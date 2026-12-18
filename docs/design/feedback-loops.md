# Feedback loops: a requirement on a cycle, and how it is analysed and monitored

**Status (2026-12-19): decided; the rlm part is implemented in v0.3.52** (`derive`'s `loop_path`, `SkippedChain::cycles`, `causal-dag`'s naming, `loop-ends`). play_launch's parity follows at its bump; the RFC-0155 amendments are nano-ros's. Proposed by the play_launch session at the user's
direction; the user approved the design in that session and asked for its implementation. nros 142 reviewed it
as RFC-0155's owner on 2026-12-19 and agreed, with changes folded in below: the immediate-forward meaning in
rule 1, the three refinements of amendment 1, and additions to amendments 2 and 3. nros 142 writes the three
RFC-0155 amendments in a nano-ros docs PR. Any rlm tag that implements this needs the user's approval before
nano-ros takes it.

Related:
- nano-ros RFC-0151 (the real-time compiler), RFC-0154 (end-to-end chain guarantees), RFC-0155 (schedulable
  items), all read from nano-ros main on 2026-12-18;
- [shared-timing-analysis.md](shared-timing-analysis.md), the split between rlm and the realizers;
- [dynamic.md](dynamic.md), each timing key as a trace property;
- ros-launch-manifest#20 (mid-route reads in `derive`, intra-node state).

## 1. Problem

An event chain is a requirement between two ends, and its route is derived over the data-flow graph. Routes
are acyclic: rlm's `derive` reports `ChainSkip::Cycle` for a chain whose route meets a cycle, and play_launch's
`critical_path` cuts a cycle at a depth-first walk's back edges. The `causal-dag` rules accept a cycle only
when one of its edges is `sampled: true`, and then the edge is simply removed from the graph.

So the data in a feedback loop flows, but no contract can state a timing requirement on the loop itself. Such
loops are common in real systems:

- **State-estimator feedback.** In Autoware's localization, NDT scan matching takes the EKF's pose as its
  initial guess (`ndt_scan_matcher`'s `ekf_pose_with_covariance` input, interpolated between two received poses
  and refused past `initial_pose_timeout_sec`, default 1 s). The EKF fuses NDT's pose as a measurement and
  absorbs measurement delay up to `extend_state_step` predict steps (default 50). Each parameter bounds the age
  of the data on one edge of the loop. Neither bounds the loop as a whole.
- **Sensor parameter control.** An exposure or frame-rate controller reads images, computes a command, and the
  camera driver applies it to a later frame. On NVIDIA's Argus stack an exposure change is reported to take
  effect after about 4 to 5 frames. The requirement is on the round trip.
- **Control through the plant.** `ros2_control`'s read, update, write cycle, or Nav2's controller with
  odometry, closes the loop through the physical robot. The software path is acyclic (sensor to actuator) and
  an ordinary event chain already states it. A cycle appears in the software graph only when a simulator
  stands in for the plant.

The first two kinds are loops closed in software. They need a new meaning; the third does not.

## 2. Terms, from the literature

| Term | Meaning here | Source |
| --- | --- | --- |
| delay element | an edge where the consumer does not run per message: a sampled read (`sampled: true` with `reads:`), read on the reader's own release | Lustre's unit delay (`pre`, `fby`); Simulink's nondirect-feedthrough blocks (Unit Delay) |
| algebraic loop | a cycle with no delay element: every hop is triggered | Simulink; Lustre calls it an instantaneous cycle, Lingua Franca a causality loop |
| release cycle | a strongly connected component of RFC-0155 D3's release relation; an algebraic loop is one | RFC-0155 D3, D10 case 1 |
| feedback loop | a cycle in the data-flow relation that holds at least one sampled edge | this note |
| loop latency L | the time from a publication of a topic X on the loop to the first later publication of X that depends causally on it | input-output delay (Cervin); maximum allowable delay, MAD (networked control) |
| jitter J | the spread of L over the loop's traversals | Cervin et al., jitter margin |
| longest gap | the longest time between two publications of X | maximum allowable transfer interval, MATI (networked control) |
| weakly-hard bound | at most `max` misses in any `in` consecutive traversals, at most `max_consecutive` in a row | Bernat et al. 2001; Maggio et al., ECRTS 2020, tie consecutive misses to control stability |

Every tool in this survey refuses an algebraic loop and accepts a cycle that crosses a delay. The
cause-effect chain literature (Becker et al. 2017, Günzel et al. 2021 and 2023, Teper et al. 2022) assumes
acyclic chains, and at least one Autoware timing study names feedback loops as a case existing ROS 2 chain
models do not represent.

## 3. The requirement: no new key

A feedback loop is stated as an event chain whose `trigger.input` and `output` are the same single topic:

```yaml
event_chains:
  localization.loop:
    trigger: { input: [/localization/ekf/pose] }
    output: [/localization/ekf/pose]
    max_latency: 300ms        # loop latency L
    max_jitter: 50ms          # J
    miss: { max: 1, in: 10, max_consecutive: 1 }
nodes:
  ndt:
    sub:
      initial: { sampled: true, max_outage: 100ms }   # the longest gap
```

(Topic names are shortened for readability.)

Rules:

1. **Meaning.** `max_latency` bounds the time from any publication of X, m, to the first later publication of
   X that depends causally on m **or on any newer publication of X**, over at least one hop. This is Günzel et
   al.'s immediate-forward reading: it means the same as the data age of X's information at its
   republication.
   - Why not the plain reading ("the first later publication that depends on m"): a loop's delay element is
     usually a `latest` read. When the reader is slower than the writer, some publications of X are overwritten
     and never read, no later X depends on them, and the plain property fails on a healthy system. The
     immediate-forward reading holds under overwrite and needs no no-loss premise, and a run-time monitor can
     judge it.
   - Where the loop's delay element is a `queue` read with RFC-0150 S3.R7's no-overwrite verdict, every
     publication is read and the plain reading holds as well. Günzel et al. (ECRTS 2023) show that the maximum
     reaction time and the maximum data age are then equal, so one bound answers both.
2. **One topic.** A loop chain has exactly one input topic, equal to its one output. Equal ends with more than
   one topic are refused.
3. **No route selector.** An event chain is routed inside its contract's launch scope, which already keeps a
   localization contract from seeing the cycle that runs through planning and a simulator. Where one scope
   holds several cycles through X, the bound is the worst over them. A selector key can be added later if a
   real case needs one.
4. **Every other chain key applies unchanged**: `max_jitter`, `miss`, availability, and per-mode scoping.
5. **What the contract does not state.** A bound counted in iterations (frames) is the duration divided by the
   period, so it is derived. Stability needs a model of the plant, which is outside the contract; the contract
   carries the L, J and miss bounds a control design produces.

All three timing quantities of section 2 therefore map onto primitive keys that already exist:
`max_latency`, `max_jitter`, and `max_outage` on the loop's subscriber (`max_outage` is a subscriber's key,
the longest time with no on-time take).

**Compatibility.** A chain with equal ends has no defined meaning today. The implementation must check what
the current code does with one (probably a zero-length route, or `ChainSkip::Cycle`) and warn once on any
existing contract that has one, since its meaning changes.

## 4. Static analysis, at the three levels of RFC-0155 D9

**Well-formedness.** The build finds every strongly connected component of the release relation. Each is
refused as an algebraic loop (RFC-0155 D10 case 1), with a diagnostic naming its nodes and topics, unless an
edge on it carries a stated rate. A cycle in the data-flow relation with a sampled edge is a feedback loop and
is well formed. Its release relation is acyclic, so the arrival and response-time fixed point (RFC-0154 D7)
never runs around it: **a well-formed feedback loop adds no fixed point and no convergence question.**

**Per item.** Unchanged.

**Per chain.**
- **Route** (`routes`, L2). The publisher of X is split into a source copy and a sink copy, so the route is a
  path that traverses the loop exactly once, with at least one hop. That satisfies RFC-0155 D9's rule that the
  chain level never unrolls a cycle past its iteration bound: a loop chain's bound is 1 by construction.
- **Composition** (`chain-compose`, RFC-0154 D5), unchanged:
  - the stimulus (X's publication) is charged 0, as for any chain;
  - a sampled hop costs one reader period plus jitter (M2), or the producer's R⁺ under P-precedence;
  - a triggering hop costs δ⁺ + R⁺ of the reader;
  - a transport hop inside an image is charged as items, and a crossing between images is a cut (one maximum
    inter-arrival time plus one response time of the crossing).
- Each path on the ring is charged exactly once (X's publisher at the end, not at the start), so for a fixed
  realization L does not depend on which topic of the loop is chosen as X.
- **Verdict.** Bounded, Unbounded or Unanalysable (RFC-0154 D1), with the same missing-fact report.
- **Certificate.** The vertex split happens at L2, before composition, so RFC-0154 D8's certificate covers the
  loop chain as it covers any other. L depends on where the precedence cut falls (section 5 item 1), so the
  certificate records the cut it was computed under.

**Whole system.** A loop chain is one more chain in the conjunction. The item table is per mode (RFC-0155 D10
case 10), so a loop exists only in the modes where its edges carry data.

**What each key gets statically:**

| Key | Static bound | Strength |
| --- | --- | --- |
| `max_latency` | `chain-compose` over one traversal | full |
| `max_jitter` | L⁺ − L⁻, which needs the best-case response R⁻ | weak: R⁻ is 0 until a best-case analysis exists, so J is bounded only by L |
| `max_outage` on X's subscriber | X's publisher's release model (RFC-0155 D2's `max_gap`) | full |
| `miss` | routed statically, judged by the realizer | as for any chain |
| loss | a `latest` read overwrites by design; a `queue` read on a loop needs RFC-0150 S3.R7's no-overwrite verdict | as for any chain |

**Rules.**
- The release-cycle refusal gets a diagnostic of its own (proposed `RLM-release-cycle`), naming the cycle. It
  replaces the silent `ChainSkip::Cycle`: a chain skipped for a cycle is reported, never dropped.
- `causal-dag` and `causal-dag-global` keep their ids and their meaning; their message uses the standard term
  ("an algebraic loop: a cycle with no delay element").

## 5. Amendments asked of RFC-0155

Agreed by nros 142 on 2026-12-19, with the refinements below; nros 142 writes them into RFC-0155.

1. **D10 case 12, precedence on a data-flow cycle.** The RFC says such a cycle has no precedence order and asks
   for a stated rank. The rank is derived instead, in line with the user's direction on #6848 that no author
   sets a rank by hand:
   - (a) **The cut falls on a sampled edge.** A surviving data-flow cycle always has one, since an all-triggering
     cycle is refused under case 1, and precedence is a question only between co-released items (on a
     triggering edge the consumer's release already orders it). Walking the ring from X's publisher, the cut is
     the last sampled edge before the walk returns to X; every other co-released pair on the ring is ordered
     topologically from X. The edge that returns into X's publisher may itself be a triggering edge, which is
     why the cut is not simply that edge.
   - (b) **With no loop chain declared**, the build does not ask for a rank either. It cuts at a sampled edge
     chosen by the same walk, from the cycle's lowest item key, and reports the edge it cut and the M2 that edge
     pays.
   - (c) **Two loop chains on one cycle** with different X may disagree on the cut. The build takes the cut of
     the chain with the least slack and reports the age that cut adds to the other chain, as
     `placement_is_unauthored` does. It never refuses for this.

   Consequence: L depends on the realization, since the cut decides which hop pays the full period, and the
   certificate records the cut (section 4).
2. **D9, "a feedback loop that crosses images stays refused (RFC-0154 D7)".** That holds for a release cycle.
   New wording: "a release cycle that crosses images stays refused (RFC-0154 D7)". A data-flow loop crossing
   images is bounded through RFC-0154 D7's cut theorem only if every crossing's publisher has a stated maximum
   inter-arrival time. Without one the verdict is Unanalysable, naming that key, not refused.
3. **D10 case 1.** The rule accepts a cycle that is rate-limited or carries a stated iteration bound, and then
   says no statement other than a rate fixes it. Ruled: keep the rate only. Two consequences:
   - case 1's strongly connected component is "of the release relation", not "of the item graph", which has
     two relations since D3;
   - D9's "the chain level never unrolls a cycle past its stated iteration bound (D10 case 1)" becomes "a loop
     chain traverses its cycle once (the route's vertex split)", since case 1 no longer has an iteration
     bound.

## 6. Monitoring and enforcement at run time

The trace property, in [dynamic.md](dynamic.md)'s notation:

    □ (pub_X(m) → ◇_[0, max_latency] pub_X(m′)),  m′ derived over at least one hop from m or from a
                                                    publication of X newer than m

The monitor judges the immediate-forward reading of rule 1: an overwritten publication is answered by the
first republication that carries any newer one.

**play_launch (Linux).**
- **Loop latency.** A node on the loop usually re-stamps its output (the EKF does), so the stamp-based
  `max-latency-runtime` cannot follow the loop. play_launch's data-age tracker (phase 88 C3) can: it carries an
  origin along carried and attributed sampled hops, and today an origin that returns to a topic it passed starts
  anew there. Recording the elapsed time at that restart is a loop-latency sample. Sampled hops are attributed
  by estimate, so the sample's premise is measured and estimated, not proved. It is therefore logged
  (`latency-unverified`), never a violation, and `--enforce-rules strict` does not fail on it. Where every node
  on the loop re-sends a stamp it took, the sample is exact and the bound is judged.
- **Jitter, gap, misses** reuse the existing monitors on the loop chain's samples: `max-jitter-runtime`,
  `outage-runtime`, `miss-window-runtime` and `miss-consecutive-runtime`.
- **Enforcement** is through the schedule: chain-aware ranking treats the loop chain as any chain, the derived
  precedence of section 5 item 1 orders it, and a reservation can isolate a coupled group (RFC-0154 D6).

**nano-ros (RTOS).** A loop chain is one more route monitor row. The route monitor reads the sample's stamp, so it
is exact only where no node on the loop re-stamps; a re-stamping node breaks it as on Linux. nano-ros settles
this when it builds the monitor row (section 9 step 4). A violation releases a `reaction` item (RFC-0155 D3); the action on a miss is
the realization's (`miss` in the platform file).

## 7. What stays out

- **Exact jitter** needs R⁻; it becomes a full bound once a best-case analysis exists.
- **Exact loop latency at run time on Linux** needs the nodes on the loop to carry a stamp.
- **Stability** needs a model of the plant.
- **A loop inside one node** (a timer reading state its own callback wrote) has no topic to name it by. That
  is ros-launch-manifest#20.

## 8. Ownership

Following [shared-timing-analysis.md](shared-timing-analysis.md) and RFC-0154 D11:

| Piece | Owner |
| --- | --- |
| equal-ends meaning, the vertex split in `routes`, the release-cycle refusal and its diagnostic, `chain-compose` unchanged | rlm (L2) |
| derived precedence from the loop's cut, the route monitor row | nano-ros (L3, L4) |
| the same route rule in `critical_path`, the loop-latency sample from the data-age tracker, reuse of the existing monitors | play_launch |

## 9. Order

1. This note, reviewed by nano-ros, and the three amendments of section 5 ruled on RFC-0155.
2. rlm: the equal-ends meaning, the vertex split and the release-cycle diagnostic in `derive`, with the
   compatibility warning of section 3. A tag, approved by the user before nano-ros takes it.
3. play_launch: `critical_path` parity (a test that both derivations route the same loop the same way), then
   the run-time loop-latency sample.
4. nano-ros: precedence from the cut, and the monitor row.

## References

- M. Pouzet, causality analysis in Lustre, MPRI course notes:
  https://www.di.ens.fr/~pouzet/cours/mpri/cours-static-7/causality.pdf
- MathWorks, Algebraic Loop Concepts: https://www.mathworks.com/help/simulink/ug/algebraic-loops.html
- E. A. Lee, Time in Lingua Franca: https://ptolemy.berkeley.edu/~eal/cps/lectures/04_TimeInLinguaFranca.pdf
- A. Cervin et al., the jitter margin: https://lup.lub.lu.se/search/files/6014445/625646.pdf
- W. P. M. H. Heemels, A. R. Teel, N. van de Wouw, D. Nešić, MATI and MAD:
  https://people.eng.unimelb.edu.au/dnesic/MASI_and_MAD_revised_v2_two_column_MATI_FINAL.pdf
- M. Maggio, A. Hamann, E. Mayer-John, D. Ziegenbein, Control-System Stability Under Consecutive Deadline
  Misses Constraints, ECRTS 2020: https://drops.dagstuhl.de/entities/document/10.4230/LIPIcs.ECRTS.2020.21
- M. Günzel et al., Timing Analysis of Asynchronized Distributed Cause-Effect Chains, RTAS 2021:
  https://daes.cs.tu-dortmund.de/storages/daes-cs/r/publications/guenzel21rtas_e2e.pdf
- M. Becker et al., End-to-end timing analysis of cause-effect chains in automotive embedded systems, JSA 2017:
  https://www.sciencedirect.com/science/article/pii/S1383762117300681
- H. Teper et al., End-To-End Timing Analysis in ROS 2, RTSS 2022:
  https://daes.cs.tu-dortmund.de/storages/daes-cs/r/publications/teper_rtss_2022.pdf
- Autoware `ndt_scan_matcher`: https://autowarefoundation.github.io/autoware_universe/pr-6268/localization/ndt_scan_matcher
- Autoware `ekf_localizer`: https://keisukeshima.github.io/autoware.universe/main/localization/ekf_localizer
- NVIDIA forum, Argus exposure latency:
  https://forums.developer.nvidia.com/t/how-to-fix-latency-when-setting-exposure-using-argus-framework/82216
