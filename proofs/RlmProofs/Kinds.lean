import RlmProofs.Keys.Latency
import RlmProofs.Keys.Outage
import RlmProofs.Keys.Loss
import RlmProofs.Keys.Endpoint
import RlmProofs.Keys.Rates
import RlmProofs.Keys.Safety

/-!
# Value kinds

Every value a contract carries has one kind (contract-semantics.md 2.1): a
Requirement is the user's goal, a Design a choice made to reach it, a Fact a
measurement or a property of the platform or plant, and a Consequence is
derived from the others.

Each kind is a **closed** type: one constructor per key 4.3 defines for that
kind, carrying the key's stated values, and the key's meaning is computed
from them by its definition in `Keys/`. No constructor takes a predicate, so
nothing can be passed in as a Fact except a fact key with its number, and a
requirement cannot be turned into a fact deliberately any more than by
accident. The proof plan's main theorem has the shape

  certify ok → (∀ facts hold of σ) → (∀ realised designs) → (∀ requirements hold of σ)

and a theorem whose hypotheses are `Fact.Holds` can only be handed facts.

## How a key's meaning becomes a predicate on a whole run

The definitions in `Keys/` are judged up to a horizon `h` and, where outage
accrues, over a mode timeline. On a whole run the key holds when it holds at
every horizon, over the run's own mode timeline: every timing key of 4.3 is
a safety property, so this is the same as holding on every finite prefix.
Before the first `mode` event the base contract is current (#54); its mode
name is `baseMode`.

A key whose meaning reads a target fact (the discovery allowance, the safe
state's settle, a subscriber's `max_latency` for `lossless`) carries that
value in its constructor, filled from the target's platform file; the
verdict is per target (2.3 rule 6).

The constructors grow with each key M0 adds: a key not listed here has no
Lean meaning yet.
-/

namespace RlmProofs

open Keys

/-- The mode name of the base contract, current before any level is entered
(#54). -/
def baseMode : ModeName := ""

/-- `tl` is the mode history of `σ` up to `h`: its changes are exactly σ's
`mode` events at or before `h`, in time order. Accrual over `[x, y)` with
`y ≤ h` reads only these. -/
def Keys.ModeTimeline.OfUpTo (tl : ModeTimeline) (σ : Trace) (h : Time) : Prop :=
  (∀ M t, t ≤ h → (σ.Has (.mode M) t ↔ (t, M) ∈ tl.changes)) ∧
  (∀ p ∈ tl.changes, p.1 ≤ h) ∧
  tl.changes.Pairwise (fun a b => a.1 ≤ b.1)

/-- A key judged up to a horizon over a mode timeline holds of the whole
run: at every horizon `h`, over the run's mode history up to `h`, starting
from the base contract. A run with infinitely many mode events before some
instant (a Zeno run) has no such history and meets this vacuously; no
realizer produces one. -/
def OverRun (σ : Trace) (P : ModeTimeline → Time → Prop) : Prop :=
  ∀ h, ∀ tl : ModeTimeline, tl.initial = baseMode → tl.OfUpTo σ h → P tl h

/-- A Fact: a measurement or a property of the target or the plant. Assumed
by theorems; a monitor checks it at run time (companion C1). -/
inductive Fact where
  /-- `pub.source_latency` at publisher `E` of node `N`. -/
  | sourceLatency (node : NodeName) (ep : EndpointName) (bound : Duration)
  /-- `count` and `created` on endpoint `E` of node `N`. -/
  | endpointCount (node : NodeName) (ep : EndpointName) (count : Nat) (created : Created)
  deriving Repr

/-- A Design value: a choice made to reach the goals. A theorem assumes what
the build realised, never the goal it serves. -/
inductive Design where
  /-- `qos.deadline` offered by publisher `E` of node `N`. -/
  | deadlineOffered (node : NodeName) (ep : EndpointName) (d : Duration)
  /-- A publisher's `min_rate`, as its window `1/f + tol`; `expected` gives
  the modes whose contract publishes the topic. -/
  | minRatePub (node : NodeName) (ep : EndpointName) (window : Duration)
      (expected : ModeName → Bool)
  /-- `modes.dwell { min, max }` on mode `M`. -/
  | dwell (mode : ModeName) (min : Duration) (max : Option Duration)
  /-- The launch file starts node `N`: its executor spins at some point.
  When it spins is a startup transient (proof plan P12), not this key. -/
  | nodeSpins (node : NodeName)

/-- A Requirement: the user's goal, a property every admissible run must
have. Concluded by theorems, never assumed. -/
inductive Requirement where
  /-- `sub.max_latency` at subscriber `E` of node `N`. -/
  | maxLatency (node : NodeName) (ep : EndpointName) (bound : Duration)
  /-- `links.<n>.max_transport`, over the endpoints that take across it. -/
  | maxTransport (takers : List (NodeName × EndpointName)) (bound : Duration)
  /-- `sub.max_publish_age` at subscriber `E` of node `N`. -/
  | maxPublishAge (node : NodeName) (ep : EndpointName) (bound : Duration)
  /-- `sub.max_outage`, with the subscriber's `max_latency` (what makes a
  take on time), the modes that expect the topic, and the target's
  discovery allowance. -/
  | maxOutage (node : NodeName) (ep : EndpointName) (maxLatency bound : Duration)
      (expected : ModeName → Bool) (allowance : Option Duration)
  /-- `topics.lossless` on topic `T`, with its subscribers and the target's
  discovery allowance. -/
  | lossless (topic : TopicName) (subs : List Subscriber) (allowance : Option Duration)
  /-- `qos.deadline` requested by subscriber `E` of node `N`. -/
  | deadlineRequested (node : NodeName) (ep : EndpointName) (d : Duration)
      (allowance : Option Duration)
  /-- A subscriber's `min_rate`, as its window `1/f + tol`. -/
  | minRateSub (node : NodeName) (ep : EndpointName) (window : Duration)
      (expected : ModeName → Bool)
  /-- `hazards.ftti` for hazard `H`, with the safe state's `settle`. -/
  | ftti (hazard : HazardName) (ftti settle : Duration)
  /-- `fault_reaction.within` for hazard `H`: each detecting subscriber's
  own bound, none where it states no `fault_reaction`. -/
  | reactionWithin (hazard : HazardName) (withinOf : NodeName → EndpointName → Option Duration)

/-- A Consequence: derived from the other kinds, never written. It carries
no meaning of its own beyond the derivation that produced it. -/
structure Consequence (α : Type) where
  key : String
  value : α

namespace Fact

/-- The fact's meaning over a whole run (4.3). -/
def Holds : Fact → Trace → Prop
  | .sourceLatency N E b, σ => SourceLatency σ N E b
  | .endpointCount N E c cr, σ => EndpointCount σ N E c cr

end Fact

namespace Design

/-- What the build realised, over a whole run (4.3). -/
def Realised : Design → Trace → Prop
  | .deadlineOffered N E d, σ => ∀ h, QosDeadlinePub σ N E d h
  | .minRatePub N E w ex, σ => OverRun σ fun tl h => MinRatePub σ tl ex N E w h
  | .dwell M mn mx, σ => ∀ h, Dwell σ M mn mx h
  | .nodeSpins N, σ => ∃ s, σ.Has (.spin N) s

end Design

namespace Requirement

/-- The requirement's meaning over a whole run (4.3). -/
def Holds : Requirement → Trace → Prop
  | .maxLatency N E b, σ => MaxLatency σ N E b
  | .maxTransport ts b, σ => MaxTransport σ ts b
  | .maxPublishAge N E b, σ => MaxPublishAge σ N E b
  | .maxOutage N E L O ex a, σ => OverRun σ fun tl h => MaxOutage σ tl ex N E L O a h
  | .lossless T subs a, σ => ∀ h, Lossless σ T subs a h
  | .deadlineRequested N E d a, σ => ∀ h, QosDeadlineSub σ N E d a h
  | .minRateSub N E w ex, σ => OverRun σ fun tl h => MinRateSub σ tl ex N E w h
  | .ftti H f s, σ => ∀ h, Ftti σ H f s h
  | .reactionWithin H w, σ => ∀ h, ReactionWithin σ H w h

end Requirement

/-- A contract's runtime content, split by kind. The main theorem is stated
over this: every fact holds and every design is realised, therefore every
requirement holds. -/
structure Obligations where
  facts : List Fact
  designs : List Design
  requirements : List Requirement

namespace Obligations

/-- What a run must satisfy for the theorem's premises: the facts and the
realised designs. -/
def Assumed (o : Obligations) (σ : Trace) : Prop :=
  (∀ f ∈ o.facts, f.Holds σ) ∧ (∀ d ∈ o.designs, d.Realised σ)

/-- What the theorem concludes. -/
def Guaranteed (o : Obligations) (σ : Trace) : Prop :=
  ∀ r ∈ o.requirements, r.Holds σ

end Obligations

end RlmProofs
