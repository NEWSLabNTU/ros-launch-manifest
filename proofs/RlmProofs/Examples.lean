import RlmProofs.Keys.Loss
import RlmProofs.Keys.Endpoint
import RlmProofs.Keys.Rates
import RlmProofs.Keys.Safety
import RlmProofs.Keys.Paths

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
      ⟨.take "planner" "scan" 0 1, 3000000⟩,
      ⟨.pub "lidar" "out" "/scan" 2 10000000, 10000000⟩,
      ⟨.take "planner" "scan" 0 2, 22000000⟩ ]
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

/-- `/scan` with its subscription created at 0, then the publisher stalls:
nothing after the take at 22 ms. From 25 ms the system is in `parked`, a mode
with no path publishing `/scan`, so outage stops accruing there. -/
def stall : FTrace where
  events :=
    [ ⟨.create "planner" "scan" 0, 0⟩,
      ⟨.pub "lidar" "out" "/scan" 1 0, 0⟩,
      ⟨.take "planner" "scan" 0 1, 3000000⟩,
      ⟨.pub "lidar" "out" "/scan" 2 10000000, 10000000⟩,
      ⟨.take "planner" "scan" 0 2, 22000000⟩,
      ⟨.mode "parked", 25000000⟩ ]
  horizon := 100000000

def running : ModeName → Bool := fun M => M == "run"

example : stall.Ordered := by decide

-- With every mode accruing, the open gap from 22 ms to the 100 ms horizon
-- is 78 ms of outage: within 80 ms, not within 50 ms.
example : MaxOutage stall.toTrace (modeTimeline stall "run") (fun _ => true)
    "planner" "scan" 12000000 80000000 none 100000000 :=
  (maxOutageB_iff ..).mp (by decide)

example : ¬ MaxOutage stall.toTrace (modeTimeline stall "run") (fun _ => true)
    "planner" "scan" 12000000 50000000 none 100000000 := fun h =>
  absurd ((maxOutageB_iff ..).mpr h) (by decide)

-- Only `run` accrues. The gaps are creation → 3 ms (3 ms), 3 → 22 ms
-- (19 ms) and 22 ms → the horizon, of which only 22 → 25 ms accrues (3 ms).
example : MaxOutage stall.toTrace (modeTimeline stall "run") running
    "planner" "scan" 12000000 19000000 none 100000000 :=
  (maxOutageB_iff ..).mp (by decide)

example : ¬ MaxOutage stall.toTrace (modeTimeline stall "run") running
    "planner" "scan" 12000000 18000000 none 100000000 := fun h =>
  absurd ((maxOutageB_iff ..).mpr h) (by decide)

/-- A subscription created at 0 whose first sample arrives at 30 ms, then
every 10 ms: the wait for the publisher to be matched. -/
def lateStart : FTrace where
  events :=
    [ ⟨.create "planner" "scan" 0, 0⟩,
      ⟨.pub "lidar" "out" "/scan" 1 29000000, 29000000⟩,
      ⟨.take "planner" "scan" 0 1, 30000000⟩,
      ⟨.pub "lidar" "out" "/scan" 2 39000000, 39000000⟩,
      ⟨.take "planner" "scan" 0 2, 40000000⟩ ]
  horizon := 45000000

-- The first gap is 30 ms. A 10 ms bound fails it with no allowance stated
-- (judged strictly from creation), and holds with a 20 ms allowance, which
-- applies to the first gap only.
example : ¬ MaxOutage lateStart.toTrace (modeTimeline lateStart "run") running
    "planner" "scan" 2000000 10000000 none 45000000 := fun h =>
  absurd ((maxOutageB_iff ..).mpr h) (by decide)

example : MaxOutage lateStart.toTrace (modeTimeline lateStart "run") running
    "planner" "scan" 2000000 10000000 (some 20000000) 45000000 :=
  (maxOutageB_iff ..).mp (by decide)

-- `lossless` on `/scan` in `stall`: both samples are taken on time against
-- 12 ms. Against 5 ms the second (taken 12 ms after its publish) is lost.
example : Lossless stall.toTrace "/scan" [⟨"planner", "scan", 12000000⟩] none 100000000 :=
  (losslessB_iff ..).mp (by decide)

example : ¬ Lossless stall.toTrace "/scan" [⟨"planner", "scan", 5000000⟩] none 100000000 :=
  fun h => absurd ((losslessB_iff ..).mpr h) (by decide)

-- Judged up to 14 ms, the second sample (published at 10 ms) is not yet
-- settled against 5 ms: it could still be taken on time.
example : Lossless stall.toTrace "/scan" [⟨"planner", "scan", 5000000⟩] none 14000000 :=
  (losslessB_iff ..).mp (by decide)

/-- `count: 2`: two instances of the subscription, created at 0; only
instance 0 ever takes. -/
def twoInstances : FTrace where
  events :=
    [ ⟨.create "planner" "scan" 0, 0⟩,
      ⟨.create "planner" "scan" 1, 0⟩,
      ⟨.pub "lidar" "out" "/scan" 1 0, 0⟩,
      ⟨.take "planner" "scan" 0 1, 1000000⟩,
      ⟨.pub "lidar" "out" "/scan" 2 10000000, 10000000⟩,
      ⟨.take "planner" "scan" 0 2, 11000000⟩ ]
  horizon := 20000000

-- Each instance is judged on its own (#55): the live instance 0 does not
-- hide the silent instance 1, whose first gap is the whole 20 ms.
example : ¬ MaxOutage twoInstances.toTrace (modeTimeline twoInstances "run") running
    "planner" "scan" 2000000 15000000 none 20000000 := fun h =>
  absurd ((maxOutageB_iff ..).mpr h) (by decide)

/-- `planner` first spins at 5 ms, after creating both instances. -/
def spun : FTrace where
  events := twoInstances.events ++ [⟨.spin "planner", 5000000⟩]
  horizon := 20000000

-- `count: 2, created: init` holds; `count: 1` is an over-count, `count: 3`
-- an under-count at the first spin.
example : EndpointCount spun.toTrace "planner" "scan" 2 .init :=
  (endpointCountB_iff ..).mp (by decide)

example : ¬ EndpointCount spun.toTrace "planner" "scan" 1 .init := fun h =>
  absurd ((endpointCountB_iff ..).mpr h) (by decide)

example : ¬ EndpointCount spun.toTrace "planner" "scan" 3 .init := fun h =>
  absurd ((endpointCountB_iff ..).mpr h) (by decide)

-- `deferred` bounds only the total: 3 allows the two instances.
example : EndpointCount spun.toTrace "planner" "scan" 3 .deferred :=
  (endpointCountB_iff ..).mp (by decide)

-- `lidar` publishes at 0 and 10 ms in `scan`. Judged up to 10 ms the
-- offered deadline of 10 ms holds and 9 ms does not; judged up to 30 ms the
-- open gap from 10 ms is already 20 ms long, so 10 ms fails: the silence is
-- caught while it lasts.
example : QosDeadlinePub scan.toTrace "lidar" "out" 10000000 10000000 :=
  (qosDeadlinePubB_iff ..).mp (by decide)

example : ¬ QosDeadlinePub scan.toTrace "lidar" "out" 9000000 10000000 := fun h =>
  absurd ((qosDeadlinePubB_iff ..).mpr h) (by decide)

example : ¬ QosDeadlinePub scan.toTrace "lidar" "out" 10000000 30000000 := fun h =>
  absurd ((qosDeadlinePubB_iff ..).mpr h) (by decide)

-- The subscriber in `stall` takes at 3 and 22 ms. With a 20 ms window,
-- min_rate holds up to 50 ms when only `run` accrues (the gap after 22 ms
-- accrues 3 ms before `parked`), and fails when every mode does (28 ms).
example : MinRateSub stall.toTrace (modeTimeline stall "run") running
    "planner" "scan" 20000000 50000000 :=
  (minRateSubB_iff ..).mp (by decide)

example : ¬ MinRateSub stall.toTrace (modeTimeline stall "run") (fun _ => true)
    "planner" "scan" 20000000 50000000 := fun h =>
  absurd ((minRateSubB_iff ..).mpr h) (by decide)

/-- A fault at 0, detected at 5 ms by `guard`'s subscriber, the reaction at 8 ms; the system enters
`stopped` at 9 ms and leaves it at 100 ms. -/
def brake : FTrace where
  events :=
    [ ⟨.fault "collision", 0⟩, ⟨.detect "collision" "guard" "scan" 0, 5000000⟩,
      ⟨.react "collision", 8000000⟩, ⟨.mode "stopped", 9000000⟩,
      ⟨.mode "slow", 100000000⟩ ]
  horizon := 200000000

-- With a 10 ms settle, the safe state is reached at 18 ms: a 20 ms FTTI
-- holds, a 15 ms one does not.
example : Ftti brake.toTrace "collision" 20000000 10000000 200000000 :=
  (fttiB_iff ..).mp (by decide)

example : ¬ Ftti brake.toTrace "collision" 15000000 10000000 200000000 := fun h =>
  absurd ((fttiB_iff ..).mpr h) (by decide)

-- The reaction follows the detection by 3 ms: the detecting subscriber's
-- within of 3 ms holds, 2 ms does not.
example : ReactionWithin brake.toTrace "collision" (fun _ _ => some 3000000) 200000000 :=
  (reactionWithinB_iff ..).mp (by decide)

example : ¬ ReactionWithin brake.toTrace "collision" (fun _ _ => some 2000000) 200000000 :=
  fun h => absurd ((reactionWithinB_iff ..).mpr h) (by decide)

-- `stopped` lasts 91 ms: a 50 ms minimum dwell holds, an 80 ms maximum does
-- not. `slow` is still open at the horizon after 100 ms, so its 150 ms
-- minimum is not yet decided while a 90 ms maximum is already broken.
example : Dwell brake.toTrace "stopped" 50000000 none 200000000 :=
  (dwellB_iff ..).mp (by decide)

example : ¬ Dwell brake.toTrace "stopped" 0 (some 80000000) 200000000 := fun h =>
  absurd ((dwellB_iff ..).mpr h) (by decide)

example : Dwell brake.toTrace "slow" 150000000 none 200000000 :=
  (dwellB_iff ..).mp (by decide)

example : ¬ Dwell brake.toTrace "slow" 0 (some 90000000) 200000000 := fun h =>
  absurd ((dwellB_iff ..).mpr h) (by decide)

-- `max_rate` on `lidar`, which publishes 10 ms apart: 100 events per second
-- (one per 10 ms) holds; 99 per second (one per 10.1 ms) does not.
example : MaxRatePub scan.toTrace "lidar" "out" 100 1000000000 :=
  (maxRatePubB_iff ..).mp (by decide)

example : ¬ MaxRatePub scan.toTrace "lidar" "out" 99 1000000000 := fun h =>
  absurd ((maxRatePubB_iff ..).mpr h) (by decide)

/-- A camera timer (period 10) triggers a `grab` that publishes 1; `detect`
is triggered by the image and publishes 2; `control`, on a timer of its own
(period 20, phase 5), reads the last detection and publishes 3. The control
tick at 5 comes before any detection, so it publishes 9 from nothing. -/
def pipeline : FTrace where
  events :=
    [ ⟨.tick "camera" "grab" 0, 0⟩, ⟨.release "camera" "grab" 0, 1⟩,
      ⟨.pub "camera" "out" "/image" 1 1, 2⟩, ⟨.emit "camera" "grab" 0 "out" 1, 2⟩,
      ⟨.tick "control" "loop" 0, 5⟩, ⟨.release "control" "loop" 0, 5⟩,
      ⟨.pub "control" "cmd" "/cmd" 9 5, 6⟩, ⟨.emit "control" "loop" 0 "cmd" 9, 6⟩,
      ⟨.take "detector" "image" 0 1, 7⟩, ⟨.release "detector" "detect" 0, 7⟩,
      ⟨.read "detector" "detect" 0 "image" 0 1, 7⟩,
      ⟨.pub "detector" "out" "/objects" 2 1, 9⟩, ⟨.emit "detector" "detect" 0 "out" 2, 9⟩,
      ⟨.take "control" "objects" 0 2, 9⟩,
      ⟨.tick "camera" "grab" 1, 10⟩,
      ⟨.tick "control" "loop" 1, 25⟩, ⟨.release "control" "loop" 1, 26⟩,
      ⟨.read "control" "loop" 1 "objects" 0 2, 26⟩,
      ⟨.pub "control" "cmd" "/cmd" 3 26, 28⟩, ⟨.emit "control" "loop" 1 "cmd" 3, 28⟩ ]
  horizon := 28

-- The control timer ticks every 20 from 5, released at most 1 late.
example : TimerPeriod pipeline.toTrace "control" "loop" 20 5 28 :=
  (timerPeriodB_iff _ _ _ _ (by decide) _ _).mp (by decide)

example : TimerJitter pipeline.toTrace "control" "loop" 1 28 :=
  (timerJitterB_iff ..).mp (by decide)

-- Its second release is late, so a jitter of 0 is not a fact of this run.
example : ¬ TimerJitter pipeline.toTrace "control" "loop" 0 28 := fun h =>
  absurd ((timerJitterB_iff ..).mpr h) (by decide)

-- The camera misses its second release: tick 1 at 10, nothing by 11.
example : ¬ TimerJitter pipeline.toTrace "camera" "grab" 1 28 := fun h =>
  absurd ((timerJitterB_iff ..).mpr h) (by decide)

-- And its third tick, at 20, never comes.
example : ¬ TimerPeriod pipeline.toTrace "camera" "grab" 10 0 28 := fun h =>
  absurd ((timerPeriodB_iff _ _ _ _ (by decide) _ _).mpr h) (by decide)

-- `detect` runs once per image, in 2 but not in 1.
example : InputTriggered pipeline.toTrace "detector" "detect" ["image"] :=
  (inputTriggeredB_iff ..).mp (by decide)

example : PathLatency pipeline.toTrace "detector" "detect" ["out"] 2 28 :=
  (pathLatencyB_iff ..).mp (by decide)

example : ¬ PathLatency pipeline.toTrace "detector" "detect" ["out"] 1 28 := fun h =>
  absurd ((pathLatencyB_iff ..).mpr h) (by decide)

-- `control` takes the detections too, but they do not trigger its loop.
example : ¬ InputTriggered pipeline.toTrace "control" "loop" ["objects"] := fun h =>
  absurd ((inputTriggeredB_iff ..).mpr h) (by decide)

example : ReadsLatest pipeline.toTrace "control" "loop" "objects" :=
  (readsLatestB_iff ..).mp (by decide)

/-- With a newer detection taken at 20, reading the old one at 26 is not
reading the latest. -/
def stale : FTrace := { pipeline with events := ⟨.take "control" "objects" 0 4, 20⟩ :: pipeline.events }

example : ¬ ReadsLatest stale.toTrace "control" "loop" "objects" := fun h =>
  absurd ((readsLatestB_iff ..).mpr h) (by decide)

-- The command at 28 carries the image: through the detection the loop read.
example : pipeline.toTrace.Carries 1 3 :=
  .step (m₁ := 2) (.step (m₁ := 1) .refl ⟨"detector", "detect", 0, "image", 0, "out", 7, 9, by
      simp [Trace.Has, FTrace.toTrace, pipeline]⟩)
    ⟨"control", "loop", 1, "objects", 0, "cmd", 26, 28, by
      simp [Trace.Has, FTrace.toTrace, pipeline]⟩

/-- A run with activations can be causal. -/
theorem pipeline_causal : pipeline.toTrace.Causal := by
  refine ⟨?_, ?_, ?_, ?_⟩
  · intro N P a t₁ t₂ h₁ h₂
    simp [Trace.Has, FTrace.toTrace, pipeline] at h₁ h₂
    rcases h₁ with ⟨⟨rfl, rfl, rfl⟩, rfl⟩ | ⟨⟨rfl, rfl, rfl⟩, rfl⟩ | ⟨⟨rfl, rfl, rfl⟩, rfl⟩ |
      ⟨⟨rfl, rfl, rfl⟩, rfl⟩ <;> simp_all
  · intro N P a E i m t h
    simp [Trace.Has, FTrace.toTrace, pipeline] at h
    rcases h with ⟨⟨rfl, rfl, rfl, rfl, rfl, rfl⟩, rfl⟩ | ⟨⟨rfl, rfl, rfl, rfl, rfl, rfl⟩, rfl⟩
    · exact ⟨⟨7, by decide, by simp [Trace.Has, FTrace.toTrace, pipeline]⟩,
        7, by decide, by simp [Trace.Has, FTrace.toTrace, pipeline]⟩
    · exact ⟨⟨26, by decide, by simp [Trace.Has, FTrace.toTrace, pipeline]⟩,
        9, by decide, by simp [Trace.Has, FTrace.toTrace, pipeline]⟩
  · intro N P a E m t h
    simp [Trace.Has, FTrace.toTrace, pipeline] at h
    rcases h with ⟨⟨rfl, rfl, rfl, rfl, rfl⟩, rfl⟩ | ⟨⟨rfl, rfl, rfl, rfl, rfl⟩, rfl⟩ |
      ⟨⟨rfl, rfl, rfl, rfl, rfl⟩, rfl⟩ | ⟨⟨rfl, rfl, rfl, rfl, rfl⟩, rfl⟩
    · exact ⟨⟨1, by decide, by simp [Trace.Has, FTrace.toTrace, pipeline]⟩, "/image", 1, by
        simp [Trace.Has, FTrace.toTrace, pipeline]⟩
    · exact ⟨⟨5, by decide, by simp [Trace.Has, FTrace.toTrace, pipeline]⟩, "/cmd", 5, by
        simp [Trace.Has, FTrace.toTrace, pipeline]⟩
    · exact ⟨⟨7, by decide, by simp [Trace.Has, FTrace.toTrace, pipeline]⟩, "/objects", 1, by
        simp [Trace.Has, FTrace.toTrace, pipeline]⟩
    · exact ⟨⟨26, by decide, by simp [Trace.Has, FTrace.toTrace, pipeline]⟩, "/cmd", 26, by
        simp [Trace.Has, FTrace.toTrace, pipeline]⟩
  · intro N₁ P₁ a₁ E₁ N₂ P₂ a₂ E₂ m t₁ t₂ h₁ h₂
    simp [Trace.Has, FTrace.toTrace, pipeline] at h₁ h₂
    rcases h₁ with ⟨⟨rfl, rfl, rfl, rfl, rfl⟩, rfl⟩ | ⟨⟨rfl, rfl, rfl, rfl, rfl⟩, rfl⟩ |
      ⟨⟨rfl, rfl, rfl, rfl, rfl⟩, rfl⟩ | ⟨⟨rfl, rfl, rfl, rfl, rfl⟩, rfl⟩ <;> simp_all

end RlmProofs.Examples
