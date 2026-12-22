import RlmProofs.Rta.Arrivals
import RlmProofs.Check.FixedPoint

/-!
# Counting the instants of a window

`cnt p a Δ` is the number of instants in `[a, a + Δ)` at which `p` holds. If
each such instant is covered by one of finitely many cases, the count is at
most the sum over the cases.
-/

namespace RlmProofs.Rta

def cnt (p : Nat → Bool) (a Δ : Nat) : Nat := countTo (fun e => p (a + e)) Δ

theorem countIn_eq_cnt (p : Nat → Bool) (a Δ : Nat) : countIn p a (a + Δ) = cnt p a Δ := by
  have h : countTo p (a + Δ) = countTo p a + cnt p a Δ := by
    induction Δ with
    | zero => rfl
    | succ Δ ih =>
      rw [← Nat.add_assoc]
      simp only [countTo, cnt, sumTo] at ih ⊢
      omega
  unfold countIn
  omega

theorem cnt_le_countTo (p : Nat → Bool) (a Δ : Nat) : cnt p a Δ ≤ countTo p (a + Δ) := by
  rw [← countIn_eq_cnt]
  exact Nat.sub_le _ _

theorem cnt_all {p : Nat → Bool} {a : Nat} (Δ : Nat) (h : ∀ e < Δ, p (a + e) = true) :
    cnt p a Δ = Δ := by
  induction Δ with
  | zero => rfl
  | succ Δ ih =>
    have ih := ih fun e he => h e (Nat.lt_succ_of_lt he)
    simp only [cnt, countTo, sumTo] at ih ⊢
    rw [ih, h Δ (Nat.lt_succ_self _)]
    rfl

theorem cnt_none {p : Nat → Bool} {a : Nat} (Δ : Nat) (h : ∀ e < Δ, p (a + e) = false) :
    cnt p a Δ = 0 := by
  induction Δ with
  | zero => rfl
  | succ Δ ih =>
    have ih := ih fun e he => h e (Nat.lt_succ_of_lt he)
    simp only [cnt, countTo, sumTo] at ih ⊢
    rw [ih, h Δ (Nat.lt_succ_self _)]
    rfl

theorem cnt_le_length (p : Nat → Bool) (a Δ : Nat) : cnt p a Δ ≤ Δ := by
  induction Δ with
  | zero => exact Nat.le_refl _
  | succ Δ ih =>
    have := Bool.toNat_le (p (a + Δ))
    simp only [cnt, countTo, sumTo] at ih ⊢
    omega

theorem cnt_mono {p q : Nat → Bool} {a : Nat} (Δ : Nat)
    (h : ∀ e < Δ, p (a + e) = true → q (a + e) = true) : cnt p a Δ ≤ cnt q a Δ := by
  induction Δ with
  | zero => exact Nat.le_refl _
  | succ Δ ih =>
    have ih := ih fun e he => h e (Nat.lt_succ_of_lt he)
    have hs := h Δ (Nat.lt_succ_self _)
    simp only [cnt, countTo, sumTo] at ih ⊢
    refine Nat.add_le_add ih ?_
    cases hp : p (a + Δ) with
    | false => exact Nat.zero_le _
    | true => rw [hs hp]; exact Nat.le_refl _

theorem cnt_prefix (p : Nat → Bool) (a : Nat) {Δ Δ' : Nat} (h : Δ ≤ Δ') : cnt p a Δ ≤ cnt p a Δ' :=
  sumTo_mono _ h

theorem cnt_or (p q : Nat → Bool) (a Δ : Nat) :
    cnt (fun t => p t || q t) a Δ ≤ cnt p a Δ + cnt q a Δ := by
  induction Δ with
  | zero => exact Nat.le_refl _
  | succ Δ ih =>
    simp only [cnt, countTo, sumTo] at ih ⊢
    cases p (a + Δ) <;> cases q (a + Δ) <;> simp <;> omega

/-- The sum over a list grows when one member's term does. -/
theorem sum_step {ι : Type} (l : List ι) (g h : ι → Nat) (hle : ∀ x, g x ≤ h x) {x : ι} (hx : x ∈ l)
    (hlt : g x < h x) : (l.map g).sum + 1 ≤ (l.map h).sum :=
  (Check.sum_strict l g h hle).2 ⟨x, hx, hlt⟩

/-- Instants covered by a finite list of cases. -/
theorem cnt_cover {ι : Type} (l : List ι) (P : ι → Nat → Bool) {p : Nat → Bool} {a : Nat} (Δ : Nat)
    (h : ∀ e < Δ, p (a + e) = true → ∃ x ∈ l, P x (a + e) = true) :
    cnt p a Δ ≤ (l.map fun x => cnt (P x) a Δ).sum := by
  induction Δ with
  | zero => exact Nat.zero_le _
  | succ Δ ih =>
    have ih := ih fun e he => h e (Nat.lt_succ_of_lt he)
    have hle : ∀ x, cnt (P x) a Δ ≤ cnt (P x) a (Δ + 1) := fun x => Nat.le_add_right _ _
    cases hp : p (a + Δ) with
    | false =>
      have hs : cnt p a (Δ + 1) = cnt p a Δ := by simp [cnt, countTo, sumTo, hp]
      rw [hs]
      exact Nat.le_trans ih (Check.sum_strict l _ _ hle).1
    | true =>
      obtain ⟨x, hx, hPx⟩ := h Δ (Nat.lt_succ_self _) hp
      have hs : cnt p a (Δ + 1) = cnt p a Δ + 1 := by simp [cnt, countTo, sumTo, hp]
      have hlt : cnt (P x) a Δ < cnt (P x) a (Δ + 1) := by simp [cnt, countTo, sumTo, hPx]
      rw [hs]
      exact Nat.le_trans (Nat.succ_le_succ ih) (sum_step l _ _ hle hx hlt)

theorem sum_le {ι : Type} (l : List ι) {g h : ι → Nat} (hle : ∀ x, g x ≤ h x) :
    (l.map g).sum ≤ (l.map h).sum := (Check.sum_strict l g h hle).1

theorem sum_add {ι : Type} (l : List ι) (g h : ι → Nat) :
    (l.map fun x => g x + h x).sum = (l.map g).sum + (l.map h).sum := by
  induction l with
  | nil => rfl
  | cons x l ih => simp only [List.map_cons, List.sum_cons, ih]; omega

/-- A sum over `0 .. N - 1` of `C` where `K` holds. -/
theorem sum_range_const (K : Nat → Bool) (C N : Nat) :
    ((List.range N).map fun k => if K k then C else 0).sum = countTo K N * C := by
  induction N with
  | zero => simp [countTo, sumTo]
  | succ N ih =>
    rw [List.range_succ, List.map_append, List.sum_append, ih]
    simp only [countTo, sumTo, Nat.add_mul]
    cases h : K N <;> simp [h]

end RlmProofs.Rta
