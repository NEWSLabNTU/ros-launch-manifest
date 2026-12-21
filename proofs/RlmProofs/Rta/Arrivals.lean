import RlmProofs.Rta.Abstract

/-!
# How many jobs of a task a window can hold

A task's job `k` has a nominal release. Nominal releases are at least the
period `T` apart, and each job is released at most the jitter `J` after its
own.

* `releases_in_window`: at most `⌈(Δ + J) / T⌉` jobs are released in a window
  `[a, a + Δ)`. That is nano-ros's `Arrival::eta`.
* `eta_succ`: at `Δ = s + 1` it is `⌊(s + J) / T⌋ + 1`, the jobs released in
  the closed window `[a, a + s]`, nano-ros's `Arrival::released_by`. So one
  count serves both of its fixed points.
* `release_after`: job `q` counted from the first one released at `a` or
  later is released at `a + q * T - J` or later.
-/

namespace RlmProofs.Rta

/-- The releases of a task with period `T` and jitter `J`. -/
structure Releases (T J : Nat) (nominal release : Nat → Nat) : Prop where
  apart : ∀ k, nominal k + T ≤ nominal (k + 1)
  not_early : ∀ k, nominal k ≤ release k
  late_by : ∀ k, release k ≤ nominal k + J

/-- The most jobs released in a half-open window of length `Δ`: the ceiling
of `(Δ + J) / T`. `T` must be positive. -/
def eta (T J Δ : Nat) : Nat := (Δ + J + (T - 1)) / T

/-- Over a closed window of length `s`. -/
theorem eta_succ {T : Nat} (hT : 0 < T) (J s : Nat) : eta T J (s + 1) = (s + J) / T + 1 := by
  unfold eta
  rw [show s + 1 + J + (T - 1) = s + J + T by omega, Nat.add_div_right _ hT]

theorem eta_mono (T J : Nat) {a b : Nat} (h : a ≤ b) : eta T J a ≤ eta T J b :=
  Nat.div_le_div_right (by omega)

/-- `m` jobs span less than `Δ + J` only if `eta` allows them. -/
theorem le_eta {T : Nat} (hT : 0 < T) {J Δ m : Nat} (h : m * T < Δ + J) : m + 1 ≤ eta T J Δ := by
  unfold eta
  refine (Nat.le_div_iff_mul_le hT).mpr ?_
  rw [Nat.add_mul, Nat.one_mul]
  omega

/-- `p` holds at most `m` times when all the places it holds lie within a span
of `m`. -/
theorem countTo_le_span {p : Nat → Bool} {m : Nat}
    (h : ∀ k k', p k = true → p k' = true → k' < k + m) (n : Nat) : countTo p n ≤ m := by
  -- from the first place `p` holds at, at most one per step
  have from_first : ∀ k₀, (∀ k < k₀, p k = false) → ∀ n, countTo p n ≤ n - k₀ := by
    intro k₀ hnone n
    induction n with
    | zero => exact Nat.zero_le _
    | succ n ih =>
      simp only [countTo, sumTo] at ih ⊢
      by_cases hn : n < k₀
      · rw [hnone n hn]
        simp only [Bool.toNat_false]
        omega
      · have : (p n).toNat ≤ 1 := Bool.toNat_le _
        omega
  induction n with
  | zero => exact Nat.zero_le _
  | succ n ih =>
    by_cases hn : p n = true
    · -- the first place is no more than `m - 1` before `n`
      have hfirst := from_first (n + 1 - m) (fun k hk => by
        cases hpk : p k with
        | false => rfl
        | true =>
          have := h k n hpk hn
          omega) (n + 1)
      omega
    · have hn' : p n = false := by simpa using hn
      simpa [countTo, sumTo, hn'] using ih

namespace Releases

variable {T J : Nat} {nominal release : Nat → Nat}

theorem nominal_apart (h : Releases T J nominal release) (k q : Nat) :
    nominal k + q * T ≤ nominal (k + q) := by
  induction q with
  | zero => simp
  | succ q ih =>
    have := h.apart (k + q)
    rw [Nat.add_mul, Nat.one_mul, ← Nat.add_assoc k q 1]
    omega

/-- **At most `eta T J Δ` jobs are released in `[a, a + Δ)`**, however many of
the task's jobs are looked at. -/
theorem releases_in_window (h : Releases T J nominal release) (hT : 0 < T) (a Δ n : Nat) :
    countTo (fun k => decide (a ≤ release k ∧ release k < a + Δ)) n ≤ eta T J Δ := by
  refine countTo_le_span (fun k k' hk hk' => ?_) n
  have hk := of_decide_eq_true hk
  have hk' := of_decide_eq_true hk'
  by_cases hle : k' ≤ k
  · have : 1 ≤ eta T J Δ := le_eta (m := 0) hT (by omega)
    omega
  · obtain ⟨q, rfl⟩ := Nat.exists_eq_add_of_le (Nat.le_of_not_le hle)
    have h₁ := h.nominal_apart k q
    have h₂ := h.not_early (k + q)
    have h₃ := h.late_by k
    have := le_eta (m := q) (J := J) (Δ := Δ) hT (by omega)
    omega

/-- Job `q` after the first one released at `a` or later: at `a + q * T - J`
or later. -/
theorem release_after (h : Releases T J nominal release) {a k : Nat} (hk : a ≤ release k) (q : Nat) :
    a + q * T ≤ release (k + q) + J := by
  have h₁ := h.nominal_apart k q
  have h₂ := h.not_early (k + q)
  have h₃ := h.late_by k
  omega

end Releases

end RlmProofs.Rta
