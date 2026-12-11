# Shared timing analysis: what rlm owns, and what each realizer owns

**Status (2026-12-11): proposed. Joint note between nano-ros and play_launch; nothing implemented.**
Sign-off: each realizer's maintainer reviews it, and a sign-off counts only once the user approves it in
that realizer's session. Until both are recorded below, no code moves.

| Realizer | Reviewer | Sign-off |
| --- | --- | --- |
| nano-ros (RTOS) | nros 241 | pending the user |
| play_launch (Linux) | play 118 | pending the user |

Origin:
- nano-ros RFC-0151 ("the real-time compiler"), section D12, ruled by the user on 2026-12-11;
- play_launch `docs/design/host-model-and-rta.md` (D1, D2; proposed 2026-11-21), §5.7 and §7;
- rlm design issue 52, which is why `derive` exists: two realizers each derived the mapper's input, and the
  two derivations disagreed.

## 1. Problem

Both realizers are about to compute the same thing: a worst-case response time R per schedulable entity,
compared with its deadline, and composed along chains. nano-ros already has a working analysis
(`nros-orchestration-ir::rta`, merged 2026-12-11). play_launch has a design for one (`sched::rta` in rlm,
step 3 of its order of work, held for this note). Without an agreement now there will be two
implementations, and issue 52 will repeat at the level of bounds rather than inputs: the same contract
proved on one runtime and refused on the other, for a reason neither can see.

nano-ros is also organising its whole path from launch to RTOS as a compiler, with intermediate levels and
passes (RFC-0151). Some of those levels are runtime-free and belong here.

## 2. The levels, and who owns each

RFC-0151 names five levels after rustc's:
- L0 source;
- L1 System IR (the `SystemModel`);
- L2 Timing IR;
- L3 Dispatch IR;
- L4 Realized IR;
- L5 artifacts.

| Piece | Owner | Why |
| --- | --- | --- |
| L0 grammar, L1 `SystemModel` | rlm | as today |
| L2 Timing IR: per entity its release (period or minimum separation, jitter), deadline, cost with evidence; paths, chains, the topic graph | rlm, a new shared type | holds no executor and no kernel |
| Response-time arithmetic, chain composition, queue backlog | rlm `sched::rta` | pure arithmetic over a task set (host-model §5.7) |
| `Diagnostic` and origins | rlm | both realizers report contract findings, and a finding's origin is a key path into the contract |
| Guarantee vocabulary (`SourceKind`, `BudgetLevel`) | rlm, extended | a bound must read the same on both runtimes |
| Target-fact term list | rlm | what the arithmetic needs from a platform (section 4) |
| View file formats: HTML report, Perfetto tracks, DOT, AMALTHEA | rlm | writers over L2 and the results |
| Pass manager and driver | each realizer | cheap to own twice, costly to coordinate |
| L3 Dispatch IR and L4 Realized IR | each realizer | nano-ros: static executor, levels and ranks, kernel and executor servers, tick, interrupts. play_launch: threads, containers, `SCHED_FIFO`, the fair server, PREEMPT_RT |
| Task-set builder and platform terms | each realizer | play_launch: `ros_launch_resolve::ros::sched_rta`; nano-ros: its RTOS passes |
| Target-fact record | each realizer | play_launch: the host model; nano-ros: a per-board timing profile |
| Platform-specific views and tracks | each realizer | added to the shared formats |

This keeps the split play_launch's host-model design already makes in §5.7: arithmetic here, Linux terms and
the task-set builder in play_launch. nano-ros's RTOS terms and builder are the counterpart of the latter.

## 3. `sched::rta`: the interface, from the copy that works

The arithmetic is incubated in nano-ros and moves here once two things settle there:
- the fixed point between per-hop delay and response time (RFC-0150 S3/S7);
- the interface below.

Its scheduling model covers both runtimes:
- levels are scheduled by fixed priority with preemption between them;
- inside a level, callbacks run to completion in rank order, i.e. fixed priority with preemption
  thresholds (Wang and Saksena 1999);
- every job of the busy period is examined, not only the first (Davis, Burns, Bril and Lukkien 2007).

A Linux thread per callback is the degenerate case: one callback per level.

The proposed shape, from nano-ros's working copy:

```text
Task      { name, level, rank, c: Option<µs>, evidence, arrival: Option<{ period, jitter }>,
            d: Option<µs>, service, unanalysable: Option<reason>, np_with: [name], extra_pass }
Service   = Direct | KernelServer { q, p } | ExecutorServer { q, p }
Core      { tasks, level_order: [FixedPriority | Edf], interferers: Option<[Term]>,
            overhead_per_release: Option<µs> }
Outcome   = Meets { r } | Misses { r: Option, why } | Unanalysable { reason }
Verdict   { task, outcome, gaps: [reason], terms: [Term] }   # terms: what made R, for `why`
```

Changes from the nano-ros copy, so that it serves both runtimes:

- **`backend: [BackendTask]` becomes `interferers: [Term]`** (section 4). An RMW's threads, a Linux IRQ
  thread and the fair server are all terms above some level. `KernelServer` stays, since it is how a
  callback is served, not what interferes with it.
- **The verdict lists its terms**, each with its premise, so a result can be explained and its class
  derived (section 5).
- **Absent never means zero.** A missing C, release or deadline makes the verdict unanalysable. A missing
  platform term is reported as a gap, and a `Meets` with gaps is not a bound (section 5).
- **One core per call.** Global multi-CPU analysis stays out (host-model §2 and §7 question 4). A
  multi-core image is several `Core`s plus the chain composition across them.

Chains keep rlm's existing composition (series sum, fork-join max). Per-hop delay and response time feed
each other through the fixed point, which runs here, so both realizers converge the same way.

## 4. Target facts: a shared term list, each realizer's own record

The arithmetic needs a platform's contribution in one shape:

```text
Term     { name, kind: Interferer { c, arrival } | Blocking { b } | Jitter { j } | Overhead { per_release },
           above_level: Option<level>, premise }
Premise  { kind: Stated | Configured | Measured { run, load } | Absent { reason }, origin }
```

Where the facts come from is each realizer's business:
- play_launch's host model reads the kernel and its configuration: the fair server or RT throttle, PREEMPT_RT,
  IRQ threads from `osnoise`, kernel blocking from `rtla timerlat`;
- nano-ros reads a per-board timing profile beside its WCET profile: tick, ISR costs, kernel overhead,
  cache and shared-bus facts.

Both lower to the same `Term`s.

**Open (play_launch host-model §7 question 1): where `PosixHost` lives.**
- (a) **In rlm.** `sched` carries it, so the model can carry it and nano-ros can read a Linux node's bound.
- (b) **In play_launch,** as "each realizer's own record" reads, with only the derived `Term`s carried in the
  model.

Proposed: (b), with the `Term`s and their premises carried in the model. A consumer needs the terms that made
a bound, not the record that produced them, and keeping records out of rlm keeps it runtime-free. If play_launch
needs the raw record in the run bundle, it can carry it there.

## 5. The guarantee vocabulary

`SourceKind` already has `Analysed`, and `BudgetLevel` has `Bound`. Two things are missing.

1. **A bound's premises.** play_launch §7 question 5 asks whether "proved on measured premises" needs its
   own level. Proposed: no new `BudgetLevel`. A `Bound` carries the list of premise kinds it rests on, and
   a consumer (an integrity profile, a safety image) states which kinds it accepts. "Proved on stated
   premises only" and "proved on measured premises" are then a filter, not two levels.
2. **The unanalysed and gapped outcomes.** A verdict with gaps is not a `Bound`. Proposed: it carries
   `SourceKind::Analysed` with `BudgetLevel::Unsupervised` and the gaps, so nothing downstream reads it as
   proved.

nano-ros's `Evidence` (`Declared | Tested | Measured`) maps onto `SourceKind` for costs
(`Requirement | Measured`, with `Tested` as `Measured` plus the test's identity). It is retired once the
shared type exists.

## 6. Diagnostics: one type, codes with a layer prefix

- **`Diagnostic`** (code, level, message, origin, notes, help) and **origins** (a key path, resolved to file
  and line only when printed) move here. Both realizers print rlm's findings the same way.
- **Codes carry a prefix per layer:**
  - `RLM-` for shared passes;
  - `NROS-` for nano-ros (its existing RFC-0129 codes);
  - `PL-` for play_launch.
- **Migration of today's ids.** play_launch's rule ids are unprefixed today (for example `rta-stale`), and
  rlm's rule names are kebab-case ids used in `acknowledged: [{ rule }]` and `check --format json`. A rule id
  is an interface (`rule_names.rs`), so the prefix arrives through the existing three-stage rename:
  1. accepted with `deprecated-spelling`;
  2. refused naming the new id;
  3. retired.

  `migrate` rewrites them. Proposed: the numeric code is an alias shown beside the existing kebab-case id
  (`RLM-0204 chain-latency`), not a replacement. Acknowledgements keep matching by id, and `explain` routes
  by prefix. To decide here: whether the kebab id or the numeric code is canonical in
  `acknowledged:`.

## 7. Views

The file formats are shared, so a reviewer reads a Linux node and an RTOS node in the same views:
- a self-contained HTML report;
- Perfetto `TrackEvent` tracks (one per core, level and callback; nano-ros's run-time trace already uses
  Perfetto);
- DOT graphs;
- an AMALTHEA export of the task set and its event chains.

rlm writes them from L2 and the verdicts. Each realizer adds its own tracks, such as Linux IRQ threads or
RTOS kernel servers.

## 8. How changes land

- **During development:** a path override to a local rlm checkout.
- **To land:** a tag bump on the same ticket, with `GRAMMAR_VERSION` and the CHANGELOG bumped with the tag.
  Pushes go to rlm main after a fetch and rebase, never a force-push. A pushed tag is never moved or reused,
  because both realizers pin by tag.
- Copying the code and deduplicating later is ruled out; it is how issue 52 happened.

## 9. Order

1. This note, signed off by both realizers (by the user, in each session).
2. The L2 type and `Diagnostic`/origin in rlm, with no consumer change. nano-ros's skeleton (its RFC-0151
   evaluation of the levels on three images) uses them through a path override.
3. `sched::rta` moved from nano-ros, with the changes in section 3, and textbook task sets as unit tests
   (play_launch host-model §6 item 1). Both realizers switch in the same release.
4. The term list and premises (section 4), then the play_launch task-set builder (host-model steps 4–5) and
   the nano-ros RTOS terms.
5. The prefix rename (section 6) through the three-stage table.
6. The view writers.

## 10. Questions for the sign-off

1. **Where `PosixHost` lives.** Proposed: play_launch, with the `Term`s in the model (section 4).
2. **Premises on a `Bound`** instead of a new `BudgetLevel`. Proposed: yes (section 5).
3. **Canonical spelling in `acknowledged:`:** the kebab id with a numeric alias. Proposed: yes (section 6).
4. **The `interferers` rename** of nano-ros's `backend` in `sched::rta`. Proposed: yes (section 3).
5. **When `sched::rta` moves:** after the S3/S7 fixed point settles in nano-ros. play_launch's step 3 waits for
   it, rather than writing a first version here now.
