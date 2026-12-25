import RlmProofs.Check.EqualRanks

/-!
# Callbacks of one level with equal ranks (rlm #139)

A plain node with three periodic callbacks under stock rclcpp states no order
between them, so they are stated as one level with equal ranks: the executor
may serve them in any order. The checks below show what that costs.

| task | level | rank | C | T |
|---|---|---|---|---|
| 0 | 0 | 0 | 1 | 10 |
| 1 | 0 | 0 | 2 | 10 |
| 2 | 0 | 0 | 3 | 10 |

Each is charged the other two as ahead of it, so each is bounded at 6, the
bound of the order that serves it last. Ranked last among distinct ranks it
gets the same 6 (`answer_congr_behind` says so for every core); ranked first
it would get 4, which equal ranks never claim.

Then a run (`run`) of two such tasks, cost 1 every 4, served in one order in
even windows and in the other in odd ones. The premises hold of it (`runs`),
so the check's bound of 2 is a statement about it, and it is tight for both:
each is served second in some window, done exactly 2 after its release.
Without such a run, acceptance of equal ranks could be vacuously sound.
-/

namespace RlmProofs.Check.EqualRankExample

open RlmProofs.Rta

/-! ## Three timers of one level and one rank -/

def three : CoreFacts 3 where
  task
    | 0 => ⟨0, 0, 0, 1, 10, 0⟩
    | 1 => ⟨0, 0, 0, 2, 10, 0⟩
    | 2 => ⟨0, 0, 0, 3, 10, 0⟩
  budgeted _ := some false
  suspends _ := some false
  waits _ := some false
  bursts _ := some false
  locks := some false
  tail := some false
  slot := some fun m => m.val

/-- Each starts once the other two are done: by 5, 4 and 3. -/
def foundThree : Fin 3 → Found
  | 0 => ⟨0, 6, [5], [6]⟩
  | 1 => ⟨0, 6, [4], [6]⟩
  | 2 => ⟨0, 6, [3], [6]⟩

example : answer three 0 (foundThree 0) .nominal 6 = .bounded := by decide
example : answer three 1 (foundThree 1) .nominal 6 = .bounded := by decide
example : answer three 2 (foundThree 2) .nominal 6 = .bounded := by decide
example : answerAll three foundThree .nominal (fun _ => 6) 0 = .bounded := by decide
/-- Not 5: some order serves task 0 after both others. -/
example : answer three 0 ⟨0, 6, [4], [5]⟩ .nominal 5 = .not_shown := by decide
/-- Nor the bound of the order that serves it first: equal ranks state no
such order. -/
example : answer three 0 ⟨0, 1, [0], [1]⟩ .nominal 1 = .not_shown := by decide

/-- Task 0 ranked first among distinct ranks: blocked by one job behind it, at
most 3, and done by 4. -/
example : answer (three.withRanks fun m => m.val) 0 ⟨3, 4, [3], [4]⟩ .nominal 4 = .bounded := by
  decide
/-- Ranked last: the same 6 as with equal ranks. -/
example : answer (three.withRanks fun m => 2 - m.val) 0 (foundThree 0) .nominal 6 = .bounded := by
  decide

/-- **And that is so for any numbers**: the claim about task 0 with equal ranks
is answered as with task 0 ranked last, the others keeping one rank. -/
example (w : Found) (o : Origin) (R : Nat) :
    answer three 0 w o R = answer (three.withRanks fun m => if m = 0 then 1 else 0) 0 w o R :=
  (answer_congr_behind (by decide) (by decide) w o R).symm

/-! ## Two equal ranks served in both orders -/

def task : Fin 2 → Task := fun _ => ⟨0, 0, 0, 1, 4, 0⟩

def facts : CoreFacts 2 where
  task := task
  budgeted _ := some false
  suspends _ := some false
  waits _ := some false
  bursts _ := some false
  locks := some false
  tail := some false
  slot := some fun m => m.val

/-- Each starts after the other's job of its window: by 1, done by 2. -/
def found : Found := ⟨0, 2, [1], [2]⟩

example : answer facts 0 found .nominal 2 = .bounded := by decide
example : answer facts 1 found .nominal 2 = .bounded := by decide
example : answer facts 0 ⟨0, 2, [0], [1]⟩ .nominal 1 = .not_shown := by decide

/-- The instant job `k` of task `i` runs: task 0 first in even windows, task 1
first in odd ones. -/
def slotOf (i : Fin 2) (k : Nat) : Nat := 4 * k + (k + i.val) % 2

/-- Both released every 4; in window `k`, the job at offset `p < 2` is task
`(k + p) % 2`'s. -/
def run : CoreRun 2 where
  nominal _ k := 4 * k
  release _ k := 4 * k
  cost _ := 1
  runs t := if t % 4 < 2 then some ⟨⟨(t / 4 + t % 4) % 2, Nat.mod_lt _ (by decide)⟩, t / 4⟩ else none

/-- The two orders: task 0 then task 1 in window 0, task 1 then task 0 in
window 1. -/
example : run.runs 0 = some ⟨0, 0⟩ ∧ run.runs 1 = some ⟨1, 0⟩ ∧ run.runs 4 = some ⟨1, 1⟩ ∧
    run.runs 5 = some ⟨0, 1⟩ := by decide

theorem runs_iff (j : Job 2) (t : Nat) : run.runs t = some j ↔ t = slotOf j.task j.index := by
  rcases j with ⟨⟨i, hi⟩, k⟩
  simp only [run, slotOf]
  split
  · simp only [Option.some.injEq, Job.mk.injEq, Fin.mk.injEq]
    omega
  · simp only [reduceCtorEq, false_iff]
    omega

theorem service_eq (j : Job 2) (t : Nat) :
    run.schedule.service j t = if slotOf j.task j.index < t then 1 else 0 := by
  induction t with
  | zero => simp [Schedule.service, countTo, sumTo]
  | succ t ih =>
    rw [service_succ, ih]
    simp only [runs_iff]
    (repeat' split) <;> omega

theorem slotOf_ge (i : Fin 2) (k : Nat) : 4 * k ≤ slotOf i k ∧ slotOf i k ≤ 4 * k + 1 := by
  unfold slotOf
  omega

/-- A job waits from its release to the instant it runs. -/
theorem pending_iff (j : Job 2) (t : Nat) :
    run.pending j t ↔ 4 * j.index ≤ t ∧ t ≤ slotOf j.task j.index := by
  unfold CoreRun.pending Schedule.completed_by
  rw [service_eq]
  simp only [run, CoreRun.schedule]
  constructor
  · rintro ⟨h₁, h₂⟩
    refine ⟨h₁, ?_⟩
    split at h₂ <;> omega
  · rintro ⟨h₁, h₂⟩
    refine ⟨h₁, ?_⟩
    split <;> omega

theorem started_iff (j : Job 2) (t : Nat) : run.started j t ↔ slotOf j.task j.index < t := by
  unfold CoreRun.started
  rw [service_eq]
  split <;> omega

variable {c : Core 2}

/-- **The rules hold**, for every core with these tasks. -/
theorem obeys (hc : c.task = task) : Obeys c run := by
  refine ⟨fun i => ?_, fun i k => ?_, fun j => ?_, fun j t h => ?_, fun j t hp => ?_,
    fun j j' t _ _ _ => ?_, fun j j' t _ _ _ => ?_, fun j j' t h hne hs hp => ?_,
    frozen_unelevated (fun _ _ => rfl), sections_unelevated (fun _ _ => rfl)⟩
  · refine ⟨fun k => ?_, fun k => ?_, fun k => ?_⟩ <;> simp [run, hc, task] <;> omega
  · simp only [run]
    omega
  · simp [run, hc, task]
  · rw [runs_iff] at h
    have := slotOf_ge j.task j.index
    exact (pending_iff j t).mpr ⟨by omega, by omega⟩
  · rw [pending_iff] at hp
    have := slotOf_ge j.task j.index
    simp only [run]
    rw [ite_eq_left (by omega)]
    exact Option.some_ne_none _
  · simp [hc, task]
  · simp [held, run, hc, task]
  · rw [started_iff] at hs
    rw [pending_iff] at hp
    omega

/-- **Rank order holds, though the order changes every window**: equal ranks
state none (`not_ahead_of_equal_rank`), and a task's own jobs keep theirs. -/
theorem in_rank_order (hc : c.task = task) (l : Nat) : InRankOrder c run l := by
  intro j j' t h _ hp _ _ ha
  rw [runs_iff] at h
  rw [pending_iff] at hp
  by_cases ht : j'.task = j.task
  · have := slotOf_ge j.task j.index
    have := slotOf_ge j'.task j'.index
    simp only [ahead, hc, task, ht] at ha
    omega
  · exact not_ahead_of_equal_rank c (by simp [hc, task]) (by simp [hc, task]) ht ha

/-- **The premises of the check hold** in this run. -/
theorem runs (hc : c.task = task) : Runs facts c run where
  rules _ _ _ _ := obeys hc
  in_order l _ := in_rank_order hc l
  in_passes l _ ho := by
    have h₁ : noneOn facts.task facts.bursts l = true := decide_eq_true fun _ _ => Or.inl rfl
    have h₂ : noneOn facts.task facts.waits l = true := decide_eq_true fun _ _ => Or.inl rfl
    have h₃ : sharedSlotOn facts l = false :=
      decide_eq_false fun ⟨_, _, hne, _, _, hs⟩ => hne (Fin.ext hs)
    simp [orderly, calm, h₁, h₂, h₃] at ho

/-- **So the check's bound is a statement about this run**: every job of
either task is done within 2 of its release, whichever order its window
serves them in. -/
theorem bounded (i : Fin 2) : ∀ k, run.schedule.completed_by ⟨i, k⟩ (run.nominal i k + 2) := by
  have ha : answer facts i found .nominal 2 = .bounded := by revert i; decide
  obtain ⟨c, hc, hall⟩ := answer_sound ha
  exact hall run (runs hc)

/-- **And 2 is tight for both**: task 1 is served second in window 0, task 0
in window 1, each then done no sooner than 2 after its release. -/
example : ¬ run.schedule.completed_by ⟨1, 0⟩ (run.nominal 1 0 + 1) ∧
    ¬ run.schedule.completed_by ⟨0, 1⟩ (run.nominal 0 1 + 1) := by
  unfold Schedule.completed_by
  rw [service_eq, service_eq]
  decide

end RlmProofs.Check.EqualRankExample
