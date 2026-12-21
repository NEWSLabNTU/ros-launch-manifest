import RlmProofs.Trace

/-!
# Finite traces: the executable model

A `Trace` is a set of timed events, possibly infinite, and the 4.3
definitions are predicates over it. The executable model works on a finite
prefix instead: a list of timed events and the instant `horizon` up to which
the list is complete. Each key's checker over a finite trace is a `Bool`
function, proved equal to the key's predicate on the set the list denotes.
That equality is what lets a differential test (nano-ros C6, play_launch's
analysis) run the Lean definitions instead of trusting a second copy.

Every timing requirement of 4.3 is a safety property over time: a violation
shows up in a finite prefix. So judging the prefix up to `horizon` is
judging the run up to that instant, and nothing a later event does can undo
a violation already seen.
-/

namespace RlmProofs

/-- A finite prefix of a run: its events, and the instant up to which the
list holds every event of the run. -/
structure FTrace where
  events : List TimedEvent
  horizon : Time
  deriving Repr

namespace FTrace

/-- The set of events a finite trace denotes. -/
def toTrace (ft : FTrace) : Trace := fun te => te ∈ ft.events

/-- Every listed event is at or before the horizon. -/
def Complete (ft : FTrace) : Prop := ∀ te ∈ ft.events, te.t ≤ ft.horizon

instance (ft : FTrace) : Decidable ft.Complete := by
  unfold Complete; exact inferInstance

end FTrace

namespace Event


/-- The fields of a `take` event. -/
def takeOf? : Event → Option (NodeName × EndpointName × Nat × MsgId)
  | .take N E i m => some (N, E, i, m)
  | _ => none

/-- The fields of a `create` event. -/
def createOf? : Event → Option (NodeName × EndpointName × Nat)
  | .create N E i => some (N, E, i)
  | _ => none

end Event

end RlmProofs
