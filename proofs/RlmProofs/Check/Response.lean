import RlmProofs.Rta.Passes
import RlmProofs.Rta.BurstExample

/-!
# Checking a response-time bound

An analysis (nano-ros's `rta`) finds, for a callback, how long the longest
busy period is and when each job of it starts and ends. That takes a search.
The checker does not repeat it: it is given those numbers and tests the
inequalities of `Rta.Solves`, once. `answer_sound` is what a passed test means.

**Three answers.**
* `bounded`: every job of the callback is done within `R` of its release. The
  claim says of which one (`Origin`): the nominal release, which nano-ros
  reports from, or the actual one, which a path's `max_latency` and a chain
  count from.
* `unanalysable w`: a premise of the theorem does not hold, or is not stated.
  No numbers would help, so none are read.
* `not_shown`: the numbers fail the test. It is no proof that the callback is
  late.

**What makes a callback unanalysable**
* anywhere on its core: a budget (a server), a callback that waits mid-run, a
  shared lock that is not under a ceiling protocol or priority inheritance,
  nor plain with every taker on one level (rlm #138), with its sections stated
  and none nested (`locksJudged`, rlm #124), work after a pass (unless its cost is stated:
  `Check/Tail.lean` charges it to the jobs before it);
* on its own level only: tasks that may share a queue, where which do is not
  stated (`CoreFacts.slot`, nano-ros #7564), or tasks stated to share one that
  differ in level or rank;
* on its own level only: a callback that shares the level and can run for
  several messages in one dispatch (nano-ros #7449). A burst holds up a more
  urgent callback for as long as it lasts, and a pass then starts several jobs
  of one callback, which `Passes` allows only as its exception. `answerAll`, which
  reads every task's numbers at once, judges such a level after all when each
  callback that may burst responds within strictly less than its period
  (`Rta/Bursts.lean`); where a callback of it can also wait one more pass, by
  the pass count, with the same condition (`response_from_nominal_passes_bursts`).

**A level where a callback waits one more pass** (nano-ros #7428), or where
two tasks share a queue and one dispatch takes one message (nano-ros #7564),
breaks rank order, so its callbacks are checked by the bound that counts passes
(`Rta/Passes.lean`): the inequalities carry `passCountMin` beside the blocking.
That count is from the busy interval's start and larger than nano-ros's own,
so a bound nano-ros computes for such a level can be `not_shown` without being
wrong.

A premise nobody states counts as broken.

**Numbers larger than needed pass.** So an analysis may charge more than the
model does, as nano-ros does for its session drain.
-/

namespace RlmProofs.Check

open RlmProofs.Rta

/-- How a lock treats the jobs that wait for it (rlm #124). -/
inductive Protocol where
  /-- Immediate priority ceiling, or SRP: a job that takes the lock runs at its
  ceiling until it lets it go (on Linux, `PTHREAD_PRIO_PROTECT` with the
  ceiling set to the most urgent taker's priority). -/
  | ceiling
  /-- Priority inheritance: a holder runs at the level of the most urgent job
  it keeps waiting (`PTHREAD_PRIO_INHERIT`). Its ceiling, as stated, is the
  most urgent level of any taker. -/
  | inherit
  /-- A plain lock: a holder keeps its own level, so a job of a middle level
  can keep a more urgent one waiting without bound. Judged only when every
  taker is on one level (rlm #138, `LockFacts.ceilingIn`). -/
  | plain
  deriving DecidableEq, Repr

/-- One lock of a core (rlm #124). -/
structure LockFacts (n : Nat) where
  protocol : Protocol
  /-- Its ceiling: a level at least as urgent as every task that takes it. -/
  ceiling : Nat
  /-- Each task that takes it, with the longest it holds it, kernel overheads
  included; `none` is not stated. A largest hold time seen in runs is
  evidence about the lock, not a bound on it, and is not stated here. -/
  takers : List (Fin n × Option Nat)

/-- What an analysis states of one core. A field that is `none` is not
stated. -/
structure CoreFacts (n : Nat) where
  /-- **Everything that runs on the core**, not only its callbacks: the RMW
  backend's tasks, interrupt handlers, the kernel's tick and the session
  drain are tasks too, each at a level that is right for it. The check cannot
  see that one is missing, and without it `bounded` can be false. -/
  task : Fin n → Task
  /-- Whether a budget holds the task back. -/
  budgeted : Fin n → Option Bool
  /-- Whether its jobs wait mid-run. -/
  suspends : Fin n → Option Bool
  /-- Whether one of its jobs can wait one more pass of its level. -/
  waits : Fin n → Option Bool
  /-- Whether one dispatch can run several of its jobs in a row, as one of a
  nano-ros subscription does for every message that waits. -/
  bursts : Fin n → Option Bool
  /-- Whether tasks share a lock. `some true` is judged only with `lockFacts`
  (rlm #124). -/
  locks : Option Bool
  /-- Whether a pass does work of its own after its callbacks. -/
  tail : Option Bool
  /-- **The queue each task is served from** (nano-ros #7564): tasks with one
  slot are the arrival streams of one callback and share its queue. Unstated,
  any two tasks of a level may share one, and the level is refused. -/
  slot : Option (Fin n → Nat)
  /-- **The core's locks** (rlm #124), each with its protocol, its ceiling and
  each taker's longest section. -/
  lockFacts : List (LockFacts n) := []
  /-- Whether a job ever takes a lock while it holds another. Nested sections
  chain blocking, and no rule here covers them. -/
  nested : Option Bool := none

/-- Why a callback has no answer. -/
inductive Why where
  | budget
  | suspension
  | lock
  | tail
  /-- On its level: one dispatch of a callback can take several messages. -/
  | burst
  /-- On its level: tasks may share a queue, and which do is not stated. -/
  | queue
  /-- A period of 0, a threshold less urgent than its level, or tasks of one
  queue that differ in level or rank. -/
  | invalid
  /-- A task of its level or a more urgent one whose releases are not stated
  to keep a period and a jitter (format 5, `Check/Releases.lean`). -/
  | releases
  deriving DecidableEq, Repr

/-- The release a bound counts from. -/
inductive Origin where
  | nominal
  /-- Up to the jitter later than the nominal one. -/
  | actual
  deriving DecidableEq, Repr

/-- `R` covers job `q` of a busy period, which ends `f` after the period starts. -/
def covers (o : Origin) (t : Task) (R q f : Nat) : Prop :=
  match o with
  | .nominal => f + t.jitter ≤ R + q * t.period
  | .actual => f ≤ R + (q * t.period - t.jitter)

instance (o : Origin) (t : Task) (R q f : Nat) : Decidable (covers o t R q f) := by
  unfold covers
  split <;> exact inferInstance

/-- When job `k` of task `i` was released, for that origin. -/
def Origin.of {n : Nat} (o : Origin) (r : CoreRun n) (i : Fin n) (k : Nat) : Nat :=
  match o with
  | .nominal => r.nominal i k
  | .actual => r.release i k

inductive Answer where
  | bounded
  | unanalysable (why : Why)
  | not_shown
  deriving DecidableEq, Repr

/-- What the analysis found for one callback. -/
structure Found where
  /-- It covers every task that may block. -/
  blocking : Nat
  /-- The longest busy period. -/
  length : Nat
  /-- The start and the end of each of its jobs. A missing one is 0. -/
  starts : List Nat
  ends : List Nat

variable {n : Nat}

/-- Whether another task has the level of `i`. -/
def shares (task : Fin n → Task) (i : Fin n) : Bool :=
  decide (∃ m, m ≠ i ∧ (task m).level = (task i).level)

/-- `p` is stated false of every callback that shares level `l`. -/
def noneOn (task : Fin n → Task) (p : Fin n → Option Bool) (l : Nat) : Bool :=
  decide (∀ m, (task m).level = l → p m = some false ∨ shares task m = false)

/-- The queue of each task, each its own where none is stated. -/
def CoreFacts.slotFn (f : CoreFacts n) : Fin n → Nat := f.slot.getD fun m => m.val

/-- Two tasks of level `l` share a queue. A job of one can then wait one more
pass while the queue serves the other's (nano-ros #7564). -/
def sharedSlotOn (f : CoreFacts n) (l : Nat) : Bool :=
  decide (∃ p q : Fin n, p ≠ q ∧ (f.task p).level = l ∧ (f.task q).level = l ∧ f.slotFn p = f.slotFn q)

/-- No callback of level `l` waits one more pass: none is stated to, and no two
share a queue. -/
def calm (f : CoreFacts n) (l : Nat) : Bool :=
  noneOn f.task f.waits l && !sharedSlotOn f l

/-- The tasks of one queue share a level and a rank, as `Passes` asks. -/
def slotsValid (f : CoreFacts n) : Bool :=
  decide (∀ p q : Fin n, f.slotFn p = f.slotFn q →
    (f.task p).level = (f.task q).level ∧ (f.task p).rank = (f.task q).rank)

/-- No callback that shares level `l` breaks its rank order: none takes several
messages in one dispatch, and none waits one more pass. -/
def orderly (f : CoreFacts n) (l : Nat) : Bool :=
  noneOn f.task f.bursts l && calm f l

/-- **The one level every taker of lock `L` is on** (rlm #138): `none` for a
lock with no taker, or with takers on two levels or more. -/
def LockFacts.oneLevel (task : Fin n → Task) (L : LockFacts n) : Option Nat :=
  match L.takers with
  | [] => none
  | p :: _ =>
    if L.takers.all fun q => decide ((task q.1).level = (task p.1).level) then some (task p.1).level
    else none

/-- **The ceiling the check analyses lock `L` with**: the stated one, except a
plain lock whose takers are all on one level `l` (rlm #138), which is analysed
as a ceiling lock with ceiling `l`. A more urgent level never takes it, so it
never waits for it; a ceiling of `l` raises no taker, every one of level `l`
and so of threshold `l` or more urgent (`ceiling_at_own_level`); and a job of
level `l` finds it held only if the holder let it start while holding, which
`Rta.SingleLevelPlain`'s premise forbids. The stated ceiling of such a lock is
not read. -/
def LockFacts.ceilingIn (task : Fin n → Task) (L : LockFacts n) : Nat :=
  match L.protocol, L.oneLevel task with
  | .plain, some l => l
  | _, _ => L.ceiling

/-- The locks are judged (rlm #124): stated, none nested, each under a ceiling
protocol or priority inheritance with a ceiling at least as urgent as every
taker, or plain with every taker on one level (rlm #138, `LockFacts.ceilingIn`),
and every taker's section stated. -/
def locksJudged (f : CoreFacts n) : Bool :=
  decide (f.locks = some true) && !f.lockFacts.isEmpty && decide (f.nested = some false) &&
    f.lockFacts.all fun L => (decide (L.protocol = .ceiling ∨ L.protocol = .inherit) ||
        decide (L.protocol = .plain) && (L.oneLevel f.task).isSome) &&
      L.takers.all fun p => p.2.isSome && decide (L.ceilingIn f.task ≤ (f.task p.1).level)

/-- No lock, or locks the check judges. -/
def locksOk (f : CoreFacts n) : Bool := decide (f.locks = some false) || locksJudged f

/-- The longest section of task `m` on a lock whose ceiling is level `l` or
more urgent (`Core.critical`), the ceiling as the check analyses it
(`LockFacts.ceilingIn`). -/
def criticalOf (f : CoreFacts n) (m : Fin n) (l : Nat) : Nat :=
  ((f.lockFacts.filter fun L => decide (L.ceilingIn f.task ≤ l)).flatMap fun L =>
    (L.takers.filter fun p => decide (p.1 = m)).map fun p => p.2.getD 0).foldl max 0

/-- Some lock is priority-inheriting (`Core.inherit`). -/
def inheritOf (f : CoreFacts n) : Bool := f.lockFacts.any fun L => decide (L.protocol = .inherit)

/-- Why task `i` cannot be judged. -/
def excluded (f : CoreFacts n) (i : Fin n) : Option Why :=
  if ¬ ∀ m, f.budgeted m = some false then some .budget
  else if ¬ ∀ m, f.suspends m = some false then some .suspension
  else if locksOk f = false then some .lock
  else if f.tail ≠ some false then some .tail
  else if f.slot = none ∧ shares f.task i = true then some .queue
  else if slotsValid f = false then some .invalid
  else if noneOn f.task f.bursts (f.task i).level = false then some .burst
  else none

/-- The core, when its numbers make one. -/
def CoreFacts.core? (f : CoreFacts n) : Option (Core n) :=
  if h : (∀ m, 0 < (f.task m).period) ∧ ∀ m, (f.task m).threshold ≤ (f.task m).level then
    some ⟨f.task, h.1, h.2, criticalOf f, inheritOf f⟩
  else none

/-- What starts behind task `i` in its busy interval: nothing on an `orderly`
level, `passCountMin` on one that works in passes. -/
def behindCount (f : CoreFacts n) (c : Core n) (i : Fin n) (L : Nat) : Fin n → Nat :=
  if orderly f (c.task i).level then fun _ => 0 else passCountMin c i L

/-- The inequalities of `SolvesShared` with the count `X`, and the bound `R`. -/
def solves (c : Core n) (i : Fin n) (X : Fin n → Nat) (w : Found) (o : Origin) (R : Nat) : Bool :=
  let s q := w.starts.getD q 0
  let f q := w.ends.getD q 0
  let t := c.task i
  decide (0 < w.length) &&
  (List.finRange n).all (fun m => !(decide ((c.task m).threshold ≤ t.level ∧
    (t.level < (c.task m).level ∨ t.level = (c.task m).level ∧ t.rank < (c.task m).rank))) ||
    decide ((c.task m).cost ≤ w.blocking)) &&
  (List.finRange n).all (fun m => !(decide (t.level < (c.task m).threshold ∧
    (t.level < (c.task m).level ∨ t.level = (c.task m).level ∧ t.rank < (c.task m).rank))) ||
    decide (c.critical m t.level ≤ w.blocking)) &&
  (!c.inherit || decide (sumOver n (behindTask c i) (share c i) ≤ w.blocking)) &&
  decide (w.blocking + total X + sumOver n (competes c i) (fun m => demand c m w.length) ≤ w.length) &&
  (List.range (eta t.period t.jitter w.length)).all fun q =>
    decide (w.blocking + total X + q * t.cost + sumOver n (before c i) (fun m => demand c m (s q + 1)) ≤ s q) &&
    decide (s q + t.cost +
      sumOver n (preempts c i) (fun m => demand c m (f q) - demand c m (s q + 1)) ≤ f q) &&
    decide (covers o t R q (f q))

theorem solves_iff {c : Core n} {i : Fin n} {X : Fin n → Nat} {w : Found} {o : Origin} {R : Nat}
    (h : solves c i X w o R = true) :
    SolvesShared c i w.blocking X w.length (fun q => w.starts.getD q 0) (fun q => w.ends.getD q 0) ∧
    ∀ q < eta (c.task i).period (c.task i).jitter w.length,
      covers o (c.task i) R q (w.ends.getD q 0) := by
  simp only [solves, Bool.and_eq_true, List.all_eq_true, List.mem_range, List.mem_finRange,
    forall_const, decide_eq_true_eq, Bool.or_eq_true, Bool.not_eq_true', decide_eq_false_iff_not] at h
  obtain ⟨⟨⟨⟨⟨h₁, h₂⟩, h₂'⟩, h₂''⟩, h₃⟩, h₄⟩ := h
  exact ⟨⟨⟨fun m hm => (h₂ m).resolve_left fun hn => hn hm,
    fun m hm => (h₂' m).resolve_left fun hn => hn hm,
    fun hc => h₂''.resolve_left fun hn => by rw [hc] at hn; exact absurd hn (by decide)⟩, h₁, h₃,
    fun q hq => (h₄ q hq).1.1, fun q hq => (h₄ q hq).1.2⟩, fun q hq => (h₄ q hq).2⟩

/-- **The check** of the claim that `R` bounds task `i`'s response from the
release `o` names. -/
def answer (f : CoreFacts n) (i : Fin n) (w : Found) (o : Origin) (R : Nat) : Answer :=
  match excluded f i with
  | some why => .unanalysable why
  | none => match f.core? with
    | none => .unanalysable .invalid
    | some c => if solves c i (behindCount f c i w.length) w o R then .bounded else .not_shown

/-- The premises about the executor. `rules` is asked of a core that has none
of the things `excluded` refuses, `in_order` of an `orderly` level, and
`in_passes` of a level with no burst that is not orderly. Nothing here proves
them; see `Rta/Levels.lean` and `Rta/Passes.lean`. -/
structure Runs (f : CoreFacts n) (c : Core n) (r : CoreRun n) : Prop where
  rules : (∀ m, f.budgeted m = some false) → (∀ m, f.suspends m = some false) →
    locksOk f = true → f.tail = some false → Obeys c r
  in_order : ∀ l, orderly f l = true → InRankOrder c r l
  in_passes : ∀ l, noneOn f.task f.bursts l = true → orderly f l = false →
    ∀ T, Nonempty (Passes c r l T (fun _ _ => False) f.slotFn)

/-- **`Runs`, with releases kept only up to level `U`** (`ObeysCut`): the
period and jitter are asked only of the tasks of level `U` or a more urgent
one. A claim about a task of level `U` needs no more (`answer_sound_cut`). -/
structure RunsCut (f : CoreFacts n) (c : Core n) (r : CoreRun n) (U : Nat) : Prop where
  rules : (∀ m, f.budgeted m = some false) → (∀ m, f.suspends m = some false) →
    locksOk f = true → f.tail = some false → ObeysCut c r U
  in_order : ∀ l, orderly f l = true → InRankOrder c r l
  in_passes : ∀ l, noneOn f.task f.bursts l = true → orderly f l = false →
    ∀ T, Nonempty (Passes c r l T (fun _ _ => False) f.slotFn)

/-- `Runs` keeps every cut. -/
theorem Runs.cut {f : CoreFacts n} {c : Core n} {r : CoreRun n} (h : Runs f c r) (U : Nat) :
    RunsCut f c r U :=
  ⟨fun h₁ h₂ h₃ h₄ => (h.rules h₁ h₂ h₃ h₄).cut U, h.in_order, h.in_passes⟩

/-- **What `bounded` means**: every job of the callback is done within `R` of
the release the claim counts from, in every run of that core. Assumes
`RunsCut` at the callback's level: the releases of a less urgent task are never
read, so a task whose releases nothing bounds, less urgent than the callback,
costs its bound nothing. -/
theorem answer_sound_cut {f : CoreFacts n} {i : Fin n} {w : Found} {o : Origin} {R : Nat}
    (ha : answer f i w o R = .bounded) :
    ∃ c : Core n, c.task = f.task ∧ ∀ r, RunsCut f c r (c.task i).level → ∀ k,
      r.schedule.completed_by ⟨i, k⟩ (o.of r i k + R) := by
  unfold answer at ha
  split at ha
  · exact absurd ha (by simp)
  · next hex =>
    split at ha
    · exact absurd ha (by simp)
    · next c hc =>
      split at ha
      · next hs =>
        have htask : c.task = f.task := by
          unfold CoreFacts.core? at hc
          split at hc
          · rw [← Option.some.inj hc]
          · exact absurd hc (by simp)
        obtain ⟨hsol, hR⟩ := solves_iff hs
        unfold excluded at hex
        (repeat' split at hex) <;> first | (cases hex; done) | skip
        next h₁ h₂ h₃ h₄ _ _ h₅ =>
        refine ⟨c, htask, fun r hr k => ?_⟩
        have hrun := hr.rules (Classical.not_not.mp h₁) (Classical.not_not.mp h₂)
          (by simpa using h₃) (Classical.not_not.mp h₄)
        have hnb : noneOn f.task f.bursts (c.task i).level = true := by
          rw [htask]
          simpa using h₅
        cases hor : orderly f (c.task i).level with
        | true =>
          have hX : behindCount f c i w.length = fun _ => 0 := by
            unfold behindCount
            rw [hor]
            rfl
          rw [hX] at hsol
          have ho := fun T => order_of_rank (L := w.length) (T := T) hrun ((hr.in_order _ hor).before T)
          cases o with
          | nominal => exact response_from_nominal_shared hrun (ho _) hsol hR
          | actual => exact response_from_release_shared hrun (ho _) hsol hR
        | false =>
          have hX : behindCount f c i w.length = passCountMin c i w.length := by
            unfold behindCount
            rw [hor]
            rfl
          rw [hX] at hsol
          cases o with
          | nominal =>
            obtain ⟨P⟩ := hr.in_passes _ hnb hor (r.nominal i k + R)
            exact response_from_nominal_passes_min hrun P hsol hR
          | actual =>
            obtain ⟨P⟩ := hr.in_passes _ hnb hor (r.release i k + R)
            exact response_from_release_passes_min hrun P hsol hR
      · exact absurd ha (by simp)

/-- **What `bounded` means**, under `Runs`: every task's releases kept. -/
theorem answer_sound {f : CoreFacts n} {i : Fin n} {w : Found} {o : Origin} {R : Nat}
    (ha : answer f i w o R = .bounded) :
    ∃ c : Core n, c.task = f.task ∧ ∀ r, Runs f c r → ∀ k,
      r.schedule.completed_by ⟨i, k⟩ (o.of r i k + R) :=
  let ⟨c, hc, hall⟩ := answer_sound_cut ha
  ⟨c, hc, fun r hr => hall r (hr.cut _)⟩

/-! ## A plain lock whose takers share one level (rlm #138) -/

theorem LockFacts.oneLevel_spec {task : Fin n → Task} {L : LockFacts n} {l : Nat}
    (h : L.oneLevel task = some l) : ∀ p ∈ L.takers, (task p.1).level = l := by
  unfold LockFacts.oneLevel at h
  split at h
  · exact absurd h (by simp)
  · next p ps hL =>
    split at h
    · next hall =>
      intro q hq
      rw [← Option.some.inj h]
      rw [hL] at hall hq
      simpa using List.all_eq_true.mp hall q hq
    · exact absurd h (by simp)

/-- **A judged plain lock has its takers on one level**, the ceiling the check
analyses it with. -/
theorem locksJudged_plain {f : CoreFacts n} (hj : locksJudged f = true) {L : LockFacts n}
    (hL : L ∈ f.lockFacts) (hp : L.protocol = .plain) :
    ∃ l, L.oneLevel f.task = some l ∧ L.ceilingIn f.task = l := by
  unfold locksJudged at hj
  simp only [Bool.and_eq_true, List.all_eq_true] at hj
  have h := (hj.2 L hL).1
  rw [hp] at h
  simp only [reduceCtorEq, or_self, decide_false, decide_true, Bool.true_and, Bool.false_or] at h
  obtain ⟨l, hl⟩ := Option.isSome_iff_exists.mp h
  refine ⟨l, hl, ?_⟩
  unfold LockFacts.ceilingIn
  rw [hp, hl]

/-- **Which jobs hold each plain lock** (rlm #138): `holds L j t`, that job
`j` holds lock `L` in `[t, t + 1)`. The realizer's premise, monitored: only a
job of a task the facts state as a taker holds it, and only while it is
released and not done, once it has run or while it runs (`Rta.SingleLevelPlain`
says what a real run must keep for this, and that the result covers only runs
where it was seen kept). -/
def PlainTaken (f : CoreFacts n) (r : CoreRun n) (holds : LockFacts n → Job n → Nat → Prop) : Prop :=
  ∀ L ∈ f.lockFacts, L.protocol = .plain → ∀ j t, holds L j t →
    j.task ∈ L.takers.map Prod.fst ∧ r.pending j t ∧ (r.started j t ∨ r.runs t = some j)

/-- **Every judged plain lock meets `SingleLevelPlain`** at the level the check
analyses it with, in a run where it is taken as `PlainTaken` says. -/
theorem PlainTaken.single_level {f : CoreFacts n} {c : Core n} {r : CoreRun n}
    {holds : LockFacts n → Job n → Nat → Prop} (ht : PlainTaken f r holds)
    (hj : locksJudged f = true) (hc : c.task = f.task) {L : LockFacts n} (hL : L ∈ f.lockFacts)
    (hp : L.protocol = .plain) : SingleLevelPlain c r (holds L) (L.ceilingIn f.task) := by
  obtain ⟨l, hl, hce⟩ := locksJudged_plain hj hL hp
  rw [hce]
  refine ⟨fun j t hh => ?_, fun j t hh => (ht L hL hp j t hh).2⟩
  obtain ⟨p, hpm, hpj⟩ := List.mem_map.mp (ht L hL hp j t hh).1
  rw [hc, ← hpj]
  exact LockFacts.oneLevel_spec hl p hpm

/-- `answer` lets through only a core whose budgets, waits, locks and tail
`Runs.rules` asks about are as it needs. -/
theorem answer_rules {f : CoreFacts n} {i : Fin n} {w : Found} {o : Origin} {R : Nat}
    (ha : answer f i w o R = .bounded) :
    (∀ m, f.budgeted m = some false) ∧ (∀ m, f.suspends m = some false) ∧ locksOk f = true ∧
      f.tail = some false := by
  unfold answer at ha
  split at ha
  · exact absurd ha (by simp)
  · next hex =>
    unfold excluded at hex
    (repeat' split at hex) <;> first | (cases hex; done) | skip
    next h₁ h₂ h₃ h₄ _ _ _ =>
    exact ⟨Classical.not_not.mp h₁, Classical.not_not.mp h₂, by simpa using h₃,
      Classical.not_not.mp h₄⟩

/-- **What `bounded` means on a core with a plain lock** (rlm #138):
`answer_sound_cut`'s bound, and, in every run that also takes each plain lock
as `PlainTaken` says, no job of a plain lock's level runs while another holds
it, so no taker ever waits for it. A plain lock the check judges has every
taker on one level (`locksJudged_plain`) and is analysed as a ceiling lock at
that level; this is why that is sound. Assumes the facts state that tasks
share a lock: with `locks = some false` no lock is read. -/
theorem answer_sound_plain {f : CoreFacts n} {i : Fin n} {w : Found} {o : Origin} {R : Nat}
    (ha : answer f i w o R = .bounded) (hl : f.locks = some true) :
    ∃ c : Core n, c.task = f.task ∧ ∀ r holds, RunsCut f c r (c.task i).level →
      PlainTaken f r holds →
      (∀ k, r.schedule.completed_by ⟨i, k⟩ (o.of r i k + R)) ∧
      ∀ L ∈ f.lockFacts, L.protocol = .plain → ∀ j j' t, holds L j t → r.runs t = some j' →
        j ≠ j' → (c.task j'.task).level < L.ceilingIn f.task := by
  obtain ⟨c, hc, hall⟩ := answer_sound_cut ha
  obtain ⟨h₁, h₂, h₃, h₄⟩ := answer_rules ha
  have hj : locksJudged f = true := by
    unfold locksOk at h₃
    rw [hl] at h₃
    simpa using h₃
  refine ⟨c, hc, fun r holds hr ht => ⟨hall r hr, fun L hL hp j j' t hh hrun hne => ?_⟩⟩
  exact (ht.single_level hj hc hL hp).runs_more_urgent (hr.rules h₁ h₂ h₃ h₄) hh hrun hne

/-! ## The check over a whole core

A level whose subscriptions take several messages in one dispatch is judged
only by reading every task's numbers at once: each task's bound rests on the
bursting tasks' bounds being below their periods (`Rta/Bursts.lean`). So
`answerAll` takes the numbers of every task. -/

/-- Whether a task may take several messages in one dispatch: unless stated
not to. -/
def maybeBursts (f : CoreFacts n) (m : Fin n) : Bool := f.bursts m != some false

/-- Why task `i` cannot be judged by `answerAll`: as `excluded`, but a level
with a burst is judged. -/
def excludedAll (f : CoreFacts n) (i : Fin n) : Option Why :=
  if ¬ ∀ m, f.budgeted m = some false then some .budget
  else if ¬ ∀ m, f.suspends m = some false then some .suspension
  else if locksOk f = false then some .lock
  else if f.tail ≠ some false then some .tail
  else if f.slot = none ∧ shares f.task i = true then some .queue
  else if slotsValid f = false then some .invalid
  else none

/-- What may start behind a job of task `m` on a level with a burst: nothing
where no callback of the level waits one more pass, and the pass count where
one does. -/
def burstCount (f : CoreFacts n) (c : Core n) (m : Fin n) (L : Nat) : Fin n → Nat :=
  if calm f (c.task m).level then fun _ => 0 else passCountMin c m L

/-- On a level `l` with a burst: every task of it passes from the nominal
release, and every one that may burst responds within less than its period. -/
def burstLevelPasses (c : Core n) (f : CoreFacts n) (w : Fin n → Found) (R : Fin n → Nat)
    (l : Nat) : Bool :=
  (List.finRange n).all fun m => !(decide ((c.task m).level = l)) ||
    (solves c m (burstCount f c m (w m).length) (w m) .nominal (R m) &&
      (!(maybeBursts f m) || decide (R m < (c.task m).period)))

/-- **The check of every task's claim**, `R m` from the release `o` names. On
a level with a burst every claim is checked from the nominal release, which
bounds the actual one too. -/
def answerAll (f : CoreFacts n) (w : Fin n → Found) (o : Origin) (R : Fin n → Nat) (i : Fin n) :
    Answer :=
  match excludedAll f i with
  | some why => .unanalysable why
  | none => match f.core? with
    | none => .unanalysable .invalid
    | some c =>
      if noneOn f.task f.bursts (f.task i).level then
        if solves c i (behindCount f c i (w i).length) (w i) o (R i) then .bounded else .not_shown
      else if burstLevelPasses c f w R (f.task i).level then .bounded else .not_shown

/-- The premises of `answerAll`: those of `answer`, and on a level with a
burst, rank order except as a burst allows where no callback of it waits one
more pass, and the pass rules except as a burst allows where one does. -/
structure RunsAll (f : CoreFacts n) (c : Core n) (r : CoreRun n) : Prop extends Runs f c r where
  in_bursts : ∀ l, noneOn f.task f.bursts l = false → calm f l = true →
    RankOrderUnlessBurst c r (maybeBursts f) l
  in_burst_passes : ∀ l, noneOn f.task f.bursts l = false → calm f l = false →
    ∀ T, Nonempty (Passes c r l T (BurstAt r (maybeBursts f)) f.slotFn)

/-- `RunsAll`, with releases kept only up to level `U`. -/
structure RunsAllCut (f : CoreFacts n) (c : Core n) (r : CoreRun n) (U : Nat) : Prop
    extends RunsCut f c r U where
  in_bursts : ∀ l, noneOn f.task f.bursts l = false → calm f l = true →
    RankOrderUnlessBurst c r (maybeBursts f) l
  in_burst_passes : ∀ l, noneOn f.task f.bursts l = false → calm f l = false →
    ∀ T, Nonempty (Passes c r l T (BurstAt r (maybeBursts f)) f.slotFn)

/-- `RunsAll` keeps every cut. -/
theorem RunsAll.cut {f : CoreFacts n} {c : Core n} {r : CoreRun n} (h : RunsAll f c r) (U : Nat) :
    RunsAllCut f c r U :=
  { toRunsCut := h.toRuns.cut U, in_bursts := h.in_bursts, in_burst_passes := h.in_burst_passes }

theorem excluded_of_all {f : CoreFacts n} {i : Fin n} (h : excludedAll f i = none)
    (hb : noneOn f.task f.bursts (f.task i).level = true) : excluded f i = none := by
  unfold excludedAll at h
  unfold excluded
  simp_all

/-- **What `bounded` means, over the whole core**: every job of the callback
is done within `R i` of the release the claim counts from, in every run of
that core. Assumes `RunsAllCut` at the callback's level: each claim is judged
with its own cut, and what it reads of the other claims, on a level with a
burst, is of tasks of its own level. -/
theorem answerAll_sound_cut {f : CoreFacts n} {w : Fin n → Found} {o : Origin} {R : Fin n → Nat}
    {i : Fin n} (ha : answerAll f w o R i = .bounded) :
    ∃ c : Core n, c.task = f.task ∧ ∀ r, RunsAllCut f c r (c.task i).level → ∀ k,
      r.schedule.completed_by ⟨i, k⟩ (o.of r i k + R i) := by
  unfold answerAll at ha
  split at ha
  · exact absurd ha (by simp)
  · next hex =>
    split at ha
    · exact absurd ha (by simp)
    · next c hc =>
      have htask : c.task = f.task := by
        unfold CoreFacts.core? at hc
        split at hc
        · rw [← Option.some.inj hc]
        · exact absurd hc (by simp)
      split at ha
      · -- no burst on the level: `answer`'s own argument
        next hnb =>
        have hans : answer f i (w i) o (R i) = .bounded := by
          unfold answer
          rw [excluded_of_all hex hnb]
          simp only [hc]
          exact ha
        obtain ⟨c', ht, hall⟩ := answer_sound_cut hans
        exact ⟨c', ht, fun r hr => hall r hr.toRunsCut⟩
      · next hnb =>
        split at ha
        · next hpass =>
          refine ⟨c, htask, fun r hr k => ?_⟩
          -- the executor's rules, from what `excludedAll` let through
          have hrun : ObeysCut c r (c.task i).level := by
            unfold excludedAll at hex
            (repeat' split at hex) <;> first | (cases hex; done) | skip
            next h₁ h₂ h₃ h₄ _ _ =>
            exact hr.rules (Classical.not_not.mp h₁) (Classical.not_not.mp h₂)
              (by simpa using h₃) (Classical.not_not.mp h₄)
          have hlev : ∀ m, (c.task m).level = (c.task i).level →
              solves c m (burstCount f c m (w m).length) (w m) .nominal (R m) = true ∧
                (maybeBursts f m = true → R m < (c.task m).period) := fun m hm => by
            unfold burstLevelPasses at hpass
            have := List.all_eq_true.mp hpass m (List.mem_finRange m)
            rw [htask] at hm
            simp only [htask, hm, decide_true, Bool.not_true, Bool.false_or, Bool.and_eq_true,
              Bool.or_eq_true, Bool.not_eq_true', decide_eq_true_eq] at this
            refine ⟨by simpa [htask] using this.1, fun hb => ?_⟩
            rcases this.2 with h | h
            · rw [hb] at h
              exact absurd h (by decide)
            · simpa [htask] using h
          have hbelow : ∀ m, (c.task m).level = (c.task i).level → maybeBursts f m = true →
              R m < (c.task m).period := fun m hm hb => (hlev m hm).2 hb
          have hbl : noneOn f.task f.bursts (c.task i).level = false := by
            rw [htask]
            simpa using hnb
          have hall : r.schedule.completed_by ⟨i, k⟩ (r.nominal i k + R i) := by
            by_cases hwaits : calm f (c.task i).level = true
            · have hcount : ∀ m, (c.task m).level = (c.task i).level →
                  burstCount f c m (w m).length = fun _ => 0 := fun m hm => by
                unfold burstCount
                rw [hm]
                simp [hwaits]
              have hrub := hr.in_bursts (c.task i).level hbl hwaits
              exact Rta.response_from_nominal_bursts hrun hrub
                (B := fun m => (w m).blocking) (L := fun m => (w m).length)
                (s := fun m q => (w m).starts.getD q 0) (f := fun m q => (w m).ends.getD q 0)
                (fun m hm => hcount m hm ▸ (solves_iff (hlev m hm).1).1)
                (fun m hm q hq => (solves_iff (hlev m hm).1).2 q hq)
                hbelow i k rfl
            · have hcount : ∀ m, (c.task m).level = (c.task i).level →
                  burstCount f c m (w m).length = passCountMin c m (w m).length := fun m hm => by
                unfold burstCount
                rw [hm]
                simp [hwaits]
              have hP := hr.in_burst_passes (c.task i).level hbl (by simpa using hwaits)
              exact Rta.response_from_nominal_passes_bursts hrun (fun T => Classical.choice (hP T))
                (B := fun m => (w m).blocking) (L := fun m => (w m).length)
                (s := fun m q => (w m).starts.getD q 0) (f := fun m q => (w m).ends.getD q 0)
                (fun m hm => hcount m hm ▸ (solves_iff (hlev m hm).1).1)
                (fun m hm q hq => (solves_iff (hlev m hm).1).2 q hq)
                hbelow i k rfl
          cases o with
          | nominal => exact hall
          | actual =>
            exact completed_mono
              (Nat.add_le_add_right ((hrun.releases i (Nat.le_refl _)).not_early k) _) hall
        · exact absurd ha (by simp)

/-- **What `bounded` means, over the whole core**, under `RunsAll`. -/
theorem answerAll_sound {f : CoreFacts n} {w : Fin n → Found} {o : Origin} {R : Fin n → Nat}
    {i : Fin n} (ha : answerAll f w o R i = .bounded) :
    ∃ c : Core n, c.task = f.task ∧ ∀ r, RunsAll f c r → ∀ k,
      r.schedule.completed_by ⟨i, k⟩ (o.of r i k + R i) :=
  let ⟨c, hc, hall⟩ := answerAll_sound_cut ha
  ⟨c, hc, fun r hr => hall r (hr.cut _)⟩

/-! ## The example of `Rta/Response.lean`, checked -/

namespace ResponseExample

/-- Nothing excluded. -/
def facts : CoreFacts 3 where
  task := Rta.Example.core.task
  budgeted _ := some false
  suspends _ := some false
  waits _ := some false
  bursts _ := some false
  locks := some false
  tail := some false
  slot := some fun m => m.val

def found : Found := ⟨3, 10, [5, 7], [7, 10]⟩

example : answer facts 1 found .nominal 10 = .bounded := by decide
/-- From the actual release it is shorter, as the jitter of 3 is not in it. -/
example : answer facts 1 found .actual 7 = .bounded := by decide
example : answer facts 1 found .actual 6 = .not_shown := by decide
/-- A bound one too small. -/
example : answer facts 1 found .nominal 9 = .not_shown := by decide
/-- A start before what is ahead of it is done. -/
example : answer facts 1 ⟨3, 10, [4, 7], [7, 10]⟩ .nominal 10 = .not_shown := by decide
/-- A second job left out. -/
example : answer facts 1 ⟨3, 10, [5], [7]⟩ .nominal 10 = .not_shown := by decide
/-- Larger numbers than needed pass, with a larger bound. -/
example : answer facts 1 ⟨4, 12, [7, 9], [10, 12]⟩ .nominal 13 = .bounded := by decide

/-- A callback of the same level that may wait one more pass, here task 2, one
less urgent: task 1 is checked by the count of passes. Task 2 may start once
more than the 6 competing jobs a busy period of 10 can hold, 3 each, so no
numbers pass: the count is larger than nano-ros's own. -/
example : answer { facts with waits := fun i => some (i = 2) } 1 found .nominal 10 = .not_shown := by
  decide
/-- Task 2 itself has nothing behind it, so it is checked as before: its one job
starts by 4, after the jobs ahead of it, and is done by 7. -/
example : answer { facts with waits := fun i => some (i = 2) } 2 ⟨0, 10, [4], [7]⟩ .nominal 7 =
    .bounded := by decide
/-- Not the other levels: task 0 is alone on its own. -/
example : answer { facts with waits := fun i => some (i = 2) } 0 ⟨0, 1, [0], [1]⟩ .nominal 1 = .bounded := by
  decide
/-- And a callback alone on its level waits for no other. -/
example : answer { facts with waits := fun i => some (i = 0) } 0 ⟨0, 1, [0], [1]⟩ .nominal 1 = .bounded := by
  decide
/-- One that may take a burst of messages does the same. -/
example : answer { facts with bursts := fun i => some (i = 2) } 1 found .nominal 10 =
    .unanalysable .burst := by decide
/-- A premise nobody states counts as broken. -/
example : answer { facts with locks := none } 1 found .nominal 10 = .unanalysable .lock := by decide
/-- Unstated queues: task 1 shares its level, so it may share a queue. -/
example : answer { facts with slot := none } 1 found .nominal 10 = .unanalysable .queue := by decide
/-- But task 0 is alone on its level, and shares nothing. -/
example : answer { facts with slot := none } 0 ⟨0, 1, [0], [1]⟩ .nominal 1 = .bounded := by decide
/-- Tasks 1 and 2 of one queue would differ in rank, which no queue does. -/
example : answer { facts with slot := some fun m => if m = 2 then 1 else m.val } 1 found .nominal 10 =
    .unanalysable .invalid := by decide

/-- Over the whole core, task 2 may take a burst of messages: task 1 is
judged, since task 2's own bound of 7 is below its period of 20. -/
def foundAll : Fin 3 → Found
  | 1 => found
  | 2 => ⟨0, 10, [4], [7]⟩
  | _ => ⟨0, 1, [0], [1]⟩

example : answerAll { facts with bursts := fun i => some (i = 2) } foundAll .nominal
    (fun i => if i = 1 then 10 else if i = 2 then 7 else 1) 1 = .bounded := by decide
/-- Task 2's bound equal to its period is not enough: a message done just as the
next arrives lets the same dispatch take that one too. -/
example : answerAll { facts with bursts := fun i => some (i = 2) } foundAll .nominal
    (fun i => if i = 1 then 10 else if i = 2 then 20 else 1) 1 = .not_shown := by decide
/-- With a callback of the level that also waits one more pass, it is judged by
the pass count, which on this core is too large for these numbers of task 1,
as it is for `answer`. -/
example : answerAll { facts with bursts := fun i => some (i = 2), waits := fun i => some (i = 1) }
    foundAll .nominal (fun i => if i = 1 then 10 else if i = 2 then 7 else 1) 1 =
    .not_shown := by decide

/-- The premises can hold: the run of `Rta/Response.lean`. -/
example : ∃ r, Runs (n := 1) ⟨Rta.Example.single.task, fun _ => some false, fun _ => some false,
    fun _ => some false, fun _ => some false, some false, some false, some fun m => m.val, [], none⟩
    Rta.Example.single r :=
  ⟨Rta.Example.run, fun _ _ _ _ => Rta.Example.run_obeys, fun l _ => Rta.Example.run_in_rank_order l,
    fun l _ ho => by
      simp [orderly, calm, noneOn, sharedSlotOn, Fin.ext_iff] at ho⟩

/-- And those of the check over the whole core. -/
example : ∃ r, RunsAll (n := 1) ⟨Rta.Example.single.task, fun _ => some false, fun _ => some false,
    fun _ => some false, fun _ => some false, some false, some false, some fun m => m.val, [], none⟩
    Rta.Example.single r :=
  ⟨Rta.Example.run, ⟨fun _ _ _ _ => Rta.Example.run_obeys, fun l _ => Rta.Example.run_in_rank_order l,
    fun l _ ho => by
      simp [orderly, calm, noneOn, sharedSlotOn, Fin.ext_iff] at ho⟩, fun l hb _ => by simp [noneOn] at hb,
    fun l hb _ => by simp [noneOn] at hb⟩


/-! ### A level with a burst, with slack

Tasks 1 and 2 share a level, 1 every 20 each, and task 2 may burst. -/

def slackTask : Fin 3 → Rta.Task
  | 0 => ⟨0, 0, 0, 1, 10, 0⟩
  | 1 => ⟨1, 0, 1, 1, 20, 0⟩
  | 2 => ⟨1, 1, 1, 1, 20, 0⟩

def slack : CoreFacts 3 := { facts with task := slackTask, bursts := fun i => some (i = 2) }

/-- What the check is given where task 1 also waits one more pass: its count is
then the pass count, one job of task 2, so it starts by 5 and is done by 6. -/
def foundSlack : Fin 3 → Found
  | 0 => ⟨0, 1, [0], [1]⟩
  | 1 => ⟨1, 6, [5], [6]⟩
  | _ => ⟨0, 3, [2], [3]⟩

def boundsSlack (R₂ : Nat) (i : Fin 3) : Nat := if i = 0 then 1 else if i = 1 then 6 else R₂

/-- Where no callback of the level waits, task 1 is bounded. -/
example : answerAll slack foundSlack .nominal (boundsSlack 3) 1 = .bounded := by decide
/-- And where task 1 also waits one more pass, by the pass count. -/
example : answerAll { slack with waits := fun i => some (i = 1) } foundSlack .nominal (boundsSlack 3) 1 =
    .bounded := by decide
example : answerAll { slack with waits := fun i => some (i = 1) } foundSlack .nominal (boundsSlack 3) 2 =
    .bounded := by decide
/-- Not with task 2's bound at its period. -/
example : answerAll { slack with waits := fun i => some (i = 1) } foundSlack .nominal (boundsSlack 20) 1 =
    .not_shown := by decide

/-! ### The premises can hold on a level with a burst

`Rta.BurstExample.run`: two callbacks on one level, and the less urgent takes
two of its messages in one dispatch, ahead of the more urgent one. -/

theorem noneOn_elsewhere {p : Fin 2 → Option Bool} {l : Nat} (hl : l ≠ 0) :
    noneOn Rta.BurstExample.core.task p l = true :=
  decide_eq_true fun m hm => absurd (hm ▸ (Rta.BurstExample.level m).symm) (Ne.symm hl)

/-- No callback on a level: the pass rules hold of it at once. -/
def passesElsewhere {l T : Nat} (hl : l ≠ 0) : Rta.Passes Rta.BurstExample.core Rta.BurstExample.run l T where
  pass t := t
  mono := id
  once := fun {x _ _ _} _ _ _ _ hx _ _ => absurd ((Rta.BurstExample.level x.task).symm.trans hx) (Ne.symm hl)
  own := fun i hi _ _ _ _ _ _ _ _ _ _ => absurd ((Rta.BurstExample.level i).symm.trans hi) (Ne.symm hl)
  front := fun {x _ _ _} _ _ hx _ _ _ _ _ _ _ => absurd ((Rta.BurstExample.level x.task).symm.trans hx) (Ne.symm hl)

theorem inRankOrderElsewhere {l : Nat} (hl : l ≠ 0) : InRankOrder Rta.BurstExample.core Rta.BurstExample.run l :=
  fun j _ _ _ _ _ hj _ => absurd ((Rta.BurstExample.level j.task).symm.trans hj) (Ne.symm hl)

def burstFacts (waits : Fin 2 → Option Bool) : CoreFacts 2 :=
  ⟨Rta.BurstExample.core.task, fun _ => some false, fun _ => some false, waits,
    fun i => some (i = 1), some false, some false, some fun m => m.val, [], none⟩

theorem maybeBursts_burstFacts (w : Fin 2 → Option Bool) :
    maybeBursts (burstFacts w) = Rta.BurstExample.bursts := by
  funext i
  rcases Rta.BurstExample.fin2 i with rfl | rfl <;> rfl

/-- The premises of the check over the whole core, on a level with a burst. -/
example : RunsAll (burstFacts fun _ => some false) Rta.BurstExample.core Rta.BurstExample.run where
  rules _ _ _ _ := Rta.BurstExample.obeys
  in_order l ho := by
    by_cases hl : l = 0
    · subst hl
      exact absurd ho (by decide)
    · exact inRankOrderElsewhere hl
  in_passes l hb _ T := by
    by_cases hl : l = 0
    · subst hl
      exact absurd hb (by decide)
    · exact ⟨passesElsewhere hl⟩
  in_bursts l hb _ := by
    by_cases hl : l = 0
    · subst hl
      rw [maybeBursts_burstFacts]
      exact Rta.BurstExample.unless_burst
    · change noneOn Rta.BurstExample.core.task _ l = false at hb
      rw [noneOn_elsewhere hl] at hb
      exact absurd hb (by decide)
  in_burst_passes l hb hw T := by
    by_cases hl : l = 0
    · subst hl
      exact absurd hw (by decide)
    · change noneOn Rta.BurstExample.core.task _ l = false at hb
      rw [noneOn_elsewhere hl] at hb
      exact absurd hb (by decide)

/-- And where task 0 also waits one more pass. -/
example : RunsAll (burstFacts fun i => some (i = 0)) Rta.BurstExample.core Rta.BurstExample.run where
  rules _ _ _ _ := Rta.BurstExample.obeys
  in_order l ho := by
    by_cases hl : l = 0
    · subst hl
      exact absurd ho (by decide)
    · exact inRankOrderElsewhere hl
  in_passes l hb _ T := by
    by_cases hl : l = 0
    · subst hl
      exact absurd hb (by decide)
    · exact ⟨passesElsewhere hl⟩
  in_bursts l hb hw := by
    by_cases hl : l = 0
    · subst hl
      exact absurd hw (by decide)
    · change noneOn Rta.BurstExample.core.task _ l = false at hb
      rw [noneOn_elsewhere hl] at hb
      exact absurd hb (by decide)
  in_burst_passes l hb _ T := by
    by_cases hl : l = 0
    · subst hl
      rw [maybeBursts_burstFacts]
      exact ⟨Rta.BurstExample.passes T⟩
    · change noneOn Rta.BurstExample.core.task _ l = false at hb
      rw [noneOn_elsewhere hl] at hb
      exact absurd hb (by decide)

end ResponseExample

end RlmProofs.Check
