import RlmProofs.Check.Response

/-!
# The lock premises can hold (rlm #124)

A run of two callbacks on two levels that share one lock under a ceiling
protocol, in which the more urgent callback really waits for the less urgent
one's critical section, and the premises of `answer_sound` hold of it:
`Obeys`, with its two lock rules, and rank order on each level. Without such a
run the bound on a locked core could be vacuously sound.

Task 0, level 0, costs 1 and is released every 4 at `4k + 1`. Task 1, level 1,
costs 3 and is released every 4 at `4k`. Task 1 runs at `4k`, takes the lock
there, holds it through `4k + 1` and `4k + 2` (at the lock's ceiling, level 0)
and lets it go when it is done. Task 0, released at `4k + 1`, is kept off the
CPU by that section and runs at `4k + 3`: a response of 3, blocking 2.
-/

namespace RlmProofs.Check.LockExample

open RlmProofs.Rta

/-- The facts: one lock, ceiling 0, held at most 2 by task 1 and not at all by
task 0. -/
def facts : CoreFacts 2 where
  task
    | 0 => ⟨0, 0, 0, 1, 4, 0⟩
    | 1 => ⟨1, 0, 1, 3, 4, 0⟩
  budgeted _ := some false
  suspends _ := some false
  waits _ := some false
  bursts _ := some false
  locks := some true
  tail := some false
  slot := some fun m => m.val
  lockFacts := [⟨.ceiling, 0, [(0, some 0), (1, some 2)]⟩]
  nested := some false

/-- The core the check builds from them. -/
def core : Core 2 where
  task := facts.task
  period_pos := by decide
  threshold_le := by decide
  critical := criticalOf facts

theorem core_eq : facts.core? = some core := by
  unfold CoreFacts.core?
  rw [dite_eq_left (by decide)]
  rfl

/-- Task 0's claim: blocked by task 1's section of 2, it is done within 3 of
its release. -/
def found : Found := ⟨2, 3, [2], [3]⟩

example : answer facts 0 found .nominal 3 = .bounded := by decide
/-- One less is not shown: the section is charged. -/
example : answer facts 0 found .nominal 2 = .not_shown := by decide
/-- A blocking term below the section is not shown either. -/
example : answer facts 0 ⟨1, 3, [2], [3]⟩ .nominal 3 = .not_shown := by decide

def run : CoreRun 2 where
  nominal i k := if i = 0 then 4 * k + 1 else 4 * k
  release i k := if i = 0 then 4 * k + 1 else 4 * k
  cost j := if j.task = 0 then 1 else 3
  runs t := if t % 4 = 3 then some ⟨0, t / 4⟩ else some ⟨1, t / 4⟩
  elevated j t := if j.task = 1 ∧ j.index = t / 4 ∧ (t % 4 = 1 ∨ t % 4 = 2) then some 0 else none

theorem fin2 (i : Fin 2) : i = 0 ∨ i = 1 := by
  rcases i with ⟨i, hi⟩
  rcases (by omega : i = 0 ∨ i = 1) with rfl | rfl
  · exact Or.inl rfl
  · exact Or.inr rfl

theorem runs0 (k t : Nat) : run.runs t = some ⟨0, k⟩ ↔ t = 4 * k + 3 := by
  simp only [run]
  split <;> simp [Job.mk.injEq] <;> omega

theorem runs1 (k t : Nat) : run.runs t = some ⟨1, k⟩ ↔ t / 4 = k ∧ t % 4 ≠ 3 := by
  simp only [run]
  split <;> simp [Job.mk.injEq] <;> omega

theorem service0 (k t : Nat) :
    run.schedule.service ⟨0, k⟩ t = if 4 * k + 3 < t then 1 else 0 := by
  induction t with
  | zero => simp [Schedule.service, countTo, sumTo]
  | succ t ih =>
    rw [service_succ, ih]
    by_cases h : run.runs t = some ⟨0, k⟩
    · rw [ite_eq_left h]
      rw [runs0] at h
      split <;> split <;> omega
    · rw [ite_eq_right h]
      rw [runs0] at h
      split <;> split <;> omega

theorem service1 (k t : Nat) :
    run.schedule.service ⟨1, k⟩ t = if t ≤ 4 * k then 0 else if 4 * k + 3 ≤ t then 3 else t - 4 * k := by
  induction t with
  | zero => simp [Schedule.service, countTo, sumTo]
  | succ t ih =>
    rw [service_succ, ih]
    by_cases h : run.runs t = some ⟨1, k⟩
    · rw [ite_eq_left h]
      rw [runs1] at h
      (repeat' split) <;> omega
    · rw [ite_eq_right h]
      rw [runs1] at h
      (repeat' split) <;> omega

theorem level (i : Fin 2) : (core.task i).level = i.val := by
  rcases fin2 i with rfl | rfl <;> rfl

theorem pending0 (k t : Nat) : run.pending ⟨0, k⟩ t ↔ 4 * k + 1 ≤ t ∧ t ≤ 4 * k + 3 := by
  unfold CoreRun.pending Schedule.completed_by
  rw [service0]
  simp only [CoreRun.schedule, run]
  by_cases h : 4 * k + 3 < t <;> simp [h] <;> omega

theorem pending1 (k t : Nat) : run.pending ⟨1, k⟩ t ↔ 4 * k ≤ t ∧ t ≤ 4 * k + 2 := by
  unfold CoreRun.pending Schedule.completed_by
  rw [service1]
  simp only [CoreRun.schedule, run]
  by_cases h₁ : t ≤ 4 * k <;> by_cases h₂ : 4 * k + 3 ≤ t <;> simp [h₁, h₂] <;> omega

theorem started0 (k t : Nat) : run.started ⟨0, k⟩ t ↔ 4 * k + 3 < t := by
  unfold CoreRun.started
  rw [service0]
  split <;> simp_all

theorem started1 (k t : Nat) : run.started ⟨1, k⟩ t ↔ 4 * k < t := by
  unfold CoreRun.started
  rw [service1]
  (repeat' split) <;> simp_all <;> omega

theorem held1 (k t : Nat) :
    held core run ⟨1, k⟩ t = if k = t / 4 ∧ (t % 4 = 1 ∨ t % 4 = 2) then 0 else 1 := by
  unfold held
  by_cases h : k = t / 4 ∧ (t % 4 = 1 ∨ t % 4 = 2)
  · have he : run.elevated ⟨1, k⟩ t = some 0 := by simp [run, h]
    rw [he, ite_eq_left h]
    rfl
  · have he : run.elevated ⟨1, k⟩ t = none := by simp_all [run]
    rw [he, ite_eq_right h]
    rfl

theorem held0 (k t : Nat) : held core run ⟨0, k⟩ t = 0 := by
  unfold held
  simp only [run]
  rw [ite_eq_right (fun h => absurd h.1 (by decide))]
  rfl

theorem critical1 : core.critical 1 0 = 2 := by decide

/-- The rules hold, the two lock rules among them. -/
theorem obeys : Obeys core run where
  releases i := by
    refine ⟨fun k => ?_, fun k => ?_, fun k => ?_⟩ <;>
      rcases fin2 i with rfl | rfl <;> simp [run, core, facts] <;> omega
  in_order i k := by rcases fin2 i with rfl | rfl <;> simp [run] <;> omega
  cost_le j := by
    rcases j with ⟨i, k⟩
    rcases fin2 i with rfl | rfl <;> simp [run, core, facts]
  only_pending := by
    rintro ⟨i, k⟩ t h
    rcases fin2 i with rfl | rfl
    · rw [runs0] at h
      rw [pending0]
      omega
    · rw [runs1] at h
      rw [pending1]
      omega
  never_idle j t _ := by
    simp only [run]
    split <;> simp
  start := by
    rintro ⟨i, k⟩ ⟨i', k'⟩ t h hns hp
    rw [level, level]
    rcases fin2 i with rfl | rfl
    · simp
    · rcases fin2 i' with rfl | rfl
      · rw [runs1] at h
        rw [started1] at hns
        rw [pending0] at hp
        omega
      · simp
  preempt := by
    rintro ⟨i, k⟩ ⟨i', k'⟩ t h hs hp
    rcases fin2 i with rfl | rfl
    · rw [runs0] at h
      rw [started0] at hs
      omega
    · rw [held1]
      rw [runs1] at h
      rw [started1] at hs
      rw [level]
      split
      · omega
      · omega
  hold := by
    rintro ⟨i, k⟩ ⟨i', k'⟩ t h hne hs hp
    rcases fin2 i with rfl | rfl
    · rw [started0] at hs
      rw [pending0] at hp
      omega
    · rw [started1] at hs
      rw [pending1] at hp
      rcases fin2 i' with rfl | rfl
      · rw [runs0] at h
        omega
      · rw [runs1] at h
        exact absurd (by rw [Job.mk.injEq]; omega) hne
  frozen := by
    rintro _ ⟨i, k⟩ t h
    simp only [run]
    rcases fin2 i with rfl | rfl
    · simp
    · have h' : ¬ (t / 4 = k ∧ t % 4 ≠ 3) := fun h' => h ((runs1 k t).mpr h')
      by_cases h₁ : k = (t + 1) / 4 ∧ ((t + 1) % 4 = 1 ∨ (t + 1) % 4 = 2)
      · exfalso
        omega
      · by_cases h₂ : k = t / 4 ∧ (t % 4 = 1 ∨ t % 4 = 2)
        · exfalso
          omega
        · simp only [true_and]
          rw [ite_eq_right h₁, ite_eq_right h₂]
  sections := by
    rintro ⟨i, k⟩ l u v hl hh _
    rcases fin2 i with rfl | rfl
    · exact absurd hl (by simp [core, facts])
    · have hl0 : l = 0 := by
        simp [core, facts] at hl
        omega
      subst hl0
      rw [critical1, service1, service1]
      -- the instant `4k`, where it holds its threshold, is not in `[u, v)`
      have h4k : ¬ (u ≤ 4 * k ∧ 4 * k < v) := fun ⟨h₁, h₂⟩ => by
        have := hh (4 * k) h₁ h₂ ((runs1 k (4 * k)).mpr (by omega))
        rw [held1] at this
        split at this <;> omega
      (repeat' split) <;> omega

/-- Rank order holds on each level: each level has one task, whose jobs never
wait together. -/
theorem in_rank_order (l : Nat) : InRankOrder core run l := by
  rintro ⟨i, k⟩ ⟨i', k'⟩ t h hns hp hl hl' hah
  dsimp only at hl hl'
  rw [level] at hl hl'
  have hi : i = i' := Fin.ext (by omega)
  subst hi
  unfold ahead at hah
  dsimp only at hah
  rcases fin2 i with rfl | rfl
  · rw [runs0] at h
    rw [pending0] at hp
    omega
  · rw [runs1] at h
    rw [started1] at hns
    rw [pending1] at hp
    omega

/-- **The premises of `answer_sound` hold** of the core the check builds and
this run: the lock rules are satisfiable, with a callback that really waits
for a section. -/
theorem runs : Runs facts core run where
  rules _ _ _ _ := obeys
  in_order l _ := in_rank_order l
  in_passes l _ ho := by
    have h₁ : noneOn facts.task facts.bursts l = true := decide_eq_true fun _ _ => Or.inl rfl
    have h₂ : noneOn facts.task facts.waits l = true := decide_eq_true fun _ _ => Or.inl rfl
    have h₃ : sharedSlotOn facts l = false :=
      decide_eq_false fun ⟨_, _, hne, _, _, hs⟩ => hne (Fin.ext hs)
    simp [orderly, calm, h₁, h₂, h₃] at ho

/-- And task 0 does wait: at `1` it is released and task 1 runs, inside its
section. -/
example : run.pending ⟨0, 0⟩ 1 ∧ run.runs 1 = some ⟨1, 0⟩ ∧ run.elevated ⟨1, 0⟩ 1 = some 0 := by
  refine ⟨(pending0 0 1).mpr (by omega), by simp [run], by simp [run]⟩

end RlmProofs.Check.LockExample
