import RlmProofs.Check.Response

/-!
# A plain lock whose takers share one level (rlm #138)

A plain lock (no ceiling, no inheritance) is judged when every taker is on one
level `l`, and analysed as a ceiling lock with ceiling `l`
(`LockFacts.ceilingIn`). The checks below show the answers: the same bound as
the lock stated under a ceiling protocol at `l`, a more urgent task that does
not take it unaffected, and takers on two levels still refused.

Then a run where the premises hold (`runs`, `taken`): task 1, level 1, holds a
plain lock through its whole job, and task 0, level 0, which does not take it,
preempts it inside that section and is done one instant after its release.
Without such a run the acceptance could be vacuously sound.
-/

namespace RlmProofs.Check.PlainLockExample

open RlmProofs.Rta

/-! ## The answers -/

/-- Three tasks: task 0 alone on level 0, tasks 1 and 2 on level 1. Tasks 1
and 2 share a plain lock, each holding it at most 1. Its stated ceiling, 0, is
not read: the check analyses it with ceiling 1. -/
def facts : CoreFacts 3 where
  task
    | 0 => ⟨0, 0, 0, 1, 4, 0⟩
    | 1 => ⟨1, 0, 1, 2, 8, 0⟩
    | 2 => ⟨1, 1, 1, 2, 8, 0⟩
  budgeted _ := some false
  suspends _ := some false
  waits _ := some false
  bursts _ := some false
  locks := some true
  tail := some false
  slot := some fun m => m.val
  lockFacts := [⟨.plain, 0, [(1, some 1), (2, some 1)]⟩]
  nested := some false

/-- The same lock under a ceiling protocol at level 1. -/
def asCeiling : CoreFacts 3 := { facts with lockFacts := [⟨.ceiling, 1, [(1, some 1), (2, some 1)]⟩] }

/-- The plain lock is judged, and analysed with ceiling 1. -/
example : locksJudged facts = true := by decide
example : (facts.lockFacts.map (·.ceilingIn facts.task)) = [1] := by decide

/-- Task 0 does not take it, and its bound is that of a core with no lock:
done 1 after its release. -/
example : answer facts 0 ⟨0, 1, [0], [1]⟩ .nominal 1 = .bounded := by decide
example : answer { facts with locks := some false, lockFacts := [] } 0 ⟨0, 1, [0], [1]⟩ .nominal 1 =
    .bounded := by decide
/-- Stated as a ceiling lock with ceiling 0 instead, task 0 would be charged a
section. -/
example : answer { facts with lockFacts := [⟨.ceiling, 0, [(1, some 1), (2, some 1)]⟩] } 0
    ⟨0, 1, [0], [1]⟩ .nominal 1 = .not_shown := by decide

/-- Task 1, blocked by task 2's job (rank behind it, same level): 6, as for the
ceiling lock at level 1, and 5 is not shown for either. -/
example : answer facts 1 ⟨2, 6, [3], [6]⟩ .nominal 6 = .bounded := by decide
example : answer asCeiling 1 ⟨2, 6, [3], [6]⟩ .nominal 6 = .bounded := by decide
example : answer facts 1 ⟨2, 6, [3], [6]⟩ .nominal 5 = .not_shown := by decide
example : answer asCeiling 1 ⟨2, 6, [3], [6]⟩ .nominal 5 = .not_shown := by decide
example : answer facts 2 ⟨0, 6, [3], [6]⟩ .nominal 6 = .bounded := by decide

/-- Takers on two levels: still refused. -/
example : answer { facts with lockFacts := [⟨.plain, 0, [(0, some 1), (1, some 1)]⟩] } 0
    ⟨0, 1, [0], [1]⟩ .nominal 1 = .unanalysable .lock := by decide
/-- A plain lock with no taker names no level, and is refused too. -/
example : answer { facts with lockFacts := [⟨.plain, 0, []⟩] } 0 ⟨0, 1, [0], [1]⟩ .nominal 1 =
    .unanalysable .lock := by decide
/-- A taker's section unstated: refused, as for any lock. -/
example : answer { facts with lockFacts := [⟨.plain, 0, [(1, some 1), (2, none)]⟩] } 0
    ⟨0, 1, [0], [1]⟩ .nominal 1 = .unanalysable .lock := by decide

/-! ## A run where the premises hold -/

/-- Task 0, level 0, costs 1 and is released every 4 at `4k + 1`; task 1,
level 1, costs 2 and is released every 4 at `4k`, and holds a plain lock, at
most 2, which task 0 does not take. -/
def runFacts : CoreFacts 2 where
  task
    | 0 => ⟨0, 0, 0, 1, 4, 0⟩
    | 1 => ⟨1, 0, 1, 2, 4, 0⟩
  budgeted _ := some false
  suspends _ := some false
  waits _ := some false
  bursts _ := some false
  locks := some true
  tail := some false
  slot := some fun m => m.val
  lockFacts := [⟨.plain, 1, [(1, some 2)]⟩]
  nested := some false

def core : Core 2 where
  task := runFacts.task
  period_pos := by decide
  threshold_le := by decide
  critical := criticalOf runFacts

theorem core_eq : runFacts.core? = some core := by
  unfold CoreFacts.core?
  rw [dite_eq_left (by decide)]
  rfl

/-- Task 0 is done 1 after its release, though task 1 holds the lock then. -/
example : answer runFacts 0 ⟨0, 1, [0], [1]⟩ .nominal 1 = .bounded := by decide

/-- Task 1 runs at `4k`, task 0 at `4k + 1`, task 1 again at `4k + 2`, and
nothing at `4k + 3`. No lock raises anyone: `elevated` is `none`. -/
def run : CoreRun 2 where
  nominal i k := if i = 0 then 4 * k + 1 else 4 * k
  release i k := if i = 0 then 4 * k + 1 else 4 * k
  cost j := if j.task = 0 then 1 else 2
  runs t := if t % 4 = 1 then some ⟨0, t / 4⟩ else if t % 4 = 3 then none else some ⟨1, t / 4⟩

/-- Task 1's job `k` holds the lock from its release to its end, `[4k, 4k + 3)`. -/
def holds (_ : LockFacts 2) (j : Job 2) (t : Nat) : Prop :=
  j.task = 1 ∧ t / 4 = j.index ∧ t % 4 ≠ 3

theorem fin2 (i : Fin 2) : i = 0 ∨ i = 1 := by
  rcases i with ⟨i, hi⟩
  rcases (by omega : i = 0 ∨ i = 1) with rfl | rfl
  · exact Or.inl rfl
  · exact Or.inr rfl

theorem runs0 (k t : Nat) : run.runs t = some ⟨0, k⟩ ↔ t = 4 * k + 1 := by
  simp only [run]
  split
  · simp [Job.mk.injEq]
    omega
  · split <;> simp [Job.mk.injEq] <;> omega

theorem runs1 (k t : Nat) : run.runs t = some ⟨1, k⟩ ↔ t / 4 = k ∧ (t % 4 = 0 ∨ t % 4 = 2) := by
  simp only [run]
  split
  · simp [Job.mk.injEq]
    omega
  · split <;> simp [Job.mk.injEq] <;> omega

theorem service0 (k t : Nat) :
    run.schedule.service ⟨0, k⟩ t = if 4 * k + 1 < t then 1 else 0 := by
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
    run.schedule.service ⟨1, k⟩ t = if t ≤ 4 * k then 0 else if t ≤ 4 * k + 2 then 1 else 2 := by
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

theorem pending0 (k t : Nat) : run.pending ⟨0, k⟩ t ↔ t = 4 * k + 1 := by
  unfold CoreRun.pending Schedule.completed_by
  rw [service0]
  simp only [CoreRun.schedule, run]
  by_cases h : 4 * k + 1 < t <;> simp [h] <;> omega

theorem pending1 (k t : Nat) : run.pending ⟨1, k⟩ t ↔ 4 * k ≤ t ∧ t ≤ 4 * k + 2 := by
  unfold CoreRun.pending Schedule.completed_by
  rw [service1]
  simp only [CoreRun.schedule, run]
  by_cases h₁ : t ≤ 4 * k <;> by_cases h₂ : t ≤ 4 * k + 2 <;> simp [h₁, h₂] <;> omega

theorem started0 (k t : Nat) : run.started ⟨0, k⟩ t ↔ 4 * k + 1 < t := by
  unfold CoreRun.started
  rw [service0]
  split <;> simp_all

theorem started1 (k t : Nat) : run.started ⟨1, k⟩ t ↔ 4 * k < t := by
  unfold CoreRun.started
  rw [service1]
  (repeat' split) <;> simp_all <;> omega

theorem held_eq (j : Job 2) (t : Nat) : held core run j t = (core.task j.task).threshold := rfl

theorem threshold (i : Fin 2) : (core.task i).threshold = i.val := by
  rcases fin2 i with rfl | rfl <;> rfl

theorem critical10 : core.critical 1 0 = 0 := by decide

/-- The rules hold. -/
theorem obeys : Obeys core run where
  releases i := by
    refine ⟨fun k => ?_, fun k => ?_, fun k => ?_⟩ <;>
      rcases fin2 i with rfl | rfl <;> simp [run, core, runFacts] <;> omega
  in_order i k := by rcases fin2 i with rfl | rfl <;> simp [run] <;> omega
  cost_le j := by
    rcases j with ⟨i, k⟩
    rcases fin2 i with rfl | rfl <;> simp [run, core, runFacts]
  only_pending := by
    rintro ⟨i, k⟩ t h
    rcases fin2 i with rfl | rfl
    · rw [runs0] at h
      rw [pending0]
      omega
    · rw [runs1] at h
      rw [pending1]
      omega
  never_idle := by
    rintro ⟨i, k⟩ t hp
    rcases fin2 i with rfl | rfl
    · rw [pending0] at hp
      subst hp
      simp only [run]
      rw [ite_eq_left (by omega)]
      simp
    · rw [pending1] at hp
      simp only [run]
      split
      · simp
      · rw [ite_eq_right (by omega)]
        simp
  start := by
    rintro ⟨i, k⟩ ⟨i', k'⟩ t h hns hp
    rw [level, level]
    rcases fin2 i with rfl | rfl
    · simp
    · rcases fin2 i' with rfl | rfl
      · rw [runs1] at h
        rw [pending0] at hp
        omega
      · simp
  preempt := by
    rintro ⟨i, k⟩ ⟨i', k'⟩ t h hs hp
    rw [held_eq, threshold, level]
    rcases fin2 i with rfl | rfl
    · simp
    · rcases fin2 i' with rfl | rfl
      · rw [runs1] at h
        rw [pending0] at hp
        omega
      · simp
  hold := by
    rintro ⟨i, k⟩ ⟨i', k'⟩ t h hne hs hp
    rw [held_eq, threshold, level]
    rcases fin2 i with rfl | rfl
    · rw [started0] at hs
      rw [pending0] at hp
      omega
    · rw [started1] at hs
      rw [pending1] at hp
      rcases fin2 i' with rfl | rfl
      · simp
      · rw [runs1] at h
        exact absurd (by rw [Job.mk.injEq]; omega) hne
  frozen := fun _ _ _ _ => rfl
  sections := by
    rintro ⟨i, k⟩ l u v hl hh _
    rcases fin2 i with rfl | rfl
    · exact absurd hl (by simp [core, runFacts])
    · have hl0 : l = 0 := by
        simp [core, runFacts] at hl
        omega
      subst hl0
      rw [critical10, service1, service1]
      -- it holds its threshold, 1, whenever it runs, so it does not run in `[u, v)`
      have hno : ∀ t, u ≤ t → t < v → ¬ (t / 4 = k ∧ (t % 4 = 0 ∨ t % 4 = 2)) := fun t h₁ h₂ h' => by
        have := hh t h₁ h₂ ((runs1 k t).mpr h')
        rw [held_eq, threshold] at this
        simp at this
      have h₀ := hno (4 * k)
      have h₂ := hno (4 * k + 2)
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

/-- **The premises of `answer_sound_cut` hold** of the core the check builds
and this run. -/
theorem runs : Runs runFacts core run where
  rules _ _ _ _ := obeys
  in_order l _ := in_rank_order l
  in_passes l _ ho := by
    have h₁ : noneOn runFacts.task runFacts.bursts l = true := decide_eq_true fun _ _ => Or.inl rfl
    have h₂ : noneOn runFacts.task runFacts.waits l = true := decide_eq_true fun _ _ => Or.inl rfl
    have h₃ : sharedSlotOn runFacts l = false :=
      decide_eq_false fun ⟨_, _, hne, _, _, hs⟩ => hne (Fin.ext hs)
    simp [orderly, calm, h₁, h₂, h₃] at ho

/-- **And the plain lock is taken as `PlainTaken` asks**: only task 1, a stated
taker, holds it, and only while its job is released and not done, from its
first instant on. -/
theorem taken : PlainTaken runFacts run holds := by
  intro L hL _ j t hh
  simp only [runFacts, List.mem_singleton] at hL
  subst hL
  obtain ⟨hj, hk, h3⟩ := hh
  rcases j with ⟨i, k⟩
  dsimp only at hj hk
  subst hj
  refine ⟨by simp, (pending1 k t).mpr (by omega), ?_⟩
  by_cases h0 : t % 4 = 0
  · exact Or.inr ((runs1 k t).mpr ⟨hk, Or.inl h0⟩)
  · exact Or.inl ((started1 k t).mpr (by omega))

/-- So `SingleLevelPlain` holds of it at level 1, the ceiling the check reads. -/
theorem single_level : SingleLevelPlain core run (holds ⟨.plain, 1, [(1, some 2)]⟩) 1 :=
  taken.single_level (by decide) rfl (by simp [runFacts]) rfl

/-- And task 0 does run inside task 1's section: at `1` task 1 holds the lock,
and task 0 runs, released at `1`. -/
example : holds ⟨.plain, 1, [(1, some 2)]⟩ ⟨1, 0⟩ 1 ∧ run.runs 1 = some ⟨0, 0⟩ ∧
    run.pending ⟨0, 0⟩ 1 := by
  refine ⟨⟨rfl, rfl, by decide⟩, by simp [run], (pending0 0 1).mpr rfl⟩

end RlmProofs.Check.PlainLockExample
