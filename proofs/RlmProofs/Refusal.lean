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
  proved checker accepts (`Rule.sound`), for example the numbers of a
  violated inequality.
* **The premises are fact and design keys, nothing else.** A rule gives an
  `Obligations`, not a predicate, so it cannot assume what no contract states.
* **A refusal is never vacuous.** Facts that contradict each other would make
  any requirement infeasible. So a rule names the part of the contract it
  reads (`Rule.part`) and shows a run on which that part's facts and designs
  hold (`Rule.satisfiable`). `Infeasible.of_includes` carries the refusal to
  every contract that includes the part.
* **The claim is about all the requirements of that part.** Several speak
  only of the messages that are taken, so a run that loses every message
  meets them (`Example.latency_alone_is_met_by_losing_everything`). Another
  requirement, such as `max_outage`, is what excludes that run, and a rule
  that needs one has to name it.
* **The runs are well-formed**, as `Assumed` asks. A run with infinitely many
  mode entries at one instant has no mode history, so it meets every
  `max_outage` and would leave nothing to refuse
  (`Example.ill_formed_runs_meet_every_outage`).
-/

namespace RlmProofs

namespace Obligations

/-- No admissible run meets the contract. -/
def Infeasible (o : Obligations) : Prop := ∀ σ, o.Assumed σ → ¬ o.Guaranteed σ

/-- `o` states everything `part` does, and allows no level `part` does not. -/
def Includes (o part : Obligations) : Prop :=
  (∀ M ∈ o.modes, M ∈ part.modes) ∧ (∀ f ∈ part.facts, f ∈ o.facts) ∧
    (∀ d ∈ part.designs, d ∈ o.designs) ∧ (∀ r ∈ part.requirements, r ∈ o.requirements)

instance (o part : Obligations) : Decidable (o.Includes part) := by
  unfold Includes; exact inferInstance

/-- A contract is infeasible when a part of it is: stating more facts,
designs or requirements never makes room for a run. -/
theorem Infeasible.of_includes {o part : Obligations} (h : part.Infeasible)
    (hi : o.Includes part) : o.Infeasible := by
  obtain ⟨hm, hf, hd, hr⟩ := hi
  intro σ ⟨hwf, hmodes, hfacts, hdesigns⟩ hg
  exact h σ ⟨hwf, fun M t hM => hm M (hmodes M t hM), fun f hfp => hfacts f (hf f hfp),
    fun d hdp => hdesigns d (hd d hdp)⟩ fun r hrp => hg r (hr r hrp)

end Obligations

namespace Refusal

/-- An error-level rule. `In` is what it reads of a contract, and `check`
runs on that and on the certificate the untrusted analysis gave. `sound` is
what makes it an error, not a warning: a rule that is only conservative
cannot give it. -/
structure Rule (In Cert : Type) where
  /-- The part of the contract the rule judges. It carries all the contract's
  levels: a run may enter only the levels the part names, so with fewer of
  them the part would say nothing about the contract's other runs, and
  `Includes` is false. -/
  part : In → Obligations
  check : In → Cert → Bool
  sound : ∀ i cert, check i cert = true → (part i).Infeasible
  /-- The part's facts and designs hold together on some run, so it is the
  requirements that cannot be met. -/
  satisfiable : ∀ i cert, check i cert = true → ∃ σ, (part i).Assumed σ

/-- **C3**: a refusal the checker accepted refuses no feasible contract. -/
theorem Rule.refuses_only_infeasible {In Cert : Type} (r : Rule In Cert) {i : In} {cert : Cert}
    (h : r.check i cert = true) {o : Obligations} (hi : o.Includes (r.part i)) :
    ¬ ∃ σ, o.Assumed σ ∧ o.Guaranteed σ :=
  fun ⟨σ, ha, hg⟩ => (r.sound i cert h).of_includes hi σ ha hg

/-- What a refusal means for the reader: some run respects every fact and
design the rule read, and fails its requirements. -/
theorem Rule.some_run_fails {In Cert : Type} (r : Rule In Cert) {i : In} {cert : Cert}
    (h : r.check i cert = true) : ∃ σ, (r.part i).Assumed σ ∧ ¬ (r.part i).Guaranteed σ :=
  have ⟨σ, ha⟩ := r.satisfiable i cert h
  ⟨σ, ha, r.sound i cert h σ ha⟩

/-! ## The second kind: a design misfit (C3, section 3.1)

A design misfit is shown by one run, not by a checker over all runs: a run on
which the facts hold and the designs are realised, each design taken to
whichever stated limit the run reaches, and a requirement is missed. A
link designed for 20 ms beside a 10 ms requirement is one: the run where a
sample takes the link's full bound loses it.

* **One run is the certificate.** Unlike an infeasible refusal, the claim is
  existential, so the run itself proves it (`MisfitRule.run`).
* **It cannot be vacuous.** The run is admissible (`MisfitRule.admissible`),
  so the rule needs no separate satisfiability proof.
* **It is carried to a contract only with its run.** `Includes` is not
  enough: a fact the contract adds may exclude the run, and with it the
  misfit. A misfit of the part is one of the contract when the run respects
  the contract's own facts, designs and levels too (`Misfit.of_includes`).
* **An infeasible part whose facts and designs can hold is a misfit**
  (`Infeasible.misfit`): every admissible run then misses. The converse is
  false, which is why the two kinds are kept apart. -/

end Refusal

namespace Obligations

/-- Some admissible run misses a requirement. -/
def Misfit (o : Obligations) : Prop := ∃ σ, o.Assumed σ ∧ ¬ o.Guaranteed σ

/-- A run that misses a requirement of `part`, and is admissible for the
contract `o` that includes it, makes `o` a misfit. -/
theorem Misfit.of_includes {o part : Obligations} {σ : Trace} (hi : o.Includes part)
    (ho : o.Assumed σ) (hmiss : ¬ part.Guaranteed σ) : o.Misfit :=
  ⟨σ, ho, fun hg => hmiss fun r hr => hg r (hi.2.2.2 r hr)⟩

/-- An infeasible contract whose facts and designs hold together on some run
is a misfit. -/
theorem Infeasible.misfit {o : Obligations} (h : o.Infeasible) (hs : ∃ σ, o.Assumed σ) :
    o.Misfit :=
  have ⟨σ, ha⟩ := hs
  ⟨σ, ha, h σ ha⟩

end Obligations

namespace Refusal

/-- An error-level rule of the second kind. Its certificate names one run,
and the rule proves that run admissible for the part it reads and that the
run misses one of the part's requirements. -/
structure MisfitRule (In Cert : Type) where
  part : In → Obligations
  check : In → Cert → Bool
  /-- The run the certificate names: the designs at their stated limits. -/
  run : In → Cert → Trace
  admissible : ∀ i cert, check i cert = true → (part i).Assumed (run i cert)
  misses : ∀ i cert, check i cert = true → ¬ (part i).Guaranteed (run i cert)

/-- **C3, design misfit**: a refusal the checker accepted is a misfit of the
part it read. -/
theorem MisfitRule.misfit {In Cert : Type} (r : MisfitRule In Cert) {i : In} {cert : Cert}
    (h : r.check i cert = true) : (r.part i).Misfit :=
  ⟨r.run i cert, r.admissible i cert h, r.misses i cert h⟩

/-- The same refusal on a contract that includes the part, when the named run
respects the contract's own facts, designs and levels too. -/
theorem MisfitRule.misfit_of_includes {In Cert : Type} (r : MisfitRule In Cert) {i : In}
    {cert : Cert} (h : r.check i cert = true) {o : Obligations} (hi : o.Includes (r.part i))
    (ho : o.Assumed (r.run i cert)) : o.Misfit :=
  Obligations.Misfit.of_includes hi ho (r.misses i cert h)

/-! ## A rule: `max_outage: 0`

Time is whole nanoseconds, so two on-time takes are at least 1 ns apart and
the outage clock accrues between them. A subscription that is created, and
expected in every mode the run can be in, therefore breaches a zero bound
whatever the publisher and the link do. The discovery allowance does not help:
it widens the first gap only. Either no on-time take ends that gap in time,
or one does and the next gap, already 1 ns long, is over the bound. -/

/-- What the rule reads. -/
structure ZeroOutage where
  modes : List ModeName
  node : NodeName
  ep : EndpointName
  count : Nat
  maxLatency : Duration
  maxOutage : Duration
  expected : List ModeName
  /-- The target's discovery allowance. The rule holds whatever it is, so a
  checker that has not read the platform file may still refuse. -/
  allowance : Option Duration

def ZeroOutage.part (z : ZeroOutage) : Obligations where
  modes := z.modes
  facts := [.endpointCount z.node z.ep z.count .init]
  designs := [.nodeSpins z.node]
  requirements := [.maxOutage z.node z.ep z.maxLatency z.maxOutage z.expected z.allowance]

/-- Where every mode of the history expects the topic, all the time accrues. -/
theorem accrued_all {ex : ModeName → Bool} {cur : ModeName} {changes : List (Time × ModeName)}
    (hcur : ex cur = true) (hall : ∀ p ∈ changes, ex p.2 = true) (x y : Nat) :
    Keys.accruedFrom ex cur changes x y = y - x := by
  induction changes generalizing cur x with
  | nil => simp [Keys.accruedFrom, hcur]
  | cons c rest ih =>
    obtain ⟨t, M⟩ := c
    have hM : ex M = true := hall (t, M) (by simp)
    simp only [Keys.accruedFrom, hcur, ite_true,
      ih hM (fun p hp => hall p (List.mem_cons_of_mem _ hp))]
    show min y t - x + (y - max x t) = y - x
    omega

/-- The subscription's instances are created and the node spins, all at 0. -/
def ZeroOutage.quietRun (z : ZeroOutage) : Trace := fun e =>
  e = ⟨.spin z.node, 0⟩ ∨ ∃ i, i < z.count ∧ e = ⟨.create z.node z.ep i, 0⟩

def zeroOutage : Rule ZeroOutage Unit where
  part := ZeroOutage.part
  check z _ := decide (z.maxOutage = 0) && decide (0 < z.count) &&
    decide (∀ M ∈ baseMode :: z.modes, M ∈ z.expected)
  sound z _ hc σ ha hg := by
    simp only [Bool.and_eq_true, decide_eq_true_eq] at hc
    obtain ⟨⟨hzero, hcount⟩, hex⟩ := hc
    obtain ⟨hwf, hmodes, hfacts, hdesigns⟩ := ha
    obtain ⟨s, hs⟩ : ∃ s, σ.Has (.spin z.node) s :=
      hdesigns (.nodeSpins z.node) (by simp [ZeroOutage.part])
    have hinst : Keys.EndpointCount σ z.node z.ep z.count .init :=
      hfacts (.endpointCount z.node z.ep z.count .init) (by simp [ZeroOutage.part])
    obtain ⟨c, hcr, _⟩ := (hinst s hs 0).2 hcount
    have hout : (Requirement.maxOutage z.node z.ep z.maxLatency z.maxOutage z.expected z.allowance).Holds σ :=
      hg _ (by simp [ZeroOutage.part])
    -- in every history of the run, all the time accrues
    have hall : ∀ till (tl : Keys.ModeTimeline), tl.initial = baseMode → tl.OfUpTo σ till →
        ∀ x y : Nat, tl.accrued (expectedIn z.expected) x y = y - x := by
      intro till tl hinit hof x y
      refine accrued_all ?_ (fun p hp => ?_) x y
      · rw [hinit]
        simpa [expectedIn] using hex baseMode (by simp)
      · have hM := hmodes p.2 p.1 ((hof.1 p.2 p.1 (hof.2.1 p hp)).2 hp)
        simpa [expectedIn] using hex p.2 (List.mem_cons_of_mem _ hM)
    -- no on-time take ever: it would open a gap already 1 ns long
    have never : ∀ x, ¬ Keys.OnTimeTakeAt σ z.node z.ep 0 z.maxLatency x := by
      intro x hx
      obtain ⟨tl, hinit, hof⟩ := exists_ofUpTo σ hwf.2.1 (x + 1)
      have hgap := (hout (x + 1) tl hinit hof).2 0 x (x + 1) (Nat.le_succ x) hx (Nat.le_succ x)
        ⟨Nat.le_refl _, Or.inl rfl⟩
        (fun t h₁ h₂ => (Nat.not_lt.mpr (Nat.le_of_lt_succ h₂) h₁).elim)
      rw [hall _ tl hinit hof, hzero, Nat.add_sub_cancel_left] at hgap
      exact Nat.not_succ_le_zero 0 hgap
    -- so the first gap outgrows the allowance
    obtain ⟨tl, hinit, hof⟩ := exists_ofUpTo σ hwf.2.1 (c + (z.allowance.getD 0 + 1))
    have hgap := (hout _ tl hinit hof).1 0 c (c + (z.allowance.getD 0 + 1)) hcr
      (Nat.le_add_right _ _) ⟨Nat.le_refl _, Or.inl rfl⟩ (fun t _ _ => never t)
    rw [hall _ tl hinit hof, hzero, Nat.add_sub_cancel_left, Nat.zero_add] at hgap
    exact Nat.not_succ_le_self _ hgap
  satisfiable z _ _ := by
    refine ⟨z.quietRun, ⟨?_, ?_, ?_⟩, ?_, ?_, ?_⟩
    · rintro T₁ T₂ m s₁ s₂ t₁ t₂ ⟨N, E, h | ⟨i, _, h⟩⟩ _ <;> simp at h
    · rintro M M' t (h | ⟨i, _, h⟩) _ <;> simp at h
    · refine Trace.causal_of_none ?_ ?_ ?_
      · rintro _ _ _ _ (h | ⟨i, _, h⟩) <;> simp at h
      · rintro _ _ _ _ _ _ _ (h | ⟨i, _, h⟩) <;> simp at h
      · rintro _ _ _ _ _ _ (h | ⟨i, _, h⟩) <;> simp at h
    · rintro M t (h | ⟨i, _, h⟩) <;> simp at h
    · intro f hf
      obtain rfl : f = .endpointCount z.node z.ep z.count .init := by
        simpa [ZeroOutage.part] using hf
      refine fun s _ i => ⟨?_, fun hi => ⟨0, Or.inr ⟨i, hi, rfl⟩, Nat.zero_le s⟩⟩
      rintro ⟨c, h | ⟨j, hj, h⟩, _⟩
      · simp at h
      · simp only [TimedEvent.mk.injEq, Event.create.injEq, true_and] at h
        exact h.1 ▸ hj
    · intro d hd
      obtain rfl : d = .nodeSpins z.node := by simpa [ZeroOutage.part] using hd
      exact ⟨0, Or.inl rfl⟩

/-- The rule on a contract that states more than it reads. -/
example :
    let o : Obligations := {
      modes := ["degraded"]
      facts := [.sourceLatency "lidar" "points" 5, .endpointCount "fusion" "in" 1 .init]
      designs := [.nodeSpins "lidar", .nodeSpins "fusion"]
      requirements := [.maxLatency "fusion" "in" 9,
        .maxOutage "fusion" "in" 9 0 [baseMode, "degraded"] (some 500)] }
    ¬ ∃ σ, o.Assumed σ ∧ o.Guaranteed σ :=
  zeroOutage.refuses_only_infeasible
    (i := ⟨["degraded"], "fusion", "in", 1, 9, 0, [baseMode, "degraded"], some 500⟩) (cert := ())
    (by decide) (by decide)

/-- The zero-outage part is a misfit too: it is infeasible, and its facts and
designs hold on the quiet run. -/
example (z : ZeroOutage) (h : zeroOutage.check z () = true) : (z.part).Misfit :=
  (zeroOutage.sound z () h).misfit (zeroOutage.satisfiable z () h)

/-! ## A hop too slow for its requirement

A hop whose least delay is above its `max_latency`. It is not a `Rule`: the
publisher's period and the least delay are not keys of 4.3 yet (rlm #63), so
they are extra premises here. It shows what such a rule will prove, and why
the premises above are needed. -/

namespace Example

/-- A topic published every `period`, its subscription, the least delay of
the hop, and what is required of it. -/
structure Hop where
  topic : TopicName
  period : Duration
  node : NodeName
  ep : EndpointName
  atLeast : Duration
  maxLatency : Duration
  maxOutage : Duration

/-- The contract: one subscription, created before the node's first spin,
and no levels. -/
def Hop.contract (h : Hop) : Obligations where
  modes := []
  facts := [.endpointCount h.node h.ep 1 .init]
  designs := [.nodeSpins h.node]
  requirements := [.maxLatency h.node h.ep h.maxLatency,
    .maxOutage h.node h.ep h.maxLatency h.maxOutage [baseMode] none]

/-- A message is published at every multiple of the period. -/
def Hop.Periodic (h : Hop) (σ : Trace) : Prop :=
  ∀ k : Nat, ∃ m s, σ.Published h.topic m s (k * h.period)

/-- No message is taken sooner than the least delay after a publish. -/
def Hop.LeastDelay (h : Hop) (σ : Trace) : Prop :=
  ∀ i m T s t₀ t₁, σ.Published T m s t₀ → σ.Has (.take h.node h.ep i m) t₁ → t₀ + h.atLeast ≤ t₁

/-- What the example assumes of a run. -/
def Hop.Assumed (h : Hop) (σ : Trace) : Prop :=
  h.contract.Assumed σ ∧ h.Periodic σ ∧ h.LeastDelay σ

/-- Every take is later than `max_latency`, so none is on time. -/
theorem Hop.never_on_time {h : Hop} {σ : Trace} (hlt : h.maxLatency < h.atLeast)
    (hd : h.LeastDelay σ) (i : Nat) (t : Time) :
    ¬ Keys.OnTimeTakeAt σ h.node h.ep i h.maxLatency t := by
  rintro ⟨m, ht, T, s, t₀, hp, _, hle⟩
  have h₁ : t₀ + h.atLeast ≤ t := hd i m T s t₀ t hp ht
  have h₂ : t ≤ t₀ + h.maxLatency := Nat.sub_le_iff_le_add'.mp hle
  exact Nat.not_lt.mpr (Nat.le_of_add_le_add_left (Nat.le_trans h₁ h₂)) hlt

/-- The hop is infeasible: no take is on time, so the first gap never ends
and outgrows any `max_outage`. -/
theorem Hop.infeasible {h : Hop} (hlt : h.maxLatency < h.atLeast) (σ : Trace) (ha : h.Assumed σ) :
    ¬ h.contract.Guaranteed σ := by
  intro hr
  obtain ⟨⟨hwf, hmodes, hfacts, hdesigns⟩, _, hdelay⟩ := ha
  have never := Hop.never_on_time hlt hdelay 0
  obtain ⟨s, hs⟩ : ∃ s, σ.Has (.spin h.node) s := hdesigns (.nodeSpins h.node) (by simp [Hop.contract])
  have hcount : Keys.EndpointCount σ h.node h.ep 1 .init :=
    hfacts (.endpointCount h.node h.ep 1 .init) (by simp [Hop.contract])
  obtain ⟨c, hcr, _⟩ := (hcount s hs 0).2 Nat.zero_lt_one
  have hout : (Requirement.maxOutage h.node h.ep h.maxLatency h.maxOutage [baseMode] none).Holds σ :=
    hr _ (by simp [Hop.contract])
  obtain ⟨tl, hinit, hof⟩ := exists_ofUpTo σ hwf.2.1 (c + (h.maxOutage + 1))
  have hgap := (hout (c + (h.maxOutage + 1)) tl hinit hof).1 0 c (c + (h.maxOutage + 1)) hcr
    (Nat.le_add_right _ _) ⟨Nat.le_refl _, Or.inl rfl⟩ (fun t _ _ => never t)
  have hall : tl.accrued (expectedIn [baseMode]) c (c + (h.maxOutage + 1)) =
      c + (h.maxOutage + 1) - c := by
    refine accrued_all (by simp [hinit, expectedIn]) (fun p hp => ?_) _ _
    exact absurd (hmodes p.2 p.1 ((hof.1 p.2 p.1 (hof.2.1 p hp)).2 hp)) (by simp [Hop.contract])
  rw [hall, Nat.add_sub_cancel_left] at hgap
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

theorem Hop.losesEverything_stays (h : Hop) (M : ModeName) (t : Time) :
    ¬ h.losesEverything.Has (.mode M) t := by
  rintro (hc | hs | ⟨k, hk⟩)
  · simp at hc
  · simp at hs
  · simp at hk

theorem Hop.losesEverything_wellFormed (h : Hop) : h.losesEverything.WellFormed := by
  refine ⟨?_, fun M _ t hm => (h.losesEverything_stays M t hm).elim, Trace.causal_of_none ?_ ?_ ?_⟩
  rotate_left
  · rintro _ _ _ _ (h | h | ⟨_, h⟩) <;> simp at h
  · rintro _ _ _ _ _ _ _ (h | h | ⟨_, h⟩) <;> simp at h
  · rintro _ _ _ _ _ _ (h | h | ⟨_, h⟩) <;> simp at h
  intro T₁ T₂ m s₁ s₂ t₁ t₂ h₁ h₂
  obtain ⟨rfl, rfl, rfl⟩ := Hop.losesEverything_publishes h₁
  obtain ⟨rfl, rfl, rfl⟩ := Hop.losesEverything_publishes h₂
  exact ⟨rfl, rfl, rfl⟩

theorem Hop.losesEverything_admissible (h : Hop) : h.Assumed h.losesEverything := by
  refine ⟨⟨h.losesEverything_wellFormed, fun M t hM => (h.losesEverything_stays M t hM).elim, ?_, ?_⟩,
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

/-- Why `infeasible` needs `max_outage` too: `max_latency` alone never makes
a hop infeasible, whatever the least delay and although the publisher keeps
its period, because the run that loses every message meets it. -/
theorem latency_alone_is_met_by_losing_everything (h : Hop) :
    ¬ ∀ σ, h.Assumed σ → ¬ (Requirement.maxLatency h.node h.ep h.maxLatency).Holds σ :=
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

/-- Why `Assumed` asks for a well-formed run: a run outside `WellFormed` on
which every fact and design holds can meet the whole contract, because
`max_outage` is then judged over nothing. -/
theorem ill_formed_runs_meet_every_outage (h : Hop) :
    ¬ ∀ σ, (∀ f ∈ h.contract.facts, f.Holds σ) → (∀ d ∈ h.contract.designs, d.Realised σ) →
      h.Periodic σ → h.LeastDelay σ → ¬ h.contract.Guaranteed σ := by
  intro hall
  obtain ⟨⟨_, _, hf, hd⟩, _, _⟩ := h.losesEverything_admissible
  have takes_nothing : ∀ i m t, ¬ h.zeno.Has (.take h.node h.ep i m) t := by
    rintro i m t (ht | ⟨n, hn⟩)
    · exact h.losesEverything_takes_nothing i m t ht
    · simp at hn
  refine hall h.zeno ?_ ?_ (fun k => ⟨k, k * h.period, "publisher", "out",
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

end Example

end Refusal

end RlmProofs
