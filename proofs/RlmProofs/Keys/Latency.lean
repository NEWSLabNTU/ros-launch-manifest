import RlmProofs.Finite

namespace RlmProofs.Keys

open Trace

/-- `sub.max_latency`, the on-time test (4.3): the take of `m` at `t` is on
time against `L` when `m` was published at some `tp ≤ t` with
`t − tp ≤ L`. -/
def OnTime (σ : Trace) (L : Duration) (m : MsgId) (t : Time) : Prop :=
  ∃ T s tp, σ.Published T m s tp ∧ tp ≤ t ∧ t - tp ≤ L

/-- `sub.max_latency` as a requirement on every take at `(N, E)`, from any
of its instances. -/
def MaxLatency (σ : Trace) (N : NodeName) (E : EndpointName) (L : Duration) : Prop :=
  ∀ i m t, σ.Has (.take N E i m) t → OnTime σ L m t

def onTimeB (ft : FTrace) (L : Duration) (m : MsgId) (t : Time) : Bool :=
  ft.events.any fun te =>
    match te.ev with
    | .pub _ _ _ m' _ => m' == m && decide (te.t ≤ t) && decide (t - te.t ≤ L)
    | _ => false

def maxLatencyB (ft : FTrace) (N : NodeName) (E : EndpointName) (L : Duration) : Bool :=
  ft.events.all fun te =>
    match te.ev with
    | .take N' E' _ m => !(N' == N && E' == E) || onTimeB ft L m te.t
    | _ => true

theorem onTimeB_iff (ft : FTrace) (L : Duration) (m : MsgId) (t : Time) :
    onTimeB ft L m t = true ↔ OnTime ft.toTrace L m t := by
  simp only [onTimeB, OnTime, List.any_eq_true, Trace.Published, Trace.Has, FTrace.toTrace]
  constructor
  · rintro ⟨⟨ev, tp⟩, hmem, h⟩
    cases ev <;> simp at h
    rename_i N E T m' s
    obtain ⟨⟨rfl, h1⟩, h2⟩ := h
    exact ⟨T, s, tp, ⟨N, E, hmem⟩, h1, Nat.sub_le_of_le_add h2⟩
  · rintro ⟨T, s, tp, ⟨N, E, hmem⟩, h1, h2⟩
    exact ⟨⟨.pub N E T m s, tp⟩, hmem, by simp [h1, h2]⟩

theorem maxLatencyB_iff (ft : FTrace) (N : NodeName) (E : EndpointName) (L : Duration) :
    maxLatencyB ft N E L = true ↔ MaxLatency ft.toTrace N E L := by
  simp only [maxLatencyB, MaxLatency, List.all_eq_true, Trace.Has, FTrace.toTrace]
  constructor
  · intro h i m t hmem
    have := h ⟨.take N E i m, t⟩ hmem
    simpa [onTimeB_iff] using this
  · rintro h ⟨ev, t⟩ hmem
    cases ev <;> simp
    rename_i N' E' i m
    by_cases hN : N' = N
    · by_cases hE : E' = E
      · subst hN; subst hE
        exact Or.inr ((onTimeB_iff ..).mpr (h i m t hmem))
      · exact Or.inl (Or.inr hE)
    · exact Or.inl (Or.inl hN)

/-- `links.<n>.max_transport` (4.3): each message's publish-to-take time
across the link is at most `L`. The link is given by the endpoints that take
across it, `(N, E)` in `takers`; each of them is then held to `L` exactly as
`max_latency` holds one subscriber. -/
def MaxTransport (σ : Trace) (takers : List (NodeName × EndpointName)) (L : Duration) : Prop :=
  ∀ p ∈ takers, MaxLatency σ p.1 p.2 L

def maxTransportB (ft : FTrace) (takers : List (NodeName × EndpointName)) (L : Duration) : Bool :=
  takers.all fun p => maxLatencyB ft p.1 p.2 L

theorem maxTransportB_iff (ft : FTrace) (takers : List (NodeName × EndpointName)) (L : Duration) :
    maxTransportB ft takers L = true ↔ MaxTransport ft.toTrace takers L := by
  simp only [maxTransportB, MaxTransport, List.all_eq_true, maxLatencyB_iff]

/-- `pub.source_latency`, a Fact (4.3): at the origin publisher `E` of node
`N`, every sample it publishes was published at most `SL` after the instant
its data describes, and not before it. -/
def SourceLatency (σ : Trace) (N : NodeName) (E : EndpointName) (SL : Duration) : Prop :=
  ∀ T m s t, σ.Has (.pub N E T m s) t → s ≤ t ∧ t - s ≤ SL

def sourceLatencyB (ft : FTrace) (N : NodeName) (E : EndpointName) (SL : Duration) : Bool :=
  ft.events.all fun te =>
    match te.ev with
    | .pub N' E' _ _ s => !(N' == N && E' == E) || (decide (s ≤ te.t) && decide (te.t - s ≤ SL))
    | _ => true

theorem sourceLatencyB_iff (ft : FTrace) (N : NodeName) (E : EndpointName) (SL : Duration) :
    sourceLatencyB ft N E SL = true ↔ SourceLatency ft.toTrace N E SL := by
  simp only [sourceLatencyB, SourceLatency, List.all_eq_true, Trace.Has, FTrace.toTrace]
  constructor
  · intro h T m s t hmem
    have := h ⟨.pub N E T m s, t⟩ hmem
    simp at this
    exact ⟨this.1, Nat.sub_le_of_le_add this.2⟩
  · rintro h ⟨ev, t⟩ hmem
    cases ev <;> simp
    rename_i N' E' T m s
    by_cases hN : N' = N
    · by_cases hE : E' = E
      · subst hN; subst hE
        obtain ⟨h1, h2⟩ := h T m s t hmem
        exact Or.inr ⟨h1, Nat.le_add_of_sub_le h2⟩
      · exact Or.inl (Or.inr hE)
    · exact Or.inl (Or.inl hN)

/-- `sub.max_publish_age` (4.3), judged per sample at the subscriber: every
sample taken at `(N, E)` was published at most `A` after the instant its
data describes. The composed bound over a launch tree (register K38) is a
theorem about this predicate, not part of it. -/
def MaxPublishAge (σ : Trace) (N : NodeName) (E : EndpointName) (A : Duration) : Prop :=
  ∀ i m t, σ.Has (.take N E i m) t →
    ∀ T s tp, σ.Published T m s tp → s ≤ tp ∧ tp - s ≤ A

def publishAgeOkB (ft : FTrace) (A : Duration) (m : MsgId) : Bool :=
  ft.events.all fun te =>
    match te.ev with
    | .pub _ _ _ m' s => !(m' == m) || (decide (s ≤ te.t) && decide (te.t - s ≤ A))
    | _ => true

def maxPublishAgeB (ft : FTrace) (N : NodeName) (E : EndpointName) (A : Duration) : Bool :=
  ft.events.all fun te =>
    match te.ev with
    | .take N' E' _ m => !(N' == N && E' == E) || publishAgeOkB ft A m
    | _ => true

theorem publishAgeOkB_iff (ft : FTrace) (A : Duration) (m : MsgId) :
    publishAgeOkB ft A m = true ↔
      ∀ T s tp, ft.toTrace.Published T m s tp → s ≤ tp ∧ tp - s ≤ A := by
  simp only [publishAgeOkB, List.all_eq_true, Trace.Published, Trace.Has, FTrace.toTrace]
  constructor
  · rintro h T s tp ⟨N, E, hmem⟩
    have := h ⟨.pub N E T m s, tp⟩ hmem
    simp at this
    exact ⟨this.1, Nat.sub_le_of_le_add this.2⟩
  · rintro h ⟨ev, tp⟩ hmem
    cases ev <;> simp
    rename_i N E T m' s
    by_cases hm : m' = m
    · subst hm
      obtain ⟨h1, h2⟩ := h T s tp ⟨N, E, hmem⟩
      exact Or.inr ⟨h1, Nat.le_add_of_sub_le h2⟩
    · exact Or.inl hm

theorem maxPublishAgeB_iff (ft : FTrace) (N : NodeName) (E : EndpointName) (A : Duration) :
    maxPublishAgeB ft N E A = true ↔ MaxPublishAge ft.toTrace N E A := by
  simp only [maxPublishAgeB, MaxPublishAge, List.all_eq_true, Trace.Has, FTrace.toTrace]
  constructor
  · intro h i m t hmem
    have := h ⟨.take N E i m, t⟩ hmem
    simp at this
    exact (publishAgeOkB_iff ft A m).mp this
  · rintro h ⟨ev, t⟩ hmem
    cases ev <;> simp
    rename_i N' E' i m
    by_cases hN : N' = N
    · by_cases hE : E' = E
      · subst hN; subst hE
        exact Or.inr ((publishAgeOkB_iff ft A m).mpr (h i m t hmem))
      · exact Or.inl (Or.inr hE)
    · exact Or.inl (Or.inl hN)

end RlmProofs.Keys
