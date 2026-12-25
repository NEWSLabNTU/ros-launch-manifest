import RlmProofs.Check.OwnTailBursts

/-!
# Each task's own tail on a level that bursts, checked (rlm #142)

A timer on level 0, and on level 1 a subscription (task 1) that may take every
waiting message in one dispatch, with a tail of its own, beside a timer
(task 2). `answerAllOwnTail` judges level 1 from each task's numbers to the
end of its callback; the subscription's bound to the end of its job, tail
included, is derived from its numbers and must stay below its period.

Then two runs meet the premises: one of the whole-drain executor
(`Rta.BurstExample`, a callback that takes two messages in one dispatch ahead
of a more urgent one), and one of option C (`Rta.OptionCExample`, a
subscription that starts two jobs in one pass), the second through
`RunsAllCut.of_optionC`. So the soundness theorems are not vacuous under
either executor. Their tails are 0: the runs are the ones the burst theorems
were shown non-vacuous with, each job costing 1; the checks above exercise a
non-zero tail.
-/

namespace RlmProofs.Check

namespace OwnTailBurstExample

open RlmProofs.Rta

/-- Task 0: level 0, cost 1 every 5. Task 1: level 1, the subscription, a
callback of 2 every 20. Task 2: level 1 behind it, 2 every 40. -/
def task : Fin 3 → Task
  | 0 => ⟨0, 0, 0, 1, 5, 0⟩
  | 1 => ⟨1, 0, 1, 2, 20, 0⟩
  | 2 => ⟨1, 1, 1, 2, 40, 0⟩

/-- Task 1 may burst, and the core has tails. -/
def facts : CoreFacts 3 where
  task := task
  budgeted _ := some false
  suspends _ := some false
  waits _ := some false
  bursts i := some (i = 1)
  locks := some false
  tail := some true
  slot := some fun m => m.val

/-- The subscription's job causes a tail of 1, so it is charged 3. -/
def tc : Fin 3 → Nat
  | 1 => 1
  | _ => 0

/-- The numbers, to the end of each callback. Task 1 is blocked by task 2's
job, 2, and starts by 3 after task 0's; its callback ends by 5. -/
def found : Fin 3 → Found
  | 0 => ⟨0, 1, [0], [1]⟩
  | 1 => ⟨2, 7, [3], [5]⟩
  | _ => ⟨0, 7, [4], [7]⟩

def bound (R₁ : Nat) (i : Fin 3) : Nat := if i = 0 then 1 else if i = 1 then R₁ else 7

/-- Every claim is judged, the subscription's included. -/
example : answerAllOwnTail facts (some tc) none found .nominal (bound 5) 1 = .bounded := by decide
example : answerAllOwnTail facts (some tc) none found .nominal (bound 5) 2 = .bounded := by decide
/-- The more urgent level is untouched. -/
example : answerAllOwnTail facts (some tc) none found .nominal (bound 5) 0 = .bounded := by decide
/-- A bound one too small. -/
example : answerAllOwnTail facts (some tc) none found .nominal (bound 4) 1 = .not_shown := by decide
/-- From the actual release too: with rank order restored, the claim keeps its
own origin. -/
example : answerAllOwnTail facts (some tc) none found .actual (bound 5) 1 = .bounded := by decide

/-- The subscription's job ends by 7: its tail, from 5, meets task 0's job
released at 5, so the search raises the end twice. -/
example : (facts.withTaskTail tc).core?.map (fun c => tailBound c 1 (found 1)) = some 7 := by decide

/-- The single-claim form still refuses the level: it does not read the
subscription's numbers. -/
example : answerOwnTail facts (some tc) none 1 (found 1) .nominal 5 = .unanalysable .burst := by decide
example : answerOwnTail facts (some tc) none 2 (found 2) .nominal 7 = .unanalysable .burst := by decide
/-- But it judges task 0, on its own level. -/
example : answerOwnTail facts (some tc) none 0 (found 0) .nominal 1 = .bounded := by decide

/-- **The tail decides**: with a period of 7, the subscription's callback ends
by 5, within its period, but its job, by 7, does not end before the next
message: the drain could take that one in the same dispatch. -/
def tight (T₁ : Nat) : CoreFacts 3 :=
  { facts with task := fun i => if i = 1 then { task 1 with period := T₁ } else task i }

example : answerAllOwnTail (tight 7) (some tc) none found .nominal (bound 5) 1 = .not_shown := by decide
example : answerAllOwnTail (tight 7) (some tc) none found .nominal (bound 5) 2 = .not_shown := by decide
example : answerAllOwnTail (tight 8) (some tc) none found .nominal (bound 5) 1 = .bounded := by decide
example : answerAllOwnTail (tight 8) (some tc) none found .nominal (bound 5) 2 = .bounded := by decide

/-- A burst that is not stated counts: task 2 unstated is judged as bursting
too, and its derived bound to the end of its job, 7, is below its period. -/
example : answerAllOwnTail { facts with bursts := fun i => if i = 0 then some false else none }
    (some tc) none found .nominal (bound 5) 1 = .bounded := by decide

/-- **A level that works in passes**, the shape option C keeps too: task 2
waits one more pass, so task 1 counts the passes of task 2 behind it, and
starts by 11. -/
def passing : CoreFacts 3 :=
  { facts with waits := fun i => some (i = 2),
               task := fun i => if i = 1 then { task 1 with period := 40 } else task i }

def foundPassing : Fin 3 → Found
  | 0 => ⟨0, 1, [0], [1]⟩
  | 1 => ⟨2, 14, [11], [13]⟩
  | _ => ⟨0, 7, [4], [7]⟩

def boundPassing (R₁ : Nat) (i : Fin 3) : Nat := if i = 0 then 1 else if i = 1 then R₁ else 7

example : answerAllOwnTail passing (some tc) none foundPassing .nominal (boundPassing 13) 1 = .bounded := by
  decide
example : answerAllOwnTail passing (some tc) none foundPassing .nominal (boundPassing 13) 2 = .bounded := by
  decide
example : answerAllOwnTail passing (some tc) none foundPassing .nominal (boundPassing 12) 1 = .not_shown := by
  decide

/-! ## The premises can hold: the whole-drain executor -/

/-- `Rta.BurstExample`'s two callbacks, with a tail stated and each tail 0. -/
def drainFacts : CoreFacts 2 :=
  ⟨Rta.BurstExample.core.task, fun _ => some false, fun _ => some false, fun _ => some false,
    fun i => some (i = 1), some false, some true, some fun m => m.val, [], none⟩

theorem drain_effective :
    effectiveTask drainFacts (some fun _ => 0) = ResponseExample.burstFacts fun _ => some false := by
  unfold effectiveTask CoreFacts.withTaskTail ResponseExample.burstFacts drainFacts
  simp only [Nat.add_zero]

/-- The premises of `answerAllOwnTail_sound`: `RunsAll` of the charged facts,
on a level whose second callback takes two messages in one dispatch, ahead of
the first, and a split of each job into its callback and its tail. -/
theorem drain_runs : RunsAll (effectiveTask drainFacts (some fun _ => 0)) Rta.BurstExample.core Rta.BurstExample.run ∧
    Nonempty (TailSplit drainFacts ((some fun _ => 0 : Option (Fin 2 → Nat)).getD fun _ => 0)
      Rta.BurstExample.run) := by
  rw [drain_effective]
  refine ⟨{ rules := fun _ _ _ _ => Rta.BurstExample.obeys
            in_order := fun l ho => ?_
            in_passes := fun l hb _ T => ?_
            in_bursts := fun l hb _ => ?_
            in_burst_passes := fun l hb hw T => ?_ },
          ⟨⟨fun j => Rta.BurstExample.run.cost j, fun _ => 0, fun _ => rfl, fun j => by
            rcases Rta.BurstExample.fin2 j.task with h | h <;> simp [h, drainFacts, Rta.BurstExample.run,
              Rta.BurstExample.core], fun _ => Nat.zero_le _⟩⟩⟩
  · by_cases hl : l = 0
    · subst hl
      exact absurd ho (by decide)
    · exact ResponseExample.inRankOrderElsewhere hl
  · by_cases hl : l = 0
    · subst hl
      exact absurd hb (by decide)
    · exact ⟨ResponseExample.passesElsewhere hl⟩
  · by_cases hl : l = 0
    · subst hl
      rw [ResponseExample.maybeBursts_burstFacts]
      exact Rta.BurstExample.unless_burst
    · change noneOn Rta.BurstExample.core.task _ l = false at hb
      rw [ResponseExample.noneOn_elsewhere hl] at hb
      exact absurd hb (by decide)
  · by_cases hl : l = 0
    · subst hl
      exact absurd hw (by decide)
    · change noneOn Rta.BurstExample.core.task _ l = false at hb
      rw [ResponseExample.noneOn_elsewhere hl] at hb
      exact absurd hb (by decide)

/-! ## The premises can hold: option C -/

/-- `Rta.OptionCExample`'s two callbacks, with a tail stated and each tail 0,
and the first stated to wait one more pass, so the level works in passes. -/
def optionCFacts : CoreFacts 2 :=
  ⟨Rta.OptionCExample.core.task, fun _ => some false, fun _ => some false, fun i => some (i = 0),
    fun i => some (i = 1), some false, some true, some fun m => m.val, [], none⟩

theorem optionC_level (m : Fin 2) :
    ((effectiveTask optionCFacts (some fun _ => 0)).task m).level = 0 := by
  rcases Rta.OptionCExample.fin2 m with rfl | rfl <;> rfl

theorem optionC_noneOn {p : Fin 2 → Option Bool} {l : Nat} (hl : l ≠ 0) :
    noneOn (effectiveTask optionCFacts (some fun _ => 0)).task p l = true :=
  decide_eq_true fun m hm => absurd (hm ▸ (optionC_level m).symm) (Ne.symm hl)

theorem optionC_maybeBursts :
    maybeBursts (effectiveTask optionCFacts (some fun _ => 0)) = Rta.OptionCExample.bursts := by
  funext i
  rcases Rta.OptionCExample.fin2 i with rfl | rfl <;> rfl

/-- No callback on a level: the pass rules hold of it at once. -/
def optionCElsewhere {l T : Nat} (hl : l ≠ 0) :
    Rta.Passes Rta.OptionCExample.core Rta.OptionCExample.run l T where
  pass t := t
  mono := id
  once := fun {x _ _ _} _ _ _ _ hx _ _ =>
    absurd ((Rta.OptionCExample.level x.task).symm.trans hx) (Ne.symm hl)
  own := fun i hi _ _ _ _ _ _ _ _ _ _ => absurd ((Rta.OptionCExample.level i).symm.trans hi) (Ne.symm hl)
  front := fun {x _ _ _} _ _ hx _ _ _ _ _ _ _ =>
    absurd ((Rta.OptionCExample.level x.task).symm.trans hx) (Ne.symm hl)

/-- **The option C premises give `RunsAllCut`** of the charged facts, and a
split of each job, on a level where the subscription starts two jobs in one
pass. -/
theorem optionC_runs : RunsAllCut (effectiveTask optionCFacts (some fun _ => 0)) Rta.OptionCExample.core
      Rta.OptionCExample.run 0 ∧
    Nonempty (TailSplit optionCFacts ((some fun _ => 0 : Option (Fin 2 → Nat)).getD fun _ => 0)
      Rta.OptionCExample.run) := by
  have obeys := Rta.OptionCExample.obeys
  refine ⟨RunsAllCut.of_optionC
    { rules := fun _ _ _ _ => obeys.cut 0
      in_order := fun l ho => ?_
      in_passes := fun l hb _ T => ?_ }
    obeys.only_pending Rta.OptionCExample.pass (fun l hb hc => ?_) (fun l hb hc T => ?_),
    ⟨⟨fun j => Rta.OptionCExample.run.cost j, fun _ => 0, fun _ => rfl, fun j => by
      rcases Rta.OptionCExample.fin2 j.task with h | h <;> simp [h, optionCFacts,
        Rta.OptionCExample.run, Rta.OptionCExample.core], fun _ => Nat.zero_le _⟩⟩⟩
  · by_cases hl : l = 0
    · subst hl
      exact absurd ho (by decide)
    · exact fun j _ _ _ _ _ hj _ =>
        absurd ((Rta.OptionCExample.level j.task).symm.trans hj) (Ne.symm hl)
  · by_cases hl : l = 0
    · subst hl
      exact absurd hb (by decide)
    · exact ⟨optionCElsewhere hl⟩
  · by_cases hl : l = 0
    · subst hl
      exact absurd hc (by decide)
    · rw [optionC_noneOn hl] at hb
      exact absurd hb (by decide)
  · by_cases hl : l = 0
    · subst hl
      rw [optionC_maybeBursts]
      exact ⟨Rta.OptionCExample.passes T⟩
    · rw [optionC_noneOn hl] at hb
      exact absurd hb (by decide)

end OwnTailBurstExample

end RlmProofs.Check
