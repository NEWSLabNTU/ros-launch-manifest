import RlmProofs.Time

/-!
# Traces

A run of the system is a timed trace σ: a set of events, each with a time
(contract-semantics.md 2.1). Every runtime meaning in 4.3 is a predicate over
σ, so this file fixes the events and nothing else.

Entities are named, as in a contract; a name is well-formed iff it denotes an
entity of the contract (2.1), which `Contract.lean` will state. Here a name
is just a string.

## Where this departs from 2.1's wording

2.1 lists `pub`, `recv`, `start`, `end`, `mode`, `fault`, `detect` and
`react`. 4.3 also reads two more, so they are events here. Each is an M0
finding, filed and fixed in the prose:

* `take`: 4.3's `max_latency` and `max_outage` are stated over
  `take(N, E, m, t)`, the instant the subscriber's code takes the sample,
  which 2.1 does not list. 2.1's `recv` is kept as the arrival (#41).
* the publisher in `pub`: 2.1 wrote `pub(T, m, t)`, but 4.3 judges
  `source_latency`, `min_rate`, `max_rate` and two fault classes per
  publisher (#49).
* `create`: 4.3's `max_outage`, `availability`, `outages` and `lossless`
  start their clock "when the subscription is created", an instant 2.1 gives
  no event for (#42).

All event times are on one reference time line. 4.3 judges `max_outage` "on
the receiver's own monotonic clock" and `max_latency` across a link's clocks;
`Clock.lean` (M0, next PR) relates each node's clock to the reference line.
-/

namespace RlmProofs

abbrev NodeName := String
abbrev EndpointName := String
abbrev TopicName := String
abbrev CallbackName := String
abbrev ModeName := String
abbrev HazardName := String

/-- A message's identity. One publish is one message: `WellFormed` asks that
each identity is published at most once. -/
abbrev MsgId := Nat

/-- An event of 2.1, without its time. -/
inductive Event where
  /-- `pub(N, E, T, m, t)`: publisher `E` of node `N` publishes message `m`
  on topic `T`; `stamp` is the instant its data describes (its
  `header.stamp`). 2.1 wrote `pub(T, m, t)`, without the publisher, which
  4.3 needs (an origin's `source_latency`, a publisher's `min_rate` and
  `max_rate`, the `repetition` and `insertion` fault classes); fixed in the
  prose by #49. -/
  | pub (node : NodeName) (ep : EndpointName) (topic : TopicName) (msg : MsgId) (stamp : Time)
  /-- `recv(N, E, m, t)`: `m` arrives at endpoint `E` of node `N`. -/
  | recv (node : NodeName) (ep : EndpointName) (msg : MsgId)
  /-- `take(N, E, m, t)`: `N`'s code takes `m` at endpoint `E` (4.3). -/
  | take (node : NodeName) (ep : EndpointName) (inst : Nat) (msg : MsgId)
  /-- The endpoint `E` of node `N` is created (4.3's "created"). -/
  | create (node : NodeName) (ep : EndpointName) (inst : Nat)
  /-- `spin(N, t)`: node `N`'s executor first spins (#57). -/
  | spin (node : NodeName)
  /-- `start(N, cb, t)`: a callback starts. -/
  | start (node : NodeName) (cb : CallbackName)
  /-- `end(N, cb, t)`: the callback ends. -/
  | finish (node : NodeName) (cb : CallbackName)
  /-- `mode(M, t)`: the system enters mode `M`. -/
  | mode (m : ModeName)
  /-- `fault(h, t)`: hazard `h`'s fault occurs. -/
  | fault (h : HazardName)
  /-- `detect(h, N, E, i, t)`: the fault is detected by instance `i` of
  subscriber `E` of node `N`, the detector whose bound ran out (#59). -/
  | detect (h : HazardName) (node : NodeName) (ep : EndpointName) (inst : Nat)
  /-- `react(h, t)`: the reaction to it happens. -/
  | react (h : HazardName)
  deriving DecidableEq, Repr

/-- An event at an instant. -/
structure TimedEvent where
  ev : Event
  t : Time
  deriving DecidableEq, Repr

/-- A run: the set of events that happen in it. Possibly infinite. -/
def Trace := TimedEvent → Prop

namespace Trace

/-- `σ` holds `e` at `t`. -/
def Has (σ : Trace) (e : Event) (t : Time) : Prop := σ ⟨e, t⟩

/-- `m` is published on `T` at `t` with stamp `s`, by some publisher. -/
def Published (σ : Trace) (T : TopicName) (m : MsgId) (s t : Time) : Prop :=
  ∃ N E, σ.Has (.pub N E T m s) t

/-- One identity is one publish: at most one `pub` event per message. -/
def OnePublishPerMessage (σ : Trace) : Prop :=
  ∀ T₁ T₂ m s₁ s₂ t₁ t₂,
    σ.Published T₁ m s₁ t₁ → σ.Published T₂ m s₂ t₂ → T₁ = T₂ ∧ s₁ = s₂ ∧ t₁ = t₂

/-- At most one mode is entered at an instant: successive mode entries have
distinct instants (#61), so the mode after any instant is determined. -/
def OneModePerInstant (σ : Trace) : Prop :=
  ∀ M M' t, σ.Has (.mode M) t → σ.Has (.mode M') t → M = M'

/-- The well-formedness every definition relies on. -/
def WellFormed (σ : Trace) : Prop :=
  σ.OnePublishPerMessage ∧ σ.OneModePerInstant

/-- `publish(m)` of 4.3, as a relation: `m`'s publication instant is `t`. A
relation rather than a function, because a trace that never publishes `m`
gives it none. -/
def PublishTime (σ : Trace) (m : MsgId) (t : Time) : Prop :=
  ∃ T s, σ.Published T m s t

/-- `stamp(m)` of 2.1, as a relation. -/
def StampOf (σ : Trace) (m : MsgId) (s : Time) : Prop :=
  ∃ T t, σ.Published T m s t

theorem publishTime_unique {σ : Trace} (wf : σ.WellFormed) {m : MsgId} {t₁ t₂ : Time}
    (h₁ : σ.PublishTime m t₁) (h₂ : σ.PublishTime m t₂) : t₁ = t₂ := by
  obtain ⟨T₁, s₁, p₁⟩ := h₁
  obtain ⟨T₂, s₂, p₂⟩ := h₂
  exact (wf.1 T₁ T₂ m s₁ s₂ t₁ t₂ p₁ p₂).2.2

end Trace

end RlmProofs
