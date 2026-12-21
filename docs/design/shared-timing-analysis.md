# Shared timing analysis: what rlm owns, and what each realizer owns

**Revision (2026-12-19): the analysis engine and the meaning of the run-time checks move to play_launch
(section 12, questions 10 to 13), signed off by both realizers' users on 2026-12-19, with play_launch's
condition that the library lives in its ROS-free layer-2 workspace (section 12.1). Section 12 replaces the
destinations section 2 gave the arithmetic and the view writers.**

**Status (2026-12-12): questions 1 to 9 signed off by both realizers. Joint note between nano-ros and
play_launch; nothing implemented.**
Sign-off: each realizer's maintainer reviews it, and a sign-off counts only once the user approves it in
that realizer's session. Until both are recorded below, no code moves.

| Realizer | Reviewer | Sign-off |
| --- | --- | --- |
| nano-ros (RTOS) | nros 241 | **signed off by the user, 2026-12-11** (questions 1 to 6, at 6f6bce1); **2026-12-12** (questions 7 to 9, at e041510); **2026-12-19** (questions 10 to 13: the user's ruling in the nano-ros session) |
| play_launch (Linux) | the play_launch session (play 118) | **signed off by the user, 2026-12-12** (questions 1 to 9, at f5de540); **2026-12-19** (questions 10 to 13, with the layer-2 condition) |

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
| Response-time arithmetic, chain composition, queue backlog | rlm `sched::rta`; **play_launch under the section 12 revision** | pure arithmetic over a task set (host-model §5.7) |
| `Diagnostic` and origins | rlm, already: `ros_launch_manifest_check::Diagnostic` | play_launch uses it directly; only nano-ros's own (RFC-0129) type moves onto it |
| Guarantee vocabulary (`SourceKind`, `BudgetLevel`) | rlm, extended | a bound must read the same on both runtimes |
| Target-fact term list | rlm | what the arithmetic needs from a platform (section 4) |
| View file formats: HTML report, Perfetto tracks, DOT, AMALTHEA | rlm; **play_launch under the section 12 revision** | writers over L2 and the results |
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

Inside a level there are two disciplines, because the runtimes differ:

- **`RankOrder`** (nano-ros's static executor): run to completion in rank order. Before a job starts, it
  waits for the released jobs of its own level at an equal or more urgent rank. Blocking is one less urgent
  member already started.
- **`Unordered`** (an rclcpp single-threaded executor): run to completion, but the executor's ready-set
  order (timers, then subscriptions, services, waitables) is not a fixed rank. The level is the executor
  thread, and the safe reading treats every other member as equal rank. Blocking is the largest other cost
  in the level.

A multi-threaded executor gets no bound: its verdict is `Unanalysable`, as in play_launch today.

The proposed shape, from nano-ros's working copy:

```text
Task      { name, level, rank: Option<rank>, c: Option<µs>, evidence, arrival: Option<{ period, jitter }>,
            d: Option<µs>, service, unanalysable: Option<reason>, np_with: [name], extra_pass }
Service   = Direct | KernelServer { q, p } | ExecutorServer { q, p }
Core      { tasks, level_order: [FixedPriority | Edf],
            inside_level: [RankOrder | Unordered], interferers: Option<[Term]>,
            overhead_per_release: Option<µs> }
Outcome   = Meets { r } | Misses { r: Option, why } | Unbounded { missing: [fact] }
          | Unanalysable { reason }
Verdict   { task, outcome, terms: [Term] }   # terms: what made R, for `why`
```

Changes from the nano-ros copy, so that it serves both runtimes:

- **`backend: [BackendTask]` becomes `interferers: [Term]`** (section 4). An RMW's threads, a Linux IRQ
  thread and the fair server are all terms above some level. `KernelServer` stays, since it is how a
  callback is served, not what interferes with it.
- **The verdict lists its terms**, each with its premise, so a result can be explained and its class
  derived (section 5).
- **`inside_level` is new.** nano-ros's copy has only `RankOrder`; `Unordered` is added for play_launch's
  builder, so it does not have to encode an executor as equal ranks by hand.
- **Absent never means zero.** A missing C, release, deadline or platform term makes the verdict `Unbounded`,
  naming each missing fact (section 5). `Unanalysable` is for a system no implemented analysis covers, where
  no stated fact would help. nano-ros's copy does not follow this yet: a missing backend or kernel term leaves
  a `Meets` with a `gaps` list, which its chain pass then holds back. It changes when the code moves.
- **One core per call.** Global multi-CPU analysis stays out (host-model §2 and §7 question 4). A
  multi-core image is several `Core`s plus the chain composition across them.

Chains keep rlm's existing composition (series sum, fork-join max). Per-hop delay and response time feed
each other through the fixed point, which runs here, so both realizers converge the same way.

## 4. Target facts: a shared term list, each realizer's own record

The arithmetic needs a platform's contribution in one shape:

```text
Term     { name, kind: Interferer { c, arrival } | Blocking { b } | Jitter { j } | Overhead { per_release },
           above_level: Option<level>, premise }
Premise  { kind: Stated | Configured | Measured { run, load }, origin }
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

Under (b), the platform file (which `sched::platform` parses with `deny_unknown_fields`) holds only the derived
`Term`s, in a typed `terms:` section rlm defines. That is also where play_launch's assumed host model
(host-model step 2) is stated: as the `Term`s it implies, each with premise `Stated`. A realizer-owned section
passed through opaquely was considered and rejected, because it would put a record back in the shared file.

## 5. The guarantee vocabulary

`SourceKind` already has `Analysed`, and `BudgetLevel` has `Bound`. Two things are missing.

1. **A bound's premises.** play_launch §7 question 5 asks whether "proved on measured premises" needs its
   own level. Proposed: no new `BudgetLevel`. A `Bound` carries the list of premise kinds it rests on, and
   a consumer (an integrity profile, a safety image) states which kinds it accepts. "Proved on stated
   premises only" and "proved on measured premises" are then a filter, not two levels.
2. **The gapped outcome.** When a fact the analysis needs is missing, there is no bound. The verdict is
   `Unbounded` and names every missing fact, whether it is a cost, a release or a platform term. No premise
   kind stands for a missing fact, so a `Bound` cannot rest on one. `BudgetLevel::Unsupervised` keeps its
   meaning ("a measured budget nothing supervises"), and `BudgetLevel::from` keeps mapping
   `source: analysed` to `Bound`. An `Unbounded` or `Unanalysable` verdict carries no `BudgetLevel` at all.
   (Revised 2026-12-21 to match [proof-plan.md](proof-plan.md) sections 1 and 3; see History.)

nano-ros's `Evidence` (`Declared | Tested | Measured`) maps onto `SourceKind` for costs
(`Requirement | Measured`, with `Tested` as `Measured` plus the test's identity). It is retired once the
shared type exists.

## 6. Diagnostics: one type, codes with a layer prefix

- **The shared `Diagnostic` is `ros_launch_manifest_check::Diagnostic`** (`check/src/check.rs`), which
  play_launch already uses. Origins are a key path, resolved to file and line only when printed. For
  play_launch nothing moves; nano-ros's own RFC-0129 type moves onto this one, gaining fields where it
  needs them (notes, help). rlx's `Diagnostic` (`rlx/src/diag.rs`) stays the extension language's front-end
  type and is converted into the shared one at the rlx boundary.
- **Codes carry a prefix per layer:**
  - `RLM-` for shared passes;
  - `NROS-` for nano-ros (its existing RFC-0129 codes);
  - `PL-` for play_launch.
- **Migration of today's ids.** play_launch's rule ids are unprefixed today (for example `drop-rate-runtime`), and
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
  Each tag has two consumers whose pins move on that ticket: play_launch's three manifests
  (`just bump-manifest`) and nano-ros's `ros-launch-manifest` tag pins
  (`git grep 'ros-launch-manifest.*tag' -- '*/Cargo.toml'`).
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
2. **Premises on a `Bound`** instead of a new `BudgetLevel`, with a gap as an `Absent` premise. (The second
   half was replaced on 2026-12-21: a gap makes the verdict `Unbounded`, section 5.)
   Proposed: yes (section 5).
3. **Canonical spelling in `acknowledged:`:** the kebab id with a numeric alias. Proposed: yes (section 6).
4. **The `interferers` rename** of nano-ros's `backend` in `sched::rta`. Proposed: yes (section 3).
5. **When `sched::rta` moves:** after the S3/S7 fixed point settles in nano-ros. play_launch's step 3 waits for
   it, rather than writing a first version here now.
6. **`Unordered` inside a level** (section 3), so the rclcpp executor maps without encoding it as equal
   ranks by hand. Proposed: yes.

## 11. Addendum: resources and clusters (proposed by nano-ros, 2026-12-12)

nano-ros's compiler design (RFC-0151 D13 and D14) adds two structures that the shared `sched::rta` interface
has to carry. Each replaces something section 3 left out. Neither is adopted until both realizers sign off on
this section.

### 11.1 Resources, each with a named protocol

Section 3 knows two causes of blocking: one less urgent member of the level (`RankOrder`), or the largest other
cost in the level (`Unordered`). Locks are missing: an RMW library's internal mutex, a driver, a mutually
exclusive group whose members sit on different levels, a structure shared across cores. Each needs its own
blocking term, and that term depends on the lock's protocol.

```text
Resource  { name, users: [{ task, hold: Option<µs> }], cores: [core], protocol, premise }
Protocol  = SameLevel | Ceiling | MrsP | Inheritance | None
```

| Protocol | Premise checked | Blocking term |
| --- | --- | --- |
| `SameLevel` | every user on one level of one core | none beyond the level's own |
| `Ceiling` (SRP, Baker 1991) | users on one core (checked by the realizer) | one critical section of a less urgent user whose ceiling is at or above the level |
| `MrsP` (Burns and Wellings 2013) | users on several cores | spin of (contending cores) × (section), charged as extra C |
| `Inheritance` | a third-party lock using priority inheritance | the chain of nested sections; unanalysable when nesting is unbounded |
| `None` | none | no bound: every verdict that depends on it is `Unanalysable` |

A `hold` that is absent makes every verdict that needs it `Unbounded`, naming it (section 5); it is never
zero. The verdict's `terms` list one term per resource that contributed, so the explanation names the lock.

Each protocol's premise is checked by the realizer that states the resource, as section 4 has each realizer
produce its own terms. The protocol's definition fixes only the blocking term. For example, a Linux
`PTHREAD_PRIO_PROTECT` mutex has no core restriction of its own, so play_launch checks that its users' affinity
masks are one shared core before stating it as `Ceiling`.

On Linux the protocol depends on the lock, not on the kernel build:

| Lock | Protocol |
| --- | --- |
| a kernel lock or `rt_mutex` (PREEMPT_RT turns spinlocks into these) | `Inheritance` |
| a pthread mutex with `PTHREAD_PRIO_INHERIT` | `Inheritance` |
| a pthread mutex with `PTHREAD_PRIO_PROTECT` | `Ceiling` (immediate priority ceiling; one core only) |
| a plain pthread mutex or `std::mutex` (Fast DDS, Cyclone DDS, rclcpp) | `None` |

So an RMW's internal lock on Linux is `None` by default, with or without PREEMPT_RT. For nano-ros: `SameLevel` is
today's exclusive-group rule, and `Ceiling` is the executor's own ceiling for a group split across levels.

**A lock a realizer cannot see.** A realizer that cannot observe a library's internal locks (play_launch
intercepts rcl publish and take, not mutexes; nano-ros has not yet inventoried its RMWs' locks) does not list
them as resources. It names one missing fact on each affected verdict instead: "internal locks of <library>
not modelled". The verdict is then `Unbounded` (section 5), so it stays honest. Both realizers state the
omission this way, so neither lists a lock the other leaves out. Until a realizer measures those locks, every
verdict that crosses such a library is `Unbounded`.

### 11.2 Clusters instead of one core per call

Section 3 says "one core per call". RFC-0151 D14 replaces that with **clusters**: a set of cores scheduled by
one scheduler instance with one policy (RTEMS's clustered scheduling, where each cluster has exactly one
scheduler instance).

```text
Cluster   { cores: [core], policy: Partitioned | GlobalFixedPriority | GlobalEdf, levels: [level] }
```

- **A cluster of one core** is today's per-core analysis, unchanged.
- **A cluster of several cores** gets a bound only where a sound analysis exists for its policy. Otherwise its
  verdicts are `Unanalysable`, naming the cluster. A multi-core cluster is never silently treated as
  partitioned.
- **A resource used from two clusters** needs `MrsP`, or it has no bound.
- **`GlobalEdf`** names a reservation partition (Linux `SCHED_DEADLINE` in a root-domain partition). It is
  `Unanalysable` until an analysis is implemented, but it is named rather than mislabelled as fixed priority.
- **Linux `SCHED_FIFO` in a multi-CPU cpuset** is stated as `GlobalFixedPriority`, with a premise recording that
  the RT push/pull balancer only approximates global fixed priority. Any textbook global-FP bound carries that
  caveat.
- **Arbitrary affinity.** A thread whose CPU mask is narrower than its cluster but more than one core is neither
  partitioned nor global. Its verdicts are `Unanalysable` unless the mask is one core or the whole cluster.

Where the shapes come from is each realizer's business, as in section 4: Zephyr CPU masks and FreeRTOS SMP
affinity on nano-ros's side; cpusets and `isolcpus` on play_launch's.

### 11.3 Questions for the sign-off

7. **Resources in `sched::rta`** with the five protocols above, and `None` meaning no bound. Proposed: yes.
8. **Clusters replace "one core per call"**, with a multi-core cluster unanalysable until a sound analysis for
   its policy is implemented. Proposed: yes.
9. **Where a lock's hold time comes from.** For an RMW library's internal mutex, each realizer measures its own
   backend; rlm carries only the term and its premise. A lock a realizer cannot see is one missing fact per
   verdict, not a listed resource (11.1; worded as an `Absent` premise until 2026-12-21). Proposed: yes, as
   section 4 does for platform terms.

## 12. Revision: the analysis engine moves to play_launch (proposed by nano-ros, 2026-12-19)

The user ruled on 2026-12-19, in the nano-ros session, that the timing analysis and the run-time checks are
implemented in play_launch. This replaces the destination of the arithmetic and the view writers in section 2
(rlm `sched::rta`, rlm view writers) and keeps everything else in this note: the L1 and L2 types, the
interface of section 3, the term list and premises of section 4, the vocabulary of section 5, the diagnostics
of section 6, and section 11.

### 12.1 Who owns what, revised

| Piece | Owner | Why |
| --- | --- | --- |
| Grammar, `SystemModel` (L1), Timing IR (L2) as a shared type | rlm | the language and its data, unchanged |
| Static contract checks (`rate-hierarchy`, `link-exceeds-latency`, `outage-aperiodic`, ...) | rlm | they read the contract alone |
| `Diagnostic` and origins, the guarantee vocabulary, the target-fact term list (`Term`, `Premise`) | rlm | the types both realizers exchange |
| The written semantics and composition theorems, and the mechanised proofs when they start | rlm | the specification every implementation is held to |
| **The analysis engine:** response-time arithmetic with the interface of section 3, arrival propagation and its fixed point with the response times, merges, chain composition, queue backlog, weakly-hard misses, the platform-independent part of the realized FTTI | **play_launch**, one library crate that both realizers call, in its ROS-free layer-2 workspace (`src/ros-launch-resolve/`) | one implementation; rlm stays free of algorithms and runtime; nano-ros builds layer 2 without ROS (`just check-layer2-isolation`), so a crate anywhere else in play_launch would pull ROS into its build |
| **The meaning of each run-time check:** silence (`max_outage`), late take (`max_latency`), rate, route deadline, and the detection-time formula each one implies | **play_launch**, in the same library | both realizers report the same violation at the same detection time |
| View file formats and writers | **play_launch** | over L2 and the engine's results |
| Linux: pass manager and driver, L3/L4 (threads, `SCHED_FIFO`, fair server), the Linux task-set builder and terms, `PosixHost`, the monitors in the container | play_launch | as section 2 |
| RTOS: pass manager and driver, L3/L4 (static executor, levels, kernel servers, tick, interrupts), the RTOS task-set builder and terms (kernel overheads, the executor's pass tail and wakes, the RMW backend's tasks and locks), per-board timing profiles, RMW descriptor facts, probe sidecars | nano-ros | as section 2 |
| The monitors on the target, in the nano-ros executor | nano-ros | they run `no_std` on the device; they implement play_launch's definition of each check, tested against it |

The library is play_launch's issue 0124, which also records the order of question 13; the other play_launch
work items are its issues 0125 to 0130. So the dependency runs one way: play_launch's library depends on rlm's types, and nano-ros's driver depends on
play_launch's library and on rlm. Nothing in rlm depends on either realizer.

### 12.2 How the code moves

- nano-ros's working copies move into the play_launch library: `nros-orchestration-ir::rta` (with the changes
  of section 3), the fixed point, merges and chain composition of `nros-rt-passes`, and the view formats of
  `nros-rt-views`. `nros-orchestration-ir` is split first, because it holds build-side types beside the
  analysis.
- Section 8 applies with play_launch in rlm's place: a path override while the code moves, a tag of the
  library to land it, and the two copies never both live. nano-ros already pins play_launch as a submodule
  (its layer-2 resolver), so the library arrives through that pin.
- play_launch's step 3 (section 9) no longer waits for a move into rlm; the move is into play_launch.

### 12.3 Questions for the sign-off

10. **The engine lives in play_launch, as one library crate both realizers call.** Proposed: yes; ruled by the
    user for nano-ros on 2026-12-19.
11. **rlm keeps only types, static contract checks, semantics and proofs.** The `sched::rta` module planned in
    section 3 is not written in rlm. Proposed: yes.
12. **play_launch defines each run-time check and its detection time; nano-ros implements the on-target
    monitors against that definition,** with a shared test table both implementations run. Proposed: yes.
13. **Order:** split `nros-orchestration-ir`, move the engine with its tests and the textbook task sets into
    the play_launch library under a path override, switch both realizers on one tag, then move the view
    formats. Proposed: yes.

## History

- 2026-12-11: proposed (5a6d938).
- 2026-12-11: revised after the play_launch session's review:
  - the shared `Diagnostic` is the existing `check::Diagnostic`, and rlx's stays local;
  - a gap is an `Absent` premise, and `Unsupervised` keeps its meaning;
  - `Unordered` inside a level for rclcpp, with a multi-threaded executor unanalysable;
  - under option (b), the platform file states only typed `Term`s;
  - both realizers' pins are named as each tag's consumers;
  - a live rule id is used as the example.

  Its answers so far: agreement on questions 1, 3 and 4, and on play_launch's step 3 waiting for the move.
- 2026-12-11: the play_launch session checked the revision and agreed with question 6; play_launch's
  sign-off is with its user. nano-ros signed off by the user (at 6f6bce1).
- 2026-12-12: section 11, resources and clusters, proposed by nano-ros (RFC-0151 D13 and D14). It needs both
  realizers' sign-off.
- 2026-12-12: section 11 revised after the play_launch session's review:
  - the Linux lock-to-protocol table, under which a plain `std::mutex` is `None`;
  - an unseen library lock is one `Absent` premise per verdict;
  - `GlobalEdf` for `SCHED_DEADLINE` partitions;
  - a caveat on `SCHED_FIFO` cpusets;
  - arbitrary affinity is `Unanalysable`;
  - protocol premises are checked by the realizer.

  play_launch agrees with questions 7 to 9 in shape; its sign-off is with its user.
- 2026-12-12: play_launch signed off by the user, on questions 1 to 9 (at f5de540). Questions 1 to 6 now
  carry both realizers' sign-off. Section 11 (questions 7 to 9) still needs nano-ros's.
- 2026-12-12: nano-ros signed off by the user, on section 11 (questions 7 to 9, at e041510). All nine
  questions now carry both realizers' sign-off.
- 2026-12-19: section 12 proposed by nano-ros after the user's ruling that the analysis engine and the
  run-time checks are implemented in play_launch. Questions 10 to 13 need both realizers' sign-off.
- 2026-12-19: play_launch signed off by the user on questions 10 to 13 (play 118 session), on the
  condition that the analysis library lives in play_launch's ROS-free layer-2 workspace
  (`src/ros-launch-resolve/`), recorded in section 12.1. nano-ros's sign-off is the user's ruling of the same
  day in the nano-ros session. Section 12 is now agreed by both realizers.
- 2026-12-21: a missing fact makes the verdict `Unbounded`, naming each one, instead of a `Bound` resting on an
  `Absent` premise. This replaces the second half of question 2, and question 9's wording, with the rule of
  [proof-plan.md](proof-plan.md) (2026-12-19). Approved by the user in the nano-ros session. play 118 checked
  that play_launch has no such premise and relies on none. nano-ros's `Meets` with `gaps` has to change with
  it (section 3).
