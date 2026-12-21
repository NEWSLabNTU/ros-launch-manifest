import RlmProofs.Keys.Latency

/-!
# The executable model on small traces

Each checker runs by `decide` in the kernel, and its `_iff` theorem carries
the verdict to the key's predicate. These are the shape a differential test
takes: a trace in, a verdict out, with the verdict proved to mean the 4.3
definition.
-/

namespace RlmProofs.Examples

open Keys

/-- A 10 ms timer publishes on `/scan` at 0 and 10 ms; the subscriber takes
the first sample after 3 ms and the second after 12 ms. -/
def scan : FTrace where
  events :=
    [ ⟨.pub "lidar" "out" "/scan" 1 0, 0⟩,
      ⟨.take "planner" "scan" 1, 3000000⟩,
      ⟨.pub "lidar" "out" "/scan" 2 10000000, 10000000⟩,
      ⟨.take "planner" "scan" 2, 22000000⟩ ]
  horizon := 30000000

example : scan.Complete := by decide

-- Both takes are within 12 ms of their publish, the second not within 5 ms.
example : MaxLatency scan.toTrace "planner" "scan" 12000000 :=
  (maxLatencyB_iff ..).mp (by decide)

example : ¬ MaxLatency scan.toTrace "planner" "scan" 5000000 := fun h =>
  absurd ((maxLatencyB_iff ..).mpr h) (by decide)

-- The timer stamps its own output when it publishes: no source latency.
example : SourceLatency scan.toTrace "lidar" "out" 0 :=
  (sourceLatencyB_iff ..).mp (by decide)

example : MaxPublishAge scan.toTrace "planner" "scan" 0 :=
  (maxPublishAgeB_iff ..).mp (by decide)

end RlmProofs.Examples
