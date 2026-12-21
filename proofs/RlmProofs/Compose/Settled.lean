import RlmProofs.Compose.Certified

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
  timer's output reflects the change by the bound plus `O + T + J + L`. The
  cache's own `max_outage` gives such an `O`; so it needs the traffic to go
  on, and a change that is sent once needs the order.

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
