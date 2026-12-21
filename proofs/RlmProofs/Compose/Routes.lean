/-!
# The earliest of several routes, when some may lose the change

An event chain with `route: earliest` is judged on the first output that
reflects the change (4.3, register K37). Several routes lead there, each with
its own bound, and some may lose the change.

* `first_output_within`: when at most `f` routes lose it, an output arrives
  within the (f + 1)-th smallest route bound.
* `bound_is_tight`: no smaller bound holds.
* `latest_needs_one_delivery`: the latest route's bound, which the derivation
  uses when no loss fact is stated, holds when at least one route delivers.
* `no_delivery_no_bound`: without even that, no bound holds. So using the
  latest route is itself a premise, "not every route loses the change".

The bounds are abstract: each is a premise here ("a route that delivers does
so within its bound"), to be discharged by the series theorems.
-/

namespace RlmProofs.Compose

/-- What one change did on one route. -/
structure Route where
  /-- The route's bound, from the change to its first output. -/
  bound : Nat
  /-- When that output came; `none` when the route lost the change. -/
  output : Option Nat

/-- The routes of a change at `t₀`: at most `f` lose it, and each of the
others delivers within its bound. -/
def Admissible (t₀ f : Nat) (rs : List Route) : Prop :=
  rs.countP (fun r => r.output.isNone) ≤ f ∧
    ∀ r ∈ rs, ∀ t, r.output = some t → t ≤ t₀ + r.bound

/-- The bounds in ascending order. -/
def ascending (bs : List Nat) : List Nat := bs.mergeSort

theorem ascending_perm (bs : List Nat) : (ascending bs).Perm bs := List.mergeSort_perm ..

theorem ascending_pairwise (bs : List Nat) : (ascending bs).Pairwise (· ≤ ·) := by
  have h := List.pairwise_mergeSort (le := fun a b : Nat => decide (a ≤ b))
    (by simpa using fun a b c => Nat.le_trans) (by simpa using Nat.le_total) bs
  simpa [ascending] using h

theorem ascending_length (bs : List Nat) : (ascending bs).length = bs.length :=
  (ascending_perm bs).length_eq

/-- The (f + 1)-th smallest of the bounds. -/
def nthSmallest (bs : List Nat) (f : Nat) (h : f < bs.length) : Nat :=
  (ascending bs)[f]'(by rw [ascending_length]; exact h)

/-- More than `f` of the bounds are at most the (f + 1)-th smallest. -/
theorem lt_count_le (bs : List Nat) (f : Nat) (h : f < bs.length) :
    f < bs.countP (· ≤ nthSmallest bs f h) := by
  have hl : f < (ascending bs).length := by rw [ascending_length]; exact h
  rw [← (ascending_perm bs).countP_eq]
  have hall : ∀ b ∈ (ascending bs).take (f + 1), decide (b ≤ nthSmallest bs f h) = true := by
    intro b hb
    obtain ⟨i, hi, rfl⟩ := List.mem_take_iff_getElem.mp hb
    have hif : i ≤ f := by omega
    rcases Nat.lt_or_eq_of_le hif with hlt | rfl
    · exact decide_eq_true (List.pairwise_iff_getElem.mp (ascending_pairwise bs) i f _ hl hlt)
    · simp [nthSmallest]
  have hcount := List.countP_eq_length.mpr hall
  have hle := (List.take_sublist (f + 1) (ascending bs)).countP_le (p := fun b => decide (b ≤ nthSmallest bs f h))
  rw [hcount, List.length_take] at hle
  omega

/-- At most `f` of the bounds are below the (f + 1)-th smallest. -/
theorem count_lt_le (bs : List Nat) (f : Nat) (h : f < bs.length) :
    bs.countP (· < nthSmallest bs f h) ≤ f := by
  have hl : f < (ascending bs).length := by rw [ascending_length]; exact h
  rw [← (ascending_perm bs).countP_eq, ← List.take_append_drop f (ascending bs), List.countP_append]
  have hzero : ((ascending bs).drop f).countP (· < nthSmallest bs f h) = 0 := by
    refine List.countP_eq_zero.mpr fun b hb => ?_
    obtain ⟨i, hi, rfl⟩ := List.mem_drop_iff_getElem.mp hb
    rcases Nat.eq_zero_or_pos i with rfl | hpos
    · simp [nthSmallest]
    · have := List.pairwise_iff_getElem.mp (ascending_pairwise bs) f (f + i) hl (by omega) (by omega)
      intro hlt
      exact Nat.not_lt.mpr this (of_decide_eq_true hlt)
  have := List.countP_le_length (p := fun b => decide (b < nthSmallest bs f h)) (l := (ascending bs).take f)
  rw [List.length_take] at this
  omega

/-- When more than `f` routes have a bound of at most `B`, some output
arrives within `B`. A checker can use this form without sorting. -/
theorem output_within_of_count {t₀ f B : Nat} {rs : List Route} (ha : Admissible t₀ f rs)
    (hc : f < rs.countP (fun r => r.bound ≤ B)) :
    ∃ r ∈ rs, ∃ t, r.output = some t ∧ t ≤ t₀ + B := by
  by_cases hex : ∃ r ∈ rs, r.bound ≤ B ∧ r.output.isNone = false
  · obtain ⟨r, hr, hb, ho⟩ := hex
    obtain ⟨t, ht⟩ : ∃ t, r.output = some t := by
      cases h : r.output with
      | none => simp [h] at ho
      | some t => exact ⟨t, rfl⟩
    exact ⟨r, hr, t, ht, Nat.le_trans (ha.2 r hr t ht) (Nat.add_le_add_left hb t₀)⟩
  · have hle : rs.countP (fun r => r.bound ≤ B) ≤ rs.countP (fun r => r.output.isNone) := by
      refine List.countP_mono_left fun r hr hb => ?_
      cases ho : r.output.isNone with
      | true => rfl
      | false => exact absurd ⟨r, hr, by simpa using hb, ho⟩ hex
    exact absurd (Nat.lt_of_lt_of_le hc (Nat.le_trans hle ha.1)) (Nat.lt_irrefl _)

/-- **The earliest-route lemma.** With at most `f` routes losing the change,
the first output arrives within the (f + 1)-th smallest route bound. -/
theorem first_output_within {t₀ f : Nat} {rs : List Route} (ha : Admissible t₀ f rs)
    (h : f < (rs.map Route.bound).length) :
    ∃ r ∈ rs, ∃ t, r.output = some t ∧ t ≤ t₀ + nthSmallest (rs.map Route.bound) f h := by
  refine output_within_of_count ha ?_
  have := lt_count_le (rs.map Route.bound) f h
  rwa [List.countP_map] at this

/-- The bound is tight: the `f` fastest routes may lose the change, and then
no output comes sooner. -/
theorem bound_is_tight (t₀ f : Nat) (bs : List Nat) (h : f < bs.length) :
    ∃ rs : List Route, rs.map Route.bound = bs ∧ Admissible t₀ f rs ∧
      ∀ r ∈ rs, ∀ t, r.output = some t → t₀ + nthSmallest bs f h ≤ t := by
  let v := nthSmallest bs f h
  refine ⟨bs.map fun b => ⟨b, if b < v then none else some (t₀ + b)⟩, ?_, ⟨?_, ?_⟩, ?_⟩
  · simp [Function.comp_def]
  · rw [List.countP_map]
    refine Nat.le_trans (List.countP_mono_left fun b _ hb => ?_) (count_lt_le bs f h)
    by_cases hlt : b < v
    · simpa using hlt
    · simp [hlt] at hb
  · intro r hr t ht
    obtain ⟨b, _, rfl⟩ := List.mem_map.mp hr
    by_cases hlt : b < v <;> simp [hlt] at ht ⊢
    omega
  · intro r hr t ht
    obtain ⟨b, _, rfl⟩ := List.mem_map.mp hr
    by_cases hlt : b < v <;> simp [hlt] at ht
    show t₀ + v ≤ t
    omega

/-- When at least one route delivers, some output arrives within the latest
route's bound: any `B` no route's bound exceeds. -/
theorem latest_needs_one_delivery {t₀ B : Nat} {rs : List Route}
    (hone : ∃ r ∈ rs, r.output.isSome) (hd : ∀ r ∈ rs, ∀ t, r.output = some t → t ≤ t₀ + r.bound)
    (hB : ∀ r ∈ rs, r.bound ≤ B) : ∃ r ∈ rs, ∃ t, r.output = some t ∧ t ≤ t₀ + B := by
  obtain ⟨r, hr, hs⟩ := hone
  obtain ⟨t, ht⟩ := Option.isSome_iff_exists.mp hs
  exact ⟨r, hr, t, ht, Nat.le_trans (hd r hr t ht) (Nat.add_le_add_left (hB r hr) t₀)⟩

/-- With no loss fact, every route may lose the change, and no bound holds,
the latest route's included. -/
theorem no_delivery_no_bound (t₀ : Nat) (bs : List Nat) :
    ∃ rs : List Route, rs.map Route.bound = bs ∧ Admissible t₀ bs.length rs ∧
      ∀ B, ¬ ∃ r ∈ rs, ∃ t, r.output = some t ∧ t ≤ t₀ + B := by
  refine ⟨bs.map fun b => ⟨b, none⟩, by simp [Function.comp_def], ⟨?_, ?_⟩, ?_⟩
  · simpa using List.countP_le_length (p := fun r : Route => r.output.isNone) (l := bs.map fun b => ⟨b, none⟩)
  · intro r hr t ht
    obtain ⟨b, _, rfl⟩ := List.mem_map.mp hr
    simp at ht
  · rintro B ⟨r, hr, t, ht, _⟩
    obtain ⟨b, _, rfl⟩ := List.mem_map.mp hr
    simp at ht

/-- Three routes of 50, 5 and 20, at most one lost: two bounds are at most
20, so an output arrives within 20. -/
example {t₀ : Nat} {o₁ o₂ o₃ : Option Nat} (ha : Admissible t₀ 1 [⟨50, o₁⟩, ⟨5, o₂⟩, ⟨20, o₃⟩]) :
    ∃ r ∈ [Route.mk 50 o₁, ⟨5, o₂⟩, ⟨20, o₃⟩], ∃ t, r.output = some t ∧ t ≤ t₀ + 20 :=
  output_within_of_count ha (by simp)

end RlmProofs.Compose
