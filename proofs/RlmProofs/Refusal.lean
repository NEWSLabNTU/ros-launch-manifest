import RlmProofs.Trace

/-!
# C3: sound refusals, the skeleton

Companion theorem C3 of the proof plan: a rule refuses a contract with an
error only when no trace satisfies it.

Two points the plan's wording leaves open, settled here:

* **One failing trace proves nothing.** "No trace satisfies the contract" is
  about all traces, so a counterexample trace cannot be the certificate. The
  certificate is what a proved checker accepts (`Rule.sound`), for example the
  two numbers of a violated inequality.
* **The empty run satisfies most requirements.** "Every message is taken
  within D" holds of a run with no message. So a refusal is about the runs
  that exercise the requirement. Read literally, C3 would let no such rule
  refuse anything (`Example.literal_reading_never_holds`).

A trace is still useful, for another question: whether the refused contract's
facts can hold at all. If they contradict each other, then every requirement
is refused, vacuously. `Witness` is a run where the facts hold and the
requirement is exercised, so the requirement is what fails.
-/

namespace RlmProofs.Refusal

/-- What a refusal is about: the facts and realised designs a run is assumed
to satisfy, the runs that exercise the requirement, and the requirement. -/
structure Claim where
  assumed : Trace → Prop
  exercised : Trace → Prop
  required : Trace → Prop

/-- No run that exercises the requirement can meet it while the facts hold. -/
def Claim.Infeasible (c : Claim) : Prop :=
  ∀ σ, c.assumed σ → c.exercised σ → ¬ c.required σ

/-- A run where the facts hold and the requirement is exercised, so the
infeasibility is not vacuous. -/
structure Claim.Witness (c : Claim) where
  run : Trace
  facts_hold : c.assumed run
  exercises : c.exercised run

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
    ¬ ∃ σ, (r.claim c).assumed σ ∧ (r.claim c).exercised σ ∧ (r.claim c).required σ := by
  rintro ⟨σ, ha, he, hr⟩
  exact r.sound c cert h σ ha he hr

/-- With a witness, some run does fail the requirement. -/
theorem Claim.Witness.fails {c : Claim} (w : c.Witness) (h : c.Infeasible) :
    ¬ c.required w.run :=
  h w.run w.facts_hold w.exercises

/-! ## One rule, end to end

A hop whose stated least delay is above the latency required of it. The keys
here are the example's own, not 4.3's. -/

namespace Example

/-- A subscription, the least delay stated for its hop, and the latency
required of it. -/
structure Hop where
  node : NodeName
  ep : EndpointName
  atLeast : Duration
  required : Duration

/-- `m` is published at `t₀` and taken by the hop's subscriber at `t₁`. -/
def Hop.Delivers (h : Hop) (σ : Trace) (m : MsgId) (t₀ t₁ : Time) : Prop :=
  σ.PublishTime m t₀ ∧ σ.Has (.take h.node h.ep m) t₁

def Hop.claim (h : Hop) : Claim where
  assumed σ := ∀ m t₀ t₁, h.Delivers σ m t₀ t₁ → t₀ + h.atLeast ≤ t₁
  exercised σ := ∃ m t₀ t₁, h.Delivers σ m t₀ t₁
  required σ := ∀ m t₀ t₁, h.Delivers σ m t₀ t₁ → t₁ ≤ t₀ + h.required

/-- The rule. The contract holds both numbers, so the certificate is empty. -/
def latencyBelowLeastDelay : Rule Hop Unit where
  claim := Hop.claim
  check h _ := decide (h.required < h.atLeast)
  sound h _ hc σ ha he hr := by
    have hlt : h.required < h.atLeast := by simpa using hc
    obtain ⟨m, t₀, t₁, hd⟩ := he
    have h₁ := ha m t₀ t₁ hd
    have h₂ := hr m t₀ t₁ hd
    exact Nat.not_lt.mpr (Nat.le_of_add_le_add_left (Nat.le_trans h₁ h₂)) hlt

/-- One message, published at 0 and taken after exactly the least delay. -/
def Hop.oneMessage (h : Hop) : Trace := fun e =>
  e = ⟨.pub "topic" 0 0, 0⟩ ∨ e = ⟨.take h.node h.ep 0, h.atLeast⟩

/-- The rule's facts can hold, whatever the numbers. -/
def Hop.witness (h : Hop) : h.claim.Witness where
  run := h.oneMessage
  facts_hold := by
    rintro m t₀ t₁ ⟨⟨T, s, hp⟩, ht⟩
    simp only [Trace.Published, Trace.Has, Hop.oneMessage, TimedEvent.mk.injEq, Event.pub.injEq,
      Event.take.injEq, reduceCtorEq, false_and, false_or, or_false] at hp ht
    rw [hp.2, ht.2]
    exact Nat.le_of_eq (Nat.zero_add _)
  exercises :=
    ⟨0, 0, h.atLeast, ⟨"topic", 0, Or.inl rfl⟩, Or.inr rfl⟩

/-- The rule refuses exactly the infeasible hops: it is not conservative. -/
theorem latencyBelowLeastDelay_exact (h : Hop) :
    latencyBelowLeastDelay.check h () = true ↔ h.claim.Infeasible := by
  refine ⟨latencyBelowLeastDelay.sound h (), fun hi => ?_⟩
  refine decide_eq_true (Nat.lt_of_not_le fun hle => hi _ h.witness.facts_hold h.witness.exercises ?_)
  rintro m t₀ t₁ ⟨⟨T, s, hp⟩, ht⟩
  simp only [Trace.Published, Trace.Has, Hop.witness, Hop.oneMessage, TimedEvent.mk.injEq,
    Event.pub.injEq, Event.take.injEq, reduceCtorEq, false_and, false_or, or_false] at hp ht
  rw [hp.2, ht.2, Nat.zero_add]
  exact hle

/-- Without `exercised`, no hop is ever infeasible: the run with no events
satisfies its facts and its requirement. -/
theorem literal_reading_never_holds (h : Hop) :
    ¬ ∀ σ, h.claim.assumed σ → ¬ h.claim.required σ := by
  intro hall
  exact hall (fun _ => False) (fun _ _ _ hd => hd.2.elim) (fun _ _ _ hd => hd.2.elim)

example : latencyBelowLeastDelay.check ⟨"n", "in", 5000000, 3000000⟩ () = true := by decide
example : latencyBelowLeastDelay.check ⟨"n", "in", 3000000, 3000000⟩ () = false := by decide

end Example

end RlmProofs.Refusal
