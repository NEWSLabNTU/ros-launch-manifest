import RlmProofs.Compose.Certified
import RlmProofs.Refusal

/-!
# When only upper bounds are known

`Order.lean` shows that a cache keeps the change when nothing on the way to
it swaps messages. Can upper bounds alone do it? (nros 241's question on rlm
#68.) If every output of a path comes within `L` of its release, and every
message within `D` of its publish, then what was made from older inputs has
left the system after some time, over any number of branches.

* `Cleared.trigger`, `Cleared.hop`: that is so. After a bound that adds up
  along the way, with the largest at a meeting point, every value *taken*
  reflects the change. No order is needed, and no single feeder.
* `old_value_stays`: **it is not enough.** The value *in* the cache is the
  last one taken, and that may be an old one that came just before the
  bound. If nothing is sent after it, it stays for ever.
* `Cleared.timer_output`: with a value taken within `O` after the bound, the
  timer's output reflects the change by the bound plus `O + T + J + L`.
* `traffic_of_maxOutage`: the cache's own `max_outage` gives that `O`, in the
  modes that expect the topic. So traffic that goes on needs no order, and a
  change that is sent once does.
* `Clears` puts the steps together, over any number of branches and timers on
  the way, and `settled_output` is the whole statement.

`OutputsWithin` is more than a path's `max_latency` says today: 4.3 asks for
*an* output within `L`, not that every output of the activation is.
-/

namespace RlmProofs.Compose.Latency

open RlmProofs RlmProofs.Keys

/-- Every value taken at `(N, E)` after `c` reflects the change. -/
def Cleared (σ : Trace) (New : MsgId → Prop) (N : NodeName) (E : EndpointName) (c : Nat) : Prop :=
  ∀ i m t, σ.Has (.take N E i m) t → c < t → Reflects σ New m

/-- A publisher of a path: what it sends comes from that path. -/
structure Feeder where
  node : NodeName
  path : PathName
  out : EndpointName

/-- Every output of the feeder after `c` reflects the change. -/
def OutCleared (σ : Trace) (New : MsgId → Prop) (f : Feeder) (c : Nat) : Prop :=
  ∀ a m t, σ.Has (.emit f.node f.path a f.out m) t → c < t → Reflects σ New m

/-- Every output of an activation comes within `L` of its release. -/
def OutputsWithin (σ : Trace) (f : Feeder) (L : Nat) : Prop :=
  ∀ a m t r, σ.Has (.emit f.node f.path a f.out m) t → σ.Has (.release f.node f.path a) r → t ≤ r + L

/-- Everything taken at `(N, E)` comes from one of the feeders, and within
`D` of its publish. -/
def FedWithin (σ : Trace) (fs : List Feeder) (N : NodeName) (E : EndpointName) (D : Nat) : Prop :=
  ∀ i m t, σ.Has (.take N E i m) t →
    ∃ f ∈ fs, ∃ a u, σ.Has (.emit f.node f.path a f.out m) u ∧ t ≤ u + D

/-- An input-triggered path clears `L` after all its trigger inputs have. -/
theorem Cleared.trigger {σ : Trace} {New : MsgId → Prop} {f : Feeder} {ins : List EndpointName}
    {c L : Nat} (hc : σ.Causal) (htrig : InputTriggered σ f.node f.path ins)
    (hin : ∀ E ∈ ins, Cleared σ New f.node E c) (hw : OutputsWithin σ f L) :
    OutCleared σ New f (c + L) := by
  intro a m t he hlt
  obtain ⟨⟨r, hrt, hr⟩, _⟩ := hc.2.2.1 _ _ _ _ _ _ he
  obtain ⟨E, hE, i, m₁, htk, hrd⟩ := htrig.2.1 a r hr
  have hrc : c < r := Nat.lt_of_add_lt_add_right (Nat.lt_of_lt_of_le hlt (hw a m t r he hr))
  exact (hin E hE i m₁ r htk hrc).madeFrom ⟨_, _, _, _, _, _, _, _, hrd, he, hrt⟩

/-- A subscription clears `D` after all that feed it have. -/
theorem Cleared.hop {σ : Trace} {New : MsgId → Prop} {fs : List Feeder} {N : NodeName}
    {E : EndpointName} {c D : Nat} (hout : ∀ f ∈ fs, OutCleared σ New f c)
    (hfed : FedWithin σ fs N E D) : Cleared σ New N E (c + D) := by
  intro i m t ht hlt
  obtain ⟨f, hf, a, u, he, hu⟩ := hfed i m t ht
  exact hout f hf a m u he (Nat.lt_of_add_lt_add_right (Nat.lt_of_lt_of_le hlt hu))

theorem settled_end {c O t e T J L : Nat} (h₁ : t ≤ c + O) (h₂ : e ≤ t + (T + J + L)) :
    e ≤ c + (O + T + J + L) := by omega

/-- A cache that has cleared by `c` and takes a value within `O` after it: a
timer that reads it publishes an output that reflects the change within
`O + T + J + L` of `c`. -/
theorem Cleared.timer_output {σ : Trace} {New : MsgId → Prop} {N : NodeName} {P : PathName}
    {E Out : EndpointName} {outs : List EndpointName} {c O T J L : Nat} (hcl : Cleared σ New N E c)
    (hT : 0 < T) (hper : ∃ φ, ∀ h, TimerPeriod σ N P T φ h) (hjit : ∀ h, TimerJitter σ N P J h)
    (hreads : ReadsLatest σ N P E) (hlat : ∀ h, PathLatency σ N P outs L h) (hout : Out ∈ outs)
    (traffic : ∃ i m t, σ.Has (.take N E i m) t ∧ c < t ∧ t ≤ c + O)
    (hstart : ∃ k s, σ.Has (.tick N P k) s ∧ s ≤ c + T) :
    ∃ a m' t', σ.Has (.emit N P a Out m') t' ∧ Reflects σ New m' ∧ t' ≤ c + (O + T + J + L) := by
  obtain ⟨i, m, t, ht, hct, htO⟩ := traffic
  obtain ⟨k, s, hs, hle⟩ := hstart
  obtain ⟨a, m', t', he, hm', _, h⟩ := Latency.timer_output (New := New) hT hper hjit hreads hlat hout ht
    (fun i' m₁ t₁ h₁ h₂ _ => hcl i' m₁ t₁ h₁ (Nat.lt_of_lt_of_le hct h₂))
    ⟨k, s, hs, Nat.le_trans hle (Nat.add_le_add_right (Nat.le_of_lt hct) T)⟩
  exact ⟨a, m', t', he, hm', settled_end htO h⟩

/-- A timer path clears `O + L` after the cache it reads, when a value is
taken there within `O`. -/
theorem Cleared.timer {σ : Trace} {New : MsgId → Prop} {f : Feeder} {E : EndpointName} {c O L : Nat}
    (hc : σ.Causal) (hcl : Cleared σ New f.node E c) (hreads : ReadsLatest σ f.node f.path E)
    (hw : OutputsWithin σ f L) (traffic : ∃ i m t, σ.Has (.take f.node E i m) t ∧ c < t ∧ t ≤ c + O) :
    OutCleared σ New f (c + O + L) := by
  obtain ⟨i, m₀, t₀, ht₀, hct, htO⟩ := traffic
  intro a m t he hlt
  obtain ⟨⟨r, hrt, hr⟩, _⟩ := hc.2.2.1 _ _ _ _ _ _ he
  have hrc : c + O < r := Nat.lt_of_add_lt_add_right (Nat.lt_of_lt_of_le hlt (hw a m t r he hr))
  have h₀r : t₀ ≤ r := Nat.le_trans htO (Nat.le_of_lt hrc)
  obtain ⟨i₂, m₂, u, hu, hru, hut⟩ := hreads.2 a f.out m t r he hr ⟨i, m₀, t₀, ht₀, h₀r⟩
  obtain ⟨t₂, _, ht₂, hlast⟩ := hreads.1 a i₂ m₂ u hu
  have h₂ : t₀ ≤ t₂ := Nat.not_lt.mp fun h => hlast i m₀ t₀ ht₀ h (Nat.le_trans h₀r hru)
  exact (hcl i₂ m₂ t₂ ht₂ (Nat.lt_of_lt_of_le hct h₂)).madeFrom ⟨_, _, _, _, _, _, _, _, hu, he, hut⟩

/-! ## Traffic from `max_outage` -/

/-- The last on-time take up to `c`, when there is one. -/
theorem last_take {p : Nat → Prop} {c : Nat} (h : ∃ x ≤ c, p x) :
    ∃ x ≤ c, p x ∧ ∀ y, x < y → y ≤ c → ¬ p y := by
  induction c with
  | zero =>
    obtain ⟨x, hx, hp⟩ := h
    exact ⟨x, hx, hp, fun y h₁ h₂ => by omega⟩
  | succ c ih =>
    by_cases hc : p (c + 1)
    · exact ⟨c + 1, Nat.le_refl _, hc, fun y h₁ h₂ => by omega⟩
    · obtain ⟨x, hx, hp⟩ := h
      have hx' : x ≤ c := by
        rcases Nat.lt_or_eq_of_le hx with h | rfl
        · omega
        · exact absurd hp hc
      obtain ⟨z, hz, hpz, hlast⟩ := ih ⟨x, hx', hp⟩
      refine ⟨z, by omega, hpz, fun y h₁ h₂ => ?_⟩
      rcases Nat.lt_or_eq_of_le h₂ with h | rfl
      · exact hlast y h₁ (by omega)
      · exact hc

/-- **`max_outage: O` gives a value within `O`** of any instant after the
subscription's creation, plus the discovery allowance while it still waits
for its first one. The topic is expected in every mode the run enters. -/
theorem traffic_of_maxOutage {σ : Trace} {N : NodeName} {E : EndpointName} {L O : Nat}
    {expected : List ModeName} {allow : Option Duration} (hwf : σ.WellFormed)
    (hout : (Requirement.maxOutage N E L O expected allow).Holds σ) {i c₀ c : Nat}
    (hcr : σ.Has (.create N E i) c₀) (hle : c₀ ≤ c)
    (hmodes : ∀ M t, σ.Has (.mode M) t → M ∈ expected) (hbase : baseMode ∈ expected) :
    ∃ i m t, σ.Has (.take N E i m) t ∧ c < t ∧ t ≤ c + (O + allow.getD 0) := by
  apply Classical.byContradiction
  intro hno
  let W : Nat := O + allow.getD 0
  let y : Nat := c + (W + 1)
  have hnone : ∀ t : Nat, c < t → t < y → ¬ OnTimeTakeAt σ N E i L t := fun t h₁ h₂ ⟨m, hm, _⟩ =>
    hno ⟨i, m, t, hm, h₁, Nat.le_of_lt_succ h₂⟩
  obtain ⟨tl, hinit, hof⟩ := exists_ofUpTo σ hwf.2.1 y
  have hall : ∀ x : Nat, tl.accrued (expectedIn expected) x y = y - x := by
    intro x
    refine Refusal.accrued_all ?_ (fun p hp => ?_) x y
    · rw [hinit]
      simpa [expectedIn] using hbase
    · simpa [expectedIn] using hmodes p.2 p.1 ((hof.1 p.2 p.1 (hof.2.1 p hp)).2 hp)
  obtain ⟨hfirst, hnext⟩ := hout y tl hinit hof
  by_cases hex : ∃ x ≤ c, OnTimeTakeAt σ N E i L x
  · obtain ⟨x, hx, htx, hlast⟩ := last_take hex
    have h := hnext i x y (Nat.le_trans hx (Nat.le_add_right _ _)) htx
      (Nat.le_trans hx (Nat.le_add_right _ _)) ⟨Nat.le_refl _, Or.inl rfl⟩
      (fun t h₁ h₂ => if hc : t ≤ c then hlast t h₁ hc else hnone t (Nat.not_le.mp hc) h₂)
    rw [hall x] at h
    have h' : y - x ≤ O := h
    omega
  · have h := hfirst i c₀ y hcr (Nat.le_trans hle (Nat.le_add_right _ _)) ⟨Nat.le_refl _, Or.inl rfl⟩
      (fun t _ h₂ => if hc : t ≤ c then fun ht => hex ⟨t, hc, ht⟩ else hnone t (Nat.not_le.mp hc) h₂)
    rw [hall c₀] at h
    have h' : y - c₀ ≤ W := h
    omega

/-! ## Any number of branches -/

/-- `(N, E)` clears by `c`, step by step from where the change comes in. -/
inductive Clears (σ : Trace) (New : MsgId → Prop) : NodeName → EndpointName → Nat → Prop where
  /-- Where the change comes in: every value taken after `c` is the change's
  own or a later one. -/
  | entry {N E c} : Cleared σ New N E c → Clears σ New N E c
  /-- Fed by paths that inputs trigger. The slowest counts. -/
  | triggered {N E c D} (fs : List Feeder) (ins : Feeder → List EndpointName) (before lat : Feeder → Nat) :
      (∀ f ∈ fs, InputTriggered σ f.node f.path (ins f)) → (∀ f ∈ fs, OutputsWithin σ f (lat f)) →
      (∀ f ∈ fs, ∀ E' ∈ ins f, Clears σ New f.node E' (before f)) →
      (∀ f ∈ fs, before f + lat f ≤ c) → FedWithin σ fs N E D → Clears σ New N E (c + D)
  /-- Fed by one timer path, whose own cache takes a value within `O`. -/
  | timer {N E c O L D} (f : Feeder) (E' : EndpointName) : Clears σ New f.node E' c →
      ReadsLatest σ f.node f.path E' → OutputsWithin σ f L →
      (∃ i m t, σ.Has (.take f.node E' i m) t ∧ c < t ∧ t ≤ c + O) → FedWithin σ [f] N E D →
      Clears σ New N E (c + O + L + D)

theorem Clears.cleared {σ : Trace} {New : MsgId → Prop} (hc : σ.Causal) {N : NodeName}
    {E : EndpointName} {c : Nat} (h : Clears σ New N E c) : Cleared σ New N E c := by
  induction h with
  | entry h => exact h
  | triggered fs ins before lat htrig hw _ hle hfed ih =>
    refine Cleared.hop (fun f hf a m t he hlt => ?_) hfed
    exact Cleared.trigger hc (htrig f hf) (ih f hf) (hw f hf) a m t he (Nat.lt_of_le_of_lt (hle f hf) hlt)
  | timer f E' _ hreads hw traffic hfed ih =>
    refine Cleared.hop (fun f' hf => ?_) hfed
    obtain rfl := List.mem_singleton.mp hf
    exact ih.timer hc hreads hw traffic

/-- **A change shows at a timer behind any number of branches**, with no
premise about order: by the slowest route `c` into its cache, plus the
cache's `max_outage`, plus the timer's own `T + J + L`. -/
theorem settled_output {σ : Trace} {New : MsgId → Prop} {N : NodeName} {P : PathName}
    {E Out : EndpointName} {outs : List EndpointName} {expected : List ModeName}
    {allow : Option Duration} {c c₀ i O T J L Lsub : Nat} (hwf : σ.WellFormed)
    (clears : Clears σ New N E c) (hT : 0 < T) (hper : ∃ φ, ∀ h, TimerPeriod σ N P T φ h)
    (hjit : ∀ h, TimerJitter σ N P J h) (hreads : ReadsLatest σ N P E)
    (hlat : ∀ h, PathLatency σ N P outs L h) (hout : Out ∈ outs)
    (outage : (Requirement.maxOutage N E Lsub O expected allow).Holds σ)
    (created : σ.Has (.create N E i) c₀) (hle : c₀ ≤ c)
    (hmodes : ∀ M t, σ.Has (.mode M) t → M ∈ expected) (hbase : baseMode ∈ expected)
    (hstart : ∃ k s, σ.Has (.tick N P k) s ∧ s ≤ c + T) :
    ∃ a m' t', σ.Has (.emit N P a Out m') t' ∧ Reflects σ New m' ∧
      t' ≤ c + (O + allow.getD 0 + T + J + L) :=
  (clears.cleared hwf.2.2).timer_output hT hper hjit hreads hlat hout
    (traffic_of_maxOutage hwf outage created hle hmodes hbase) hstart

/-- **Upper bounds alone are not enough.** In `Example.stale` every output
comes at once and the cache has cleared by 2: nothing is taken after it. Yet
the last value taken is the old one, and no output ever reflects the change.
The run needs no second branch for this: one hop that swaps two messages
does the same. -/
theorem old_value_stays :
    OutputsWithin Example.stale ⟨"loop", "p", "out"⟩ 0 ∧ Cleared Example.stale (· = 1) "loop" "in" 2 ∧
      ∀ a m t, Example.stale.Has (.emit "loop" "p" a "out" m) t → ¬ Reflects Example.stale (· = 1) m := by
  refine ⟨fun a m t r he hr => ?_, fun i m t ht hlt => ?_, Example.stale_never_reflects⟩
  · obtain ⟨_, _, _, _, rfl⟩ := Example.stale_emit.mp he
    obtain ⟨_, _, rfl⟩ := Example.stale_release.mp hr
    exact Nat.le_refl _
  · obtain ⟨_, _, _, ⟨_, rfl⟩ | ⟨_, rfl⟩⟩ := Example.stale_take.mp ht <;> exact absurd hlt (by decide)

end RlmProofs.Compose.Latency
