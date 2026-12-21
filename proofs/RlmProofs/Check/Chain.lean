import RlmProofs.Compose.Routes

/-!
# Checking the end-to-end bound of an event chain

Per-step bounds are premises: a node path's `max_latency`, a hop's
transport. A checker is given a claimed end-to-end bound and tests it.

* `seriesCheck`: the steps of one route add up to at most the claim.
* `latestCheck`: every listed route does, so the last output is within it.
* `earliestCheck`: more than `f` of the listed routes do, so the first output
  is within it although `f` of them may lose the change. The routes must not
  pass a point that waits for several inputs (a `sync:` path): there the
  slowest input counts, and `Joins.lean` has the check for it.
* `graphCheck`: the latest route without listing routes. The claim is a value
  per point of the graph, tested once per edge, so the work does not grow
  with the number of routes. The graph may have cycles; one whose steps take
  any time makes every value fail (`cycle_costs_nothing`).

A step whose bound is not stated makes a check fail. It is never read as zero.

The checks are about the routes they are given. That the listed routes are
all the routes of a contract, and that a run follows them (theorems 1 to 3),
is not proved here.
-/

namespace RlmProofs.Check

open RlmProofs.Compose

variable {ι : Type}

/-- The sum of the steps' bounds; `none` when one is not stated. -/
def total (stated : ι → Option Nat) : List ι → Option Nat
  | [] => some 0
  | i :: r => match stated i, total stated r with
    | some b, some s => some (b + s)
    | _, _ => none

/-- A change at `t` came out of the route at `t'`, each step within its
bound. A step with no stated bound may take any time. -/
def Follows (stated : ι → Option Nat) : List ι → Nat → Nat → Prop
  | [], t, t' => t' = t
  | i :: r, t, t' => ∃ u, (∀ b, stated i = some b → u ≤ t + b) ∧ Follows stated r u t'

/-- Theorem 1 over the stated bounds: a route is at most their sum. -/
theorem follows_le_total {stated : ι → Option Nat} {r : List ι} {s t t' : Nat}
    (hs : total stated r = some s) (h : Follows stated r t t') : t' ≤ t + s := by
  induction r generalizing s t with
  | nil =>
    have : t' = t := h
    omega
  | cons i r ih =>
    obtain ⟨u, hu, hr⟩ := h
    cases hb : stated i with
    | none => simp [total, hb] at hs
    | some b =>
      cases hq : total stated r with
      | none => simp [total, hb, hq] at hs
      | some q =>
        have hs' : b + q = s := by simpa [total, hb, hq] using hs
        have h₁ := hu b hb
        have h₂ := ih hq hr
        omega

/-- The steps of `r` are all stated and add up to at most `B`. -/
def seriesCheck (stated : ι → Option Nat) (B : Nat) (r : List ι) : Bool :=
  match total stated r with
  | some s => decide (s ≤ B)
  | none => false

theorem seriesCheck_iff {stated : ι → Option Nat} {B : Nat} {r : List ι} :
    seriesCheck stated B r = true ↔ ∃ s, total stated r = some s ∧ s ≤ B := by
  unfold seriesCheck
  cases total stated r <;> simp

theorem seriesCheck_sound {stated : ι → Option Nat} {B : Nat} {r : List ι}
    (hc : seriesCheck stated B r = true) {t t' : Nat} (h : Follows stated r t t') : t' ≤ t + B := by
  obtain ⟨s, hs, hle⟩ := seriesCheck_iff.mp hc
  exact Nat.le_trans (follows_le_total hs h) (Nat.add_le_add_left hle t)

/-- Every route is within `B`. -/
def latestCheck (stated : ι → Option Nat) (B : Nat) (routes : List (List ι)) : Bool :=
  routes.all (seriesCheck stated B)

/-- **Latest route:** whatever comes out of a listed route does so within the
bound, the last output included. -/
theorem latestCheck_sound {stated : ι → Option Nat} {B : Nat} {routes : List (List ι)}
    (hc : latestCheck stated B routes = true) {t t' : Nat} {r : List ι} (hr : r ∈ routes)
    (h : Follows stated r t t') : t' ≤ t + B :=
  seriesCheck_sound (List.all_eq_true.mp hc r hr) h

/-- More than `f` routes are within `B`. Only for chains with no `sync:` path;
see `Example.a_fast_route_is_not_enough` in `Joins.lean`. -/
def earliestCheck (stated : ι → Option Nat) (f B : Nat) (routes : List (List ι)) : Bool :=
  decide (f < routes.countP (seriesCheck stated B))

/-- **Earliest route:** each outcome is a route and the instant its output
came, `none` when it lost the change. If at most `f` lost it, some output
came within the bound. -/
theorem earliestCheck_sound {stated : ι → Option Nat} {f B t : Nat}
    {outcomes : List (List ι × Option Nat)}
    (hc : earliestCheck stated f B (outcomes.map Prod.fst) = true)
    (hlost : outcomes.countP (fun o => o.2.isNone) ≤ f)
    (hrun : ∀ o ∈ outcomes, ∀ t', o.2 = some t' → Follows stated o.1 t t') :
    ∃ o ∈ outcomes, ∃ t', o.2 = some t' ∧ t' ≤ t + B := by
  -- a route with an unstated step gets the bound its own output shows
  let asRoute : List ι × Option Nat → Route := fun o =>
    ⟨(total stated o.1).getD (o.2.getD 0), o.2⟩
  have ha : Admissible t f (outcomes.map asRoute) := by
    refine ⟨by rw [List.countP_map]; exact hlost, fun r hr t' ht' => ?_⟩
    obtain ⟨o, ho, rfl⟩ := List.mem_map.mp hr
    have ho' : o.2 = some t' := ht'
    show t' ≤ t + (total stated o.1).getD (o.2.getD 0)
    cases hs : total stated o.1 with
    | some s => exact follows_le_total hs (hrun o ho t' ho')
    | none => simp [ho']
  have hcount : f < (outcomes.map asRoute).countP (fun r => r.bound ≤ B) := by
    rw [List.countP_map]
    refine Nat.lt_of_lt_of_le (of_decide_eq_true hc) ?_
    rw [List.countP_map]
    refine List.countP_mono_left fun o _ ho => ?_
    obtain ⟨s, hs, hle⟩ := seriesCheck_iff.mp ho
    simpa [asRoute, hs] using hle
  obtain ⟨r, hr, t', ht', hle⟩ := output_within_of_count ha hcount
  obtain ⟨o, ho, rfl⟩ := List.mem_map.mp hr
  exact ⟨o, ho, t', ht', hle⟩

/-! ## The latest route, without listing routes -/

/-- One step of the chain's graph, between two of its points. -/
structure Edge (ι : Type) where
  src : Nat
  dst : Nat
  step : ι

/-- The steps of a route through the graph from `u` to `v`. -/
def IsRoute (edges : List (Edge ι)) : Nat → List ι → Nat → Prop
  | u, [], v => u = v
  | u, i :: r, v => ∃ e ∈ edges, e.src = u ∧ e.step = i ∧ IsRoute edges e.dst r v

/-- `value` is a claimed latest arrival at each point. Each edge is tested
once: arriving at its source by `value` and taking its step's bound is no
later than the claim at its destination. -/
def graphCheck (stated : ι → Option Nat) (edges : List (Edge ι)) (value : Nat → Nat) : Bool :=
  edges.all fun e => match stated e.step with
    | some b => decide (value e.src + b ≤ value e.dst)
    | none => false

/-- **Latest route, by graph:** a change at `t` at point `u` is out at `v`
within the difference of the two claims, whatever route it took. -/
theorem graphCheck_sound {stated : ι → Option Nat} {edges : List (Edge ι)} {value : Nat → Nat}
    (hc : graphCheck stated edges value = true) {u v : Nat} {r : List ι} (hr : IsRoute edges u r v)
    {t t' : Nat} (h : Follows stated r t t') : t' + value u ≤ t + value v := by
  induction r generalizing u t with
  | nil =>
    have h₁ : u = v := hr
    have h₂ : t' = t := h
    rw [h₁, h₂]
    exact Nat.le_refl _
  | cons i r ih =>
    obtain ⟨e, he, rfl, rfl, hrest⟩ := hr
    obtain ⟨w, hw, hf⟩ := h
    have hedge := List.all_eq_true.mp hc e he
    cases hb : stated e.step with
    | none => simp [hb] at hedge
    | some b =>
      have h₁ : value e.src + b ≤ value e.dst := by simpa [hb] using hedge
      have h₂ := hw b hb
      have h₃ := ih hrest hf
      omega

/-- Along a route that passes, every step is stated, and the bounds add up to
at most the difference of the two claims. -/
theorem graphCheck_total {stated : ι → Option Nat} {edges : List (Edge ι)} {value : Nat → Nat}
    (hc : graphCheck stated edges value = true) {u v : Nat} {r : List ι} (hr : IsRoute edges u r v) :
    ∃ s, total stated r = some s ∧ value u + s ≤ value v := by
  induction r generalizing u with
  | nil =>
    have h : u = v := hr
    exact ⟨0, rfl, by rw [h]; exact Nat.le_refl _⟩
  | cons i r ih =>
    obtain ⟨e, he, rfl, rfl, hrest⟩ := hr
    obtain ⟨s, hs, hle⟩ := ih hrest
    have hedge := List.all_eq_true.mp hc e he
    cases hb : stated e.step with
    | none => simp [hb] at hedge
    | some b =>
      have h₁ : value e.src + b ≤ value e.dst := by simpa [hb] using hedge
      exact ⟨b + s, by simp [total, hb, hs], by omega⟩

/-- **Cycles.** `graphCheck_sound` does not need an acyclic graph. A cyclic
one passes only if every cycle is made of steps with the bound 0. So a pass
still bounds every route, however often it goes round, and a cycle that takes
time has no value that passes. -/
theorem cycle_costs_nothing {stated : ι → Option Nat} {edges : List (Edge ι)} {value : Nat → Nat}
    (hc : graphCheck stated edges value = true) {u : Nat} {r : List ι} (hr : IsRoute edges u r u) :
    total stated r = some 0 := by
  obtain ⟨s, hs, hle⟩ := graphCheck_total hc hr
  rw [hs, show s = 0 by omega]

/-! ## Examples: two routes, 5 + 10 and 40, and a step with no bound -/

namespace Example

def bounds : Nat → Option Nat
  | 0 => some 5
  | 1 => some 10
  | 2 => some 40
  | _ => none

example : latestCheck bounds 40 [[0, 1], [2]] = true := by decide
example : latestCheck bounds 39 [[0, 1], [2]] = false := by decide
example : earliestCheck bounds 0 15 [[0, 1], [2]] = true := by decide
/-- When one of the two may lose the change, the fast route is not enough. -/
example : earliestCheck bounds 1 15 [[0, 1], [2]] = false := by decide
/-- An unstated step fails the check, whatever the claim. -/
example (B : Nat) : seriesCheck bounds B [0, 3] = false := rfl
example : graphCheck bounds [⟨0, 1, 0⟩, ⟨1, 2, 1⟩, ⟨0, 2, 2⟩] (fun p => [0, 5, 40].getD p 0) = true := by
  decide

/-- With an edge back from 2 to 0 that takes 1, no value passes. -/
example (value : Nat → Nat) :
    graphCheck (fun i : Nat => some i) [⟨0, 2, 0⟩, ⟨2, 0, 1⟩] value = false := by
  refine Bool.eq_false_iff.mpr fun h => ?_
  have := cycle_costs_nothing h (u := 0) (r := [0, 1])
    ⟨⟨0, 2, 0⟩, by simp, rfl, rfl, ⟨2, 0, 1⟩, by simp, rfl, rfl, rfl⟩
  simp [total] at this

end Example

end RlmProofs.Check
