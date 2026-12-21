import RlmProofs.Check.Chain

/-!
# Checking a chain in which some points wait for all their inputs

On a `latest` chain the last input counts at every point: a path without
`sync:` runs on each of its inputs, and its last output follows the last of
them. On an `earliest` chain the first input counts, except at a path with
`sync:`, which waits for its matched set (4.3, register K37), and at a point
that reads a cache fed by several branches: there a slow branch may write an
older value over a newer one (rlm #69). `Join.of` is that rule, so a checker takes it from the contract and not from a claim.

A list of routes cannot say that: one fast route through a synchronised path
would pass `earliestCheck` and be wrong (`Example.a_fast_route_is_not_enough`).

Here each point of the graph is one of the two, and the claim is one value per
point, tested once per edge. `joinCheck_sound` covers any mixture of the two.

* Point 0 is the start, and the only one. A point left without inputs by
  mistake is refused.
* The points are numbered so that every edge goes up. Without that, two
  points that wait for the first arrival could each justify the other's
  value, with no input behind either.
* An edge with no stated bound fails the check where the last input
  counts, and cannot justify the value where the first does.
* No route may lose the change. The check is for the case where every edge
  delivers; `earliestCheck` is the one with losses.
-/

namespace RlmProofs.Check

/-- What a point does with its inputs. -/
inductive Join where
  /-- The last of them counts. Every point of a `latest` chain is one, not
  only its end. On an `earliest` chain: a path with `sync:`, and a reader of a
  cache that several branches feed. -/
  | last
  /-- The first to come counts. -/
  | first
  deriving DecidableEq, Repr

/-- Which one a point is, from the chain's `route:`, whether the point is a
path with `sync:`, and whether it reads a cache fed by several branches. -/
def Join.of (latest sync sharedCache : Bool) : Join :=
  if latest || sync || sharedCache then .last else .first

/-- An input of a point: the point it comes from and the step taken. -/
structure Input (ι : Type) where
  src : Nat
  step : ι

/-- The chain's points `0 .. n - 1`, from the start, point 0. -/
structure Joins (ι : Type) where
  n : Nat
  join : Nat → Join
  inputs : Nat → List (Input ι)

variable {ι : Type}

/-- The input `e` brings the change to a point by `B`, going by the claims. -/
def Input.within (stated : ι → Option Nat) (value : Nat → Nat) (B : Nat) (e : Input ι) : Bool :=
  match stated e.step with
  | some b => decide (value e.src + b ≤ B)
  | none => false

/-- `value` is the claimed arrival at each point, counted from the change. -/
def joinCheck (stated : ι → Option Nat) (g : Joins ι) (value : Nat → Nat) : Bool :=
  (List.range g.n).all fun p =>
    (g.inputs p).all (fun e => decide (e.src < p)) &&
      (p == 0 || !(g.inputs p).isEmpty && match g.join p with
        | .last => (g.inputs p).all (Input.within stated value (value p))
        | .first => (g.inputs p).any (Input.within stated value (value p)))

/-- `at_ p` is when the change is out at point `p`. The start has it at `t`.
Where the last input counts, it is out once some input, the last, has come;
where the first counts, no later than any input. An input comes within its
step's bound of its source, when the bound is stated. -/
def Arrives (stated : ι → Option Nat) (g : Joins ι) (t : Nat) (at_ : Nat → Nat) : Prop :=
  ∀ p < g.n,
    if p = 0 then at_ p = t
    else
      let comes := fun e : Input ι => ∀ b, stated e.step = some b → at_ p ≤ at_ e.src + b
      match g.join p with
      | .last => ∃ e ∈ g.inputs p, comes e
      | .first => ∀ e ∈ g.inputs p, comes e

/-- **Mixed joins:** values that pass the check bound the arrival at every
point. -/
theorem joinCheck_sound {stated : ι → Option Nat} {g : Joins ι} {value : Nat → Nat}
    (hc : joinCheck stated g value = true) {t : Nat} {at_ : Nat → Nat}
    (hrun : Arrives stated g t at_) : ∀ p < g.n, at_ p ≤ t + value p := by
  have within : ∀ {p : Nat} {e : Input ι}, (∀ b, stated e.step = some b → at_ p ≤ at_ e.src + b) →
      at_ e.src ≤ t + value e.src → e.within stated value (value p) = true → at_ p ≤ t + value p := by
    intro p e hcomes hsrc hw
    unfold Input.within at hw
    cases hb : stated e.step with
    | none => simp [hb] at hw
    | some b =>
      have h₁ : value e.src + b ≤ value p := by simpa [hb] using hw
      have h₂ := hcomes b hb
      omega
  intro p
  induction p using Nat.strongRecOn with
  | ind p ih =>
    intro hp
    have hcp := List.all_eq_true.mp hc p (List.mem_range.mpr hp)
    rw [Bool.and_eq_true] at hcp
    obtain ⟨hup, hjoin⟩ := hcp
    have hsrc : ∀ e ∈ g.inputs p, at_ e.src ≤ t + value e.src := fun e he =>
      have hlt : e.src < p := of_decide_eq_true (List.all_eq_true.mp hup e he)
      ih e.src hlt (Nat.lt_trans hlt hp)
    have hr := hrun p hp
    by_cases h₀ : p = 0
    · simp only [h₀, ite_true] at hr
      rw [h₀, hr]
      exact Nat.le_add_right _ _
    · have hne : (p == 0) = false := by simpa using h₀
      rw [hne, Bool.false_or, Bool.and_eq_true] at hjoin
      have hjoin := hjoin.2
      simp only [h₀, ite_false] at hr
      cases hj : g.join p with
      | last =>
        simp only [hj] at hr hjoin
        obtain ⟨e, he, hcomes⟩ := hr
        exact within hcomes (hsrc e he) (List.all_eq_true.mp hjoin e he)
      | first =>
        simp only [hj] at hr hjoin
        obtain ⟨e, he, hw⟩ := List.any_eq_true.mp hjoin
        exact within (hr e he) (hsrc e he) hw

namespace Example

/-- Two inputs from the change, of 5 and 40, meet at point 1. -/
def meet (j : Join) : Joins Nat where
  n := 2
  join := fun _ => j
  inputs := fun p => if p = 1 then [⟨0, 5⟩, ⟨0, 40⟩] else []

/-- Where the first arrival counts, 5 is enough. Where point 1 waits for
both, 5 is refused and 40 passes. -/
example : joinCheck some (meet .first) (fun p => if p = 1 then 5 else 0) = true ∧
    joinCheck some (meet .last) (fun p => if p = 1 then 5 else 0) = false ∧
    joinCheck some (meet .last) (fun p => if p = 1 then 40 else 0) = true := by decide

/-- **Why a list of routes is not enough.** `earliestCheck` accepts 5 for the
two routes, but where they meet at a `sync:` path the output comes at 40. -/
theorem a_fast_route_is_not_enough :
    earliestCheck some 0 5 [[5], [40]] = true ∧
      ∃ at_, Arrives some (meet .last) 0 at_ ∧ ¬ at_ 1 ≤ 5 := by
  refine ⟨by decide, fun p => if p = 1 then 40 else 0, fun p hp => ?_, by decide⟩
  have hp' : p = 0 ∨ p = 1 := by simp only [meet] at hp; omega
  rcases hp' with rfl | rfl
  · simp
  · exact ⟨⟨0, 40⟩, by simp [meet], fun b hb => by simp at hb; subst hb; simp⟩

/-- **Every point of a `latest` chain is `last`.** Point 1 has no `sync:` and
runs on both inputs, so its last output is at 40: 5 is refused on a `latest`
chain and passes on an `earliest` one. -/
example : joinCheck some (meet (Join.of true false false)) (fun p => if p = 1 then 5 else 0) = false ∧
    joinCheck some (meet (Join.of false false false)) (fun p => if p = 1 then 5 else 0) = true := by decide

/-- A second point without inputs is refused, whatever it claims. -/
example (value : Nat → Nat) (j : Join) :
    joinCheck (fun _ : Nat => some 0) ⟨2, fun _ => j, fun _ => []⟩ value = false := by
  simp [joinCheck, List.range, List.range.loop]

/-- Two points that take the first arrival, each fed by the other: refused,
whatever they claim. -/
example (value : Nat → Nat) : joinCheck (fun _ : Nat => some 0)
    ⟨2, fun _ => .first, fun p => [⟨1 - p, 0⟩]⟩ value = false := by
  simp [joinCheck, List.range, List.range.loop]

end Example

end RlmProofs.Check
