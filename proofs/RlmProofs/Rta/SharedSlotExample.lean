import RlmProofs.Rta.Passes

/-!
# The pass rules can hold of a shared queue

A run of three callbacks on one level in which two of them, tasks 0 and 1, are
the arrival streams of one callback and share its queue (nano-ros #7564): one
dispatch takes one message. Both streams have a message waiting at the front of
a pass; the slot serves task 1's, so task 0's waits for the next pass, and task
2, behind both, starts in between. `Passes.front` with the default slot (each
task its own) is false of this run, since task 0 was waiting at the front and
had not started; with the slot of the queue (`qslot`) it holds, because a job of
task 0's slot started in that pass. Without such a run the per-slot rule could
be vacuously sound.
-/

namespace RlmProofs.Rta

namespace SharedSlotExample

/-- Three callbacks on one level, each costing 1: tasks 0 and 1, the two
streams of one callback (rank 0), every 4; task 2 (rank 1) every 2. -/
def core : Core 3 where
  task
    | 0 => ⟨0, 0, 0, 1, 4, 0⟩
    | 1 => ⟨0, 0, 0, 1, 4, 0⟩
    | 2 => ⟨0, 1, 0, 1, 2, 0⟩
  period_pos := by decide
  threshold_le := by decide

/-- The queue each task is served from: tasks 0 and 1 share one. -/
def qslot (i : Fin 3) : Nat := if i = 2 then 1 else 0

/-- Each pass is two instants. Tasks 0 and 1 release a message together at
`4k`; the slot serves task 1's at `4k` and task 0's at `4k + 2`, one pass later.
Task 2's job `m` is released at `2m + 1` and runs then. -/
def run : CoreRun 3 where
  nominal i k := if i = 2 then 2 * k + 1 else 4 * k
  release i k := if i = 2 then 2 * k + 1 else 4 * k
  cost _ := 1
  runs t := if t % 4 = 0 then some ⟨1, t / 4⟩ else if t % 4 = 2 then some ⟨0, t / 4⟩
    else some ⟨2, t / 2⟩

/-- The pass of an instant. -/
def pass (t : Nat) : Nat := t / 2

/-- When a job runs. -/
def when (j : Job 3) : Nat :=
  if j.task = 0 then 4 * j.index + 2 else if j.task = 1 then 4 * j.index else 2 * j.index + 1

theorem fin3 (i : Fin 3) : i = 0 ∨ i = 1 ∨ i = 2 := by
  rcases i with ⟨i, hi⟩
  rcases (by omega : i = 0 ∨ i = 1 ∨ i = 2) with rfl | rfl | rfl
  · exact Or.inl rfl
  · exact Or.inr (Or.inl rfl)
  · exact Or.inr (Or.inr rfl)

theorem runs_iff (j : Job 3) (t : Nat) : run.runs t = some j ↔ t = when j := by
  rcases j with ⟨i, k⟩
  rcases fin3 i with rfl | rfl | rfl <;> simp only [run, when] <;> (repeat' split) <;>
    simp_all [Job.mk.injEq] <;> omega

theorem service (j : Job 3) (t : Nat) : run.schedule.service j t = if when j < t then 1 else 0 := by
  induction t with
  | zero => simp [Schedule.service, countTo, sumTo]
  | succ t ih =>
    rw [service_succ, ih]
    simp only [runs_iff]
    (repeat' split) <;> omega

theorem release_le (j : Job 3) : run.release j.task j.index ≤ when j ∧ when j ≤ run.release j.task j.index + 2 := by
  rcases j with ⟨i, k⟩
  rcases fin3 i with rfl | rfl | rfl <;> simp [run, when] <;> omega

theorem pending_iff (j : Job 3) (t : Nat) :
    run.pending j t ↔ run.release j.task j.index ≤ t ∧ t ≤ when j := by
  unfold CoreRun.pending Schedule.completed_by
  rw [service]
  simp only [CoreRun.schedule, run]
  constructor
  · rintro ⟨h₁, h₂⟩
    split at h₂ <;> omega
  · rintro ⟨h₁, h₂⟩
    refine ⟨h₁, ?_⟩
    split <;> omega

theorem started_iff (j : Job 3) (t : Nat) : run.started j t ↔ when j < t := by
  unfold CoreRun.started
  rw [service]
  split <;> simp_all

theorem starts_iff (j : Job 3) (t : Nat) : StartsAt run j t ↔ t = when j := by
  unfold StartsAt
  rw [runs_iff, started_iff]
  omega

theorem level (i : Fin 3) : (core.task i).level = 0 := by
  rcases fin3 i with rfl | rfl | rfl <;> rfl

theorem when_lt {x y : Job 3} (ht : x.task = y.task) (hi : x.index < y.index) : when x < when y := by
  rcases x with ⟨i, k⟩
  rcases y with ⟨i', k'⟩
  dsimp only at ht hi
  subst ht
  rcases fin3 i with rfl | rfl | rfl <;> simp [when] <;> omega

/-- The rules hold. -/
theorem obeys : Obeys core run := by
  refine ⟨fun i => ⟨fun k => ?_, fun k => ?_, fun k => ?_⟩, fun i k => ?_, fun j => ?_,
    fun j t h => ?_, fun j t _ => ?_, fun j j' t _ _ _ => ?_, fun j j' t _ _ _ => ?_,
    fun j j' t _ _ hs hp => ?_, frozen_unelevated (fun _ _ => rfl),
    sections_unelevated (fun _ _ => rfl)⟩
  all_goals first
    | (rcases fin3 i with rfl | rfl | rfl <;> simp [run, core] <;> omega)
    | skip
  · rcases fin3 j.task with h | h | h <;> simp [run, core, h]
  · rw [runs_iff] at h
    rw [pending_iff]
    have := release_le j
    omega
  · simp only [run]
    (repeat' split) <;> simp
  · rw [level, level]
    omega
  · rw [held_of_none rfl]
    simp [show ∀ i, (core.task i).threshold = 0 from fun i => by
      rcases fin3 i with rfl | rfl | rfl <;> rfl]
  · rw [started_iff] at hs
    rw [pending_iff] at hp
    have := release_le j
    rcases j with ⟨i, k⟩
    rcases fin3 i with rfl | rfl | rfl <;> simp [run, when] at hs hp this <;> omega

theorem own (i : Fin 3) : OwnInOrder run i := by
  intro x y t hr hns hp hx hy hlt
  rw [runs_iff] at hr
  rw [pending_iff] at hp
  have := when_lt (hy.trans hx.symm) hlt
  omega

/-- **The pass rules hold with the queue's slot**, before every instant. -/
def passes (T : Nat) : Passes core run 0 T (fun _ _ => False) qslot where
  pass := pass
  slot_same := fun {p q} h => by
    rcases fin3 p with rfl | rfl | rfl <;> rcases fin3 q with rfl | rfl | rfl <;>
      simp_all [qslot, core]
  mono := fun h => Nat.div_le_div_right h
  once := fun {x y u v} hx hy huv _ _ ht hp => by
    rw [starts_iff] at hx hy
    rcases x with ⟨i, k⟩
    rcases y with ⟨i', k'⟩
    dsimp only at ht hx hy ⊢
    subst ht
    simp only [pass] at hp
    rcases fin3 i with rfl | rfl | rfl <;> simp [when] at hx hy <;> omega
  own := fun i _ => (own i).before T
  front := fun {x y f u} hx _ _ hfu hfp hfirst hpend hns hz hbeh => by
    -- The first instant of a pass is even.
    have hf : f % 2 = 0 := by
      apply Classical.byContradiction
      intro h2
      exact hfirst (f - 1) (by omega) (by simp only [pass] at hfp ⊢; omega)
    simp only [pass] at hfp
    rw [starts_iff] at hx
    rw [pending_iff] at hpend
    rw [started_iff] at hns
    unfold Behind at hbeh
    rcases x with ⟨i, k⟩
    rcases y with ⟨i', k'⟩
    dsimp only at hx hpend hns hbeh hz
    rcases fin3 i with rfl | rfl | rfl <;> rcases fin3 i' with rfl | rfl | rfl <;>
      simp [core] at hbeh
    · -- Task 0's message waits at the front; task 1's, of its slot, was served.
      simp [run, when] at hx hpend hns
      exact hz ⟨1, k'⟩ (4 * k') ((starts_iff _ _).mpr (by simp [when])) (by simp [qslot])
        (by omega) (by omega)
    · simp [run, when] at hx hpend hns
      omega

/-- The default slot's rule is false of this run: task 2 starts at 1 while task
0's first message, waiting at the front of the pass, has not started, and no
job of task 0 itself has. -/
example : StartsAt run ⟨2, 0⟩ 1 ∧ run.pending ⟨0, 0⟩ 0 ∧ ¬ run.started ⟨0, 0⟩ 1 ∧
    (∀ z v, StartsAt run z v → z.task = (0 : Fin 3) → 0 ≤ v → v < 1 → False) := by
  refine ⟨(starts_iff _ _).mpr (by simp [when]), (pending_iff _ _).mpr (by simp [run, when]),
    by rw [started_iff]; simp [when], fun z v hz hzt _ hv => ?_⟩
  rw [starts_iff] at hz
  rcases z with ⟨i, k⟩
  dsimp only at hzt hz
  subst hzt
  simp [when] at hz
  omega

end SharedSlotExample

end RlmProofs.Rta
