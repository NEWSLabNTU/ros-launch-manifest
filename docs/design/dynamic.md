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
| `sub.max_age` | `□ (take_s(m) → now − stamp(m) ≤ max_age)` | `max-age-runtime` | `max_age_runtime_fires_when_stamp_too_old` |
| `paths.max_latency` (event chain) | `□ (pub_in(m) → ◇_[0, max_latency] pub_out(m'))`, m' reflecting m (same stamp carried) | `max-latency-runtime` | existing scope-path tests |
| `paths.max_jitter` | over the chain's latencies ℓ₁, ℓ₂, …: `max ℓ − min ℓ ≤ max_jitter` | unmonitored | none: register entry K13 |
| `pub.min_rate: f` | `□ (pub_p → ◇_[0, 1/f + tol] pub_p) ∧ □ ◆_[0, 1/f + tol] pub_p` once p has published | `rate-hierarchy-runtime`, `rate-unverified` without tol | `f4_min_rate_gap_bound`, `f4_min_rate_catches_a_late_stall_the_mean_hides`, `f4_min_rate_without_jitter_is_unverified_not_violated` |
| `sub.min_rate` | as above at the take, with tol adding the link's transport variation | unmonitored (the publisher side is) | none: K13 |
| `arrival_curve { rate, burst, min_interarrival }` | `∀ s ≤ t: #arrivals[s, t] ≤ burst + rate·(t − s)`, consecutive arrivals ≥ `min_interarrival` apart | unmonitored | none: K13 |
| `drop { max: N, in: W }` | over each subscription's settled sequence of delivered/lost: every W consecutive hold ≤ N lost | `drop-rate-runtime`, `drop-unmonitored` without stamps | `f4_drop_window_bound` |
| `drop.max_consecutive: K` | no run of more than K consecutive lost | `drop-consecutive-runtime` | `f4_drop_consecutive_bound` |
| `miss { max, in, max_consecutive }` | the `drop` formulas over a path's deadline misses | `deadline-runtime` (DDS deadline events) for single misses; the window is unmonitored | none: K13 |
| `modes.dwell { min, max }` | `□ (enter(M) → ¬leave(M) U_[min, ∞) ⊤) ∧ □ (enter(M) → ◇_[0, max] leave(M))` | levels observer (`mode-availability`) enters and leaves levels; dwell bounds unmonitored | none: K13 |
| `transitions[].guard.holds` | `□ (move(M, M') → holds(guard))` | levels observer | levels tests |
| `hazards.ftti` | `□ (fault(h) → ◇_[0, ftti] safe(h))` with fdti + frti ≤ ftti | `hazard-detected`, `hazard-reaction`, `hazard-recovered` | `hazard_silence_is_detected_and_the_provenance_free_sink_publish_is_the_reaction` |
| `fault_reaction.within` | `□ (violation → ◇_[0, within] react)` | `hazard-reaction` | as above |
| `safe_state.settle` | `□ (react → ◇_[0, settle] safe)`; the safe state's `commands` hold from then | `safe-state-violated`, `safe-state-unjudged` | levels tests |
| `links.<n>.max_transport` | `□ (pub(m) → ◇_[0, max_transport] take(m))` per hop across the link | `check --against <run>` (`transport-exceeded`), by decision (links.md L5) not live | `check --against` tests |

## What the tests established

- `drop` is now the window bound it is defined as; the long-run ratio the old
  monitor computed (register K1) could not see a burst: two losses in one
  window of 4 among 100 messages is 2 %, under a `1 / 4` ratio, and breaks
  the window. `drop.max_consecutive` was read and judged by nothing (K2).
- `min_rate` is a gap bound. The mean since the first publish (K9) let a 400 ms
  stall after fifty on-time publishes at 20 Hz pass a 10 Hz bound;
  `f4_min_rate_catches_a_late_stall_the_mean_hides` is that trace.

## Unmonitored keys (register K13)

`paths.max_jitter`, `sub.min_rate`, `arrival_curve`, the window of `miss`, and
`modes.dwell` have a definition and no run-time monitor in play_launch. Each is
judged statically where a static rule exists (`jitter-range`, `rate-hierarchy`,
`dwell-*`). K13 is closed key by key, by a monitor with a trace test here, or
by a recorded decision that the key is static-only, as links' L5 was.
