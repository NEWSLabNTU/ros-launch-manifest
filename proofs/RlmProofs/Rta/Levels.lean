import RlmProofs.Rta.Arrivals

/-!
# The scheduling model: one core, levels and preemption thresholds

What nano-ros does on one core (RFC-0150, S7): levels are scheduled by fixed
priority with preemption between them, and inside a level one worker runs its
callbacks to completion. That is fixed priority with preemption thresholds
(Wang and Saksena 1999). Level 0 is the most urgent, and rank 0 inside a
level.

**Thresholds, not a relation.** `threshold i` is the level a job of task `i`
holds once it has started: only levels more urgent than that preempt it. It
is at least as urgent as the task's own level, so a level's callbacks never
preempt each other. An arbitrary relation "cannot preempt" would not do: were
`mid` allowed to preempt a started `lo` and `hi` not, `mid` would delay `hi`
through `lo`, and no blocking term counts that (nros 241's review of rlm
#76).

**Named premises of what is built on this**
* Every cost includes the kernel's overheads.
* No server, no self-suspension, and no work after a pass. A checker refuses
  a core that has one.
* **A shared lock is under a ceiling protocol** (rlm #124): a job inside a
  critical section holds the lock's ceiling (`CoreRun.elevated`, `held`),
  changes the level it holds only while it runs (`Obeys.frozen`), and runs at
  most its stated section at a stretch at that level while a job of that level
  or a more urgent one waits (`Obeys.sections`). A run with no lock meets
  both. Priority inheritance breaks `frozen`, a waiting job
  raising the holder's level while the holder does not run, so a core with an
  inheriting lock (`Core.inherit`) is not asked it; several jobs behind can
  then block, one per task, and the blocking covers their sum.
* **A plain lock is judged only when every taker is on one level `l`**
  (rlm #138), and then as a ceiling lock with ceiling `l`, which raises no
  taker (`ceiling_at_own_level`). That rests on `SingleLevelPlain`: a job
  holds it only while it is released and not done, and from its first instant
  on, so a level-`l` job never runs while another holds it
  (`SingleLevelPlain.runs_more_urgent`) and no taker ever waits for it
  (`SingleLevelPlain.never_waits`). The realizer monitors what makes a real
  run meet it: one CPU, no suspension while holding, no yield to a job of the
  same level while holding, and no mutex shared with another process.
* **No callback of the level waits one more pass of it** (`InRankOrder`).
  That breaks rule 5 inside the level: less urgent jobs start while it waits.
  It happens to a timer that comes due during a pass, and to any callback
  released again in a pass it already ran in, so the premise does not hold for
  a level that a timer shares. nano-ros bounds such a level by counting passes
  (nano-ros #7428). `Response.lean`'s general bounds (`*_shared`) replace this
  premise with `Order`: a task's own jobs in order, and a count of what starts
  behind them. `Passes.lean` gives that count for a level that works in
  passes, looser than nano-ros's own. Only the bounds of that level's own
  tasks need either premise.
* **One dispatch runs one job.** A nano-ros subscription runs its callback for
  every message that waits (nano-ros #7449), so the later ones of a burst go
  ahead of a more urgent callback of the level. That breaks `InRankOrder` too.
  `Bursts.lean` replaces it with `RankOrderUnlessBurst`, which allows exactly
  that, and recovers rank order where every task that bursts responds within
  less than its period (`response_from_nominal_bursts`).
* **Releases are read only up to the bounded task's level** (`ObeysCut`): a
  less urgent task holds the task up only by blocking, so how often it is
  released, which nothing may bound for a callback released by messages, is
  never read.
* **The executor schedules by rules 1 to 6**: the fields of `Obeys`, and
  `InRankOrder` for the level. Nothing here proves it. Its evidence is nano-ros's: the dispatch rule settled in
  nano-ros #7191 and the tests that pin it.
-/

namespace RlmProofs.Rta

/-- A callback, as a task of one core. -/
structure Task where
  level : Nat
  rank : Nat
  /-- The level its jobs hold once started. -/
  threshold : Nat
  /-- The longest its jobs run, kernel overheads included. -/
  cost : Nat
  period : Nat
  jitter : Nat

/-- The `n` tasks of a core, and what a checker has to test of them. -/
structure Core (n : Nat) where
  task : Fin n → Task
  period_pos : ∀ i, 0 < (task i).period
  /-- A started job holds its own level or a more urgent one. -/
  threshold_le : ∀ i, (task i).threshold ≤ (task i).level
  /-- **Its longest critical section** on a lock whose ceiling is level `ℓ`
  or more urgent (rlm #124): the most a job of the task runs, at a stretch,
  while it holds a level `ℓ` or more urgent that is more urgent than its
  threshold (`Obeys.sections`). Two sections taken back to back, with no
  instant run at its own threshold between them, are one. 0 for a task that
  takes no lock. -/
  critical : Fin n → Nat → Nat := fun _ _ => 0
  /-- **Some lock is priority-inheriting** (rlm #124): a holder runs at the
  level of the most urgent job it keeps waiting, which may rise while it does
  not run. `false`: every lock is under a ceiling protocol. -/
  inherit : Bool := false

/-- Job `k` of task `i`, counted in the order of release. -/
structure Job (n : Nat) where
  task : Fin n
  index : Nat
  deriving DecidableEq

/-- A run of the core: what is released, what each job costs, and which job
has the CPU in each instant `[t, t + 1)`. -/
structure CoreRun (n : Nat) where
  nominal : Fin n → Nat → Nat
  release : Fin n → Nat → Nat
  cost : Job n → Nat
  runs : Nat → Option (Job n)
  /-- **The level a job holds while it is in a critical section** (rlm #124),
  the ceiling of the lock it holds; `none` outside one. Under a ceiling
  protocol (immediate priority ceiling, SRP) a job that takes a lock runs at
  that lock's ceiling until it lets it go. -/
  elevated : Job n → Nat → Option Nat := fun _ _ => none

namespace CoreRun

variable {n : Nat}

/-- The run as the abstract theorem sees it. -/
def schedule (r : CoreRun n) : Schedule (Job n) where
  arrival j := r.release j.task j.index
  cost := r.cost
  served j t := decide (r.runs t = some j)

/-- Released and not done. -/
def pending (r : CoreRun n) (j : Job n) (t : Nat) : Prop :=
  r.release j.task j.index ≤ t ∧ ¬ r.schedule.completed_by j t

/-- It has had the CPU before `t`. -/
def started (r : CoreRun n) (j : Job n) (t : Nat) : Prop := 0 < r.schedule.service j t

end CoreRun

/-- **The level a started job holds at `t`**: its threshold, or the ceiling of
the lock it holds when that is more urgent. -/
def held {n : Nat} (c : Core n) (r : CoreRun n) (j : Job n) (t : Nat) : Nat :=
  match r.elevated j t with
  | some l => min l (c.task j.task).threshold
  | none => (c.task j.task).threshold

theorem held_le_threshold {n : Nat} (c : Core n) (r : CoreRun n) (j : Job n) (t : Nat) :
    held c r j t ≤ (c.task j.task).threshold := by
  unfold held
  split <;> omega

theorem held_le_level {n : Nat} (c : Core n) (r : CoreRun n) (j : Job n) (t : Nat) :
    held c r j t ≤ (c.task j.task).level :=
  Nat.le_trans (held_le_threshold c r j t) (c.threshold_le j.task)

theorem held_of_none {n : Nat} {c : Core n} {r : CoreRun n} {j : Job n} {t : Nat}
    (h : r.elevated j t = none) : held c r j t = (c.task j.task).threshold := by
  unfold held
  rw [h]

/-- `j` is to start before `j'` when both wait: a more urgent level, else a
more urgent rank; and one task's jobs in the order of their index, also when
jitter releases two at one instant. Between tasks of equal rank there is no
rule, so the bound holds for any order. nano-ros takes the one registered
first, not the one released first. -/
def ahead {n : Nat} (c : Core n) (j j' : Job n) : Prop :=
  let t := c.task j.task
  let t' := c.task j'.task
  t.level < t'.level ∨ t.level = t'.level ∧ (t.rank < t'.rank ∨ j.task = j'.task ∧ j.index < j'.index)

/-- **Equal ranks state no order** (rlm #139): of two jobs of different tasks
with one level and one rank, neither is ahead of the other. So `InRankOrder`
lets the executor start them in either order, a different one in each pass if
it likes, and every bound built on it holds for each such order. What a bound
charges for such a task is what it charges for one ranked ahead
(`before_of_equal_rank`), and never a blocking (`not_blocks_of_equal_rank`). -/
theorem not_ahead_of_equal_rank {n : Nat} (c : Core n) {j j' : Job n}
    (hl : (c.task j.task).level = (c.task j'.task).level)
    (hr : (c.task j.task).rank = (c.task j'.task).rank) (hne : j.task ≠ j'.task) : ¬ ahead c j j' := by
  unfold ahead
  dsimp only
  omega

/-- **The rules of the scheduler**, 1 to 6. A bound for a task reads rule 6's
`releases` only of its own level and the more urgent ones (`ObeysCut`). -/
structure Obeys {n : Nat} (c : Core n) (r : CoreRun n) : Prop where
  /-- Rule 6. Releases keep the period and the jitter. -/
  releases : ∀ i, Releases (c.task i).period (c.task i).jitter (r.nominal i) (r.release i)
  /-- Rule 6. A task's jobs are released in the order of their index. -/
  in_order : ∀ i k, r.release i k ≤ r.release i (k + 1)
  /-- Rule 1. No job costs more than its task's cost. -/
  cost_le : ∀ j, r.cost j ≤ (c.task j.task).cost
  /-- Rule 1. Only a job that is released and not done runs. -/
  only_pending : ∀ j t, r.runs t = some j → r.pending j t
  /-- Rule 2. The CPU is never idle while a job waits. -/
  never_idle : ∀ j t, r.pending j t → r.runs t ≠ none
  /-- Rule 5, between levels. A job starts only when none of a more urgent
  level waits. -/
  start : ∀ j j' t, r.runs t = some j → ¬ r.started j t → r.pending j' t →
    ¬ (c.task j'.task).level < (c.task j.task).level
  /-- Rule 3. A started job is preempted at once by a level the level it
  holds allows: its threshold, or the ceiling of a lock it holds. -/
  preempt : ∀ j j' t, r.runs t = some j → r.started j t → r.pending j' t →
    ¬ (c.task j'.task).level < held c r j t
  /-- Rules 3 and 4. And by no other: while it is not done, what else runs is
  of such a level, so never a job of its own. -/
  hold : ∀ j j' t, r.runs t = some j' → j ≠ j' → r.started j t → r.pending j t →
    (c.task j'.task).level < held c r j t
  /-- **The ceiling protocol** (rlm #124). A job takes or lets go of a lock
  only while it runs, so the level it holds changes only then. Priority
  inheritance breaks this, a waiting job raising the holder's level, so it is
  asked only of a core with no inheriting lock. -/
  frozen : c.inherit = false → ∀ j t, r.runs t ≠ some j → r.elevated j (t + 1) = r.elevated j t
  /-- **Sections are as stated** (rlm #124): a job that, at every instant it
  runs in `[u, v)`, holds level `l` or a more urgent one, `l` more urgent than
  its threshold, is inside one critical section on a lock with a ceiling of
  `l` or more urgent, and runs at most `Core.critical` in it. Under priority
  inheritance the ceiling is the most urgent level of any taker, and this
  holds when sections do not nest, a holder's level rises only while it holds
  a lock, and it lets a lock go only while it runs: once out of its section it
  holds its threshold, and takes the next lock only by running at it.

  Asked only of a stretch in which, at every instant, a job of level `l` or a
  more urgent one waits (rlm #129, D5): a lock released piece by piece with a
  handoff to the most urgent waiter is then let go after each piece, while
  with nobody waiting its pieces may run back to back. Two pieces taken back
  to back while such a job waits are one section. -/
  sections : ∀ (x : Job n) (l u v : Nat), l < (c.task x.task).threshold →
    (∀ t, u ≤ t → t < v → r.runs t = some x → held c r x t ≤ l) →
    (∀ t, u ≤ t → t < v → ∃ p : Job n, r.pending p t ∧ (c.task p.task).level ≤ l) →
    r.schedule.service x v ≤ r.schedule.service x u + c.critical x.task l

/-- **The rules of the scheduler, with releases kept only up to level `U`**:
`Obeys`, except that rule 6's period and jitter are asked only of the tasks of
level `U` or a more urgent one. A bound for a task of level `U` needs no more
(`Response.lean`): a less urgent task holds it up only by blocking, through
`start`, `preempt`, `hold` and `sections`, never by what it releases. So a
task whose releases nothing bounds, a callback released by messages, costs
the bounds of the more urgent levels nothing. Its fields are those of
`Obeys`; see there. -/
structure ObeysCut {n : Nat} (c : Core n) (r : CoreRun n) (U : Nat) : Prop where
  releases : ∀ i, (c.task i).level ≤ U →
    Releases (c.task i).period (c.task i).jitter (r.nominal i) (r.release i)
  in_order : ∀ i k, r.release i k ≤ r.release i (k + 1)
  cost_le : ∀ j, r.cost j ≤ (c.task j.task).cost
  only_pending : ∀ j t, r.runs t = some j → r.pending j t
  never_idle : ∀ j t, r.pending j t → r.runs t ≠ none
  start : ∀ j j' t, r.runs t = some j → ¬ r.started j t → r.pending j' t →
    ¬ (c.task j'.task).level < (c.task j.task).level
  preempt : ∀ j j' t, r.runs t = some j → r.started j t → r.pending j' t →
    ¬ (c.task j'.task).level < held c r j t
  hold : ∀ j j' t, r.runs t = some j' → j ≠ j' → r.started j t → r.pending j t →
    (c.task j'.task).level < held c r j t
  frozen : c.inherit = false → ∀ j t, r.runs t ≠ some j → r.elevated j (t + 1) = r.elevated j t
  sections : ∀ (x : Job n) (l u v : Nat), l < (c.task x.task).threshold →
    (∀ t, u ≤ t → t < v → r.runs t = some x → held c r x t ≤ l) →
    (∀ t, u ≤ t → t < v → ∃ p : Job n, r.pending p t ∧ (c.task p.task).level ≤ l) →
    r.schedule.service x v ≤ r.schedule.service x u + c.critical x.task l

/-- **Every task's releases keep their period and jitter: every cut.** -/
theorem Obeys.cut {n : Nat} {c : Core n} {r : CoreRun n} (h : Obeys c r) (U : Nat) :
    ObeysCut c r U :=
  ⟨fun i _ => h.releases i, h.in_order, h.cost_le, h.only_pending, h.never_idle, h.start,
    h.preempt, h.hold, h.frozen, h.sections⟩

/-- A cut keeps every less urgent cut. -/
theorem ObeysCut.mono {n : Nat} {c : Core n} {r : CoreRun n} {U U' : Nat} (h : ObeysCut c r U)
    (hU : U' ≤ U) : ObeysCut c r U' :=
  ⟨fun i hi => h.releases i (Nat.le_trans hi hU), h.in_order, h.cost_le, h.only_pending,
    h.never_idle, h.start, h.preempt, h.hold, h.frozen, h.sections⟩

/-- With every task under the cut, it is `Obeys`. -/
theorem ObeysCut.obeys {n : Nat} {c : Core n} {r : CoreRun n} {U : Nat} (h : ObeysCut c r U)
    (hU : ∀ i, (c.task i).level ≤ U) : Obeys c r :=
  ⟨fun i => h.releases i (hU i), h.in_order, h.cost_le, h.only_pending, h.never_idle, h.start,
    h.preempt, h.hold, h.frozen, h.sections⟩

/-- **Rule 5, inside level `l`**: its jobs start in the order of `ahead`. A
level needs it only for the bounds of its own tasks, so a level that breaks
it costs the other levels nothing. -/
def InRankOrder {n : Nat} (c : Core n) (r : CoreRun n) (l : Nat) : Prop :=
  ∀ j j' t, r.runs t = some j → ¬ r.started j t → r.pending j' t →
    (c.task j.task).level = l → (c.task j'.task).level = l → ¬ ahead c j' j

/-- Rule 5 inside level `l`, before the instant `T` only. A bound for a job due
by `T` needs no more (`Response.lean`). -/
def InRankOrderBefore {n : Nat} (c : Core n) (r : CoreRun n) (l T : Nat) : Prop :=
  ∀ j j' t, t < T → r.runs t = some j → ¬ r.started j t → r.pending j' t →
    (c.task j.task).level = l → (c.task j'.task).level = l → ¬ ahead c j' j

theorem InRankOrder.before {n : Nat} {c : Core n} {r : CoreRun n} {l : Nat} (h : InRankOrder c r l)
    (T : Nat) : InRankOrderBefore c r l T :=
  fun j j' t _ => h j j' t

/-- The tasks that may block task `i`: they are not to start before its jobs,
and once started they hold `i`'s level or a more urgent one. -/
def blocks {n : Nat} (c : Core n) (i b : Fin n) : Prop :=
  (c.task b).threshold ≤ (c.task i).level ∧
    ((c.task i).level < (c.task b).level ∨
      (c.task i).level = (c.task b).level ∧ (c.task i).rank < (c.task b).rank)

/-- **A task of `i`'s level and rank blocks it by no rule** (rlm #139): it is
not behind `i`, so the bound charges its jobs as it charges those ranked
ahead, never as a blocking. -/
theorem not_blocks_of_equal_rank {n : Nat} (c : Core n) {i m : Fin n}
    (hl : (c.task m).level = (c.task i).level) (hr : (c.task m).rank = (c.task i).rank) :
    ¬ blocks c i m := by
  unfold blocks
  omega

/-- The tasks whose critical sections may block task `i` (rlm #124): not to
start before its jobs, and holding a level less urgent than `i`'s outside a
section, so they hold `i` back only from inside one. -/
def lockBlocks {n : Nat} (c : Core n) (i b : Fin n) : Prop :=
  (c.task i).level < (c.task b).threshold ∧
    ((c.task i).level < (c.task b).level ∨
      (c.task i).level = (c.task b).level ∧ (c.task i).rank < (c.task b).rank)

/-- Nor through a critical section (rlm #139). -/
theorem not_lockBlocks_of_equal_rank {n : Nat} (c : Core n) {i m : Fin n}
    (hl : (c.task m).level = (c.task i).level) (hr : (c.task m).rank = (c.task i).rank) :
    ¬ lockBlocks c i m := by
  unfold lockBlocks
  omega

/-- **At most one job blocks.** Two started, unfinished jobs that both hold a
level at least as urgent as `ℓ` while not being more urgent than `ℓ`
themselves cannot be: the second could not have started. -/
theorem one_blocker {n : Nat} {c : Core n} {r : CoreRun n} {U : Nat} (h : ObeysCut c r U) {i : Fin n} {j j' : Job n}
    {t : Nat} (hb : blocks c i j.task) (hb' : blocks c i j'.task) (hne : j ≠ j')
    (hrun : r.runs t = some j') (hs : r.started j t) (hp : r.pending j t) : False := by
  have hold := Nat.lt_of_lt_of_le (h.hold j j' t hrun hne hs hp) (held_le_threshold c r j t)
  obtain ⟨h₁, h₂⟩ := hb
  obtain ⟨_, h₄⟩ := hb'
  omega

/-! ## A plain lock whose takers share one level (rlm #138) -/

/-- **A plain lock all of whose holders are of level `l`** (rlm #138): the
premise under which the check analyses such a lock as a ceiling lock with
ceiling `l` (`Check.LockFacts.ceilingIn`). `holds j t` is that job `j` holds
the lock in `[t, t + 1)`.

* `level`: only jobs of level `l` ever hold it; the takers the facts state are
  all of that level, and every job that takes it is of a task stated among them.
* `inside`: a job holds it only while it is released and not done, and only
  once it has run or while it runs. So the lock is let go before the callback
  ends: it is never held across the executor's yield between callbacks, while
  another job of the level starts.

**The realizer monitors it, and the result covers only runs where it held.**
The model has one CPU and no job that suspends, so a real run is one of its
runs, with this premise, only when: the unit is pinned to one CPU; no
critical section suspends (a holder that sleeps lets a job of its level run);
nothing yields to a job of the same level while holding the lock (nano-ros's
ranked executor yields between callbacks); and no mutex is shared with
another process, whose threads are no task of the core (play_launch #244
measured Fast DDS's shared-memory transport taking interprocess mutexes
without priority inheritance; `meta.middleware_env` is the evidence that none
is in use). Under the rules of `ObeysCut` it then follows that no job of level
`l` runs while another holds the lock (`runs_more_urgent`), so no taker ever
waits for it (`never_waits`). -/
structure SingleLevelPlain {n : Nat} (c : Core n) (r : CoreRun n) (holds : Job n → Nat → Prop)
    (l : Nat) : Prop where
  level : ∀ j t, holds j t → (c.task j.task).level = l
  inside : ∀ j t, holds j t → r.pending j t ∧ (r.started j t ∨ r.runs t = some j)

/-- **A ceiling at a taker's own level raises it to nothing**: a job of level
`l` holds at most its threshold, at least as urgent as `l`, so the ceiling `l`
leaves `held` as it is. A plain lock analysed with that ceiling is charged as
a lock that elevates nobody, which a plain lock is. -/
theorem ceiling_at_own_level {n : Nat} (c : Core n) {i : Fin n} {l : Nat}
    (hl : (c.task i).level = l) : min l (c.task i).threshold = (c.task i).threshold :=
  Nat.min_eq_right (hl ▸ c.threshold_le i)

/-- **While a job holds the lock, only a more urgent level runs** (rlm #138):
whatever else runs is of a level more urgent than `l`, so never a taker. -/
theorem SingleLevelPlain.runs_more_urgent {n : Nat} {c : Core n} {r : CoreRun n}
    {holds : Job n → Nat → Prop} {l U : Nat} (hp : SingleLevelPlain c r holds l)
    (h : ObeysCut c r U) {j j' : Job n} {t : Nat} (hh : holds j t) (hrun : r.runs t = some j')
    (hne : j ≠ j') : (c.task j'.task).level < l := by
  obtain ⟨hpend, hs | hr⟩ := hp.inside j t hh
  · have h₁ := h.hold j j' t hrun hne hs hpend
    have h₂ := held_le_level c r j t
    rw [hp.level j t hh] at h₂
    omega
  · rw [hr] at hrun
    exact absurd (Option.some.inj hrun) hne

/-- **No taker waits for the lock** (rlm #138): a job that holds it at some
instant never runs while another job holds it. So the lock holds up no job,
of its level or of any other, and its sections block only as a ceiling-`l`
lock's do. -/
theorem SingleLevelPlain.never_waits {n : Nat} {c : Core n} {r : CoreRun n}
    {holds : Job n → Nat → Prop} {l U : Nat} (hp : SingleLevelPlain c r holds l)
    (h : ObeysCut c r U) {j j' : Job n} {t t' : Nat} (hh : holds j t) (hrun : r.runs t = some j')
    (hne : j ≠ j') : ¬ holds j' t' := fun hh' => by
  have := hp.runs_more_urgent h hh hrun hne
  rw [hp.level j' t' hh'] at this
  exact Nat.lt_irrefl _ this

end RlmProofs.Rta
