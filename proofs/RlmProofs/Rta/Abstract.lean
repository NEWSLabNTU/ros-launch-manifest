/-!
# Abstract response-time analysis

A port of Prosa's `analysis/abstract/definitions.v` and `abstract_rta.v`
(Bozhko and Brandenburg, ECRTS 2020), at commit 6cf818eb of
gitlab.mpi-sws.org/RT-PROOFS/rt-proofs. The definitions and hypotheses are
Prosa's, under Prosa's names. The proof is written anew. Prosa is under the
BSD 2-Clause License, kept in `LICENSE.prosa` beside this file.

A job is delayed by whatever keeps it from running: `interference j t`. The
theorem knows nothing of priorities or levels. It takes bounds on that
interference in two stages and gives a response time:

1. until the job is sure to have `rtct` units of service, delayed by all work
   ahead of it (`IBF_P`);
2. from then until it is done, delayed by what may still preempt it
   (`IBF_NP`).

These are the two fixed points of nano-ros's `rta::busy_period_jobs`, which
computes a start and then a finish. A callback, once started, is preempted
only by more urgent levels, so `rtct = 1`, and `F` is its start plus 1.

**What differs from Prosa**
* A job gets one unit of service in an instant or none (`served`). Prosa's is
  any processor state. That one job runs at a time is not needed here;
  `Levels.lean` states it.
* `H_R_is_maximum` ranges over every relative arrival `A < L`, and lets the
  second stage end at any `X` up to `A + R`. Prosa's ranges over a search
  space inside `A < L`, where the first bound changes, and carries the
  solution from there to the arrivals between. That solution is an `X` here,
  so this hypothesis asks no more.
* A job of the task under analysis that arrives is one predicate, `ofTask`.

**Not here:** that a real schedule meets the hypotheses. Slice 2 shows it for
fixed-priority levels, and the link to `Trace` comes after that.
-/

namespace RlmProofs.Rta

/-- The sum of `f` over the instants before `n`. -/
def sumTo (f : Nat → Nat) : Nat → Nat
  | 0 => 0
  | n + 1 => sumTo f n + f n

/-- The number of instants before `n` at which `p` holds. -/
def countTo (p : Nat → Bool) (n : Nat) : Nat := sumTo (fun t => (p t).toNat) n

/-- The number of instants in `[a, b)` at which `p` holds. -/
def countIn (p : Nat → Bool) (a b : Nat) : Nat := countTo p b - countTo p a

theorem sumTo_mono (f : Nat → Nat) {a b : Nat} (h : a ≤ b) : sumTo f a ≤ sumTo f b := by
  induction h with
  | refl => exact Nat.le_refl _
  | step _ ih => exact Nat.le_trans ih (Nat.le_add_right _ _)

/-- Where `p` and `q` are opposites, their counts add up to the length. -/
theorem countIn_add {p q : Nat → Bool} {a : Nat} (d : Nat)
    (h : ∀ t, a ≤ t → t < a + d → p t = !q t) : countIn p a (a + d) + countIn q a (a + d) = d := by
  induction d with
  | zero => simp [countIn]
  | succ d ih =>
    have ih := ih fun t h₁ h₂ => h t h₁ (by omega)
    have hp := sumTo_mono (fun t => (p t).toNat) (Nat.le_add_right a d)
    have hq := sumTo_mono (fun t => (q t).toNat) (Nat.le_add_right a d)
    have hd := h (a + d) (Nat.le_add_right _ _) (by omega)
    simp only [countIn, countTo, sumTo] at ih ⊢
    cases hq' : q (a + d) <;> simp [hd, hq'] <;> omega

/-- Jobs and what the processor does with them. -/
structure Schedule (Job : Type) where
  /-- When the job is released. -/
  arrival : Job → Nat
  /-- How much service it needs. -/
  cost : Job → Nat
  /-- Whether it runs in the instant `[t, t + 1)`. -/
  served : Job → Nat → Bool

/-- What delays a job, and the work that will: Prosa's `Interference` and
`InterferingWorkload`. -/
structure Delays (Job : Type) where
  interference : Job → Nat → Bool
  interfering_workload : Job → Nat → Nat

variable {Job : Type}

namespace Schedule

/-- The service the job has had before `t`. -/
def service (s : Schedule Job) (j : Job) (t : Nat) : Nat := countTo (s.served j) t

def completed_by (s : Schedule Job) (j : Job) (t : Nat) : Prop := s.cost j ≤ s.service j t

/-- It arrived before `t` and is not done at `t`. -/
def pending_earlier_and_at (s : Schedule Job) (j : Job) (t : Nat) : Prop :=
  s.arrival j < t ∧ ¬ s.completed_by j t

theorem completed_mono {s : Schedule Job} {j : Job} {a b : Nat} (h : a ≤ b)
    (hc : s.completed_by j a) : s.completed_by j b :=
  Nat.le_trans hc (sumTo_mono _ h)

end Schedule

section Definitions

variable (s : Schedule Job) (d : Delays Job)

def cumulative_interference (j : Job) (a b : Nat) : Nat := countIn (d.interference j) a b

/-- All the delay that could come has been taken, and the job is not left
over from before `t`. -/
def quiet_time (j : Job) (t : Nat) : Prop :=
  countTo (d.interference j) t = sumTo (d.interfering_workload j) t ∧ ¬ s.pending_earlier_and_at j t

def busy_interval_prefix (j : Job) (t₁ t₂ : Nat) : Prop :=
  (t₁ ≤ s.arrival j ∧ s.arrival j < t₂) ∧ quiet_time s d j t₁ ∧
    ∀ t, t₁ < t → t < t₂ → ¬ quiet_time s d j t

def busy_interval (j : Job) (t₁ t₂ : Nat) : Prop :=
  busy_interval_prefix s d j t₁ t₂ ∧ quiet_time s d j t₂

/-- In its busy interval a job either is delayed or runs. Asked of every job
that arrives (`arrives`), as in Prosa. -/
def work_conserving (arrives : Job → Prop) : Prop :=
  ∀ j t₁ t₂ t, arrives j → 0 < s.cost j → busy_interval_prefix s d j t₁ t₂ → t₁ ≤ t → t < t₂ →
    (¬ d.interference j t = true ↔ s.served j t = true)

def busy_intervals_are_bounded_by (ofTask : Job → Prop) (L : Nat) : Prop :=
  ∀ j, ofTask j → 0 < s.cost j → ∃ t₁ t₂, (t₁ ≤ s.arrival j ∧ s.arrival j < t₂) ∧ t₂ ≤ t₁ + L ∧
    busy_interval s d j t₁ t₂

/-- `IBF X Δ` bounds the delay in the first `Δ` of the job's busy interval,
while the job is not done, for every `X` that `Param` relates to the job. -/
def job_interference_is_bounded_by (ofTask : Job → Prop) (IBF : Nat → Nat → Nat)
    (Param : Job → Nat → Prop) : Prop :=
  ∀ t₁ t₂ Δ j, ofTask j → busy_interval s d j t₁ t₂ → t₁ + Δ < t₂ → ¬ s.completed_by j (t₁ + Δ) →
    ∀ X, Param j X → cumulative_interference d j t₁ (t₁ + Δ) ≤ IBF X Δ

/-- The job arrives `A` after its busy interval starts. -/
def relative_arrival_time_of_job_is_A (j : Job) (A : Nat) : Prop :=
  ∀ t₁ t₂, busy_interval s d j t₁ t₂ → A = s.arrival j - t₁

/-- By `F` after its busy interval starts the job has had `rtct` units of
service, and `F` solves the first stage's inequality. -/
def relative_time_to_reach_rtct (rtct : Nat) (IBF_P : Nat → Nat → Nat) (j : Job) (F : Nat) : Prop :=
  ∀ t₁ t₂, busy_interval s d j t₁ t₂ →
    rtct + IBF_P (s.arrival j - t₁) F ≤ F ∧ rtct ≤ s.service j (t₁ + F)

end Definitions

/-- A busy interval is unique. -/
theorem busy_interval_is_unique {s : Schedule Job} {d : Delays Job} {j : Job} {t₁ t₂ u₁ u₂ : Nat}
    (h : busy_interval s d j t₁ t₂) (h' : busy_interval s d j u₁ u₂) : t₁ = u₁ ∧ t₂ = u₂ := by
  obtain ⟨⟨⟨h₁, h₂⟩, hq, hn⟩, he⟩ := h
  obtain ⟨⟨⟨h₁', h₂'⟩, hq', hn'⟩, he'⟩ := h'
  constructor
  · rcases Nat.lt_trichotomy t₁ u₁ with hlt | heq | hgt
    · exact absurd hq' (hn _ hlt (by omega))
    · exact heq
    · exact absurd hq (hn' _ hgt (by omega))
  · rcases Nat.lt_trichotomy t₂ u₂ with hlt | heq | hgt
    · exact absurd he (hn' _ (by omega) hlt)
    · exact heq
    · exact absurd he' (hn _ (by omega) hgt)

/-- If the wanted progress and the delay fit into the first `Δ` of the busy
interval, the job makes that progress. -/
theorem j_receives_enough_service {s : Schedule Job} {d : Delays Job} {arrives : Job → Prop}
    (hwc : work_conserving s d arrives) {j : Job} (hj : arrives j) (hpos : 0 < s.cost j)
    {t₁ t₂ Δ progress : Nat} (hbusy : busy_interval_prefix s d j t₁ t₂) (hin : t₁ + Δ ≤ t₂)
    (hfit : progress + cumulative_interference d j t₁ (t₁ + Δ) ≤ Δ) :
    progress ≤ s.service j (t₁ + Δ) := by
  have hadd := countIn_add (p := s.served j) (q := d.interference j) (a := t₁) Δ fun t h₁ h₂ => by
    have := hwc j t₁ t₂ t hj hpos hbusy h₁ (by omega)
    cases hi : d.interference j t <;> cases hs : s.served j t <;> simp_all
  have hle : countIn (s.served j) t₁ (t₁ + Δ) ≤ s.service j (t₁ + Δ) := Nat.sub_le _ _
  unfold cumulative_interference at hfit
  omega

/-- **One job**: if `F` solves the first stage's inequality and `X ≥ F` the
second's, the job is done `X` after its busy interval starts. This is the
section `ProofOfTheorem` of Prosa, with the bounds stated for this job only. -/
theorem completed_in_busy_interval {s : Schedule Job} {d : Delays Job} {arrives : Job → Prop}
    (hwc : work_conserving s d arrives) {j : Job} (hj : arrives j) (hpos : 0 < s.cost j)
    {t₁ t₂ : Nat} (hbusy : busy_interval s d j t₁ t₂) {cost rtct F X : Nat} {ibfP ibfNP : Nat → Nat}
    (hcost : s.cost j ≤ cost)
    (hP : ∀ Δ, t₁ + Δ < t₂ → ¬ s.completed_by j (t₁ + Δ) →
      cumulative_interference d j t₁ (t₁ + Δ) ≤ ibfP Δ)
    (hNP : rtct ≤ s.service j (t₁ + F) → ∀ Δ, t₁ + Δ < t₂ → ¬ s.completed_by j (t₁ + Δ) →
      cumulative_interference d j t₁ (t₁ + Δ) ≤ ibfNP Δ)
    (hFX : F ≤ X) (hF : rtct + ibfP F ≤ F) (hX : cost + ibfNP X ≤ X) :
    s.completed_by j (t₁ + X) := by
  by_cases hout : t₂ ≤ t₁ + X
  · -- the busy interval ends first, and the job with it
    exact s.completed_mono hout (Classical.byContradiction fun hnc => hbusy.2.2 ⟨hbusy.1.1.2, hnc⟩)
  -- the first stage
  have hstage : s.completed_by j (t₁ + F) ∨ rtct ≤ s.service j (t₁ + F) := by
    by_cases hc : s.completed_by j (t₁ + F)
    · exact Or.inl hc
    · exact Or.inr (j_receives_enough_service hwc hj hpos hbusy.1 (by omega)
        (Nat.le_trans (Nat.add_le_add_left (hP F (by omega) hc) _) hF))
  rcases hstage with hc | hserv
  · exact s.completed_mono (Nat.add_le_add_left hFX _) hc
  -- the second stage
  apply Classical.byContradiction
  intro hnc
  exact hnc (Nat.le_trans hcost (j_receives_enough_service hwc hj hpos hbusy.1 (by omega)
    (Nat.le_trans (Nat.add_le_add_left (hNP hserv X (by omega) hnc) _) hX)))

/-- **One job, in a busy prefix**: the same, for an interval that need not
have ended, as long as it lasts past `t₁ + X`. Nothing after `t₁ + X` is read. -/
theorem completed_in_busy_prefix {s : Schedule Job} {d : Delays Job} {arrives : Job → Prop}
    (hwc : work_conserving s d arrives) {j : Job} (hj : arrives j) (hpos : 0 < s.cost j)
    {t₁ t₂ : Nat} (hbusy : busy_interval_prefix s d j t₁ t₂) {cost rtct F X : Nat}
    {ibfP ibfNP : Nat → Nat}
    (hcost : s.cost j ≤ cost) (hlong : t₁ + X < t₂)
    (hP : ∀ Δ, t₁ + Δ < t₂ → ¬ s.completed_by j (t₁ + Δ) →
      cumulative_interference d j t₁ (t₁ + Δ) ≤ ibfP Δ)
    (hNP : rtct ≤ s.service j (t₁ + F) → ∀ Δ, t₁ + Δ < t₂ → ¬ s.completed_by j (t₁ + Δ) →
      cumulative_interference d j t₁ (t₁ + Δ) ≤ ibfNP Δ)
    (hFX : F ≤ X) (hF : rtct + ibfP F ≤ F) (hX : cost + ibfNP X ≤ X) :
    s.completed_by j (t₁ + X) := by
  have hstage : s.completed_by j (t₁ + F) ∨ rtct ≤ s.service j (t₁ + F) := by
    by_cases hc : s.completed_by j (t₁ + F)
    · exact Or.inl hc
    · exact Or.inr (j_receives_enough_service hwc hj hpos hbusy (by omega)
        (Nat.le_trans (Nat.add_le_add_left (hP F (by omega) hc) _) hF))
  rcases hstage with hc | hserv
  · exact s.completed_mono (Nat.add_le_add_left hFX _) hc
  apply Classical.byContradiction
  intro hnc
  exact hnc (Nat.le_trans hcost (j_receives_enough_service hwc hj hpos hbusy (by omega)
    (Nat.le_trans (Nat.add_le_add_left (hNP hserv X (by omega) hnc) _) hX)))

/-- **Some progress, in a busy prefix** (rlm #129): the same as
`completed_in_busy_prefix`, but the second stage asks only for `progress`
units of service, which may be less than the job's cost. Then the job is done
by `t₁ + X`, or has had that much service by then. Nothing after `t₁ + X` is
read. -/
theorem progress_in_busy_prefix {s : Schedule Job} {d : Delays Job} {arrives : Job → Prop}
    (hwc : work_conserving s d arrives) {j : Job} (hj : arrives j) (hpos : 0 < s.cost j)
    {t₁ t₂ : Nat} (hbusy : busy_interval_prefix s d j t₁ t₂) {progress rtct F X : Nat}
    {ibfP ibfNP : Nat → Nat} (hlong : t₁ + X < t₂)
    (hP : ∀ Δ, t₁ + Δ < t₂ → ¬ s.completed_by j (t₁ + Δ) →
      cumulative_interference d j t₁ (t₁ + Δ) ≤ ibfP Δ)
    (hNP : rtct ≤ s.service j (t₁ + F) → ∀ Δ, t₁ + Δ < t₂ → ¬ s.completed_by j (t₁ + Δ) →
      cumulative_interference d j t₁ (t₁ + Δ) ≤ ibfNP Δ)
    (hFX : F ≤ X) (hF : rtct + ibfP F ≤ F) (hX : progress + ibfNP X ≤ X) :
    s.completed_by j (t₁ + X) ∨ progress ≤ s.service j (t₁ + X) := by
  have hstage : s.completed_by j (t₁ + F) ∨ rtct ≤ s.service j (t₁ + F) := by
    by_cases hc : s.completed_by j (t₁ + F)
    · exact Or.inl hc
    · exact Or.inr (j_receives_enough_service hwc hj hpos hbusy (by omega)
        (Nat.le_trans (Nat.add_le_add_left (hP F (by omega) hc) _) hF))
  rcases hstage with hc | hserv
  · exact Or.inl (s.completed_mono (Nat.add_le_add_left hFX _) hc)
  by_cases hnc : s.completed_by j (t₁ + X)
  · exact Or.inl hnc
  · exact Or.inr (j_receives_enough_service hwc hj hpos hbusy (by omega)
      (Nat.le_trans (Nat.add_le_add_left (hNP hserv X (by omega) hnc) _) hX))

/-- **`uniprocessor_response_time_bound`**: `R` bounds the response time of
every job of the task. -/
theorem uniprocessor_response_time_bound {s : Schedule Job} {d : Delays Job}
    {arrives ofTask : Job → Prop} {task_cost task_rtct L R : Nat} {IBF_P IBF_NP : Nat → Nat → Nat}
    (H_arrives : ∀ j, ofTask j → arrives j)
    (H_valid_job_cost : ∀ j, ofTask j → s.cost j ≤ task_cost)
    (H_work_conserving : work_conserving s d arrives)
    (H_bounded_busy_interval_exists : busy_intervals_are_bounded_by s d ofTask L)
    (H_job_interference_is_bounded_IBFP :
      job_interference_is_bounded_by s d ofTask IBF_P (relative_arrival_time_of_job_is_A s d))
    (H_job_interference_is_bounded_IBFNP :
      job_interference_is_bounded_by s d ofTask IBF_NP
        (relative_time_to_reach_rtct s d task_rtct IBF_P))
    (H_R_is_maximum : ∀ A < L, ∃ X ≤ A + R, ∃ F ≤ X, task_rtct + IBF_P A F ≤ F ∧
      task_cost + IBF_NP F X ≤ X) :
    ∀ j, ofTask j → s.completed_by j (s.arrival j + R) := by
  intro j hj
  rcases Nat.eq_zero_or_pos (s.cost j) with hzero | hpos
  · show s.cost j ≤ _
    rw [hzero]
    exact Nat.zero_le _
  obtain ⟨t₁, t₂, ⟨h₁, h₂⟩, hL, hbusy⟩ := H_bounded_busy_interval_exists j hj hpos
  obtain ⟨X, hX, F, hF, hfix, hfix'⟩ := H_R_is_maximum (s.arrival j - t₁) (by omega)
  refine s.completed_mono (a := t₁ + X) (by omega) ?_
  refine completed_in_busy_interval H_work_conserving (H_arrives j hj) hpos hbusy
    (H_valid_job_cost j hj) (fun Δ hΔ hc => ?_) (fun hserv Δ hΔ hc => ?_) hF hfix hfix'
  · exact H_job_interference_is_bounded_IBFP t₁ t₂ Δ j hj hbusy hΔ hc _ fun u₁ u₂ h => by
      rw [(busy_interval_is_unique hbusy h).1]
  · exact H_job_interference_is_bounded_IBFNP t₁ t₂ Δ j hj hbusy hΔ hc F fun u₁ u₂ h => by
      rw [← (busy_interval_is_unique hbusy h).1]
      exact ⟨hfix, hserv⟩

/-! ## The hypotheses can all hold -/

namespace Example

/-- One job of cost 2, released at 0. Another job runs first, for 3. -/
def alone : Schedule Unit := ⟨fun _ => 0, fun _ => 2, fun _ t => decide (3 ≤ t ∧ t < 5)⟩

/-- Delayed while the other runs, and whenever it does not run itself. The
work that delays it comes at the start, 3 of it, and after its end as it is
used. -/
def delays : Delays Unit := ⟨fun _ t => !decide (3 ≤ t ∧ t < 5), fun _ t => if t = 0 then 3 else if t < 5 then 0 else 1⟩

theorem taken (n : Nat) : countTo (delays.interference ()) n = if n ≤ 3 then n else if n ≤ 5 then 3 else n - 2 := by
  induction n with
  | zero => rfl
  | succ n ih =>
    simp only [countTo, sumTo] at ih ⊢
    rw [ih]
    have h : (!decide (3 ≤ n ∧ n < 5)).toNat = if 3 ≤ n ∧ n < 5 then 0 else 1 := by
      by_cases h : 3 ≤ n ∧ n < 5 <;> simp [h]
    simp only [delays, h]
    (repeat' split) <;> omega

theorem coming (n : Nat) : sumTo (delays.interfering_workload ()) n = if n = 0 then 0 else if n ≤ 5 then 3 else n - 2 := by
  induction n with
  | zero => rfl
  | succ n ih =>
    simp only [sumTo]
    rw [ih]
    simp only [delays]
    (repeat' split) <;> omega

theorem given (n : Nat) : alone.service () n = if n ≤ 3 then 0 else if n ≤ 5 then n - 3 else 2 := by
  induction n with
  | zero => rfl
  | succ n ih =>
    simp only [Schedule.service, countTo, sumTo] at ih ⊢
    rw [ih]
    have h : (decide (3 ≤ n ∧ n < 5)).toNat = if 3 ≤ n ∧ n < 5 then 1 else 0 := by
      by_cases h : 3 ≤ n ∧ n < 5 <;> simp [h]
    simp only [alone, h]
    (repeat' split) <;> omega

theorem quiet_iff (t : Nat) : quiet_time alone delays () t ↔ t = 0 ∨ 5 ≤ t := by
  unfold quiet_time Schedule.pending_earlier_and_at Schedule.completed_by
  rw [taken, coming, given]
  simp only [alone]
  (repeat' split) <;> omega

theorem busy : busy_interval alone delays () 0 5 :=
  ⟨⟨⟨Nat.le_refl _, by simp [alone]⟩, (quiet_iff 0).mpr (Or.inl rfl), fun t h₁ h₂ hq => by
    have := (quiet_iff t).mp hq
    omega⟩, (quiet_iff 5).mpr (Or.inr (Nat.le_refl _))⟩

/-- The theorem gives 5, which is when the job ends: it starts by 3, so it
has one unit of service by `F = 4`, and nothing delays it after that. -/
example : alone.completed_by () (alone.arrival () + 5) := by
  refine uniprocessor_response_time_bound (d := delays) (arrives := fun _ => True) (ofTask := fun _ => True)
    (task_cost := 2) (task_rtct := 1) (L := 5) (IBF_P := fun _ _ => 3) (IBF_NP := fun _ _ => 3)
    (fun _ _ => trivial) (fun _ _ => Nat.le_refl _) (fun j t₁ t₂ t _ _ _ _ _ => ?_)
    (fun _ _ _ => ⟨0, 5, busy.1.1, Nat.le_refl _, busy⟩) (fun t₁ t₂ Δ j _ hb h _ _ _ => ?_)
    (fun t₁ t₂ Δ j _ hb h _ _ _ => ?_) (fun A _ => ⟨5, by omega, 4, by omega, Nat.le_refl _, by omega⟩) () trivial
  · simp [alone, delays]
  all_goals
    cases j
    obtain ⟨rfl, rfl⟩ := busy_interval_is_unique busy hb
    simp only [cumulative_interference, countIn, taken]
    (repeat' split) <;> omega

end Example

end RlmProofs.Rta
