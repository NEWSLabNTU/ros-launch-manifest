/-!
# Time

Time is whole nanoseconds, a natural number (proof plan, section 7). A
`Time` is an instant on one clock, counted from that clock's origin; a
`Duration` is a length. Both are `Nat`, so the kernel's arbitrary-precision
arithmetic applies to every bound and certificate value.

`Nat` is `Time` and `Duration` alike on purpose. The contract states every
bound as a length and compares it with a difference of instants, and `Nat`
subtraction truncates at zero, so `t₁ - t₀` is the elapsed time whenever
`t₀ ≤ t₁`, which every definition here states before it subtracts.
-/

namespace RlmProofs

/-- An instant: whole nanoseconds from a clock's origin. -/
abbrev Time := Nat

/-- A length of time in whole nanoseconds. -/
abbrev Duration := Nat

/-- The elapsed time from `t₀` to `t₁`. Only meaningful when `t₀ ≤ t₁`;
every use states that order. -/
def elapsed (t₀ t₁ : Time) : Duration := t₁ - t₀

theorem elapsed_add {t₀ t₁ : Time} (h : t₀ ≤ t₁) : t₀ + elapsed t₀ t₁ = t₁ := by
  unfold elapsed
  exact Nat.add_sub_of_le h

/-- The half-open window `[s, s + w)`. -/
def inWindow (s : Time) (w : Duration) (t : Time) : Prop := s ≤ t ∧ t < s + w

instance (s : Time) (w : Duration) (t : Time) : Decidable (inWindow s w t) := by
  unfold inWindow; exact inferInstance

/-- The closed interval `[a, b]`. -/
def inClosed (a b t : Time) : Prop := a ≤ t ∧ t ≤ b

instance (a b t : Time) : Decidable (inClosed a b t) := by
  unfold inClosed; exact inferInstance

end RlmProofs
