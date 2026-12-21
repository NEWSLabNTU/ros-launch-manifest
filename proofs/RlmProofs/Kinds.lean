import RlmProofs.Keys.Latency
import RlmProofs.Keys.Outage
import RlmProofs.Keys.Loss
import RlmProofs.Keys.Endpoint
import RlmProofs.Keys.Rates
import RlmProofs.Keys.Paths
import RlmProofs.Keys.Safety

/-!
# Value kinds

Every value a contract carries has one kind (contract-semantics.md 2.1): a
Requirement is the user's goal, a Design a choice made to reach it, a Fact a
measurement or a property of the platform or plant, and a Consequence is
derived from the others.

Each kind is a **closed** type: one constructor per key 4.3 defines for that
kind, carrying the key's stated values as data (numbers, names, lists of modes or
of subscribers), and the key's meaning is computed from them by its
definition in `Keys/`. No constructor takes a predicate or a function, so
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
from the base contract. On a well-formed run that history exists at every
horizon (`exists_ofUpTo`), so this is never vacuous. -/
def OverRun (σ : Trace) (P : ModeTimeline → Time → Prop) : Prop :=
  ∀ h, ∀ tl : ModeTimeline, tl.initial = baseMode → tl.OfUpTo σ h → P tl h

/-- The mode events before `n`, as an ordered list: exists for every `n` when
at most one mode is entered per instant. Time is `Nat`, so only finitely
many instants lie below `n`. -/
theorem exists_modesBelow (σ : Trace) (one : σ.OneModePerInstant) (n : Nat) :
    ∃ cs : List (Time × ModeName),
      (∀ M t, t < n → (σ.Has (.mode M) t ↔ (t, M) ∈ cs)) ∧
      (∀ p ∈ cs, p.1 < n) ∧ cs.Pairwise (fun a b => a.1 ≤ b.1) := by
  induction n with
  | zero => exact ⟨[], fun _ _ h => absurd h (Nat.not_lt_zero _), by simp, List.Pairwise.nil⟩
  | succ n ih =>
    obtain ⟨cs, hiff, hlt, hpw⟩ := ih
    by_cases hm : ∃ M, σ.Has (.mode M) n
    · obtain ⟨M, hM⟩ := hm
      refine ⟨cs ++ [(n, M)], fun M' t ht => ?_, fun p hp => ?_, ?_⟩
      · rcases Nat.lt_succ_iff_lt_or_eq.mp ht with ht | rfl
        · rw [hiff M' t ht]
          constructor
          · intro h; exact List.mem_append_left _ h
          · intro h
            rcases List.mem_append.mp h with h | h
            · exact h
            · simp at h; exact absurd h.1 (Nat.ne_of_lt ht)
        · constructor
          · intro h
            rw [one M' M t h hM]
            exact List.mem_append_right _ (List.mem_singleton.mpr rfl)
          · intro h
            rcases List.mem_append.mp h with h | h
            · exact absurd (hlt _ h) (Nat.lt_irrefl _)
            · simp at h; rw [h]; exact hM
      · rcases List.mem_append.mp hp with h | h
        · exact Nat.lt_succ_of_lt (hlt p h)
        · simp at h; rw [h]; exact Nat.lt_succ_self n
      · refine List.pairwise_append.mpr ⟨hpw, List.pairwise_singleton _ _, fun a ha b hb => ?_⟩
        simp at hb; rw [hb]; exact Nat.le_of_lt (hlt a ha)
    · refine ⟨cs, fun M' t ht => ?_, fun p hp => Nat.lt_succ_of_lt (hlt p hp), hpw⟩
      rcases Nat.lt_succ_iff_lt_or_eq.mp ht with ht | rfl
      · exact hiff M' t ht
      · constructor
        · intro h; exact absurd ⟨M', h⟩ hm
        · intro h; exact absurd (hlt _ h) (Nat.lt_irrefl _)

/-- On a run with at most one mode entry per instant, the mode history up to
any horizon exists, so `OverRun` is never vacuous. -/
theorem exists_ofUpTo (σ : Trace) (one : σ.OneModePerInstant) (h : Time) :
    ∃ tl : ModeTimeline, tl.initial = baseMode ∧ tl.OfUpTo σ h := by
  obtain ⟨cs, hiff, hlt, hpw⟩ := exists_modesBelow σ one (h + 1)
  exact ⟨⟨baseMode, cs⟩, rfl, fun M t ht => hiff M t (Nat.lt_succ_of_le ht),
    fun p hp => Nat.le_of_lt_succ (hlt p hp), hpw⟩

/-- A Fact: a measurement or a property of the target or the plant. Assumed
by theorems; a monitor checks it at run time (companion C1). -/
inductive Fact where
  /-- `pub.source_latency` at publisher `E` of node `N`. -/
  | sourceLatency (node : NodeName) (ep : EndpointName) (bound : Duration)
  /-- `count` and `created` on endpoint `E` of node `N`. -/
  | endpointCount (node : NodeName) (ep : EndpointName) (count : Nat) (created : Created)
  /-- A timer path's release jitter on this target (`measured.timers`). -/
  | timerJitter (node : NodeName) (path : PathName) (jitter : Duration)
  /-- `paths.reads`: path `P` reads the sampled subscription `E`. -/
  | reads (node : NodeName) (path : PathName) (ep : EndpointName)
  deriving Repr, DecidableEq

/-- Which fact, without its value: what an analysis asks for, and what a gap
report names. One constructor per `Fact` constructor. -/
inductive FactKey where
  | sourceLatency (node : NodeName) (ep : EndpointName)
  | endpointCount (node : NodeName) (ep : EndpointName)
  | timerJitter (node : NodeName) (path : PathName)
  | reads (node : NodeName) (path : PathName) (ep : EndpointName)
  deriving Repr, DecidableEq

/-- A Design value: a choice made to reach the goals. A theorem assumes what
the build realised, never the goal it serves. -/
inductive Design where
  /-- `qos.deadline` offered by publisher `E` of node `N`. -/
  | deadlineOffered (node : NodeName) (ep : EndpointName) (d : Duration)
  /-- A publisher's `min_rate`, as its window `1/f + tol`; `expected` gives
  the modes whose contract publishes the topic. -/
  | minRatePub (node : NodeName) (ep : EndpointName) (window : Duration)
      (expected : List ModeName)
  /-- A publisher's `max_rate`, `n` events per `d` nanoseconds (#58). -/
  | maxRatePub (node : NodeName) (ep : EndpointName) (n : Nat) (d : Duration)
  /-- `modes.dwell { min, max }` on mode `M`. -/
  | dwell (mode : ModeName) (min : Duration) (max : Option Duration)
  /-- The launch file starts node `N`: its executor spins at some point.
  When it spins is a startup transient (proof plan P12), not this key. -/
  | nodeSpins (node : NodeName)
  /-- `trigger.timer.period` on path `P`. The phase is not stated, so some
  phase holds. -/
  | timerPeriod (node : NodeName) (path : PathName) (period : Duration)
  /-- `trigger.input` on path `P`, without `sync:`. -/
  | inputTriggered (node : NodeName) (path : PathName) (ins : List EndpointName)
  deriving Repr, DecidableEq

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
  take on time), the modes whose contract publishes the topic (`baseMode`
  among them where the base contract does), and the target's discovery
  allowance. -/
  | maxOutage (node : NodeName) (ep : EndpointName) (maxLatency bound : Duration)
      (expected : List ModeName) (allowance : Option Duration)
  /-- `topics.lossless` on topic `T`, with its subscribers and the target's
  discovery allowance. -/
  | lossless (topic : TopicName) (subs : List Subscriber) (allowance : Option Duration)
  /-- `qos.deadline` requested by subscriber `E` of node `N`. -/
  | deadlineRequested (node : NodeName) (ep : EndpointName) (d : Duration)
      (allowance : Option Duration)
  /-- A subscriber's `min_rate`, as its window `1/f + tol`. -/
  | minRateSub (node : NodeName) (ep : EndpointName) (window : Duration)
      (expected : List ModeName)
  /-- A subscriber's `max_rate`, `n` events per `d` nanoseconds (#58). -/
  | maxRateSub (node : NodeName) (ep : EndpointName) (n : Nat) (d : Duration)
  /-- `hazards.ftti` for hazard `H`, with the safe state's `settle`. -/
  | ftti (hazard : HazardName) (ftti settle : Duration)
  /-- `fault_reaction.within` for hazard `H`: each detecting subscriber
  `(node, endpoint)` that states `fault_reaction`, with its own bound. -/
  | reactionWithin (hazard : HazardName) (withins : List (NodeName × EndpointName × Duration))
  /-- `paths.<p>.max_latency` on a node path, over its outputs. -/
  | pathLatency (node : NodeName) (path : PathName) (outs : List EndpointName) (bound : Duration)
  deriving Repr, DecidableEq

/-- The modes listed: the predicate the outage-type keys accrue in. -/
def expectedIn (ms : List ModeName) : ModeName → Bool := fun M => ms.contains M

/-- The first stated `within` of a subscriber, none where it states none. -/
def withinIn (ws : List (NodeName × EndpointName × Duration)) (N : NodeName) (E : EndpointName) :
    Option Duration :=
  (ws.find? fun (n, e, _) => n == N && e == E).map fun (_, _, w) => w

/-- A Consequence: derived from the other kinds, never written. It carries
no meaning of its own beyond the derivation that produced it. -/
structure Consequence (α : Type) where
  key : String
  value : α

namespace Fact

def key : Fact → FactKey
  | .sourceLatency N E _ => .sourceLatency N E
  | .endpointCount N E _ _ => .endpointCount N E
  | .timerJitter N P _ => .timerJitter N P
  | .reads N P E => .reads N P E

/-- The fact's meaning over a whole run (4.3). -/
def Holds : Fact → Trace → Prop
  | .sourceLatency N E b, σ => SourceLatency σ N E b
  | .endpointCount N E c cr, σ => EndpointCount σ N E c cr
  | .timerJitter N P J, σ => ∀ h, TimerJitter σ N P J h
  | .reads N P E, σ => ReadsLatest σ N P E

end Fact

namespace Design

/-- What the build realised, over a whole run (4.3). -/
def Realised : Design → Trace → Prop
  | .deadlineOffered N E d, σ => ∀ h, QosDeadlinePub σ N E d h
  | .minRatePub N E w ex, σ => OverRun σ fun tl h => MinRatePub σ tl (expectedIn ex) N E w h
  | .maxRatePub N E n d, σ => MaxRatePub σ N E n d
  | .dwell M mn mx, σ => ∀ h, Dwell σ M mn mx h
  | .nodeSpins N, σ => ∃ s, σ.Has (.spin N) s
  | .timerPeriod N P T, σ => ∃ φ, ∀ h, TimerPeriod σ N P T φ h
  | .inputTriggered N P ins, σ => InputTriggered σ N P ins

end Design

namespace Requirement

/-- The requirement's meaning over a whole run (4.3). -/
def Holds : Requirement → Trace → Prop
  | .maxLatency N E b, σ => MaxLatency σ N E b
  | .maxTransport ts b, σ => MaxTransport σ ts b
  | .maxPublishAge N E b, σ => MaxPublishAge σ N E b
  | .maxOutage N E L O ex a, σ => OverRun σ fun tl h => MaxOutage σ tl (expectedIn ex) N E L O a h
  | .lossless T subs a, σ => ∀ h, Lossless σ T subs a h
  | .deadlineRequested N E d a, σ => ∀ h, QosDeadlineSub σ N E d a h
  | .minRateSub N E w ex, σ => OverRun σ fun tl h => MinRateSub σ tl (expectedIn ex) N E w h
  | .maxRateSub N E n d, σ => MaxRateSub σ N E n d
  | .ftti H f s, σ => ∀ h, Ftti σ H f s h
  | .reactionWithin H ws, σ => ∀ h, ReactionWithin σ H (withinIn ws) h
  | .pathLatency N P outs L, σ => ∀ h, PathLatency σ N P outs L h

end Requirement

/-- A contract's runtime content, split by kind. The main theorem is stated
over this: every fact holds and every design is realised, therefore every
requirement holds. -/
structure Obligations where
  /-- The contract's levels (`modes:`), the only modes a run may enter. A
  contract with no levels has none, and its runs no mode entries. -/
  modes : List ModeName
  facts : List Fact
  designs : List Design
  requirements : List Requirement

namespace Obligations

/-- What a run must satisfy for the theorem's premises: it is well-formed
(one publish per message, one mode entry per instant, no effect before its
cause), it enters only the
contract's own levels, its facts hold and its designs are realised. The
levels matter as much: a run that entered a mode in no key's list would stop
every outage clock for good and meet every `max_outage`. Well-formedness is what makes every whole-run
meaning non-vacuous (`exists_ofUpTo`): without it a run with no mode history
would meet every outage-type requirement for free, and a refusal could never
be justified by one. -/
def Assumed (o : Obligations) (σ : Trace) : Prop :=
  σ.WellFormed ∧ (∀ M t, σ.Has (.mode M) t → M ∈ o.modes) ∧
    (∀ f ∈ o.facts, f.Holds σ) ∧ (∀ d ∈ o.designs, d.Realised σ)

/-- What the theorem concludes. -/
def Guaranteed (o : Obligations) (σ : Trace) : Prop :=
  ∀ r ∈ o.requirements, r.Holds σ

end Obligations

end RlmProofs
