import RlmProofs.Analysis.Premise
import RlmProofs.Kinds

/-!
# The facts a contract states, as an environment

An analysis asks for a fact by its key, not knowing the value, so a key here
is a `Fact` without its numbers. The value of a stated key is the `Fact`
itself, which keeps the number with its meaning.

What makes the environment honest to read: a value it gives is one of the
contract's facts (`env_stated`), so it holds on every admissible run
(`env_holds`); and a key is absent exactly when no fact of the contract has
it (`env_absent_iff`).
-/

namespace RlmProofs

/-- Which fact, without its value. One constructor per `Fact` constructor. -/
inductive FactKey where
  | sourceLatency (node : NodeName) (ep : EndpointName)
  | endpointCount (node : NodeName) (ep : EndpointName)
  deriving Repr, DecidableEq

def Fact.key : Fact → FactKey
  | .sourceLatency N E _ => .sourceLatency N E
  | .endpointCount N E _ _ => .endpointCount N E

namespace Obligations

open Analysis

/-- The contract's facts, by key. -/
def env (o : Obligations) : Env FactKey Fact := fun k => o.facts.find? fun f => f.key == k

theorem env_stated {o : Obligations} {k : FactKey} {f : Fact} (h : o.env k = some f) :
    f ∈ o.facts ∧ f.key = k :=
  ⟨List.mem_of_find?_eq_some h, by simpa using List.find?_some h⟩

theorem env_holds {o : Obligations} {σ : Trace} (ha : o.Assumed σ) {k : FactKey} {f : Fact}
    (h : o.env k = some f) : f.Holds σ :=
  ha.1 f (env_stated h).1

theorem env_absent_iff {o : Obligations} {k : FactKey} :
    o.env.Absent k ↔ ∀ f ∈ o.facts, f.key ≠ k := by
  simp [Env.Absent, env]

/-- The stated source latencies, as numbers an analysis can add up. -/
def sourceLatencies (o : Obligations) : Env (NodeName × EndpointName) Duration := fun p =>
  match o.env (.sourceLatency p.1 p.2) with
  | some (.sourceLatency _ _ b) => some b
  | _ => none

/-- A number read from the contract means what 4.3 says of its key. -/
theorem sourceLatencies_mean {o : Obligations} {σ : Trace} (ha : o.Assumed σ) {N : NodeName}
    {E : EndpointName} {b : Duration} (h : o.sourceLatencies (N, E) = some b) :
    Keys.SourceLatency σ N E b := by
  unfold sourceLatencies at h
  split at h
  · next N' E' b' hf =>
    obtain ⟨hm, hk⟩ := env_stated hf
    simp only [Fact.key, FactKey.sourceLatency.injEq] at hk
    obtain ⟨rfl, rfl⟩ := hk
    cases h
    exact ha.1 _ hm
  · cases h

/-- It is missing exactly when the contract does not state it. -/
theorem sourceLatencies_absent_iff {o : Obligations} {N : NodeName} {E : EndpointName} :
    o.sourceLatencies.Absent (N, E) ↔ ∀ b, Fact.sourceLatency N E b ∉ o.facts := by
  constructor
  · intro h b hm
    unfold Env.Absent sourceLatencies at h
    cases hf : o.env (.sourceLatency N E) with
    | none => exact env_absent_iff.1 hf _ hm rfl
    | some f =>
      obtain ⟨_, hk⟩ := env_stated hf
      cases f with
      | sourceLatency N' E' b' => simp [hf] at h
      | endpointCount N' E' c cr => simp [Fact.key] at hk
  · intro h
    cases hs : o.sourceLatencies (N, E) with
    | none => exact hs
    | some b =>
      unfold sourceLatencies at hs
      split at hs
      · next N' E' b' hf =>
        obtain ⟨hm, hk⟩ := env_stated hf
        simp only [Fact.key, FactKey.sourceLatency.injEq] at hk
        obtain ⟨rfl, rfl⟩ := hk
        exact (h _ hm).elim
      · cases hs

end Obligations

end RlmProofs
