import RlmProofs.Kinds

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

* **The claim is about proper runs.** 4.3's outage keys are judged over the
  run's mode history. A run with infinitely many mode changes before some
  instant has none, so it meets every `max_outage` (`OverRun`). That is
  harmless where a requirement is concluded, but here it would leave nothing
  to refuse (`Example.improper_runs_meet_every_outage`). `Proper` excludes such runs, which no realizer produces.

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

/-- A run as a realizer can produce it: one publish per message, and a mode
history up to every instant. -/
structure Proper (σ : Trace) : Prop where
  wellFormed : σ.WellFormed
  history : ∀ h, ∃ tl : Keys.ModeTimeline, tl.initial = baseMode ∧ tl.OfUpTo σ h

/-- A contract's claim: its facts and realised designs, and all of its
requirements. -/
def Claim.ofObligations (o : Obligations) : Claim := ⟨fun σ => Proper σ ∧ o.Assumed σ, o.Guaranteed⟩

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
with a `max_outage`. The contract is an `Obligations`, so its requirements,
its creation fact and "the node spins" have 4.3's meanings. Two premises are
the example's own: the publisher's period, and the least delay, for which
4.3 has no key. -/

namespace Example

/-- A topic published every `period`, its subscription, the least delay
stated for the hop, and what is required of it. -/
structure Hop where
  topic : TopicName
  period : Duration
  node : NodeName
  ep : EndpointName
  atLeast : Duration
  maxLatency : Duration
  maxOutage : Duration

/-- The contract: one subscription, created before the node's first spin and
expected in every mode. -/
def Hop.contract (h : Hop) : Obligations where
  facts := [.endpointCount h.node h.ep 1 .init]
  designs := [.nodeSpins h.node]
  requirements := [.maxLatency h.node h.ep h.maxLatency,
    .maxOutage h.node h.ep h.maxLatency h.maxOutage (fun _ => true) none]

/-- A message is published at every multiple of the period. -/
def Hop.Periodic (h : Hop) (σ : Trace) : Prop :=
  ∀ k : Nat, ∃ m s, σ.Published h.topic m s (k * h.period)

/-- No message is taken sooner than the least delay after a publish. -/
def Hop.LeastDelay (h : Hop) (σ : Trace) : Prop :=
  ∀ i m T s t₀ t₁, σ.Published T m s t₀ → σ.Has (.take h.node h.ep i m) t₁ → t₀ + h.atLeast ≤ t₁

def Hop.claim (h : Hop) : Claim where
  assumed σ := (Claim.ofObligations h.contract).assumed σ ∧ h.Periodic σ ∧ h.LeastDelay σ
  required := h.contract.Guaranteed

/-- The same contract with `max_latency` as its only requirement. -/
def Hop.latencyOnly (h : Hop) : Claim where
  assumed := h.claim.assumed
  required := (Requirement.maxLatency h.node h.ep h.maxLatency).Holds

/-- Every take is later than `max_latency`, so none is on time. -/
theorem Hop.never_on_time {h : Hop} {σ : Trace} (hlt : h.maxLatency < h.atLeast)
    (hd : h.LeastDelay σ) (i : Nat) (t : Time) :
    ¬ Keys.OnTimeTakeAt σ h.node h.ep i h.maxLatency t := by
  rintro ⟨m, ht, T, s, t₀, hp, _, hle⟩
  have h₁ : t₀ + h.atLeast ≤ t := hd i m T s t₀ t hp ht
  have h₂ : t ≤ t₀ + h.maxLatency := Nat.sub_le_iff_le_add'.mp hle
  exact Nat.not_lt.mpr (Nat.le_of_add_le_add_left (Nat.le_trans h₁ h₂)) hlt

/-- Where every mode expects the topic, all the time accrues. -/
theorem accrued_everywhere (cur : ModeName) (changes : List (Time × ModeName)) (x y : Nat) :
    Keys.accruedFrom (fun _ => true) cur changes x y = y - x := by
  induction changes generalizing cur x with
  | nil => simp [Keys.accruedFrom]
  | cons c rest ih =>
    obtain ⟨t, M⟩ := c
    simp only [Keys.accruedFrom, ite_true, ih]
    show min y t - x + (y - max x t) = y - x
    omega

/-- The rule. The contract holds both numbers, so the certificate is empty.
The first gap never ends, so it outgrows any `max_outage`. -/
def latencyBelowLeastDelay : Rule Hop Unit where
  claim := Hop.claim
  check h _ := decide (h.maxLatency < h.atLeast)
  sound h _ hc σ ha hr := by
    have hlt : h.maxLatency < h.atLeast := by simpa using hc
    obtain ⟨⟨hproper, hfacts, hdesigns⟩, _, hdelay⟩ := ha
    have never := Hop.never_on_time hlt hdelay 0
    obtain ⟨s, hs⟩ : ∃ s, σ.Has (.spin h.node) s := hdesigns (.nodeSpins h.node) (by simp [Hop.contract])
    have hcount : Keys.EndpointCount σ h.node h.ep 1 .init :=
      hfacts (.endpointCount h.node h.ep 1 .init) (by simp [Hop.contract])
    obtain ⟨c, hcr, _⟩ := (hcount s hs 0).2 Nat.zero_lt_one
    have hout : (Requirement.maxOutage h.node h.ep h.maxLatency h.maxOutage (fun _ => true) none).Holds σ :=
      hr _ (by simp [Hop.contract])
    obtain ⟨tl, hinit, hof⟩ := hproper.history (c + (h.maxOutage + 1))
    have hgap := (hout (c + (h.maxOutage + 1)) tl hinit hof).1 0 c (c + (h.maxOutage + 1)) hcr
      (Nat.le_add_right _ _) ⟨Nat.le_refl _, Or.inl rfl⟩ (fun t _ _ => never t)
    simp only [Keys.ModeTimeline.accrued, accrued_everywhere, Option.getD_none,
      Nat.add_sub_cancel_left] at hgap
    exact Nat.not_succ_le_self _ hgap

/-- The subscription is created and the node spins at 0, message `k` is
published at `k * period`, and none is ever taken. -/
def Hop.losesEverything (h : Hop) : Trace := fun e =>
  e = ⟨.create h.node h.ep 0, 0⟩ ∨ e = ⟨.spin h.node, 0⟩ ∨
  ∃ k, e = ⟨.pub "publisher" "out" h.topic k (k * h.period), k * h.period⟩

theorem Hop.losesEverything_takes_nothing (h : Hop) (i : Nat) (m : MsgId) (t : Time) :
    ¬ h.losesEverything.Has (.take h.node h.ep i m) t := by
  rintro (hc | hs | ⟨k, hk⟩)
  · simp at hc
  · simp at hs
  · simp at hk

theorem Hop.losesEverything_publishes {h : Hop} {T : TopicName} {m : MsgId} {s t : Time}
    (hp : h.losesEverything.Published T m s t) :
    T = h.topic ∧ s = m * h.period ∧ t = m * h.period := by
  obtain ⟨N, E, hc | hs | ⟨k, hk⟩⟩ := hp
  · simp at hc
  · simp at hs
  · simp only [TimedEvent.mk.injEq, Event.pub.injEq] at hk
    obtain ⟨⟨_, _, rfl, rfl, rfl⟩, rfl⟩ := hk
    exact ⟨rfl, rfl, rfl⟩

theorem Hop.losesEverything_proper (h : Hop) : Proper h.losesEverything where
  wellFormed := by
    intro T₁ T₂ m s₁ s₂ t₁ t₂ h₁ h₂
    obtain ⟨rfl, rfl, rfl⟩ := Hop.losesEverything_publishes h₁
    obtain ⟨rfl, rfl, rfl⟩ := Hop.losesEverything_publishes h₂
    exact ⟨rfl, rfl, rfl⟩
  history till := by
    refine ⟨⟨baseMode, []⟩, rfl, fun M t _ => ?_, by simp, List.Pairwise.nil⟩
    simp only [List.not_mem_nil, iff_false]
    rintro (hc | hs | ⟨k, hk⟩)
    · simp at hc
    · simp at hs
    · simp at hk

theorem Hop.losesEverything_admissible (h : Hop) : h.claim.assumed h.losesEverything := by
  refine ⟨⟨h.losesEverything_proper, ?_, ?_⟩,
    fun k => ⟨k, k * h.period, "publisher", "out", Or.inr (Or.inr ⟨k, rfl⟩)⟩,
    fun i m _ _ _ t₁ _ ht => (h.losesEverything_takes_nothing i m t₁ ht).elim⟩
  · intro f hf
    obtain rfl : f = .endpointCount h.node h.ep 1 .init := by simpa [Hop.contract] using hf
    refine fun s _ i => ⟨?_, fun hi => ⟨0, Or.inl ?_, Nat.zero_le s⟩⟩
    · rintro ⟨c, hc | hs | ⟨k, hk⟩, _⟩
      · simp at hc
        omega
      · simp at hs
      · simp at hk
    · rw [Nat.lt_one_iff.mp hi]
  · intro d hd
    obtain rfl : d = .nodeSpins h.node := by simpa [Hop.contract] using hd
    exact ⟨0, Or.inr (Or.inl rfl)⟩

/-- The rule's facts and designs can hold together, whatever the numbers. -/
def Hop.witness (h : Hop) : h.claim.Witness := ⟨h.losesEverything, h.losesEverything_admissible⟩

/-- Why the claim is about the whole contract: `max_latency` alone never
makes a hop infeasible, whatever the least delay and although the publisher
keeps its period, because the run that loses every message meets it. -/
theorem latency_alone_is_met_by_losing_everything (h : Hop) : ¬ h.latencyOnly.Infeasible :=
  fun hi => hi _ h.losesEverything_admissible fun i m t ht =>
    (h.losesEverything_takes_nothing i m t ht).elim

/-- `losesEverything`, with infinitely many mode changes at instant 0. -/
def Hop.zeno (h : Hop) : Trace := fun e =>
  h.losesEverything e ∨ ∃ n, e = ⟨.mode (String.ofList (List.replicate n 'a')), 0⟩

theorem Hop.zeno_has_no_history (h : Hop) (till : Time) (tl : Keys.ModeTimeline) :
    ¬ tl.OfUpTo h.zeno till := by
  intro hof
  have bounded : ∀ l : List (Time × ModeName), ∃ b, ∀ p ∈ l, p.2.length ≤ b := by
    intro l
    induction l with
    | nil => exact ⟨0, by simp⟩
    | cons a l ih =>
      obtain ⟨b, hb⟩ := ih
      refine ⟨max a.2.length b, fun p hp => ?_⟩
      rcases List.mem_cons.mp hp with rfl | hp
      · exact Nat.le_max_left _ _
      · exact Nat.le_trans (hb p hp) (Nat.le_max_right _ _)
  obtain ⟨b, hb⟩ := bounded tl.changes
  have hmem := (hof.1 (String.ofList (List.replicate (b + 1) 'a')) 0 (Nat.zero_le _)).1
    (Or.inr ⟨b + 1, rfl⟩)
  have := hb _ hmem
  simp at this
  omega

/-- Why the claim is about proper runs: without `Proper`, no hop is ever
infeasible. The run with no mode history meets the whole contract, because
`max_outage` is then judged over nothing. -/
theorem improper_runs_meet_every_outage (h : Hop) :
    ¬ ∀ σ, h.contract.Assumed σ → h.Periodic σ → h.LeastDelay σ → ¬ h.contract.Guaranteed σ := by
  intro hall
  obtain ⟨⟨_, hf, hd⟩, _, _⟩ := h.losesEverything_admissible
  have takes_nothing : ∀ i m t, ¬ h.zeno.Has (.take h.node h.ep i m) t := by
    rintro i m t (ht | ⟨n, hn⟩)
    · exact h.losesEverything_takes_nothing i m t ht
    · simp at hn
  refine hall h.zeno ⟨?_, ?_⟩ (fun k => ⟨k, k * h.period, "publisher", "out",
    Or.inl (Or.inr (Or.inr ⟨k, rfl⟩))⟩) (fun i m _ _ _ t₁ _ ht => (takes_nothing i m t₁ ht).elim) ?_
  · intro f hmem
    have hold := hf f hmem
    obtain rfl : f = .endpointCount h.node h.ep 1 .init := by simpa [Hop.contract] using hmem
    intro s _ i
    have hc := hold 0 (Or.inr (Or.inl rfl)) i
    constructor
    · rintro ⟨c, (hcr | ⟨n, hn⟩), _⟩
      · rcases hcr with hcr | hcr | ⟨k, hk⟩
        · simp at hcr
          omega
        · simp at hcr
        · simp at hk
      · simp at hn
    · intro hi
      obtain ⟨c, hcr, hc0⟩ := hc.2 hi
      exact ⟨c, Or.inl hcr, Nat.le_trans hc0 (Nat.zero_le s)⟩
  · intro d hmem
    obtain rfl : d = .nodeSpins h.node := by simpa [Hop.contract] using hmem
    exact ⟨0, Or.inl (Or.inr (Or.inl rfl))⟩
  · intro r hmem
    simp only [Hop.contract, List.mem_cons, List.not_mem_nil, or_false] at hmem
    rcases hmem with rfl | rfl
    · exact fun i m t ht => (takes_nothing i m t ht).elim
    · exact fun till tl _ hof => (h.zeno_has_no_history till tl hof).elim

example : latencyBelowLeastDelay.check ⟨"t", 100, "n", "in", 5000000, 3000000, 7⟩ () = true := by
  decide
example : latencyBelowLeastDelay.check ⟨"t", 100, "n", "in", 3000000, 3000000, 7⟩ () = false := by
  decide

end Example

end RlmProofs.Refusal
