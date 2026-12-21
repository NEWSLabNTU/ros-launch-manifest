import RlmProofs.Check.Chain

/-!
# Checking a chain whose routes meet

Where routes meet, a list of routes is not enough: at a path with `sync:`
the slowest input counts, on an `earliest` chain too, and one fast route
through it would pass `earliestCheck` and be wrong
(`Example.a_fast_route_is_not_enough`).

Nor is one instant per point. Two branches may meet in a path without
`sync:`, which runs on both, and write one cache: the late run overwrites
the new value with one made from an older input (rlm #69, #71). So a point of
a chain has **two** instants:

* the *first*, when it first puts out something that reflects the change;
* the *last*, when everything it puts out from then on does.

A trigger passes on both. A value read from a cache counts from the last
instant of what wrote it. `ChainPoint.firstWays` and `lastWays` are those
rules; a checker takes them from the contract, not from a claim.

`joinCheck` is about the general form: each instant has *ways* to be reached,
each way a group of inputs, and it is no later than the last input of any one
way. The claim is one value per instant, tested once per edge.

* The instants are numbered so that every edge goes up. Without that, two
  instants could each justify the other's value, with no input behind either.
* The first `starts` instants are the start. Any other without a way is
  refused, so an edge left out by mistake is not taken for a start.
* An edge with no stated bound cannot justify a value.
* No route may lose the change. `earliestCheck` is the check with losses.

**Not proved here:** that the two instants of a run follow these rules
(`Arrives` is a premise). For the last instant and a cache that also needs
the order kept, or fresh traffic: see `Compose/Settled.lean`.
-/

namespace RlmProofs.Check

/-- An input of an instant: the instant it comes from and the step taken. -/
structure Input (ι : Type) where
  src : Nat
  step : ι

/-- Instants `0 .. n - 1`, and the ways to reach each. -/
structure Joins (ι : Type) where
  n : Nat
  starts : Nat
  ways : Nat → List (List (Input ι))

variable {ι : Type}

/-- The input `e` comes by `B`, going by the claims. -/
def Input.within (stated : ι → Option Nat) (value : Nat → Nat) (B : Nat) (e : Input ι) : Bool :=
  match stated e.step with
  | some b => decide (value e.src + b ≤ B)
  | none => false

/-- `value` is the claimed instant, counted from the change: some way has
inputs, and all of them within it. -/
def joinCheck (stated : ι → Option Nat) (g : Joins ι) (value : Nat → Nat) : Bool :=
  (List.range g.n).all fun p =>
    decide (p < g.starts) || (g.ways p).any fun way =>
      !way.isEmpty && way.all fun e => decide (e.src < p) && e.within stated value (value p)

/-- `at_ p` is the instant `p` in a run. The start is at `t`. Any other is,
for each of its ways, no later than some input of that way, the last one,
plus that input's step, when its bound is stated. -/
def Arrives (stated : ι → Option Nat) (g : Joins ι) (t : Nat) (at_ : Nat → Nat) : Prop :=
  ∀ p < g.n, if p < g.starts then at_ p = t else
    ∀ way ∈ g.ways p, ∃ e ∈ way, ∀ b, stated e.step = some b → at_ p ≤ at_ e.src + b

/-- **Joins:** values that pass the check bound every instant. -/
theorem joinCheck_sound {stated : ι → Option Nat} {g : Joins ι} {value : Nat → Nat}
    (hc : joinCheck stated g value = true) {t : Nat} {at_ : Nat → Nat}
    (hrun : Arrives stated g t at_) : ∀ p < g.n, at_ p ≤ t + value p := by
  intro p
  induction p using Nat.strongRecOn with
  | ind p ih =>
    intro hp
    have hcp := List.all_eq_true.mp hc p (List.mem_range.mpr hp)
    have hr := hrun p hp
    by_cases h₀ : p < g.starts
    · rw [ite_eq_left h₀] at hr
      rw [hr]
      exact Nat.le_add_right _ _
    · rw [ite_eq_right h₀] at hr
      rw [decide_eq_false h₀, Bool.false_or] at hcp
      obtain ⟨way, hway, hall⟩ := List.any_eq_true.mp hcp
      have hall := (Bool.and_eq_true_iff.mp hall).2
      obtain ⟨e, he, hcomes⟩ := hr way hway
      obtain ⟨hup, hw⟩ := Bool.and_eq_true_iff.mp (List.all_eq_true.mp hall e he)
      have hlt : e.src < p := of_decide_eq_true hup
      have hsrc := ih e.src hlt (Nat.lt_trans hlt hp)
      unfold Input.within at hw
      cases hb : stated e.step with
      | none => simp [hb] at hw
      | some b =>
        have h₁ : value e.src + b ≤ value p := by simpa [hb] using hw
        have h₂ := hcomes b hb
        omega

/-! ## A chain's points as pairs of instants -/

/-- An input of a point of the chain: the point it comes from, the step
taken, and, when it is a cached read, the number of the
sampled subscription. -/
structure ChainInput (ι : Type) where
  src : Nat
  step : ι
  cache : Option Nat := none

/-- A point of the chain: whether it waits for a matched set, and its
inputs. -/
structure ChainPoint (ι : Type) where
  sync : Bool
  inputs : List (ChainInput ι)

/-- The first instant of point `p`, and its last. -/
def firstOf (p : Nat) : Nat := 2 * p
def lastOf (p : Nat) : Nat := 2 * p + 1

/-- An input as it counts for a first instant: a trigger from the first
instant of its source, a cached read from the last. -/
def ChainInput.forFirst (e : ChainInput ι) : Input ι :=
  ⟨if e.cache.isSome then lastOf e.src else firstOf e.src, e.step⟩

/-- How a point's first instant is reached. With `sync:`, once all inputs are
there. Without, by any trigger alone, or by any cache once all that write it
have caught up. -/
def ChainPoint.firstWays (c : ChainPoint ι) : List (List (Input ι)) :=
  if c.sync then [c.inputs.map ChainInput.forFirst]
  else c.inputs.map fun e =>
    if e.cache.isSome then (c.inputs.filter fun e' => e'.cache == e.cache).map ChainInput.forFirst
    else [e.forFirst]

/-- How its last instant is reached: once every input has caught up. -/
def ChainPoint.lastWays (c : ChainPoint ι) : List (List (Input ι)) :=
  [c.inputs.map fun e => ⟨lastOf e.src, e.step⟩]

/-- The instants of a chain of `n` points, from its start, point 0. The bound
of an `earliest` chain is the claim at `firstOf` its end, of a `latest` one
at `lastOf` it. -/
def chainJoins (n : Nat) (point : Nat → ChainPoint ι) : Joins ι where
  n := 2 * n
  starts := 2
  ways p := if p % 2 = 0 then (point (p / 2)).firstWays else (point (p / 2)).lastWays

namespace Example

/-- Two inputs from the change, of 5 and 40, meet at point 1. -/
def meet (sync : Bool) : Joins Nat :=
  chainJoins 2 fun p => ⟨sync, if p = 1 then [{ src := 0, step := 5 }, { src := 0, step := 40 }] else []⟩

/-- Without `sync:`, the first output comes by 5, and all of them reflect the
change by 40. With it, 5 is refused. -/
example : joinCheck some (meet false) (fun p => [0, 0, 5, 40].getD p 0) = true ∧
    joinCheck some (meet false) (fun p => [0, 0, 5, 39].getD p 0) = false ∧
    joinCheck some (meet true) (fun p => [0, 0, 5, 40].getD p 0) = false ∧
    joinCheck some (meet true) (fun p => [0, 0, 40, 40].getD p 0) = true := by decide

/-- **Why a list of routes is not enough.** `earliestCheck` accepts 5 for the
two routes, but where they meet at a `sync:` path the output comes at 40. -/
theorem a_fast_route_is_not_enough :
    earliestCheck some 0 5 [[5], [40]] = true ∧
      ∃ at_, Arrives some (meet true) 0 at_ ∧ ¬ at_ (firstOf 1) ≤ 5 := by
  refine ⟨by decide, fun p => if p < 2 then 0 else 40, fun p hp => ?_, by decide⟩
  have hp' : p = 0 ∨ p = 1 ∨ p = 2 ∨ p = 3 := by simp only [meet, chainJoins] at hp; omega
  rcases hp' with rfl | rfl | rfl | rfl
  · rfl
  · rfl
  · intro way hw
    obtain rfl := List.mem_singleton.mp hw
    exact ⟨⟨0, 40⟩, by simp [ChainInput.forFirst, firstOf],
      fun b hb => by simp at hb; subst hb; simp⟩
  · intro way hw
    obtain rfl := List.mem_singleton.mp hw
    exact ⟨⟨1, 40⟩, by simp [lastOf], fun b hb => by simp at hb; subst hb; simp⟩

/-- **Why one instant per point is not enough** (rlm #71). The branches of 5
and 40 meet at point 1, which runs on both. Point 2 reads its output from a
cache, at a cost of 1. Its first output that is sure to reflect the change
comes by 41: from 6 on it may still find the late run's old value. -/
def relay : Joins Nat :=
  chainJoins 3 fun p => ⟨false, if p = 1 then [{ src := 0, step := 5 }, { src := 0, step := 40 }]
    else if p = 2 then [{ src := 1, step := 1, cache := some 0 }] else []⟩

example : joinCheck some relay (fun p => [0, 0, 5, 40, 6, 41].getD p 0) = false ∧
    joinCheck some relay (fun p => [0, 0, 5, 40, 41, 41].getD p 0) = true := by decide

/-- A point with no input is refused, whatever it claims, with `sync:` or
without. -/
example (value : Nat → Nat) (sync : Bool) :
    joinCheck (fun _ : Nat => some 0) (chainJoins 2 fun _ => ⟨sync, []⟩) value = false := by
  cases sync <;>
    simp [joinCheck, chainJoins, List.range, List.range.loop, ChainPoint.firstWays, ChainPoint.lastWays]

/-- Two instants that each rest on the other: refused, whatever they claim. -/
example (value : Nat → Nat) :
    joinCheck (fun _ : Nat => some 0) ⟨2, 0, fun p => [[⟨1 - p, 0⟩]]⟩ value = false := by
  simp [joinCheck, List.range, List.range.loop]

end Example

end RlmProofs.Check
