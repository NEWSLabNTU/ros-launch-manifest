import RlmProofs.Rta.Bursts

/-!
# The burst premises can hold

A run of two callbacks on one level in which the less urgent one takes two of
its messages in one dispatch, out of rank order, and the premises of
`Bursts.lean` hold of it: `RankOrderUnlessBurst`, and the pass rules with the
burst exception (`passes_of_unless_burst`). Without such a run every bound on
a level with a burst could be vacuously sound.
-/

namespace RlmProofs.Rta

variable {n : Nat} {c : Core n} {r : CoreRun n} {U : Nat}

/-- **Each instant its own pass**: a run that keeps rank order but for bursts
keeps the pass rules but for bursts. -/
def passes_of_unless_burst (h : ObeysCut c r U) {bursts : Fin n → Bool} {l : Nat}
    (hrun : RankOrderUnlessBurst c r bursts l) (hown : ∀ i, (c.task i).level = l → OwnInOrder r i)
    (T : Nat) : Passes c r l T (BurstAt r bursts) where
  pass t := t
  mono := id
  once := fun _ _ huv _ _ _ hp => absurd hp (Nat.ne_of_lt huv)
  own := fun i hi => (hown i hi).before T
  front := fun {x y f u} hx _ hl hfu hfp _ hpend _ _ hbeh => by
    have hfu' : f = u := hfp
    subst hfu'
    have hyl : (c.task y.task).level = l := by
      have := h.start x y f hx.1 hx.2 hpend
      unfold Behind at hbeh
      omega
    have hah : ahead c y x := by
      unfold Behind at hbeh
      unfold ahead
      omega
    exact hrun x y f hx.1 hx.2 hpend hl hyl hah

namespace BurstExample

/-- Two callbacks on one level, each costing 1: task 0, the more urgent, every
4; task 1, which may take every waiting message, every 1, released up to 1
late. -/
def core : Core 2 where
  task
    | 0 => ⟨0, 0, 0, 1, 4, 0⟩
    | 1 => ⟨0, 1, 0, 1, 1, 1⟩
  period_pos := by decide
  threshold_le := by decide

/-- In every 4 instants: task 1's jobs `2k` and `2k + 1` are both released at
`4k + 1`, the first runs at `4k + 1`, task 0's job is released at `4k + 2`,
and task 1's second job runs at `4k + 2` in the same dispatch, ahead of it.
Task 0 runs at `4k + 3`. -/
def run : CoreRun 2 where
  nominal i k := if i = 0 then 4 * k + 2 else 4 * (k / 2) + k % 2
  release i k := if i = 0 then 4 * k + 2 else 4 * (k / 2) + 1
  cost _ := 1
  runs t := if t % 4 = 1 then some ⟨1, 2 * (t / 4)⟩ else if t % 4 = 2 then some ⟨1, 2 * (t / 4) + 1⟩
    else if t % 4 = 3 then some ⟨0, t / 4⟩ else none

/-- When a job runs. -/
def slot (j : Job 2) : Nat := if j.task = 0 then 4 * j.index + 3 else 4 * (j.index / 2) + 1 + j.index % 2

theorem fin2 (i : Fin 2) : i = 0 ∨ i = 1 := by
  rcases i with ⟨i, hi⟩
  rcases (by omega : i = 0 ∨ i = 1) with rfl | rfl
  · exact Or.inl rfl
  · exact Or.inr rfl

theorem runs_iff (j : Job 2) (t : Nat) : run.runs t = some j ↔ t = slot j := by
  rcases j with ⟨i, k⟩
  rcases fin2 i with rfl | rfl <;> simp only [run, slot] <;> (repeat' split) <;>
    simp_all [Job.mk.injEq] <;> omega

theorem service (j : Job 2) (t : Nat) : run.schedule.service j t = if slot j < t then 1 else 0 := by
  induction t with
  | zero => simp [Schedule.service, countTo, sumTo]
  | succ t ih =>
    rw [service_succ, ih]
    simp only [runs_iff]
    (repeat' split) <;> omega

theorem release_le (j : Job 2) : run.release j.task j.index ≤ slot j ∧ slot j ≤ run.release j.task j.index + 1 := by
  rcases j with ⟨i, k⟩
  rcases fin2 i with rfl | rfl <;> simp [run, slot] <;> omega

theorem pending_iff (j : Job 2) (t : Nat) :
    run.pending j t ↔ run.release j.task j.index ≤ t ∧ t ≤ slot j := by
  unfold CoreRun.pending Schedule.completed_by
  rw [service]
  simp only [CoreRun.schedule, run]
  constructor
  · rintro ⟨h₁, h₂⟩
    split at h₂ <;> omega
  · rintro ⟨h₁, h₂⟩
    refine ⟨h₁, ?_⟩
    split <;> omega

theorem started_iff (j : Job 2) (t : Nat) : run.started j t ↔ slot j < t := by
  unfold CoreRun.started
  rw [service]
  split <;> simp_all

theorem level (i : Fin 2) : (core.task i).level = 0 := by
  rcases fin2 i with rfl | rfl <;> rfl

theorem slot_lt {x y : Job 2} (ht : x.task = y.task) (hi : x.index < y.index) : slot x < slot y := by
  rcases x with ⟨i, k⟩
  rcases y with ⟨i', k'⟩
  dsimp only at ht hi
  subst ht
  rcases fin2 i with rfl | rfl <;> simp [slot] <;> omega

/-- The rules hold. -/
theorem obeys : Obeys core run := by
  refine ⟨fun i => ⟨fun k => ?_, fun k => ?_, fun k => ?_⟩, fun i k => ?_, fun j => ?_,
    fun j t h => ?_, fun j t h => ?_, fun j j' t _ _ _ => ?_, fun j j' t _ _ _ => ?_,
    fun j j' t _ _ hs hp => ?_, frozen_unelevated (fun _ _ => rfl),
    sections_unelevated (fun _ _ => rfl)⟩
  all_goals first
    | (rcases fin2 i with rfl | rfl <;> simp [run, core] <;> omega)
    | skip
  · rcases fin2 j.task with h | h <;> simp [run, core, h]
  · rw [runs_iff] at h
    rw [pending_iff]
    have := release_le j
    omega
  · rw [pending_iff] at h
    have := release_le j
    rcases j with ⟨i, k⟩
    simp only [run]
    rcases fin2 i with rfl | rfl <;> simp [run, slot] at h this ⊢ <;> (repeat' split) <;> simp <;> omega
  · rw [level, level]
    omega
  · rw [held_of_none rfl]
    simp [show ∀ i, (core.task i).threshold = 0 from fun i => by
      rcases fin2 i with rfl | rfl <;> rfl]
  · rw [started_iff] at hs
    rw [pending_iff] at hp
    omega

/-- Task 1 may burst. -/
def bursts (i : Fin 2) : Bool := decide (i = 1)

/-- Its second job of each pair starts ahead of task 0's, as a burst allows. -/
theorem unless_burst : RankOrderUnlessBurst core run bursts 0 := by
  intro j j' t hr hns hp _ _ hah
  rw [runs_iff] at hr
  rw [pending_iff] at hp
  rcases j with ⟨i, m⟩
  rcases j' with ⟨i', k⟩
  unfold ahead at hah
  dsimp only at hr hp hah ⊢
  rw [level, level] at hah
  rcases fin2 i with rfl | rfl <;> rcases fin2 i' with rfl | rfl
  · simp [core] at hah
    have := slot_lt (x := ⟨0, k⟩) (y := ⟨0, m⟩) rfl hah
    simp [slot, run] at hp hr this
    omega
  · simp [core] at hah
  · -- task 0 waits while task 1 starts: its second job of the pair
    simp [slot, run] at hp hr
    refine ⟨rfl, ⟨1, m - 1⟩, t - 1, rfl, ?_, ?_, by omega, ?_⟩
    · simp only [ne_eq, Job.mk.injEq, true_and]
      omega
    · simp only [run]
      simp
      omega
    · rw [pending_iff]
      simp [slot, run]
      omega
  · simp [core] at hah
    have := slot_lt (x := ⟨1, k⟩) (y := ⟨1, m⟩) rfl hah
    simp [slot, run] at hp hr this
    omega

/-- Two messages of task 1 do wait together, and the second starts while task
0's job waits: the run is out of rank order. -/
example : run.pending ⟨1, 0⟩ 1 ∧ run.pending ⟨1, 1⟩ 1 ∧ run.runs 2 = some ⟨1, 1⟩ ∧
    run.pending ⟨0, 0⟩ 2 ∧ ¬ InRankOrder core run 0 := by
  refine ⟨(pending_iff _ _).mpr (by simp [run, slot]), (pending_iff _ _).mpr (by simp [run, slot]),
    by simp [run], (pending_iff _ _).mpr (by simp [run, slot]), fun h => ?_⟩
  refine h ⟨1, 1⟩ ⟨0, 0⟩ 2 (by simp [run]) (by rw [started_iff]; simp [slot])
    ((pending_iff _ _).mpr (by simp [run, slot])) (level _) (level _) ?_
  simp [ahead, core]

theorem own (i : Fin 2) : OwnInOrder run i := by
  intro x y t hr hns hp hx hy hlt
  rw [runs_iff] at hr
  rw [pending_iff] at hp
  have := slot_lt (hy.trans hx.symm) hlt
  omega

/-- And the pass rules with the burst exception. -/
def passes (T : Nat) : Passes core run 0 T (BurstAt run bursts) :=
  passes_of_unless_burst (obeys.cut 0) unless_burst (fun i _ => own i) T

end BurstExample

end RlmProofs.Rta
