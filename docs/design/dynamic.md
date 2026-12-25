# L4, dynamic: each timing key as a trace property

Status: stage F4 of [contract-semantics.md](contract-semantics.md). Section 4.3
there gives each timing key one meaning over a timed trace σ. This document
writes each as a metric temporal logic (MTL) formula, names the run-time
monitor that judges it, and the trace test that holds the monitor to the
formula. A key with no monitor is said to be unmonitored here, which is a
register entry, not a silence.

## Notation

σ is a timed trace of the events of 2.1. `□` is "always", `◇_[a,b]` "eventually
within [a, b] from now", `◆_[a,b]` "at some point within [a, b] in the past".
For a publisher endpoint p, `pub_p` holds at each of its publishes; for a
subscriber s, `take_s(m)` at its take of message m. `stamp(m)` is the header
stamp. A tolerance `tol` is a target fact (2.3 rule 6): the producing timer's
release jitter from the target's `measured.timers`, else the contract's own
deprecated `jitter`. Where a formula needs a fact the target does not state,
the monitor reports the key *unverified* once and judges nothing (rule 3).

Monitors are play_launch's `runtime_enforcement` (the Linux realizer); nano-ros
realizes some keys in the image instead. Tests named `f4_*` are in
`src/play_launch/src/runtime_enforcement/mod.rs`; each feeds a synthetic trace
to the engine and checks the verdict the formula gives on it, including a
trace that satisfies the formula and one that breaks it.

## The keys

| Key | MTL formula | Monitor (rule id) | Trace test |
|---|---|---|---|
| `sub.max_latency` (v0.3.48) | `□ (take_s(m) → on_time(m) ⇔ take − publish(m) ≤ max_latency)`; a late take counts as lost (where the link's clocks are not synchronised every take is on time) | the consumer's, at its v0.3.48 bump (`max-age-runtime` retired) | conformance `k35-late-take-opens-an-outage` |
| `sub.max_outage` (v0.3.48) | from the subscription's creation, `□ (expected → ◇_[0, max_outage] take_on_time)`, the first interval `max_outage + allowance` (the platform file's `discovery.allowance`), time accruing only while the mode has a path publishing the topic | the consumer's, at its bump | conformance `k35-outage-*` |
| `sub.availability { min, over }` (v0.3.48) | in every window of `over` from creation, the down-time past `max_outage` ≤ (1 − min)·over, reportable as soon as a window's budget is spent | the consumer's, at its bump | conformance `k35-availability-*` |
| `sub.outages { max, in }` (v0.3.55) | an episode starts when a gap between on-time takes accrues past the topic's nominal gap (`min_i (T_i + J_i + S_i) + max_latency` over the producing timers, S_i the publishing path's response spread (K53), `consequence::outage_nominal_gap_ms`; the first gap from creation, plus the discovery allowance; accruing only while the mode has a path publishing the topic); in every window `[s, s + in)` at most `max` episodes start, reportable at the start of the `max + 1`-th. With a producing timer's jitter or spread, or the subscriber's `max_latency`, unknown, not judged | the consumer's, at its bump; `outages-unverified` once (as `rate-unverified`) without the facts | conformance `k39-outages-*` |
| `topics.lossless` (v0.3.48) | no sample settled as lost (never taken, or taken past `max_latency`) | the consumer's, at its bump | conformance `k35-lossless-one-loss` |
| `paths.max_latency` (event chain) | `□ (pub_in(m) → ◇_[0, max_latency] pub_out(m'))`, m' reflecting m (same stamp carried) | `max-latency-runtime`; `latency-unverified` (a log line, register K23) when 20 outputs carried no input's stamp | existing scope-path tests; `k23_a_chain_without_carried_stamps_is_unverified` |
| `paths.max_jitter` | over the chain's latencies ℓ₁, ℓ₂, …: `max ℓ − min ℓ ≤ max_jitter` | `max-jitter-runtime` | `f4_max_jitter_on_an_event_chain` |
| `pub.min_rate: f` | `□ (pub_p → ◇_[0, 1/f + tol] pub_p) ∧ □ ◆_[0, 1/f + tol] pub_p` once p has published | `rate-hierarchy-runtime`, `rate-unverified` without tol | `f4_min_rate_gap_bound`, `f4_min_rate_catches_a_late_stall_the_mean_hides`, `f4_min_rate_without_jitter_is_unverified_not_violated` |
| `sub.min_rate` | as above at the take: `□ (take_s → ◇_[0, 1/f + tol] take_s)` and the silence, with tol the producing timers' release jitter plus the link's transport variation, bounded by the target's measured transport (`consequence::sub_rate_tolerance_ms`) | `sub-rate-runtime`, `sub-rate-unverified` without either fact; a topic is judged by the most permissive bound among its declared subscribers (K15) | `conformance/k13-sub-min-rate-*` through `rlm_trace_conformance` |
| `arrival_curve { rate, burst, min_interarrival }` | `∀ s ≤ t: #arrivals[s, t] ≤ burst + rate·(t − s)`, consecutive arrivals ≥ `min_interarrival` apart. For this affine curve the first clause is exactly a token bucket (capacity `burst`, refill `rate`, one token per arrival, starting full), which is how it is monitored, in constant memory | `arrival-curve-runtime`, judged by the taking subscription's own curve (register K15: a take is mapped to its declared subscriber through the node that created it; with no owner known, the most permissive curve among the topic's subscribers) | `f4_min_interarrival_at_the_subscriber`; `timing::tests` for the curve |
| `srv.min_interarrival` | consecutive requests a server takes ≥ `min_interarrival` apart | `arrival-curve-runtime`, judged by the taking server's own declaration (its node, from the server's creation; with none known, the weakest among the service's servers, and nothing when one states none) (register K21) | `k21_a_servers_min_interarrival_is_judged_per_server` |
| `drop { max: N, in: W }` | refused since v0.3.48 (register K35): loss is stated in time, `max_outage` | `drop-rate-runtime` retired with the key | — |
| `drop.max_consecutive: K` | refused since v0.3.48 with `drop` | `drop-consecutive-runtime` retired | — |
| `miss { max, in, max_consecutive }` | the weakly-hard window formulas (every `in` consecutive hold ≤ `max`, no run past `max_consecutive`) over a path's activations, an activation missing when no response follows within the deadline | event chain: `miss-window-runtime`, `miss-consecutive-runtime` (an activation is a stamped input publish; it misses when no output carrying its stamp comes within `max_latency`; counted from the chain's first matched output); single misses `deadline-runtime`. Where `miss` is stated, `max_latency` is a weakly-hard deadline at run time (v0.3.70, play_launch #278): a single late job is a counted miss, reported at info, and only the window or the run is an error; without `miss` every late job is an error. Static response bounds are unchanged. Node path: static-only on Linux by decision | `conformance/k13-miss-*` through `rlm_trace_conformance` |
| `modes.dwell { min, max }` | `□ (enter(M) → ◇_[0, max] leave(M))` and the floor `□ (enter(M) → ¬leave(M) U_[min, ∞) ⊤)`, both over the SYSTEM's mode | static-only on Linux by decision (register K29): no topic carries the system's mode, and play_launch's levels observer infers a level from availability, so it can see neither `enter(M)` nor `leave(M)`. Judged by the `dwell-*` rules | the `dwell-*` static cases |
| `transitions[].guard.holds` | `□ (move(M, M') → holds(guard))` | static-only on Linux by decision (register K30): the observer never sees a `move(M, M')`, for the reason K29 gives | the `transition-*` static rules |
| `hazards.ftti` | `□ (fault(h) → ◇_[0, ftti] safe(h))` with fdti + frti ≤ ftti | `hazard-detected` (silence judged only against a stated detector, a reacting subscriber's `max_outage` or lease; without one `detection-unverified`, a log line, register K28), `hazard-reaction`, `hazard-recovered` | `hazard_silence_is_detected_and_the_provenance_free_sink_publish_is_the_reaction` |
| `fault_reaction.within` | `□ (violation → ◇_[0, within] react)`, the violation being the detector's bound running out (the guard's last on-time take plus `max_outage`, or the lease) | `reaction-within-runtime`, the tightest `within` among a guard's reacting subscribers; also when no reaction comes in time (register K31) | `k31_fault_reaction_within_is_judged` |
| `external.on_silence.after` | the consumer is in its own safe state after `after` of silence; a level's commanded topic silent past it while the level holds is the consumer's state, not the commanded one | `final-element-silent` as a warning; without `on_silence` (and no reacting subscriber with `max_outage`) silence past ten median gaps is an error (register K27) | `a_commanded_topics_silence_is_judged_against_on_silence_after` |
| `safe_state.settle` | `□ (react → ◇_[0, settle] safe)`; the safe state's `commands` hold from then | `safe-state-violated`, `safe-state-unjudged` | levels tests |
| `links.<n>.max_transport` | `□ (pub(m) → ◇_[0, max_transport] take(m))` per hop across the link | `check --against <run>` (`transport-exceeded`), by decision (links.md L5) not live | `check --against` tests |

## Breach instants, rule ids and detection delay (since v0.3.66)

Decided on play_launch #32 (design: play_launch
`docs/design/runtime-check-definitions.md`, PR 86; signed off by nano-ros, an
amendment to shared-timing-analysis.md 12.3 Q12): the meaning of each check
is rlm's, including **when** a violation is decided.

- **The breach instant `t_b`** of a violated trace is the earliest instant at
  which the trace up to then decides the violation, on the judging monitor's
  clock. It is a consequence of the trace and the contract, the same for
  every realizer: `check::conformance::breach` computes it, and a run-time
  case states it as `breach_ms`. Where it depends on the far end of a link (a
  loss is decided at the far end's publish plus `max_latency`) it is
  `t_b ± ε`, ε the link's `clock_offset` (rlm #109), and `Breach::within_ms`
  carries ε; across a link with no ε the check is unverified, as on-time is.
  A take whose being on time is undecided counts as on time.
- **Only the first breach** per (rule, endpoint) is pinned: realizers report
  each once. `k35-outage-first-breach-of-two` checks that a second, longer
  breach does not move the first.
- **The detection delay** `D = t_known − t_b`, from the breach to the monitor
  knowing, is the realizer's: it states, per rule id and beside the term ids
  its analysis charges, a formula whose code terms are its own (a sweep
  period, a spin, a park granule) and whose host terms come from
  `measured.<target>` (the tick, a timer's jitter, ε). An FDTI charges `D`. The
  time from knowing to the report leaving the realizer (writing a note,
  batching) is a separate term `R`, added only where a reaction goes through
  the report. A realizer may state no bound for a trigger class; an FDTI that
  charges it is then not bounded, naming it.
- **One rule id per key**, below; a realizer's other id for the same key is
  read as an alias for one release.

| Key | `t_b` | Rule id | Alias (one release) |
|---|---|---|---|
| `sub.max_outage` | the last on-time take (or the creation, plus the allowance on the first interval) plus `max_outage`, accruing only while expected | `outage-runtime` | nano-ros `silence-runtime` |
| `sub.max_latency` (a late take) | not a violation by itself: a late take counts as lost, judged through `max_outage` and `lossless`; a realizer may log it as info | `late-take` (info) | nano-ros `late-take-runtime` |
| `sub.availability` | the first instant some window of `over` holds more than `(1 − min)·over` of down-time | `availability-runtime` | — |
| `sub.outages` | the start of the `max + 1`-th episode in a window | `outages-runtime` | — |
| `topics.lossless` | the first lost sample's publish plus `max_latency`, `± ε` | `lossless-runtime` | — |
| `pub.min_rate` | the first gap's start plus `1/f + tol` | `rate-hierarchy-runtime` | — |
| `sub.min_rate` | the first take gap's start plus `1/f + tol` | `sub-rate-runtime` | — |
| `miss` (event chain) | the deadline (`t_in + max_latency`) of the activation that first breaks the window | `miss-window-runtime`, `miss-consecutive-runtime` | nano-ros `deadline-miss-runtime` (single misses) |
| event chain `max_latency` | `t_in + max_latency`, whether or not an output ever comes | `max-latency-runtime` | — |
| `count` / `created` | the creation past `count`; for `init`, the first spin when fewer exist then, or a creation after it, whichever is first | `endpoint-count-runtime` | — |
| `fault_reaction.within` | the violation plus `within` | `reaction-within-runtime` | nano-ros `route-deadline-runtime` |

## What the tests established

- (before v0.3.48, when `drop` was a key) `drop` was the window bound it was defined as; the long-run ratio the old
  monitor computed (register K1) could not see a burst: two losses in one
  window of 4 among 100 messages is 2 %, under a `1 / 4` ratio, and breaks
  the window. `drop.max_consecutive` was read and judged by nothing (K2).
- `min_rate` is a gap bound. The mean since the first publish (K9) let a 400 ms
  stall after fifty on-time publishes at 20 Hz pass a 10 Hz bound;
  `f4_min_rate_catches_a_late_stall_the_mean_hides` is that trace.

## Unmonitored keys (register K13)

Monitored since: `paths.max_jitter`, `arrival_curve` and `min_interarrival`,
(v0.3.40) `sub.min_rate` and an event chain's `miss` window, and (v0.3.42)
`fault_reaction.within` (K31), an event chain's `drop` (refused since v0.3.48) and a server's
`min_interarrival` (K21) and `external.on_silence.after` (K27). Decided
static-only: `modes.dwell`, its ceiling since v0.3.42 too, and
`transitions[].guard.holds` (K29, K30: no topic carries
the system's mode, so neither `enter(M)` nor `move(M, M')` is observable on
Linux), and a node path's
`miss` on Linux (rcl hooks see neither a timer's tick nor a take that
publishes nothing, so an activation is not observable; nano-ros realizes it
in the image). The audit ([audit.md](audit.md)) found keys this list missed:
K21, K30 and K31.

`sub.min_rate`'s tolerance uses the target's measured link transport as the
bound on its variation. Transport is never negative, so the variation is at
most the maximum; the bound is sound and looser than the true one by the
link's minimum transport. Without either fact the bound is unverified.

## Run-time conformance cases

The trace tests above are play_launch's. Since v0.3.40 the suite carries
run-time cases too (`conformance/`, a `trace` in `case.json`): rlm resolves
the bound and its tolerance from the contract and the target, judges the
trace with `check::conformance::judge_trace` (the formulas above as code),
and a realizer feeds the same trace to its own monitor through
`trace_cases()`. play_launch's adapter is `rlm_trace_conformance`.
