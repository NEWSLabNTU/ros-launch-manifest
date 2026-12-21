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
* `tick`, `release`, `read` and `emit`: 4.3's node-path `max_latency` runs
  from "the release" of "every activation of P" to "the publish reflecting
  it", and a chain's asks which output reflects a change. No event said that
  an activation exists, what it used or what it published. `start` and
  `end` bound a callback's execution, which is something else (#69).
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
abbrev PathName := String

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
  /-- `tick(N, P, k, t)`: nominal release `k` of the timer that triggers path
  `P` of node `N`. The release itself may come later, by the timer's
  jitter. -/
  | tick (node : NodeName) (path : PathName) (k : Nat)
  /-- `release(N, P, a, t)`: activation `a` of path `P` of node `N` is
  released: for an input trigger the take of the triggering message, for a
  timer the instant tick `a` is released. -/
  | release (node : NodeName) (path : PathName) (act : Nat)
  /-- `read(N, P, a, E, i, m, t)`: activation `a` uses `m`, which `N` took
  from instance `i` of its subscriber `E`, as the trigger or from a cache. -/
  | read (node : NodeName) (path : PathName) (act : Nat) (ep : EndpointName) (inst : Nat)
      (msg : MsgId)
  /-- `emit(N, P, a, E, m, t)`: the publish of `m` by publisher `E` of node
  `N` is activation `a`'s. -/
  | emit (node : NodeName) (path : PathName) (act : Nat) (ep : EndpointName) (msg : MsgId)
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

/-- What makes an activation one: it is released once; what it reads its
node has already taken, and it reads and publishes only after its release;
its `emit` is a publish by its own node at that instant; and a message is
published by one activation. So causes come before effects. -/
def Causal (σ : Trace) : Prop :=
  (∀ N P a t₁ t₂, σ.Has (.release N P a) t₁ → σ.Has (.release N P a) t₂ → t₁ = t₂) ∧
  (∀ N P a E i m t, σ.Has (.read N P a E i m) t →
    (∃ r, r ≤ t ∧ σ.Has (.release N P a) r) ∧ ∃ t', t' ≤ t ∧ σ.Has (.take N E i m) t') ∧
  (∀ N P a E m t, σ.Has (.emit N P a E m) t →
    (∃ r, r ≤ t ∧ σ.Has (.release N P a) r) ∧ ∃ T s, σ.Has (.pub N E T m s) t) ∧
  (∀ N₁ P₁ a₁ E₁ N₂ P₂ a₂ E₂ m t₁ t₂, σ.Has (.emit N₁ P₁ a₁ E₁ m) t₁ →
    σ.Has (.emit N₂ P₂ a₂ E₂ m) t₂ → N₁ = N₂ ∧ P₁ = P₂ ∧ a₁ = a₂)

/-- A run without activation events is causal. -/
theorem causal_of_none {σ : Trace} (hr : ∀ N P a t, ¬ σ.Has (.release N P a) t)
    (hu : ∀ N P a E i m t, ¬ σ.Has (.read N P a E i m) t)
    (he : ∀ N P a E m t, ¬ σ.Has (.emit N P a E m) t) : σ.Causal :=
  ⟨fun _ _ _ _ _ h => (hr _ _ _ _ h).elim, fun _ _ _ _ _ _ _ h => (hu _ _ _ _ _ _ _ h).elim,
    fun _ _ _ _ _ _ h => (he _ _ _ _ _ _ h).elim,
    fun _ _ _ _ _ _ _ _ _ _ _ h => (he _ _ _ _ _ _ h).elim⟩

/-- The well-formedness every definition relies on. -/
def WellFormed (σ : Trace) : Prop :=
  σ.OnePublishPerMessage ∧ σ.OneModePerInstant ∧ σ.Causal

/-- `m'` was made from `m` in one step: the activation that published `m'`
used `m`, taken as its trigger or read from a cache before the publish. -/
def MadeFrom (σ : Trace) (m m' : MsgId) : Prop :=
  ∃ N P a E i E' t t', σ.Has (.read N P a E i m) t ∧ σ.Has (.emit N P a E' m') t' ∧ t ≤ t'

/-- `m'` carries `m`: it is `m`, or was made from a message that carries it.
composition-proofs.md A3, for one message. -/
inductive Carries (σ : Trace) (m : MsgId) : MsgId → Prop where
  | refl : Carries σ m m
  | step {m₁ m₂ : MsgId} : Carries σ m m₁ → σ.MadeFrom m₁ m₂ → Carries σ m m₂

theorem Carries.trans {σ : Trace} {m₁ m₂ m₃ : MsgId} (h : σ.Carries m₁ m₂) (h' : σ.Carries m₂ m₃) :
    σ.Carries m₁ m₃ := by
  induction h' with
  | refl => exact h
  | step _ hs ih => exact .step ih hs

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

/-- A cause comes first: what `m'` was made from was taken by the node
before the node published `m'`. -/
theorem MadeFrom.taken_before {σ : Trace} (hc : σ.Causal) {m m' : MsgId} (h : σ.MadeFrom m m') :
    ∃ N E i E' T s t t', σ.Has (.take N E i m) t ∧ σ.Has (.pub N E' T m' s) t' ∧ t ≤ t' := by
  obtain ⟨N, P, a, E, i, E', t, t', hr, he, hle⟩ := h
  obtain ⟨_, t₀, h₀, ht⟩ := hc.2.1 N P a E i m t hr
  obtain ⟨_, T, s, hp⟩ := hc.2.2.1 N P a E' m' t' he
  exact ⟨N, E, i, E', T, s, t₀, t', ht, hp, Nat.le_trans h₀ hle⟩

end Trace

end RlmProofs
