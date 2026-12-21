import RlmProofs.Keys.Outage

/-!
# Loss: `topics.lossless`

4.3: no sample of the topic is settled as lost at any subscriber: every
publish is taken within the subscriber's `max_latency`. A sample published
inside the target's discovery allowance (from the subscription's creation)
may precede the match and is not charged.

Judged up to a horizon `h`, a sample published at `tp` is settled as lost at
a subscriber once `tp + max_latency ≤ h` passes with no on-time take of it:
before that instant it may still be taken on time.
-/

namespace RlmProofs.Keys

open Trace

/-- A subscriber of the topic, as `lossless` judges it: its endpoint and its
`max_latency`. -/
structure Subscriber where
  node : NodeName
  ep : EndpointName
  maxLatency : Duration
  deriving Repr, DecidableEq

/-- `m` is taken on time by instance `i` of the subscriber. -/
def TakenOnTime (σ : Trace) (s : Subscriber) (i : Nat) (m : MsgId) : Prop :=
  ∃ t, σ.Has (.take s.node s.ep i m) t ∧ OnTime σ s.maxLatency m t

/-- `topics.lossless` for topic `T` (4.3), judged up to `h`, over the topic's
subscribers and the target's discovery `allowance`: every sample published
on `T` at or after a subscriber's creation plus the allowance, and settled by
`h`, is taken on time by that subscriber. Each instance is judged on its
own, from its own creation (#55); a sample is settled at its publish plus
the subscriber's own `max_latency` (#56). -/
def Lossless (σ : Trace) (T : TopicName) (subs : List Subscriber) (allowance : Option Duration)
    (h : Time) : Prop :=
  ∀ s ∈ subs, ∀ i c, σ.Has (.create s.node s.ep i) c →
    ∀ m st tp, σ.Published T m st tp → c + allowance.getD 0 ≤ tp → tp + s.maxLatency ≤ h →
      TakenOnTime σ s i m

def takenOnTimeB (ft : FTrace) (s : Subscriber) (i : Nat) (m : MsgId) : Bool :=
  ft.events.any fun te =>
    match te.ev with
    | .take N E i' m' => N == s.node && E == s.ep && i' == i && m' == m &&
        onTimeB ft s.maxLatency m te.t
    | _ => false

def losslessB (ft : FTrace) (T : TopicName) (subs : List Subscriber) (allowance : Option Duration)
    (h : Time) : Bool :=
  subs.all fun s => (creations ft s.node s.ep).all fun (i, c) =>
    ft.events.all fun te =>
      match te.ev with
      | .pub _ _ T' m _ =>
          !(T' == T && decide (c + allowance.getD 0 ≤ te.t) && decide (te.t + s.maxLatency ≤ h)) ||
            takenOnTimeB ft s i m
      | _ => true

theorem takenOnTimeB_iff (ft : FTrace) (s : Subscriber) (i : Nat) (m : MsgId) :
    takenOnTimeB ft s i m = true ↔ TakenOnTime ft.toTrace s i m := by
  simp only [takenOnTimeB, TakenOnTime, List.any_eq_true, Trace.Has, FTrace.toTrace]
  constructor
  · rintro ⟨⟨ev, t⟩, hmem, h⟩
    cases ev <;> simp at h
    obtain ⟨⟨⟨⟨rfl, rfl⟩, rfl⟩, rfl⟩, hon⟩ := h
    exact ⟨t, hmem, (onTimeB_iff ..).mp hon⟩
  · rintro ⟨t, hmem, hon⟩
    exact ⟨⟨.take s.node s.ep i m, t⟩, hmem, by simp [(onTimeB_iff ..).mpr hon]⟩

theorem losslessB_iff (ft : FTrace) (T : TopicName) (subs : List Subscriber)
    (allowance : Option Duration) (h : Time) :
    losslessB ft T subs allowance h = true ↔ Lossless ft.toTrace T subs allowance h := by
  simp only [losslessB, Lossless, List.all_eq_true, Prod.forall]
  constructor
  · intro H s hs i c hc m st tp hpub hc' hh
    obtain ⟨N, E, hmem⟩ := hpub
    have := H s hs i c ((mem_creations ..).mpr hc) ⟨.pub N E T m st, tp⟩ hmem
    simp [hc', hh] at this
    exact (takenOnTimeB_iff ..).mp this
  · intro H s hs i c hc ⟨ev, tp⟩ hmem
    cases ev <;> simp
    rename_i N E T' m st
    by_cases hT : T' = T
    · subst hT
      by_cases hc' : c + allowance.getD 0 ≤ tp
      · by_cases hh : tp + s.maxLatency ≤ h
        · exact Or.inr ((takenOnTimeB_iff ..).mpr
            (H s hs i c ((mem_creations ..).mp hc) m st tp ⟨N, E, hmem⟩ hc' hh))
        · exact Or.inl (Or.inr (Nat.lt_of_not_le hh))
      · exact Or.inl (Or.inl (Or.inr (Nat.lt_of_not_le hc')))
    · exact Or.inl (Or.inl (Or.inl hT))

end RlmProofs.Keys
