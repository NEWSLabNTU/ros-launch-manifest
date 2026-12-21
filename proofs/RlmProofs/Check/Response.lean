import RlmProofs.Rta.Response

/-!
# Checking a response-time bound

An analysis (nano-ros's `rta`) finds, for a callback, how long the longest
busy period is and when each job of it starts and ends. That takes a search.
The checker does not repeat it: it is given those numbers and tests the
inequalities of `Rta.Solves`, once. `answer_sound` is what a passed test means.

**Three answers.**
* `bounded`: every job of the callback is done within `R` of its nominal
  release.
* `unanalysable w`: a premise of the theorem does not hold, or is not stated.
  No numbers would help, so none are read.
* `not_shown`: the numbers fail the test. It is no proof that the callback is
  late.

**What makes a callback unanalysable**
* anywhere on its core: a budget (a server), a callback that waits mid-run, a
  lock inside the RMW library, work after a pass;
* on its own level only: a callback that shares the level and can wait one
  more pass of it (nano-ros #7428). Its bound needs a second theorem, one that
  counts passes.

A premise nobody states counts as broken.

**Numbers larger than needed pass.** So an analysis may charge more than the
model does, as nano-ros does for its session drain.
-/

namespace RlmProofs.Check

open RlmProofs.Rta

/-- What an analysis states of one core. A field that is `none` is not
stated. -/
structure CoreFacts (n : Nat) where
  task : Fin n → Task
  /-- Whether a budget holds the task back. -/
  budgeted : Fin n → Option Bool
  /-- Whether its jobs wait mid-run. -/
  suspends : Fin n → Option Bool
  /-- Whether one of its jobs can wait one more pass of its level. -/
  waits : Fin n → Option Bool
  /-- Whether tasks share a lock the levels do not account for. -/
  locks : Option Bool
  /-- Whether a pass does work of its own after its callbacks. -/
  tail : Option Bool

/-- Why a callback has no answer. -/
inductive Why where
  | budget
  | suspension
  | lock
  | tail
  /-- On its level: a callback can wait one more pass. -/
  | extra_pass
  /-- A period of 0, or a threshold less urgent than its level. -/
  | invalid
  deriving DecidableEq, Repr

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

/-- No callback that shares level `l` waits one more pass of it. -/
def orderly (f : CoreFacts n) (l : Nat) : Bool :=
  decide (∀ m, (f.task m).level = l → f.waits m = some false ∨ shares f.task m = false)

/-- Why task `i` cannot be judged. -/
def excluded (f : CoreFacts n) (i : Fin n) : Option Why :=
  if ¬ ∀ m, f.budgeted m = some false then some .budget
  else if ¬ ∀ m, f.suspends m = some false then some .suspension
  else if f.locks ≠ some false then some .lock
  else if f.tail ≠ some false then some .tail
  else if orderly f (f.task i).level = false then some .extra_pass
  else none

/-- The core, when its numbers make one. -/
def CoreFacts.core? (f : CoreFacts n) : Option (Core n) :=
  if h : (∀ m, 0 < (f.task m).period) ∧ ∀ m, (f.task m).threshold ≤ (f.task m).level then
    some ⟨f.task, h.1, h.2⟩
  else none

/-- The inequalities of `Solves`, and the bound `R` from the nominal release. -/
def solves (c : Core n) (i : Fin n) (w : Found) (R : Nat) : Bool :=
  let s q := w.starts.getD q 0
  let f q := w.ends.getD q 0
  let t := c.task i
  decide (0 < w.length) &&
  (List.finRange n).all (fun m => !(decide ((c.task m).threshold ≤ t.level ∧
    (t.level < (c.task m).level ∨ t.level = (c.task m).level ∧ t.rank < (c.task m).rank))) ||
    decide ((c.task m).cost ≤ w.blocking)) &&
  decide (w.blocking + sumOver n (competes c i) (fun m => demand c m w.length) ≤ w.length) &&
  (List.range (eta t.period t.jitter w.length)).all fun q =>
    decide (w.blocking + q * t.cost + sumOver n (before c i) (fun m => demand c m (s q + 1)) ≤ s q) &&
    decide (s q + t.cost +
      sumOver n (preempts c i) (fun m => demand c m (f q) - demand c m (s q + 1)) ≤ f q) &&
    decide (f q + t.jitter ≤ R + q * t.period)

theorem solves_iff {c : Core n} {i : Fin n} {w : Found} {R : Nat} (h : solves c i w R = true) :
    Solves c i w.blocking w.length (fun q => w.starts.getD q 0) (fun q => w.ends.getD q 0) ∧
    ∀ q < eta (c.task i).period (c.task i).jitter w.length,
      w.ends.getD q 0 + (c.task i).jitter ≤ R + q * (c.task i).period := by
  simp only [solves, Bool.and_eq_true, List.all_eq_true, List.mem_range, List.mem_finRange,
    forall_const, decide_eq_true_eq, Bool.or_eq_true, Bool.not_eq_true', decide_eq_false_iff_not] at h
  obtain ⟨⟨⟨h₁, h₂⟩, h₃⟩, h₄⟩ := h
  exact ⟨⟨fun m hm => (h₂ m).resolve_left fun hn => hn hm, h₁, h₃,
    fun q hq => (h₄ q hq).1.1, fun q hq => (h₄ q hq).1.2⟩, fun q hq => (h₄ q hq).2⟩

/-- **The check** of the claim that `R` bounds task `i`'s response from its
nominal release. -/
def answer (f : CoreFacts n) (i : Fin n) (w : Found) (R : Nat) : Answer :=
  match excluded f i with
  | some why => .unanalysable why
  | none => match f.core? with
    | none => .unanalysable .invalid
    | some c => if solves c i w R then .bounded else .not_shown

/-- The premises about the executor. `rules` is asked of a core that has none
of the things `excluded` refuses, `in_order` of a level where no callback
waits one more pass. Nothing here proves them; see `Rta/Levels.lean`. -/
structure Runs (f : CoreFacts n) (c : Core n) (r : CoreRun n) : Prop where
  rules : (∀ m, f.budgeted m = some false) → (∀ m, f.suspends m = some false) →
    f.locks = some false → f.tail = some false → Obeys c r
  in_order : ∀ l, orderly f l = true → InRankOrder c r l

/-- **What `bounded` means**: every job of the callback is done within `R` of
its nominal release, in every run of that core. Assumes `Runs`. -/
theorem answer_sound {f : CoreFacts n} {i : Fin n} {w : Found} {R : Nat}
    (ha : answer f i w R = .bounded) :
    ∃ c : Core n, c.task = f.task ∧ ∀ r, Runs f c r → ∀ k,
      r.schedule.completed_by ⟨i, k⟩ (r.nominal i k + R) := by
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
        next h₁ h₂ h₃ h₄ h₅ =>
        refine ⟨c, htask, fun r hr k => ?_⟩
        refine response_from_nominal (hr.rules (Classical.not_not.mp h₁) (Classical.not_not.mp h₂)
          (Classical.not_not.mp h₃) (Classical.not_not.mp h₄)) (hr.in_order _ ?_) hsol hR k
        rw [htask]
        simpa using h₅
      · exact absurd ha (by simp)

/-! ## The example of `Rta/Response.lean`, checked -/

namespace ResponseExample

/-- Nothing excluded. -/
def facts : CoreFacts 3 where
  task := Rta.Example.core.task
  budgeted _ := some false
  suspends _ := some false
  waits _ := some false
  locks := some false
  tail := some false

def found : Found := ⟨3, 10, [5, 7], [7, 10]⟩

example : answer facts 1 found 10 = .bounded := by decide
/-- A bound one too small. -/
example : answer facts 1 found 9 = .not_shown := by decide
/-- A start before what is ahead of it is done. -/
example : answer facts 1 ⟨3, 10, [4, 7], [7, 10]⟩ 10 = .not_shown := by decide
/-- A second job left out. -/
example : answer facts 1 ⟨3, 10, [5], [7]⟩ 10 = .not_shown := by decide
/-- Larger numbers than needed pass, with a larger bound. -/
example : answer facts 1 ⟨4, 12, [7, 9], [10, 12]⟩ 13 = .bounded := by decide

/-- A callback of the same level that may wait one more pass, here one less
urgent, leaves the level without an answer. -/
example : answer { facts with waits := fun i => some (i = 2) } 1 found 10 =
    .unanalysable .extra_pass := by decide
/-- Not the other levels: task 0 is alone on its own. -/
example : answer { facts with waits := fun i => some (i = 2) } 0 ⟨0, 1, [0], [1]⟩ 1 = .bounded := by
  decide
/-- And a callback alone on its level waits for no other. -/
example : answer { facts with waits := fun i => some (i = 0) } 0 ⟨0, 1, [0], [1]⟩ 1 = .bounded := by
  decide
/-- A premise nobody states counts as broken. -/
example : answer { facts with locks := none } 1 found 10 = .unanalysable .lock := by decide

/-- The premises can hold: the run of `Rta/Response.lean`. -/
example : ∃ r, Runs (n := 1) ⟨Rta.Example.single.task, fun _ => some false, fun _ => some false,
    fun _ => some false, some false, some false⟩ Rta.Example.single r :=
  ⟨Rta.Example.run, fun _ _ _ _ => Rta.Example.run_obeys, fun l _ => Rta.Example.run_in_rank_order l⟩

end ResponseExample

end RlmProofs.Check
