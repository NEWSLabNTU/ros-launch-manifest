import RlmProofs.Keys.Outage

/-!
# Endpoints: `count` and `created`

A Fact (4.3): the node's code creates the endpoint `count` times. Instance
`i` counts from 0 in creation order, and the node's first spin is the event
`spin(N, t)` (#57).

* `created: init`: the instances created by the first spin are exactly
  `0 … count − 1`.
* `created: deferred`: every instance ever created has an index below
  `count`, so at most `count` in all, whenever created.

This is also the premise every subscriber key needs: without it, a run that
never creates the subscription meets `max_outage` and `lossless` vacuously.
-/

namespace RlmProofs.Keys

open Trace

/-- When an endpoint's instances are created (4.3 `created`). -/
inductive Created where
  | init
  | deferred
  deriving Repr, DecidableEq

/-- `count` / `created` for endpoint `E` of node `N`, a Fact. For `init`,
it holds of a run whose first spin is at `s`. -/
def EndpointCount (σ : Trace) (N : NodeName) (E : EndpointName) (count : Nat) : Created → Prop
  | .init => ∀ s, σ.Has (.spin N) s → ∀ i, (∃ c, σ.Has (.create N E i) c ∧ c ≤ s) ↔ i < count
  | .deferred => ∀ i c, σ.Has (.create N E i) c → i < count

/-- The first-spin instants of `N`. -/
def spinTimes (ft : FTrace) (N : NodeName) : List Time :=
  ft.events.filterMap fun te =>
    match te.ev with
    | .spin N' => if N' == N then some te.t else none
    | _ => none

theorem mem_spinTimes (ft : FTrace) (N : NodeName) (s : Time) :
    s ∈ spinTimes ft N ↔ ft.toTrace.Has (.spin N) s := by
  simp only [spinTimes, List.mem_filterMap, Trace.Has, FTrace.toTrace]
  constructor
  · rintro ⟨⟨ev, t'⟩, hmem, h⟩
    cases ev <;> simp at h
    obtain ⟨rfl, rfl⟩ := h
    exact hmem
  · intro hmem
    exact ⟨⟨.spin N, s⟩, hmem, by simp⟩

def endpointCountB (ft : FTrace) (N : NodeName) (E : EndpointName) (count : Nat) : Created → Bool
  | .init =>
      let cs := creations ft N E
      (spinTimes ft N).all fun s =>
        (List.range count).all (fun i => cs.any fun (j, c) => j == i && decide (c ≤ s)) &&
        cs.all (fun (j, c) => !decide (c ≤ s) || decide (j < count))
  | .deferred => (creations ft N E).all fun (j, _) => decide (j < count)

theorem endpointCountB_iff (ft : FTrace) (N : NodeName) (E : EndpointName) (count : Nat)
    (cr : Created) :
    endpointCountB ft N E count cr = true ↔ EndpointCount ft.toTrace N E count cr := by
  cases cr
  · simp only [endpointCountB, EndpointCount, List.all_eq_true, Bool.and_eq_true, List.any_eq_true,
      Bool.or_eq_true, Bool.not_eq_true', decide_eq_true_eq, decide_eq_false_iff_not,
      List.mem_range, Prod.exists, Prod.forall, beq_iff_eq]
    constructor
    · intro H s hs i
      obtain ⟨h1, h2⟩ := H s ((mem_spinTimes ..).mpr hs)
      constructor
      · rintro ⟨c, hc, hcs⟩
        rcases h2 i c ((mem_creations ..).mpr hc) with h | h
        · exact absurd hcs h
        · exact h
      · intro hi
        obtain ⟨j, c, hmem, rfl, hcs⟩ := h1 i hi
        exact ⟨c, (mem_creations ..).mp hmem, hcs⟩
    · intro H s hs
      have H := H s ((mem_spinTimes ..).mp hs)
      refine ⟨fun i hi => ?_, fun j c hmem => ?_⟩
      · obtain ⟨c, hc, hcs⟩ := (H i).mpr hi
        exact ⟨i, c, (mem_creations ..).mpr hc, rfl, hcs⟩
      · by_cases hcs : c ≤ s
        · exact Or.inr ((H j).mp ⟨c, (mem_creations ..).mp hmem, hcs⟩)
        · exact Or.inl hcs
  · simp only [endpointCountB, EndpointCount, List.all_eq_true, decide_eq_true_eq, Prod.forall]
    constructor
    · intro H i c hc
      exact H i c ((mem_creations ..).mpr hc)
    · intro H j c hmem
      exact H j c ((mem_creations ..).mp hmem)

end RlmProofs.Keys
