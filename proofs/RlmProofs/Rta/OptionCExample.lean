import RlmProofs.Rta.Workload

/-!
# The option C premises can hold

A run of two callbacks on one level in which the less urgent one, a
subscription, takes two of its messages in one dispatch, so starts two jobs in
one pass, as nano-ros's option C allows (#7464): the messages had both waited
when the dispatch began. The pass rules hold of it with that exception
(`OptionCAt`), which names only the subscription, and the cost premises of
`response_from_nominal_passes_option_c` hold too. Without such a run the
option C bound could be vacuously sound.
-/

namespace RlmProofs.Rta

variable {n : Nat}

/-- **A start option C allows in a pass that already ran its task**: job `y`
of a task that `bursts` starts at `v` in the dispatch that another job of its
task started at `u`, in the same pass, and `y` was released by `u`, so it was
waiting when that dispatch began. -/
def OptionCAt (r : CoreRun n) (bursts : Fin n → Bool) (pass : Nat → Nat) (y : Job n) (v : Nat) :
    Prop :=
  bursts y.task = true ∧ ∃ z u, z.task = y.task ∧ z ≠ y ∧ StartsAt r z u ∧ u < v ∧
    pass u = pass v ∧ r.release y.task y.index ≤ u

theorem optionCAt_bursts {r : CoreRun n} {bursts : Fin n → Bool} {pass : Nat → Nat} :
    ∀ y v, OptionCAt r bursts pass y v → bursts y.task = true := fun _ _ h => h.1

namespace OptionCExample

/-- Two callbacks on one level, each costing 1: task 0, the more urgent, every
4; task 1, a subscription that may run several waiting messages, every 1,
released up to 1 late. -/
def core : Core 2 where
  task
    | 0 => ⟨0, 0, 0, 1, 4, 0⟩
    | 1 => ⟨0, 1, 0, 1, 1, 1⟩
  period_pos := by decide
  threshold_le := by decide

/-- In every 4 instants, one pass: task 1's jobs `2k` and `2k + 1` are both
released at `4k + 1` and both run in one dispatch, at `4k + 1` and `4k + 2`;
task 0's job is released at `4k + 3` and runs then. -/
def run : CoreRun 2 where
  nominal i k := if i = 0 then 4 * k + 3 else 4 * (k / 2) + k % 2
  release i k := if i = 0 then 4 * k + 3 else 4 * (k / 2) + 1
  cost _ := 1
  runs t := if t % 4 = 1 then some ⟨1, 2 * (t / 4)⟩ else if t % 4 = 2 then some ⟨1, 2 * (t / 4) + 1⟩
    else if t % 4 = 3 then some ⟨0, t / 4⟩ else none

/-- The pass of an instant. -/
def pass (t : Nat) : Nat := t / 4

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

theorem starts_iff (j : Job 2) (t : Nat) : StartsAt run j t ↔ t = slot j := by
  unfold StartsAt
  rw [runs_iff, started_iff]
  omega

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

theorem own (i : Fin 2) : OwnInOrder run i := by
  intro x y t hr hns hp hx hy hlt
  rw [runs_iff] at hr
  rw [pending_iff] at hp
  have := slot_lt (hy.trans hx.symm) hlt
  omega

/-- **The pass rules with option C's exception**, before every instant. -/
def passes (T : Nat) : Passes core run 0 T (OptionCAt run bursts pass) where
  pass := pass
  mono := fun h => Nat.div_le_div_right h
  once := fun {x y u v} hx hy huv _ _ ht hp => by
    rw [starts_iff] at hx hy
    rcases x with ⟨i, k⟩
    rcases y with ⟨i', k'⟩
    dsimp only at ht hx hy ⊢
    subst ht
    simp only [pass] at hp
    rcases fin2 i with rfl | rfl
    · simp [slot] at hx hy
      omega
    · simp [slot] at hx hy
      refine ⟨rfl, ⟨1, k⟩, u, rfl, ?_, (starts_iff _ _).mpr (by simp [slot, hx]), huv,
        by simp only [pass]; omega, ?_⟩
      · simp only [ne_eq, Job.mk.injEq, true_and]
        omega
      · simp [run]
        omega
  own := fun i _ => (own i).before T
  front := fun {x y f u} hx _ _ hfu hfp hfirst hpend _ _ _ => by
    -- The first instant of a pass is a multiple of 4, and nothing waits then.
    have hf : f % 4 = 0 := by
      apply Classical.byContradiction
      intro h4
      exact hfirst (f - 1) (by omega) (by simp only [pass] at hfp ⊢; omega)
    rw [pending_iff] at hpend
    rcases y with ⟨i, k⟩
    rcases fin2 i with rfl | rfl <;> simp [run, slot] at hpend <;> omega

/-- The exception does fire: task 1's second message starts in the pass its
first did. -/
example : OptionCAt run bursts pass ⟨1, 1⟩ 2 :=
  ⟨rfl, ⟨1, 0⟩, 1, rfl, by simp, (starts_iff _ _).mpr (by simp [slot]), by omega, rfl,
    by simp [run]⟩

/-- Every job meets `R` from its nominal release: task 0 within 1, task 1
within 2. -/
def R (i : Fin 2) : Nat := if i = 0 then 1 else 2

theorem meets (j : Job 2) : run.schedule.completed_by j (run.nominal j.task j.index + R j.task) := by
  unfold Schedule.completed_by
  rw [service]
  show run.cost j ≤ _
  rcases j with ⟨i, k⟩
  have : slot ⟨i, k⟩ < run.nominal i k + R i := by
    rcases fin2 i with rfl | rfl <;> simp [run, slot, R] <;> omega
  simp only [this, ↓reduceIte]
  exact Nat.le_refl _

/-- **The option C premises hold** of this run: the pass rules with an
exception that names only the subscription, which is on the level, costs no
more than its period and no more than its bound. -/
theorem premises :
    (∀ y v, OptionCAt run bursts pass y v → bursts y.task = true) ∧
    (∀ m, bursts m = true → (core.task m).level = 0) ∧
    (∀ m, bursts m = true → (core.task m).cost ≤ R m) ∧
    (∀ m, bursts m = true → (core.task m).cost ≤ (core.task m).period) := by
  refine ⟨optionCAt_bursts, fun m _ => level m, fun m hm => ?_, fun m hm => ?_⟩ <;>
    rcases fin2 m with rfl | rfl <;> simp_all [bursts, core, R]

end OptionCExample

end RlmProofs.Rta
