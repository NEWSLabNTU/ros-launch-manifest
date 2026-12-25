import RlmProofs.Check.Response

/-!
# A pass's own tail, charged to the job before it (rlm #123)

A real executor does work of its own after a pass's callbacks: it drains its
session, keeps its timers and moves deadlines. `CoreFacts.tail = some true`
says so, and the check then answers `unanalysable tail` for every callback of
the core, since `Obeys` has no rule for work that is no job's.

That work cannot be a `Task`: it happens once per pass, and passes can run
back to back, so it has no minimum separation for a period to state.

**Charged to the job before it.** A tail follows the last callback of its
pass, on the same worker, before that worker takes anything else. So a run
with tails is a run without them in which each job's cost includes the tail
that may follow it: the job that ended a pass runs on through its tail. A
level `l` whose tail costs at most `tc l` is then a level whose callbacks each
cost `tc l` more (`CoreFacts.withTail`, `tailed`), and the check of that core is the
check of this one. Every job is charged, though only the last of each pass is
followed by a tail, so the charge is at least the tails' work: more than the
model does, which passes (`Response.lean`, "numbers larger than needed pass").

**The premises this adds** (`Runs` of the charged facts, and nothing proves
them):
* A tail runs on the worker of its pass, right after that pass's last
  callback, and the worker takes no job of its own level before it is done.
* While it runs, the worker holds the level the job before it held. The
  check asks that every task of a level with a tail cost has its threshold
  at its level, so that held level is the level itself; a level where some
  task holds a more urgent level is refused (`tailLevelsHold`).
* A tail of level `l` costs at most `tc l`, kernel overheads included.
* A pass that ran no callback has no tail. Work the executor does when it
  wakes with nothing to run is a task of its own (the session drain is one,
  `CoreFacts.task`).

A level whose tail cost is unstated is charged nothing: `tc l = 0` says that
level's passes have no tail. A tail stated (`tail = some true`) with no cost
at all stays `unanalysable tail`.
-/

namespace RlmProofs.Check

open RlmProofs.Rta

variable {n : Nat}

/-- A task whose every job also carries the tail its level's pass may end
with. -/
def tailed (tc : Nat → Nat) (t : Task) : Task :=
  { t with cost := t.cost + tc t.level }

/-- The facts of the same core with each level's tail charged to its tasks'
costs, and so with no tail left over. -/
def CoreFacts.withTail (f : CoreFacts n) (tc : Nat → Nat) : CoreFacts n :=
  { f with task := fun m => tailed tc (f.task m), tail := some false }

/-- Every task of a level with a tail cost has its threshold at its level, so
the level a tail holds is its own (the second premise above). -/
def tailLevelsHold (f : CoreFacts n) (tc : Nat → Nat) : Bool :=
  (List.finRange n).all fun m =>
    decide (tc (f.task m).level = 0) || decide ((f.task m).threshold = (f.task m).level)

/-- The facts the check judges: with the tail charged where one is stated
with a cost, as given otherwise. -/
def effective (f : CoreFacts n) (tc : Option (Nat → Nat)) : CoreFacts n :=
  match f.tail, tc with
  | some true, some t => f.withTail t
  | _, _ => f

/-- **The check with tails**: a stated tail with its cost (`tc`, per level)
is charged to the jobs before it; with no cost, or on a level that a task
holds above, it stays `unanalysable tail`. With no tail it is `answer`. -/
def answerTail (f : CoreFacts n) (tc : Option (Nat → Nat)) (i : Fin n) (w : Found) (o : Origin)
    (R : Nat) : Answer :=
  match f.tail, tc with
  | some true, some t =>
    if tailLevelsHold f t then answer (f.withTail t) i w o R else .unanalysable .tail
  | _, _ => answer f i w o R

/-- `answerAll` with tails, as `answerTail` is `answer` with them. -/
def answerAllTail (f : CoreFacts n) (tc : Option (Nat → Nat)) (w : Fin n → Found) (o : Origin)
    (R : Fin n → Nat) (i : Fin n) : Answer :=
  match f.tail, tc with
  | some true, some t =>
    if tailLevelsHold f t then answerAll (f.withTail t) w o R i else .unanalysable .tail
  | _, _ => answerAll f w o R i

/-- A `bounded` of `answerTail` is a `bounded` of `answer` over the facts it
judged. -/
theorem answerTail_effective {f : CoreFacts n} {tc : Option (Nat → Nat)} {i : Fin n} {w : Found}
    {o : Origin} {R : Nat} (ha : answerTail f tc i w o R = .bounded) :
    answer (effective f tc) i w o R = .bounded := by
  unfold answerTail at ha
  unfold effective
  revert ha
  generalize f.tail = x
  intro ha
  rcases x with _ | _ | _ <;> rcases tc with _ | t <;> simp only at ha ⊢ <;> try exact ha
  split at ha
  · exact ha
  · exact absurd ha (by simp)

theorem answerAllTail_effective {f : CoreFacts n} {tc : Option (Nat → Nat)} {w : Fin n → Found}
    {o : Origin} {R : Fin n → Nat} {i : Fin n} (ha : answerAllTail f tc w o R i = .bounded) :
    answerAll (effective f tc) w o R i = .bounded := by
  unfold answerAllTail at ha
  unfold effective
  revert ha
  generalize f.tail = x
  intro ha
  rcases x with _ | _ | _ <;> rcases tc with _ | t <;> simp only at ha ⊢ <;> try exact ha
  split at ha
  · exact ha
  · exact absurd ha (by simp)

/-- **What `bounded` means with tails**: every job of the callback, its tail
included, is done within `R` of the release the claim counts from, in every
run of the core whose costs carry the tails. Assumes `Runs` of the charged
facts: the premises above. -/
theorem answerTail_sound {f : CoreFacts n} {tc : Option (Nat → Nat)} {i : Fin n} {w : Found}
    {o : Origin} {R : Nat} (ha : answerTail f tc i w o R = .bounded) :
    ∃ c : Core n, c.task = (effective f tc).task ∧ ∀ r, Runs (effective f tc) c r → ∀ k,
      r.schedule.completed_by ⟨i, k⟩ (o.of r i k + R) :=
  answer_sound (answerTail_effective ha)

/-- `answerTail_sound`, with releases kept only up to the callback's level. -/
theorem answerTail_sound_cut {f : CoreFacts n} {tc : Option (Nat → Nat)} {i : Fin n} {w : Found}
    {o : Origin} {R : Nat} (ha : answerTail f tc i w o R = .bounded) :
    ∃ c : Core n, c.task = (effective f tc).task ∧
      ∀ r, RunsCut (effective f tc) c r (c.task i).level → ∀ k,
        r.schedule.completed_by ⟨i, k⟩ (o.of r i k + R) :=
  answer_sound_cut (answerTail_effective ha)

/-- `answerAll_sound` with tails. -/
theorem answerAllTail_sound {f : CoreFacts n} {tc : Option (Nat → Nat)} {w : Fin n → Found}
    {o : Origin} {R : Fin n → Nat} {i : Fin n} (ha : answerAllTail f tc w o R i = .bounded) :
    ∃ c : Core n, c.task = (effective f tc).task ∧ ∀ r, RunsAll (effective f tc) c r → ∀ k,
      r.schedule.completed_by ⟨i, k⟩ (o.of r i k + R i) :=
  answerAll_sound (answerAllTail_effective ha)

/-- `answerAllTail_sound`, with releases kept only up to the callback's level. -/
theorem answerAllTail_sound_cut {f : CoreFacts n} {tc : Option (Nat → Nat)} {w : Fin n → Found}
    {o : Origin} {R : Fin n → Nat} {i : Fin n} (ha : answerAllTail f tc w o R i = .bounded) :
    ∃ c : Core n, c.task = (effective f tc).task ∧
      ∀ r, RunsAllCut (effective f tc) c r (c.task i).level → ∀ k,
        r.schedule.completed_by ⟨i, k⟩ (o.of r i k + R i) :=
  answerAll_sound_cut (answerAllTail_effective ha)

/-! ## The example of `Rta/Response.lean`, with a tail -/

namespace TailExample

/-- `ResponseExample.facts`, with a tail stated. -/
def facts : CoreFacts 3 := { ResponseExample.facts with tail := some true }

/-- A tail with no cost stays refused. -/
example : answerTail facts none 1 ResponseExample.found .nominal 10 = .unanalysable .tail := by
  decide

/-- A tail of cost 0 on every level is the core without one. -/
example : answerTail facts (some fun _ => 0) 1 ResponseExample.found .nominal 10 = .bounded := by
  decide

/-- A tail costs the bound: task 1's numbers, which pass without one, do not
pass with a tail of 1 charged to every job. -/
example : answerTail facts (some fun _ => 1) 1 ResponseExample.found .nominal 10 = .not_shown := by
  decide

end TailExample

end RlmProofs.Check
