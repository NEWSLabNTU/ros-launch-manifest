import RlmProofs.Kinds
import RlmProofs.Keys.Latency

/-!
# C3: sound refusals, the skeleton

Companion theorem C3 of the proof plan: a rule refuses a contract with an
error only when no trace satisfies it. Here that is stated over the same
premises as the main theorem: no run on which the facts hold and the designs
are realised (`Obligations.Assumed`) meets the contract's requirements
(`Obligations.Guaranteed`).

* **One failing trace proves nothing.** The claim is about all runs, so a
  counterexample trace cannot be the certificate. The certificate is what a
  proved checker accepts (`Rule.sound`), for example the two numbers of a
  violated inequality.
* **The claim is about the whole contract, not one requirement.** Several
  requirements speak only of the messages that are taken, so a run that loses
  every message meets them, however regularly the publisher publishes
  (`Example.latency_alone_is_met_by_losing_everything`). Another requirement,
  such as `max_outage`, is what excludes that run. A rule that needs one has
  to look for it in the contract; without it, the refusal is not sound and
  the rule must be a warning.

A trace answers another question: whether the facts and designs can hold
together at all. If they contradict each other, any requirement is refused,
vacuously. `Witness` is a run on which they hold.
-/

namespace RlmProofs.Refusal

/-- What a refusal is about: what a run is assumed to satisfy, and what the
contract requires of it. -/
structure Claim where
  assumed : Trace → Prop
  required : Trace → Prop

/-- A contract's claim: its facts and realised designs, and all of its
requirements. -/
def Claim.ofObligations (o : Obligations) : Claim := ⟨o.Assumed, o.Guaranteed⟩

/-- No admissible run meets the contract. -/
def Claim.Infeasible (c : Claim) : Prop := ∀ σ, c.assumed σ → ¬ c.required σ

/-- An admissible run, so the infeasibility is not vacuous. -/
structure Claim.Witness (c : Claim) where
  run : Trace
  admissible : c.assumed run

/-- An error-level rule. `check` runs on a contract and the certificate the
untrusted analysis gave; `sound` is what makes it an error, not a warning. A
rule that is only conservative cannot give `sound`, so it cannot be one. -/
structure Rule (Contract Cert : Type) where
  claim : Contract → Claim
  check : Contract → Cert → Bool
  sound : ∀ c cert, check c cert = true → (claim c).Infeasible

/-- **C3**: a refusal the checker accepted refuses no feasible contract. -/
theorem Rule.refuses_only_infeasible {Contract Cert : Type} (r : Rule Contract Cert) {c : Contract}
    {cert : Cert} (h : r.check c cert = true) :
    ¬ ∃ σ, (r.claim c).assumed σ ∧ (r.claim c).required σ := by
  rintro ⟨σ, ha, hr⟩
  exact r.sound c cert h σ ha hr

/-- With a witness, an admissible run does fail the contract. -/
theorem Claim.Witness.fails {c : Claim} (w : c.Witness) (h : c.Infeasible) :
    ¬ c.required w.run :=
  h w.run w.admissible

/-! ## One rule, end to end

A hop whose stated least delay is above its `max_latency`, on a subscription
that must also receive something. `max_latency` is 4.3's (`Keys.MaxLatency`).
The least delay, the period and "receives something" are the example's own:
4.3 has no least-delay key, and "receives something" stands in for a finite
`max_outage`. -/

namespace Example

/-- A topic published every `period`, its subscription, the least delay
stated for the hop, and the latency required of it. -/
structure Hop where
  topic : TopicName
  period : Duration
  node : NodeName
  ep : EndpointName
  atLeast : Duration
  maxLatency : Duration

/-- Design: a message is published at every multiple of the period. -/
def Hop.Periodic (h : Hop) (σ : Trace) : Prop :=
  ∀ k : Nat, ∃ m s, σ.Published h.topic m s (k * h.period)

/-- Fact: no message is taken sooner than the least delay after a publish. -/
def Hop.LeastDelay (h : Hop) (σ : Trace) : Prop :=
  ∀ m T s t₀ t₁, σ.Published T m s t₀ → σ.Has (.take h.node h.ep m) t₁ → t₀ + h.atLeast ≤ t₁

/-- Requirement: the subscription takes at least one message. -/
def Hop.Receives (h : Hop) (σ : Trace) : Prop := ∃ m t, σ.Has (.take h.node h.ep m) t

def Hop.claim (h : Hop) : Claim where
  assumed σ := h.Periodic σ ∧ h.LeastDelay σ
  required σ := Keys.MaxLatency σ h.node h.ep h.maxLatency ∧ h.Receives σ

/-- The same contract with `max_latency` as its only requirement. -/
def Hop.latencyOnly (h : Hop) : Claim where
  assumed := h.claim.assumed
  required σ := Keys.MaxLatency σ h.node h.ep h.maxLatency

/-- The rule. The contract holds both numbers, so the certificate is empty. -/
def latencyBelowLeastDelay : Rule Hop Unit where
  claim := Hop.claim
  check h _ := decide (h.maxLatency < h.atLeast)
  sound h _ hc σ ha hr := by
    have hlt : h.maxLatency < h.atLeast := by simpa using hc
    obtain ⟨m, t₁, ht⟩ := hr.2
    obtain ⟨T, s, t₀, hp, _, hle⟩ := hr.1 m t₁ ht
    have h₁ : t₀ + h.atLeast ≤ t₁ := ha.2 m T s t₀ t₁ hp ht
    have h₂ : t₁ ≤ t₀ + h.maxLatency := Nat.sub_le_iff_le_add'.mp hle
    exact Nat.not_lt.mpr (Nat.le_of_add_le_add_left (Nat.le_trans h₁ h₂)) hlt

/-- Message `k` is published at `k * period`, and none is ever taken. -/
def Hop.losesEverything (h : Hop) : Trace := fun e =>
  ∃ k, e = ⟨.pub "publisher" "out" h.topic k (k * h.period), k * h.period⟩

theorem Hop.losesEverything_takes_nothing (h : Hop) (m : MsgId) (t : Time) :
    ¬ h.losesEverything.Has (.take h.node h.ep m) t := by
  rintro ⟨k, hk⟩
  simp at hk

theorem Hop.losesEverything_admissible (h : Hop) : h.claim.assumed h.losesEverything :=
  ⟨fun k => ⟨k, k * h.period, "publisher", "out", k, rfl⟩,
   fun m _ _ _ t₁ _ ht => (h.losesEverything_takes_nothing m t₁ ht).elim⟩

/-- The rule's facts and designs can hold together, whatever the numbers. -/
def Hop.witness (h : Hop) : h.claim.Witness := ⟨h.losesEverything, h.losesEverything_admissible⟩

/-- Why the claim is about the whole contract: `max_latency` alone never
makes a hop infeasible, whatever the least delay and although the publisher
keeps its period, because the run that loses every message meets it. -/
theorem latency_alone_is_met_by_losing_everything (h : Hop) : ¬ h.latencyOnly.Infeasible :=
  fun hi => hi _ h.losesEverything_admissible fun m t ht =>
    (h.losesEverything_takes_nothing m t ht).elim

example : latencyBelowLeastDelay.check ⟨"t", 100, "n", "in", 5000000, 3000000⟩ () = true := by decide
example : latencyBelowLeastDelay.check ⟨"t", 100, "n", "in", 3000000, 3000000⟩ () = false := by decide

end Example

end RlmProofs.Refusal
