/-!
# The post-fixed-point check

An analysis solves a cyclic system `x = f x` (arrival propagation, a response
time) by iteration. The checker does not repeat it. It is given a value `x`
and tests `f x ≤ x`, once.

* `iterate_le`: then every iterate from the bottom is at most `x`.
* `least_fixed_point`: and the iteration ends, at the least fixed point,
  which is at most `x`. That does not hold in every order: an iteration can
  climb for ever below `x`. It needs a measure in `Nat` that every strict
  step up raises, which is a hypothesis here. Vectors of `Nat` have one,
  their sum (`vector_strict`).

`f` must be monotone, and the bottom must be below `x`; both are premises.

**Not proved here:** that the least fixed point of a propagation map bounds
what happens in a run. For arrival propagation along a route without a cycle
that is `RouteArrivals.lean`; for a cycle it is still to come.
-/

namespace RlmProofs.Check

variable {α : Type} {le : α → α → Prop} {f : α → α} {bot x : α}

/-- `n` rounds of the iteration. -/
def iterate (f : α → α) (bot : α) : Nat → α
  | 0 => bot
  | n + 1 => f (iterate f bot n)

/-- `f` keeps the order. -/
def Monotone (le : α → α → Prop) (f : α → α) : Prop := ∀ a b, le a b → le (f a) (f b)

/-- A value that passes the check bounds every iterate. -/
theorem iterate_le (trans : ∀ a b c, le a b → le b c → le a c) (mono : Monotone le f)
    (hbot : le bot x) (check : le (f x) x) (n : Nat) : le (iterate f bot n) x := by
  induction n with
  | zero => exact hbot
  | succ n ih => exact trans _ _ _ (mono _ _ ih) check

/-- The iterates ascend. -/
theorem iterate_ascends (mono : Monotone le f) (hbot : ∀ a, le bot a) (n : Nat) :
    le (iterate f bot n) (iterate f bot (n + 1)) := by
  induction n with
  | zero => exact hbot _
  | succ n ih => exact mono _ _ ih

/-- **A passing check bounds the least fixed point, and shows there is one**,
in an order where nothing climbs for ever below a value. `strict` states
that: `size` is a measure in `Nat` that every strict step up raises. The iteration ends within `size x` rounds, at a
fixed point that is below every value that passes the check. -/
theorem least_fixed_point (trans : ∀ a b c, le a b → le b c → le a c) (mono : Monotone le f)
    (hbot : ∀ a, le bot a) (size : α → Nat) (strict : ∀ a b, le a b → a = b ∨ size a < size b)
    (check : le (f x) x) :
    ∃ n ≤ size x, f (iterate f bot n) = iterate f bot n ∧
      ∀ y, le (f y) y → le (iterate f bot n) y := by
  have below := iterate_le trans mono (hbot x) check
  have hex : ∃ n ≤ size x, f (iterate f bot n) = iterate f bot n := by
    apply Classical.byContradiction
    intro hno
    have grow : ∀ n, n ≤ size x + 1 → n ≤ size (iterate f bot n) := by
      intro n
      induction n with
      | zero => exact fun _ => Nat.zero_le _
      | succ n ih =>
        intro hn
        rcases strict _ _ (iterate_ascends mono hbot n) with heq | hlt
        · exact (hno ⟨n, Nat.le_of_succ_le_succ hn, heq.symm⟩).elim
        · exact Nat.lt_of_le_of_lt (ih (Nat.le_of_succ_le hn)) hlt
    have h := grow (size x + 1) (Nat.le_refl _)
    rcases strict _ _ (below (size x + 1)) with heq | hlt
    · rw [heq] at h
      exact Nat.not_succ_le_self _ h
    · exact Nat.not_succ_le_self _ (Nat.le_of_lt (Nat.lt_of_le_of_lt h hlt))
  obtain ⟨n, hn, hfix⟩ := hex
  exact ⟨n, hn, hfix, fun y hy => iterate_le trans mono (hbot y) hy n⟩

/-! ## Vectors of `Nat` have such a measure -/

theorem sum_strict {ι : Type} (l : List ι) (g h : ι → Nat) (hle : ∀ i, g i ≤ h i) :
    (l.map g).sum ≤ (l.map h).sum ∧ ((∃ i ∈ l, g i < h i) → (l.map g).sum < (l.map h).sum) := by
  induction l with
  | nil => simp
  | cons i l ih =>
    simp only [List.map_cons, List.sum_cons]
    refine ⟨Nat.add_le_add (hle i) ih.1, ?_⟩
    rintro ⟨j, hj, hlt⟩
    rcases List.mem_cons.mp hj with rfl | hj
    · exact Nat.add_lt_add_of_lt_of_le hlt ih.1
    · exact Nat.add_lt_add_of_le_of_lt (hle i) (ih.2 ⟨j, hj, hlt⟩)

/-- The sum of a vector meets `least_fixed_point`'s `strict`. -/
theorem vector_strict {n : Nat} (a b : Fin n → Nat) (h : ∀ i, a i ≤ b i) :
    a = b ∨ ((List.finRange n).map a).sum < ((List.finRange n).map b).sum := by
  by_cases heq : ∀ i, a i = b i
  · exact Or.inl (funext heq)
  · obtain ⟨i, hi⟩ := Classical.not_forall.mp heq
    exact Or.inr ((sum_strict _ a b h).2 ⟨i, List.mem_finRange i, Nat.lt_of_le_of_ne (h i) hi⟩)

/-- The check on vectors of `Nat`, with nothing left to assume but that `f`
is monotone. -/
theorem vector_least_fixed_point {n : Nat} {f : (Fin n → Nat) → Fin n → Nat} {x : Fin n → Nat}
    (mono : Monotone (fun a b => ∀ i, a i ≤ b i) f) (check : ∀ i, f x i ≤ x i) :
    ∃ y, f y = y ∧ (∀ i, y i ≤ x i) ∧ ∀ z, (∀ i, f z i ≤ z i) → ∀ i, y i ≤ z i := by
  obtain ⟨k, _, hfix, hleast⟩ := least_fixed_point (le := fun a b : Fin n → Nat => ∀ i, a i ≤ b i)
    (bot := fun _ => 0) (fun _ _ _ h₁ h₂ i => Nat.le_trans (h₁ i) (h₂ i)) mono
    (fun _ _ => Nat.zero_le _) _ vector_strict check
  exact ⟨_, hfix, hleast x check, hleast⟩

end RlmProofs.Check
