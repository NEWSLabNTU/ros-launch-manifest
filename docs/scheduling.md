# Scheduling Specification Crate

**Crate:** `ros-launch-manifest-sched` (this repository's workspace,
alongside `types`, `check`, `model` and `derive`).

**Purpose:** portable scheduling specification and derivation shared
between `play_launch` (Linux RT, via `ros-launch-resolve`) and `nano-ros`
(RTOS targets). The integrator ships one small **platform file** per
target; per-node scheduling is **derived** from the timing facts the launch
tree and its contracts already state — read off the resolved SystemModel by
the `derive` crate — by a named, pluggable **priority assignment** policy
(`priority_assignment:`; in the code a `SchedMapper`, which is why this
document also says "mapper"), with explicit per-node **overrides** that
always beat derived values. The key was `mapper:` before rlm v0.3.7 (phase
98 N6) and is refused naming the new one since v0.3.9.

**Key invariant:** everything platform-agnostic (timing facts, chain
structure, priority *ordering*) is kept separate from platform
realization (OS priority numbers, scheduler classes, cores). The shared
part is the **algorithm**, not the output — each consumer runs its own
realizer over the same ranking core.

One schema: the **v2 platform file** (`<stem>.system.<target>.yaml`):
priority assignment + platform facts + overrides. This is what ships through the
contract discovery channels. The v1 `system.toml` scheduling schema
(hand-written tasks + `[[assign]]`) and its `.toml` bridge were removed in
v0.3.0 (play_launch phase 41.6); a `.toml` platform file is refused with
the v2 form. Its replacement is `priority_assignment: manual` plus
`overrides:`.

## Where scheduling facts come from

The mapper input is derived **once**, in this repository, by the `derive`
crate (`derive/src/lib.rs`): `mapper_input_from_model(&SystemModel,
&DeriveFacts) -> (MapperInput, DeriveReport)` reads the facts the *checker*
resolved per entity out of the resolved SystemModel and returns what the
mappers below rank, plus a report of what the model could not tell it. The
contract keys behind those facts are in
[launch-manifest.md](launch-manifest.md) and
[format-reference.md](format-reference.md).

| Fact | Rule (`derive/src/lib.rs`) |
|------|----------------------------|
| effective trigger | the model's per-path `trigger`; a path carrying none is `Unclassified`, **never** a timer (listed in `DeriveReport::paths_without_trigger`) |
| `rate_hz` | the fastest `Timer` trigger among the node's paths, and nothing else — authored `topics.<t>.rate` and `pub.<ep>.min_rate` are runtime promises no mapper reads |
| `deadline_us` / `path_budget_ms` | min over the node's paths' `max_latency` and its services' `max_response` |
| `criticality` | the model's effective (hazard-derived, phase 72) value when it carries one, else the advisory `high`/`medium`/`low` label |
| `claims_concurrency` | declared `concurrency.exclusive` sets sharing a member merge; concurrency is claimed unless one merged group covers every declared path (`exclusive: []` claims it; an absent declaration, or a single path, does not) |
| `exec_ms` | `DeriveFacts::path_exec_ms` keyed `"<node FQN>/<path>"`, else `DeriveFacts::node_exec_ms` and only when the node has exactly ONE path — with several, the split is unknown and attributing the whole node's cost to any one of them would overstate it |
| chains | `resolve_chains`: one per event chain that declares a budget — the causal route its `route:` selects (the longest by default, the earliest under `route: earliest`, since v0.3.54) from the scope's input topics to its output topics within its subtree, timer paths as `Boundary` elements (`period_ms = 1000 / rate_hz`), the rest as `Segment`s; chain criticality = max over members. An event chain that yields none is reported with a reason (`ChainSkip::{NoBudget, NoEndpoints, Cycle, NoRoute, NoPathOnRoute}`) |

**An input's release bound is carried, not ranked** (since v0.1.68). A
subscriber or a service server may state what bounds its arrivals:
`arrival_curve: { min_interarrival }` (a sporadic task's T_min; on the
endpoint itself before v0.3.32, refused there since v0.3.36), and the
target's platform file may serve it with a budget Q per period P under
`realization.nodes.<node>.reservations` ([below](#v2-platform-file); a
contract's `budget` + `budget_period` was deprecated in v0.3.31 and is
refused since v0.3.36, since a reservation is how a target runs the
callback).
The model carries them on `SubContract` and `SrvContract`
(`min_interarrival_ms`, `budget_ms`, `budget_period_ms`), and no mapper
reads them yet. A consumer that builds a task record per callback
reads them there: nano-ros RFC-0108 D1 classifies each callback as periodic,
sporadic, served or unanalysable, and refuses an unanalysable event input on
an image that supervises a deadline.

**A client's call mode is carried, not ranked** (since v0.1.69). A
service client (`cli.<e>.call`) or an action's clients (`actions.<a>.call`)
may state whether the callback that sends the request waits for the
response (`blocking`) or a later callback takes it (`async`). The model
carries it in `Contracts::cli_endpoints` and
`Contracts::action_cli_endpoints` (`CliContract::call`), absent when
unstated. A consumer with preemption levels reads it there: nano-ros
RFC-0108 D8.3 refuses a blocking call whose server runs at the client's
own level (a deadlock) or a less urgent one (an inversion), and reports an
unstated call to such a server.

**Cost is authorable, and a deadline is never a cost.** `DeriveFacts` is the
one input the model does not carry, because it differs per platform:
play_launch fills `node_exec_ms` from the platform file's `budget`
([below](#v2-platform-file)), nano-ros from its `[wcet]` profile. Neither is
synthesized from a `max_latency` — absent cost stays ABSENT, which is what
lets `MapWarning::ChainFeasibleWithoutWcet` report a chain as feasible *on
incomplete evidence* rather than as feasible
([Diagnostics](#diagnostics)).

`sched` itself stays a pure algorithm crate — no parser, no `model`
dependency — so `derive` sits *above* `model` (which already depends on
`sched`) instead of inside it.

On a model resolved before the trigger fact existed, every path reads as
`Unclassified`, the derivation ranks nothing, and the report lists every
path. That is deliberate: a stale model must be visible as such, not
scheduled from a guess.

> **Design issue #52** (landed R1–R4, tag `v0.1.37`): before this, each
> consumer built `MapperInput` itself and the two disagreed on the trigger,
> the chains, the criticality, `claims_concurrency`, `rate_hz`,
> `deadline_us` and `exec_ms`. `resolve_chains` is the port of
> play_launch's `manifest_graph` onto the model (`derive/src/graph.rs`).
> Adoption is staged: play_launch consumes it (phase-78), nano-ros's
> `nros-orchestration-ir::mapper_input` is still its own until phase-457.
> One seam is open — `MapperNode::scope` is the namespace the `manual`
> mapper's `[[assign]] scope =` selector matches, while `derive` copies the
> model's file-scope key; patched consumer-side for now. See
> [design-issues.md](design-issues.md).

## v2 Platform File

One file names one target (`target:` header). `posix` (Linux RT, with
`native` accepted as an alias) is typed concretely; any other target
parses as raw passthrough — the consumer (nano-ros) validates its own
per-target vocabulary. Schema and every rule below:
`sched/src/platform.rs`.

```yaml
target: posix                # required, non-empty
priority_assignment: chain_aware  # SchedMapper name, looked up in MapperRegistry
reservations: off            # off (default) | required — POLICY, so not under resources
resources:                   # platform facts, typed per target
  rt_priority_band: { min: 10, max: 40 }
  isolated_cpus: [0]
  rr_timeslice: 100ms        # the host's GLOBAL SCHED_RR slice; absent = unknown
overrides:                   # explicit per-node pins; beat derived values, always
  control_node: { priority: 20, core: 0 }
  obstacle_detector: { budget: 8000us, uclamp_max: 800 }
  telemetry_logger: { sched_class: SCHED_BATCH, nice: 10 }
  planner: { cpus: [4, 5] }
```

A platform file of any target may also state the terms of a supervised
budget's detection delay (since v0.3.22), which belong to the processor and
its scheduler rather than to the software:

<!-- yaml-check: skip — a fragment of a platform file, which needs its `target:` and scheduling keys -->
```yaml
supervision:
  tick: 1ms       # the period the monitor's clock is read at (positive)
  switch: 50us    # the interrupt plus thread switch a `timer` mechanism adds
```

A contract stated them as a root `supervision:` before v0.3.22; that copy
read for one release, deprecated, and is refused since v0.3.27. One contract checked for two targets takes each target's terms from
that target's file.

Since v0.3.34 (play_launch phase 107 C) a platform file of any target
also states how the target realizes the contracts: which mechanism detects
each fault reaction's fault, what checks each supervised bound and how its
run-time monitor is tuned, and what the executor does on a deadline miss.
These are a realizer's choices, not what the code does or must achieve:

<!-- yaml-check: skip — a fragment of a platform file, which needs its `target:` and scheduling keys -->
```yaml
realization:
  nodes:
    /control/emergency_stop:         # the node's FQN or its contract key, as `overrides:`
      fault_reaction:
        scan: { mechanism: diagnostics }       # qos | diagnostics | application
      supervise:
        paths.brake.max_latency: { mechanism: timer }   # a bound path below the node
        paths.brake.safe_state.settle:
          mechanism: timer                     # executor | timer
          early: { within: 1019ms, decrease: 0.15 m/s }   # a settle's only
          resume: { after: 3 periods }
      deadline_policy:
        brake: skip_next                       # continue | skip_next | abort
      reservations:                            # since v0.3.35
        sub.scan: { budget: 2ms, period: 100ms }   # sub.<e> | srv.<e>: one input's server
      arrival_ceiling:                         # since v0.3.72
        sub.scan: monitor                      # monitor | { enforce: defer | drop }
  event_chains:
    lidar_to_brake:
      supervise: { max_latency: { mechanism: timer } }
      deadline_policy: abort
```

Since v0.3.37 a platform file also states what runs measured on its target
(contract-semantics.md section 7, decision 4). A measurement holds for the
target it was taken on while one contract is built for every target, so the
contract keeps the designed bound and the platform file the observation, raw
and without a margin:

<!-- yaml-check: skip — a fragment of a platform file, which needs its `target:` and scheduling keys -->
```yaml
measured:
  links:                              # links.<name> in the contract
    host_serial: { max: 46.42ms, n: 4800, run: play_log/2026-12-10_10-00 }
    tsn_bus: { max: 2ms, configured: "TSN schedule, 1 ms cycle" }
  timers:                             # <node>/<path>: a timer path's release jitter
    /control/loop/tick: { jitter: 1.8ms, n: 9000 }
  paths:                              # <node>/<path>: take to publish
    /control/loop/tick: { max: 3.1ms, min: 0.4ms, n: 9000 }
  ages:                               # <node>/<subscriber>: data age at the take
    /control/loop/odom: { max: 12ms, n: 9000 }
```

A node is named by FQN or bare name, as in `overrides:`.

A consumer judges each link on the target. It reports `link-unsourced`
where the target neither measures the link nor states a bound its
configuration guarantees (`configured:` names what guarantees it, in place
of `n` and `run`). It reports `link-measured-exceeds` where the measured or
configured maximum is over the designed bound. The consumer also judges
each path and age: `path-measured-exceeds` and `age-measured-exceeds`
report a maximum over the path's `max_latency` or the subscriber's
`max_latency` (a measured age at the take is the sample's one-hop latency;
`max_age` before v0.3.48).

The consumer reads two values from here that replace deprecated contract
keys: a timer's jitter (replacing `trigger.timer.jitter`) and a path's
best case, `min` (replacing `min_latency`).

`early` and `resume` are read by the contract grammar's own rules
(`parse_realization_str`), so a value refused in a contract is refused here
with the same message. A contract wrote these as `fault_reaction.mechanism`,
`supervise: { mechanism, early, resume }` and `miss.action` before v0.3.34;
they read with a `deprecated-spelling` warning until v0.3.36 and are
refused since, and `play_launch migrate` prints the entry to write here.

`arrival_ceiling` (since v0.3.72) is how the node holds one input,
`sub.<endpoint>` or `srv.<endpoint>`, to its declared `arrival_curve`.
`monitor`: the node counts arrivals per window against the curve and
reports and reacts; its releases are not proved by this, it is a monitored
rate. `{ enforce: defer }`: a message beyond the curve waits, and is
counted, so the callback's releases keep the curve, with the enforcing
mechanism as the premise; a deferred message waits at most q/ρ behind a
token bucket of rate ρ, or q·m behind a `min_interarrival` m, where q is
the deferral queue's depth (the subscription's QoS depth), and the wait
adds to the input's latency. An arrival that finds the queue full is
dropped and counted: that is loss, against `max_outage`, so `defer` is
lossless only where the input's own arrival curve is known to fit.
`{ enforce: drop }`: beyond the curve, the arrival is dropped and counted
(loss, against `max_outage`). It fills the endpoint's `arrival_ceiling`.
An entry for an endpoint with no `arrival_curve` is unusable, and so is an
enforced one on a subscriber of a `lossless: true` topic.

`reservations` (since v0.3.35) is the server that runs ONE input's
callback: a budget Q per period P for `sub.<endpoint>` or
`srv.<endpoint>`, both durations with a unit, Q <= P. It fills the same
model fields the contract's `budget` + `budget_period` did
(`budget_ms`/`budget_period_ms` on `SubContract`/`SrvContract`), so a
consumer that builds a task record per callback reads it unchanged. It is
not `overrides.<node>.budget`: that reserves the whole node (Linux's
`SCHED_DEADLINE` runtime for its thread-group leader) and takes its period
from the node's rate. A target that cannot serve one callback apart (rclcpp
on Linux) simply states no entry. A supervision's
`reaction`/`enters` and `observes` stay in the contract: what a miss starts
and what shows the safe state reached are statements about the system.

A consumer folds the section into each parsed contract with
`Manifest::apply_realization(&realization, &fqn_of)`, before any rule reads
a mechanism, and reports from the returned `RealizationReport`: an
`Unstated` supervision (a mechanism neither states, now that the contract
need not), an `Overridden` contract value, an `Unusable` entry (a bound the
contract does not supervise, an `early` on a bound that is not a settle,
a reservation for an input the contract does not declare or for a kind that
is not an input),
and, over the whole launch tree, `Realization::unmatched` entries. `migrate`
reports each contract key with the entry to write and writes nothing, since
a contract does not say which target's file it belongs in.

- **`posix` `resources`** (`PosixResources`, `deny_unknown_fields`):
  `rt_priority_band: Option<PriorityBand>` (`{ min: i64, max: i64 }`,
  inclusive), `isolated_cpus: Vec<u32>` (advisory; not enforced by this
  crate). For `target: posix` the band is validated at parse time:
  `min <= max` and entirely inside Linux's legal `SCHED_FIFO`/`SCHED_RR`
  range `1..=99` (`POSIX_RT_PRIORITY_MIN`/`MAX`), else
  `PlatformError::InvalidPriorityBand`.
- **`posix` `overrides.<node>`** (`PosixOverride`): `priority:
  Option<i64>`, `core: Option<u32>`, `cpus: Vec<u32>`, `sched_class:
  Option<String>`, `nice: Option<i32>`, `uclamp_min`/`uclamp_max:
  Option<u32>`, `budget: Option<Duration>`.
  Keys use the same selector vocabulary as v1 `[[assign]].nodes`: full
  FQN or bare last segment. Parsing lives here; *applying* overrides is
  the caller's job (see [Consumers](#consumers)).

  Every combination rule is checked at parse time
  (`validate_posix_override`), because an override that reaches the
  syscall layer comes back as an `EINVAL` with no node name attached:
  `sched_class` must be one of the six real policies (**unknown is an
  error** — it used to become `SCHED_OTHER` silently, so a typo dropped a
  node out of real-time); `priority` only with `SCHED_FIFO`/`SCHED_RR`
  and `nice` only with `SCHED_OTHER`/`SCHED_BATCH`; `SCHED_DEADLINE`
  takes no CPU pin at all; `core` and `cpus` are mutually exclusive;
  `nice ∈ -20..=19`; `uclamp ∈ 0..=1024` with `min <= max` (the kernel's
  scale, `UCLAMP_MAX`, not a percentage). `uclamp_min` is a **no-op on RT
  policies** — they already default to 1024/1024 — so it parses and the
  consumer warns rather than silently doing nothing; `uclamp_max` is the
  useful RT knob, letting an RT thread run *below* the maximum performance
  point.

  `budget` is the **declared execution cost** — the only legitimate
  source for a `SCHED_DEADLINE` reservation's runtime, and the field
  `play_launch measure` emits. Written `8000us`/`8ms`; a bare number and
  the old `budget_us` spelling are refused (v0.3.0). It is not a proven WCET; it is a
  declared high-percentile observed cost used *as* an upper bound.
  `budget: 0us` is rejected: absent and zero are different answers, and a
  declared zero would silently mean "free".

  `sleep_setup` (since v0.3.70) is the CPU time the node's executor spends
  from reading the clock to starting its sleep. An executor that sleeps for
  a length computes it from that clock read, so its own setup and any more
  urgent work in between make a timer fire late by as much. A consumer
  charges it as release jitter on the node's timers: the least `w` with
  `w = sleep_setup + more urgent work in w`. Here zero is an answer: `0us`
  is an executor that sleeps until a point in time. Absent means not
  stated. It is stated per node, because the setup grows with what the
  executor holds; nodes sharing one executor state the same number.

- **`reservations`** (`ReservationMode`, top level beside `priority_assignment:`):
  `off` (default) or `required`. Deliberately not inside `resources:` —
  that holds facts about the machine, and whether to reserve is a policy
  choice. Opt-in because reservations are all-or-nothing within a band: a
  reserved node preempts every fixed-priority thread regardless of
  priority, so a band holding both loses the ordering the mapper
  computed. Without the switch, adding one `budget` would turn that
  rule into a hard error nobody asked for.

- **`rr_timeslice`**: the host's `SCHED_RR` slice, written `100ms`
  (the old `rr_timeslice_us` spelling is refused since v0.3.0). A platform *fact*,
  which is why it sits in `resources:` — on Linux the slice is a global
  sysctl (`/proc/sys/kernel/sched_rr_timeslice_ms`, default **100 ms**),
  not a per-task value, so the per-task `TaskPlatformSpec::time_slice`
  cannot express it. Since `v0.3.66` no mapper derives `SCHED_RR`, so it
  decides nothing; a tie warning reports it as information. Absent means
  unknown, never "assume the default".
- **Unknown target** (`zephyr`, `freertos`, …): `resources`/`overrides`
  parse as raw `serde_yaml_ng::Value` (`PlatformResources::Raw` /
  `PlatformOverrideEntry::Raw`) — untyped, never range-validated (e.g.
  Zephyr's negative cooperative priorities), passed through for the
  consumer to validate.
- Entry point: `parse_platform_file(path) -> Result<PlatformFile,
  PlatformError>` dispatches on extension — `.yaml`/`.yml` → this schema
  (`parse_platform_file_yaml`); `.toml` → `PlatformError::LegacyToml`,
  naming the v2 form.

```rust
pub struct PlatformFile {
    pub target: String,
    pub priority_assignment: String,
    pub reservations: ReservationMode,
    pub resources: PlatformResources,
    pub overrides: BTreeMap<String, PlatformOverrideEntry>,
}
```

## `SchedMapper` Trait and Registry

```rust
pub trait SchedMapper {
    fn name(&self) -> &str;
    fn map(&self, input: &MapperInput, facts: &PlatformFacts)
        -> Result<SchedPlan, MapError>;
    fn map_with_diagnostics(&self, input: &MapperInput, facts: &PlatformFacts)
        -> Result<(SchedPlan, MapDiagnostics), MapError> { /* default: map() + empty */ }
}
```

- **`MapperInput`** — dependency-free facts, built by `derive`
  ([above](#where-scheduling-facts-come-from)); not a serde type:

  ```rust
  pub struct MapperNode {
      pub name: String,                    // FQN
      pub scope: String,                   // namespace / event chain
      pub rate_hz: Option<f64>,            // terms: allow (a model field, Hz)
      pub deadline_us: Option<u64>,
      pub criticality: Option<Criticality>, // Low < Medium < High
      pub path_budget_ms: Option<f64>,     // filled by `derive`; read by no built-in mapper
      pub paths: Vec<MapperPath>,          // per-path facts (chain_aware only)
      pub claims_concurrency: bool,        // `false` == every path serialises
  }
  pub struct MapperInput {
      pub nodes: Vec<MapperNode>,
      pub chains: Vec<ResolvedChain>,      // chain_aware only
  }
  ```

  `claims_concurrency` is the one bit a mapper needs from a node's
  `concurrency:` declaration: a node whose callbacks all serialise behaves
  as a single-threaded executor and one claiming concurrency does not,
  which is what decides whether a **per-thread** reservation is sound.
  `false` is the safe default and matches an absent declaration.

- **`PlatformFacts`** — alias for `PlatformResources` (the platform
  file's parsed `resources`).
- **`SchedPlan`** — alias for `ResolvedTaskTable` (deliberately reused:
  "ordered priority/core/sched_class placement grouped by task, with
  member node names" is what every mapper produces). A rank holding one
  node emits a one-member task named after it; a rank holding several
  (nodes whose ranking fact is exactly equal) emits one task carrying all
  of them, named after the shared fact. Nodes with no usable facts
  collapse into `DEFAULT_TASK` (priority 0, no `sched_class` — non-RT).
- **`MapperRegistry`** — `register(Box<dyn SchedMapper>)`, `get(name)`;
  `with_builtins()` pre-registers **four** mappers: `manual`,
  `rate_monotonic`, `deadline_monotonic`, `chain_aware`. Consumers
  register additional mappers at link time; no dynamic loading.
- **`MapError`** — `MissingPriorityBand`, `InvalidPriorityBand`,
  `Resolve(SchedError)`.

## Built-in Mappers

- **`manual`** — derives nothing: every node is placed in `DEFAULT_TASK`,
  so the file's `overrides:` are the only placement. Needs no priority
  band; ignores `facts`. (Until v0.3.0 it reproduced the v1 task +
  `[[assign]]` resolution and was reachable only through the `.toml`
  bridge.)
- **`rate_monotonic`** — higher `rate_hz` → higher priority, spread
  linearly across `resources.rt_priority_band` (rank 0 → `band.max`,
  last → `band.min`; a narrow band produces ties, never inversions).
  Deterministic: rate descending; nodes at **exactly** the same rate
  collapse into ONE rank, with members ordered by node name. No `rate_hz`
  → `DEFAULT_TASK`. Requires a valid posix band
  (`sched/src/mapper.rs`).
- **`deadline_monotonic`** — same shape, ranked by `deadline_us`
  ascending (shorter deadline → higher priority); equal deadlines collapse
  the same way.
- **`chain_aware`** — chain-first shaping; the primary mapper for
  systems declaring end-to-end `event_chains:`. Detailed below.

### An exact tie is a fact, and every mapper treats it the same way

All three deriving mappers share ONE answer to "what does a tie mean". It is
stated here because `rate_monotonic` and `deadline_monotonic` used to answer
it differently: they sorted by rate/deadline and broke the tie by NODE NAME,
so two 30 Hz nodes got priorities 40 and 30. A different priority between
equal-period nodes is a policy statement, and there the policy was the
alphabet — renaming a node changed who preempts whom (design issue #53, in
`v0.1.38`).

**Collapse.** Rate-monotonic theory assigns equal periods equal priority, so
the band is spread over the number of **distinct** values, not the number of
nodes: four nodes at two rates take two levels, not four
(`rank_groups`/`spread_priority`, `sched/src/mapper.rs`). Equality is exact
and on the value as declared — 30 and 30.000001 do not tie, and nothing is
rounded into one: the collapse states a fact the contract carries, and a
tolerance would invent one it does not. A rank holding more than one node is
ONE task carrying all of them as sorted `members`, named after the fact they
share (`rate_hz=30`, `deadline_us=5000`) rather than after any one member — a
task named `/a` holding `/a` and `/b` would read as a task holding only `/a`.
A one-node rank still names itself after its node, so nothing moves for
untied plans. The consumer explodes a grouped task into one task per member
before applying overrides, so a multi-member task is transparent downstream.

**Run under FIFO, and report.** Every tie runs under `SCHED_FIFO`, and
`tie_warnings` (`sched/src/chain_aware_mapper.rs`) reports each tied set as a
`MapWarning::UnmitigatedPriorityTie`. Under `SCHED_FIFO` a started job runs
to completion against its equals and only a more urgent priority preempts
it, which is what the response-time proof models: one level, one slot per
node (`proofs/docs/premises.md`). A tied node whose job never finishes holds
its equals off, which is why the tie is reported.

`SCHED_RR` is never derived (since `v0.3.66`). Until then the mapper derived
it for a tie whenever `resources.rr_timeslice` was shorter than the shortest
period among the tied nodes. But RR's slice expiry preempts a started job in
favour of an equal and requeues it behind them, which breaks the proof's
`hold` rule: a certificate for such a tie would be checked and still prove
nothing about the run. An explicit `SCHED_RR` in an `overrides:` entry is
still honoured; it is that entry's statement, not the mapper's.

The warning still carries the host's slice and the shortest period, as
information. Each mapper answers the period from the fact it ranks on:
`1/rate_hz` (`period_from_rate`), the deadline under the implicit-deadline
assumption, or for `chain_aware` the shortest budget among the node's paths
(`shortest_node_budget_us`). Absent is not zero, and a non-positive or
non-finite rate is not a period.

**Band-compression ties are ties too.** Five distinct rates in a three-level
band produce equal priorities; they run under `SCHED_FIFO` and are reported
like an exact tie.

Both simple mappers emit `class: real_time` and `sched_class: SCHED_FIFO`
per ranked node, and populate `warnings`
only — `details` (per-rank `--explain` provenance) remains a `chain_aware`
feature. Neither writes the typed `posix` placement: **`ResolvedTask::posix`
stays `None` for these two**, so the consumer reads the `sched_class`/`priority`/`core` trio for these plans.
That looks like an oversight and is not — play_launch's `derive_reservations`
and `report_jitter_placement` both test `task.posix` for real-time-ness, so
filling it would make every `rate_monotonic` task reservation-eligible and
silence its jitter warnings. Changing it is a separate decision from the tie
rule.

**Applying `overrides` is not part of the trait** — "override beats
derived, always" is mapper-independent logic the caller applies after
`map()` returns.

## The `chain_aware` Mapper

Derives a global priority order from the chains in `MapperInput::chains`
(PiCAS-style: drain chains toward their sinks), falling back to
criticality-bucketed rate/deadline ordering for everything else. Those
chains are *derived* routes, one per event chain with a budget — the
`chains:` vocabulary was removed in phase 68 W4 and nothing authors a route
by hand. When `input.chains` is empty the mapper degrades gracefully to the
fallback, which is how a system with no event chains (and nano-ros today)
runs it. Implementation: `sched/src/chain_aware_mapper.rs`.

![From contract facts to two schedulers: the agnostic core and the two realizers](img/mapper-pipeline.png)

Algorithm (steps 1–4 platform-agnostic, 5–6 POSIX realization):

1. **Feasibility** (`chain_feasibility`). Per chain: `sampling_cost_ms = Σ
   over boundary elements (period_ms + exec_ms)`; `controllable_ms =
   max_latency_ms − sampling_cost_ms`. Not strictly positive →
   `MapWarning::ChainInfeasible`, chain excluded from shaping (members fall
   through to the non-chain path). An ABSENT `exec_ms` is still *counted* as
   zero — there is nothing better to count — but each such boundary is
   recorded and reported as `MapWarning::ChainFeasibleWithoutWcet`, so a
   `feasible` verdict computed from missing evidence does not read as a
   measured one. (Same rule as the static `chain-sampling-feasibility` check
   — see
   [contract-theory.md](contract-theory.md#cross-scope-chains-and-sampling-cost).)
2. **Chain order.** Criticality descending (chain criticality = max over
   member nodes, derived by the caller), controllable-slack ascending,
   name ascending.
3. **Within a chain** (`chain_item_order`). Walk elements sink→source: each
   causal *segment* ranks drain-toward-sink (`nodes_in_topo_order`
   reversed); each maximal run of timer *boundaries* keeps its walk position
   but is internally re-ordered rate-monotonically (shorter `period_ms`
   first, node name to break that).
4. **Non-chain remainder** (`non_chain_item_order`). Bucket by criticality
   (High, Medium, Low, none), then order by one unified ascending time
   budget per path: the timer period (`1000/rate_hz`) for timer paths, the
   declared `max_latency_ms` for input paths. Under the implicit-deadline
   assumption RM *is* DM, so the one comparison reproduces both orderings
   and interleaves a mixed bucket instead of splitting it by trigger kind.
   Paths with no derivable budget — `once`, `aperiodic`, `unclassified`,
   or an input path with no declared `max_latency` — never rank, and their
   node falls to `DEFAULT_TASK` unless another of its paths ranked. Items
   with **exactly** equal (criticality, budget) collapse into one rank
   (`tie_group`).
5. **Band compression** (POSIX realizer, `assign_priorities_compressed`).
   Runs are seeded one per item, except that a maximal run sharing one
   `Some(tie_group)` is merged up front — that collapse is unconditional,
   not scarcity-driven. While the run count exceeds the band's inclusive
   width (`max − min + 1`), adjacent runs merge tail-first, first within the
   same `fine_group` (segment / boundary run / bucket), then within the same
   `coarse_group` (the same chain); never across the chain/non-chain divide
   or a criticality bucket. If still too wide, the overflow clamps into
   `band.min` (ties, never inversions) with `MapWarning::BandTooNarrow`
   naming the irreducible class count, the width and the clamped classes.
   Priorities are dense from `band.max` downward — not the linear spread of
   the simple mappers.
6. **Node projection.** A node's final priority = **max** over all its
   ranked paths (this also resolves nodes shared across chains). The RT
   policy is then chosen per node by the shared tie rule
   ([above](#an-exact-tie-is-a-fact-and-every-mapper-treats-it-the-same-way)),
   with the period read as the shortest budget among the node's paths
   (`shortest_node_budget_us`). Unlike the two simple mappers, `chain_aware`
   *does* write the typed placement: each ranked task carries
   `posix: Some(PosixPlacement { sched: Fifo|Rr, affinity: Inherit, uclamp:
   None })` beside the `sched_class` and `priority` fields.

### Agnostic core / realizer split

The mapper is split so RTOS consumers can reuse the ranking without the
Linux priority model:

- **`chain_aware_rank(&MapperInput) -> RankedPlan`** (also
  `ChainAwareMapper::rank`) — steps 1–4 only. No `PlatformFacts`, no
  band, no OS priorities, infallible.

  ```rust
  pub struct RankItem {
      pub node: String,
      pub path: String,
      pub fine_group: usize,            // segment / boundary-run / bucket;
                                        // doubles as RTOS executor grouping
      pub coarse_group: Option<String>, // chain name; None = non-chain
      pub tie_group: Option<usize>,     // Some ⇒ unconditional collapse
      pub provenance: String,
  }
  pub struct RankedPlan { pub items: Vec<RankItem>, pub warnings: Vec<MapWarning> }
  ```

  `items` order *is* the priority order, highest first.
- **`realize_posix(ranked, input, facts)`** — private; steps 5–6.
  Reached through `ChainAwareMapper::map` / `map_with_diagnostics`.
  Split-parity is test-asserted: realize(rank(input)) is byte-identical
  to the pre-split combined output.
- nano-ros implements its **own realizer** (`realize_rtos`) over the
  same `RankedPlan` — see [Consumers](#consumers).

### Diagnostics

`map_with_diagnostics` returns `MapDiagnostics { details, warnings }`
(deliberately non-serializable — diagnostic output, never embedded in a
model):

- `ChainAwareDetail { node, path: Option<String>, priority, provenance }` —
  per-(node, path) `--explain` rows; `chain_aware` always fills `path`.
  Provenance strings, verbatim from the mapper:
  `derived(chain_aware: <chain> segment drain <k>/<n>)`,
  `derived(chain_aware: <chain> boundary RM period=<p>ms)`,
  `derived(chain_aware: non-chain criticality=Some(High) budget_ms=<b>)`
  (criticality rendered as Rust `Debug` of the `Option`),
  each suffixed `-> prio <p>` by the realizer — e.g.
  `derived(chain_aware: points_to_cmd segment drain 2/2) -> prio 39`.
- `MapWarning`, all four variants:
  - `ChainInfeasible { chain, sampling_cost_ms, budget_ms }` — sampling cost
    alone consumes the chain's budget; no priority assignment fixes it.
  - `ChainFeasibleWithoutWcet { chain, boundaries_without_wcet }` — the
    verdict was `feasible`, but one or more timer boundaries carry no
    `exec_ms` and were counted as ZERO, so it is feasible *on incomplete
    evidence*, optimistic by an unknown amount. Each entry is a
    `"<node>/<path>"`. An evidence problem, not a scheduling one; this is
    what an absent declared cost produces, and why no cost is ever
    substituted from a deadline.
  - `UnmitigatedPriorityTie { priority, nodes, rr_timeslice_us,
    shortest_period_us }` — two or more nodes ended at the same priority.
    They run under `SCHED_FIFO`; `SCHED_RR` is never derived (since
    `v0.3.66`). Both numbers are carried as information, both `Option`; an
    absent `rr_timeslice_us` means the platform file did not state it, never
    "assume the 100 ms default". Emitted by `rate_monotonic` and
    `deadline_monotonic` too since `v0.1.38` (design issue #53), not only by
    `chain_aware`. (The variant keeps its name for compatibility.)
  - `BandTooNarrow { distinct_classes, band_width, clamped }` — the band
    could not hold the classes remaining after every legal collapse; the
    lowest were clamped into `band.min` (ties, never inversions).
    `clamped` labels them `chain '<name>'` or `non-chain bucket`, deduped,
    in ranked order.

`rate_monotonic` and `deadline_monotonic` populate `warnings` only —
`details` (per-rank `--explain` provenance) remains a `chain_aware` feature.

## Chain Vocabulary (`chain.rs`)

![Chain anatomy: segments, boundaries, and what the route leaves out](img/chain-anatomy.png)

The two element kinds are the whole of why a route is not just a list of
nodes. A **segment** is a run of input-triggered paths: a message crosses it
run-to-completion, and where it lands in the order is a scheduling decision.
A **boundary** is a timer-triggered path: the message waits for a clock, and
no priority assignment shortens that wait. Everything else in the graph --
a second input into a boundary, a consumer off the route, a `sampled: true`
read -- is still scheduled, but from its own local facts rather than from
the chain's budget.

A deliberate minimal mirror of the `types` crate's Vocabulary v2, so that
`sched` stays a pure algorithm crate: it never reads a contract, never
parses one, and depends on `types` for nothing but the `Duration` spelling
(no `check`, `model` or `derive` dep). All data types serde round-trip; the two
data-carrying enums (`EffectiveTrigger`, `ChainElement`) are adjacently
tagged so their YAML stays plain mappings, no `!tags`:

- `EffectiveTrigger` — `Timer { rate_hz } | Input(endpoints) | Once |
  Aperiodic | Unclassified`; `period_ms() = 1000/rate_hz`, `None` for a
  non-positive or non-finite rate.
- `MapperPath { name, effective_trigger, max_latency_ms, exec_ms,
  inputs, outputs, max_jitter_ms, miss }` — the per-(node, path)
  requirement unit. `max_latency_ms` is the **deadline** fact; `exec_ms` is
  the separate **cost** slot, in milliseconds, filled only from a declared
  budget ("no WCET is ever invented"). `max_jitter_ms` is a spread, not a
  second deadline: a path carrying one has a stability requirement that
  best-effort placement cannot honour, which is all a mapper does with it.
- `MapperMiss { tolerate_n, tolerate_w, consecutive, action }` +
  `MapperMissAction { Continue, SkipNext, Abort }` — deadline-miss handling,
  mirrored from the contract vocabulary rather than re-exported (these
  types are `Serialize + Deserialize`; the contract types are
  Serialize-only). `requires_detection()` is true of every form of it;
  `is_enforceable_on_linux()` is true only of `Continue`, which is what CBS
  already does on an exhausted reservation — the other two are obligations
  on the node, and a realizer must report them rather than silently
  substituting `Continue`.
- `ConcurrencyContract { exclusive: Vec<Vec<String>> }` — a node's declared
  exclusion relation between its own paths. **Absent is not empty**: no
  declaration means every path serialises (what `rclcpp`'s implicit
  `MutuallyExclusive` group and nano-ros's `default_cbg_type` already do),
  while `exclusive: []` is the opposite claim. The map that holds it
  carries the distinction; a bare `Vec` would lose it.
- `ChainSemantics { Reaction, Age }` — **nothing branches on this**, here or
  in the checker. It survives only as a field of `ResolvedChain` that
  crosses into `system_model.yaml` and on to nano-ros; every route this
  crate now sees is derived, and a derived route is `Reaction`.
- `SegmentNode { node, path }`; `ChainElement` —
  `Segment { nodes_in_topo_order: Vec<SegmentNode> }`
  | `Boundary { node, path, period_ms, exec_ms }`.
- `ResolvedChain { name, criticality, max_latency_ms, semantics,
  elements }`. Chain-level criticality does not exist in the authored
  vocabulary — it is derived as the max over member nodes.

**Where the route comes from.** This crate takes chains already resolved:
it has no launch DAG and no topic graph, by design. `derive::resolve_chains`
(`derive/src/graph.rs`) builds them from the model — the critical path of
the subgraph between an event chain's two ends, topologically sorted by
construction and fork-join correct (`max` over branches, not a sum). Before
phase 68 W4 the caller instead took an authored `segments:` list verbatim,
which was already author-linearized — so the fan-in tie-break rule in the
crate's doc comments (longest-path-to-sink, then deadline, then name) had
never had an input that would distinguish it from declaration order. Both
`chains:` and `segments:` are parse errors today.

## Validation Helpers

Pure functions over an already-derived `SchedPlan`; the caller decides
warn-vs-strict and presentation (`--sched-apply`, `--explain`):

- **`band_violations(plan, band)`** — every non-default task whose
  priority falls outside `[band.min, band.max]`. Two kinds of task are
  skipped rather than compared, because neither HAS a priority to compare:
  the synthesized default task, and any task whose typed placement returns
  `PosixSched::priority() == None` — i.e. a `SCHED_DEADLINE` reservation,
  whose `priority` field is absent, not zero. Comparing those was the same
  defect class as the `SCHED_OTHER 10` task once "clamped" into the RT band:
  a state Linux cannot represent, and fatal under strict mode.
- **`rate_priority_contradictions(input, plan)`** /
  **`deadline_priority_contradictions(input, plan)`** — pairwise scan: a
  node with strictly higher rate (or strictly shorter deadline) than
  another must not land at strictly lower priority.
  `rate_monotonic`/`deadline_monotonic` never trigger this by
  construction. `chain_aware` triggers it **by design** — chain rank
  deliberately overrides raw timing facts — so the consumer suppresses
  those as chain-intended; hand-authored overrides and the `manual`
  mapper's independent tasks can trigger it as genuine mistakes.

## Task types (`TaskDef`)

A task's portable head and its per-platform sub-tables. The v1
`system.toml` file that authored them with `[[assign]]` rules is gone
(v0.3.0); the types remain because nano-ros's own `system.toml` `[tasks.*]`
block and the SystemModel's `execution.tasks` use them.

A task is one named set of scheduling parameters and its placement, to
which nodes and callback groups are bound: the AUTOSAR OS task into which
runnables are mapped, with the periodic task model's period, deadline and
budget on its head. On an RTOS it is one task running an executor over the
callback groups bound to it; on Linux play_launch applies it to every
thread of a node's process. Until v0.3.10 it was called a *tier*. Since <!-- terms: allow -->
v0.3.11 a `system.toml` that writes `[tiers.<name>]` or `group_tiers` is <!-- terms: allow -->
refused, naming the new key and `migrate`, which rewrites the file
(`system_config::migrate_system_toml_str`). The model's key is
`execution.tasks` since schema 5; a schema-4 (or older) model's
`execution.tiers` is rewritten on read. <!-- terms: allow -->


```toml
# ===== GENERIC (portable — byte-identical across platforms) =====
[tasks.control]
class = "real_time"        # best_effort | real_time | time_triggered | interrupt
deadline    = "50ms"
period      = "20ms"
budget      = "5ms"
deadline_policy = "warn"   # ignore | warn | skip | fault
spin_period = "1ms"
# above = "transport"      # optional: placed above the reserved transport band

# ===== PLATFORM (same shape per target, values differ) =====
[tasks.control.posix]      # `native` accepted as alias
priority    = 80
sched_class = "SCHED_FIFO"
core        = 1
[tasks.control.freertos]
priority    = 12
stack_bytes = 8192
deadline    = "40ms"       # optional per-platform tighten
```

Every duration field is written with a unit (`ns`/`us`/`ms`/`s`). Since
v0.3.0 a bare number is an error asking for one, and the `<name>_us`
spellings (`deadline_us`, `period_us`, `budget_us`, `spin_period_us`,
`time_slice_us`, `rr_timeslice_us`) are unknown fields. A SystemModel
written before the Duration migration still loads:
`SystemModel::from_yaml_str` rewrites those keys in `execution.tasks` (a
bare number there was microseconds).

- `deny_unknown_fields` on the generic `TaskDef` head — a stray
  `priority` on the head is a parse error; that is what enforces "no
  priority leakage" portability.
- **`above = "transport"`** on the head (`ReservedBand`, a closed set whose
  one member is `transport`; anything else is a parse error, and the key is
  refused in a platform sub-table). It states a system fact, not a number:
  the task is placed above the port's reserved transport band instead of in
  its application pool. This crate only carries it; the realizer that owns
  the port's address plan (nano-ros RFC-0079 section 6) places the task, and
  decides what a platform without a transport band does with it.
- **`TaskPlatformSpec`** per target sub-table (`posix`, `freertos`,
  `zephyr`, `threadx`, `nuttx`): `priority` (a level, `i64` to admit
  Zephyr negative coop priorities, or `default`; below), `stack_bytes`,
  `core` (one CPU) or `cpus` (several, an affinity mask; not both),
  `sched_class`, `nice` (`-20..=19`, `SCHED_OTHER`/`SCHED_BATCH` only),
  `uclamp: { min, max }` (Linux uclamp, `0..=1024`, an absent bound the
  kernel's own; `min` is a no-op on an RT policy),
  `preempt_threshold`, and per-platform overrides of the generic head:
  `deadline`, `budget`/`period` (sporadic budget + replenishment period,
  both required for a sporadic policy — lets one platform's kernel sporadic
  server engage, e.g. NuttX `SCHED_SPORADIC`, without affecting other
  targets), and `time_slice` (round-robin slice among same-priority tasks;
  ThreadX-only today, ignored elsewhere — on Linux the slice is the global
  `resources.rr_timeslice`, not a per-task value).
- **`priority: default`** (`Priority::Default`, since v0.3.66) is the
  scheduler's default policy: `SCHED_OTHER` on Linux, tuned by `nice`, and
  on an RTOS what its scheduler gives a thread no priority was asked for. A
  `SCHED_OTHER`, `SCHED_BATCH` or `SCHED_IDLE` task writes it instead of a
  priority 0 its policy has no use for; `SCHED_FIFO`/`SCHED_RR` with it are
  refused. It is not "no constraint" and never the top level: every level
  sorts above it, and a fixed-priority response-time analysis does not
  analyse such a task, so it gets no response time (on Linux it costs the
  real-time tasks nothing beyond what the fair server charges). The
  synthesized default task (the nodes no task claims) is `default` too.
- **`resolve(tasks, assigns, nodes, target) -> ResolvedTaskTable`**
  (`resolve.rs`), for a caller that builds tasks and `AssignRule`s in
  memory: explicit `nodes` selectors win over `scope` selectors
  (silently); a same-level double-claim for two *different* tasks →
  `SchedError::NodeMatchedByMultipleTasks` (duplicate claims for the
  same task are accepted); missing
  `[tasks.<t>.<target>]` → `MissingPlatformSpec`; unmatched selectors →
  `UnknownNodeSelector`/`UnknownScopeSelector`. Output sorted priority
  descending. `ResolvedTask` is the flat 14-field record (placement from
  the platform sub-table, policy from the generic head, effective
  `deadline_us = spec ?? head`, sorted `members`, plus the typed
  `posix: Option<PosixPlacement>`); its duration fields are microseconds
  (`period_us`, `budget_us`, `deadline_us`, `spin_period_us`) because it is
  the wire to play_launch and nano-ros, while `TaskDef` carries `Duration`.
  **`SCHED_DEADLINE` is not authorable on a task**: the task schema has
  no per-task runtime, so a `sched_class = "SCHED_DEADLINE"` sub-table is
  a `PosixError::UnknownSchedClass` naming the v2 platform file instead of
  a reservation invented from nothing.
- These types do double duty: the SystemModel's `execution.tasks`
  reuses `TaskDef`/`TaskPlatformSpec` (re-exported through the `model`
  crate), so one schema serves nano-ros's `system.toml` tasks, the
  model's applied-task layer, and the mapper pipeline.

## Consumers

### play_launch / ros-launch-resolve (Linux RT) — shipped

The full pipeline lives in `ros-launch-resolve`
(`resolve/src/ros/sched_loader.rs`, `sched_derive.rs`); `play_launch`
consumes it and owns the apply layer. User guide:
play_launch `docs/guide/rt-scheduling.md`.

- **Discovery** (v2 files only): explicit `--sched <path>` > overlay
  (`--contracts` / `$PLAY_LAUNCH_CONTRACTS` / XDG / `/etc`, layout
  `<root>/<pkg>/launch/<stem>.system.<target>.yaml`) > provider sidecar
  next to the launch file. Same channels as contracts. `--target`
  (default `posix`) must match the file's `target:` header.
- **Derive pipeline** (`derive_sched_plan`): build the `MapperInput` with
  `derive` ([above](#where-scheduling-facts-come-from)) → parse platform
  file → look up mapper in `with_builtins()` → `map_with_diagnostics` →
  flatten grouped tasks to one task per node → **apply overrides**
  (selector = FQN or bare name; a priority-only override implies
  `SCHED_FIFO` + `real_time` and promotes the node out of the default task;
  overriding a chain member below its chain rank warns) → band violations
  (clamp + warn, or error under `--sched-apply strict`) → rate/deadline
  contradiction warnings (with chain-intended suppression).
- **`SCHED_DEADLINE` is derived HERE, not in this crate.** The mapper never
  emits a reservation; `sched_loader` does, because the decision needs the
  platform file's `reservations:` mode, the declared budgets and which
  nodes are containers — none of which the mapper sees. The rules:
  runtime from the declared `budget`, period from `1/rate_hz` propagated
  along a chain from its source, deadline declared-else-period;
  all-or-nothing within the RT band (a reserved thread preempts every
  fixed-priority one, so a band holding both loses the derived ordering);
  scoped to nodes carrying a timing fact; **containers exempt**, since
  `--container-mode isolated` is the default and without the exemption
  nearly every system would hard-error. The parameters ride the portable
  task head (`budget_us`/`deadline_us`/`period_us`) so a later `up`, which
  reads the model and never the platform file, can rebuild them.
- **Where it runs**: fresh derive on `check --sched [--explain]`,
  `resolve`, `launch`, and `run`. `up <model.yaml>` does **not**
  re-run the mapper — it reads the model's `execution.tasks` +
  `execution.bindings` (see below).
- **What lands in the SystemModel**: only the applied schedule —
  synthesized `TaskDef`s + `bindings` (FQN → task, default task
  excluded). **No resolved plan is embedded** (`execution.sched` landed
  and was reverted, 2026-07-20 maintainer decision, rlm `f090400`): the
  model is *input*; causality + execution modeling is each consumer's
  job. Mapper identity, chain decomposition, per-path ranks, and
  diagnostics exist only on a fresh derive — hence `up --explain`
  shows degraded `derived((applied): task ...)` provenance.
- **Apply layer** (play_launch): `--sched-apply off|warn|strict`
  (default `warn`; on `launch`, `up`, and `run`); per-TID
  `sched_setattr(2)` across `/proc/<pid>/task/*` — not
  `sched_setscheduler(2)`, which cannot express `SCHED_DEADLINE`, uclamp or
  any `sched_flags` value — plus `sched_setaffinity(2)` where the policy
  permits one; non-root via the `CAP_SYS_NICE` `play_launch_rt_helper`
  (`play_launch setcap`). Applied to regular nodes, container processes
  (re-applied on respawn), and composable nodes on their LOADED event.

  ```bash
  # Sidecar <stem>.system.posix.yaml shipped next to the launch file
  # (or in the overlay) is discovered automatically:
  play_launch check --sched --explain <pkg> <launch_file>  # derived plan + provenance
  play_launch launch <pkg> <launch_file>                   # derive + apply (warn on failure)
  play_launch launch <pkg> <launch_file> --sched-apply strict   # abort if apply fails

  # Explicit platform file:
  play_launch check --sched bringup.system.posix.yaml --explain <pkg> <launch_file>
  ```

### nano-ros (RTOS) — shipped, derived path opt-in

nano-ros pins this repository and consumes the **agnostic core**, never the
posix realizer. Design of record: nano-ros RFC-0050 §"Input model" and
RFC-0052 §"system-model RTOS mapper".

- **Derivation**: `nros-orchestration-ir::mapper_input` still builds
  `MapperInput` itself, from the resolved SystemModel's input layers
  (`structure.nodes`, `contracts.node_paths`, `contracts.pub_endpoints`)
  — never from any embedded plan. It reconstructs the trigger from
  `input: []` plus the first output's `min_rate_hz`, passes no chains and
  reads the criticality label, so it ranks from different facts than
  play_launch does. Its phase-457 replaces the module with a call into
  `derive` ([above](#where-scheduling-facts-come-from)), at which point the
  `min_rate_hz` reconstruction goes and `resolve_chains` gives nano-ros the
  same chains play_launch ranks by. Until then `chain_aware_rank` degrades
  to the criticality-bucketed rate/deadline fallback by construction.
- **Realizer**: `realize_rtos` maps the `RankedPlan` onto per-RTOS
  capabilities (`SchedCaps`: priority count, numbering direction, EDF,
  sporadic reservation, preemption threshold, affinity) for
  posix/Zephyr/FreeRTOS/ThreadX/NuttX, recording per-dimension
  native/backfill/degrade provenance. Its v1 realizes activation,
  urgency, deadline, and budget (e.g. Zephyr native EDF via
  `k_thread_deadline_set`, NuttX `SCHED_SPORADIC` budgets); placement
  and preemption-threshold are modeled in `SchedCaps` with runtime
  support landed, but the realizer does not emit them yet (later
  waves). `RankItem.fine_group` doubles as its executor grouping.

  **What an RTOS realizer decides, per dimension.** The order is the
  crate's; what enforces it is the target's. Each dimension resolves to a
  kernel primitive where the target has one and to the executor where it
  does not, and the third outcome, a recorded degradation, is a fact
  about the image rather than a silent substitution:

  | dimension | native, where the kernel has it | backfilled by the executor |
  |---|---|---|
  | urgency, preemption | task priority (Zephyr, FreeRTOS, ThreadX), `SCHED_FIFO` (POSIX) | nothing above the kernel can preempt |
  | deadline | Zephyr `k_thread_deadline_set` (EDF among equal priorities) | a per-callback monitor, then the declared `miss` action |
  | budget | NuttX `SCHED_SPORADIC` | a sporadic gate: no further dispatch until the next replenishment |
  | release window | none | a time-triggered frame around the callback |
  | starvation | none | a scheduled gap once a task has run too long without blocking |

  The executor column is why `MapperMiss::is_enforceable_on_linux()` is not
  the same question on an RTOS: `SkipNext` and `Abort` are obligations a
  cooperative executor between callbacks *can* discharge, where CBS on Linux
  can only continue.
- **Authoring**: nano-ros authors its own `system.toml` (its bringup
  config: `[tasks.*]`, `[[node_overrides]]`, lifecycle, bridges — a
  superset role, ingested via the model's system-config layer, reusing
  `sched::TaskDef`). It does **not** yet author v2
  `<stem>.system.<target>.yaml` platform files — its resolver plumbs
  `--sched`, but the workspace sync never passes it. The derived
  (mapper) path activates only when a model carries no declared
  `execution.tasks`.

## Distribution & Cross-Repo Sharing

- **Authored in** this repo and consumed as a **git dependency pinned by
  tag** — there is no vendored copy and no submodule. play_launch pins it
  from three manifests that must name the same tag (naming one tag is what
  makes cargo resolve ONE instance; two revisions would make `SystemModel`
  two incompatible types); nano-ros pins its own. Consumers may sit on
  different tags — check them before assuming API parity, and read
  [CHANGELOG.md](../CHANGELOG.md) for what moved between two.
- **Dependencies:** `serde`, `thiserror`, `toml`, `serde_yaml_ng`, and
  `ros-launch-manifest-types` for the `Duration` spelling. Pure host code;
  no parser, no `check`/`model`/`derive` deps, no runtime deps — which is
  what lets `derive` depend on `sched` and not the reverse.
- **Portability:** generic facts and the ranking core are byte-identical
  across platforms; platform numbers exist only in per-target sub-tables
  (v1), the posix realizer (Linux), or consumer-owned realizers (RTOS).

## Design of Record

- play_launch `docs/superpowers/specs/2026-07-01-shared-scheduling-crate-design.md`
  — v1 / shared-crate design.
- play_launch `docs/superpowers/specs/2026-07-16-rt-config-v2-design.md`
  — v2 derived-scheduling design (Phase 41).
- nano-ros `docs/design/0050-system-model.md`, `0052-system-model-rtos-mapper.md`
  — cross-repo agreement: input-only model, algorithm-shared-not-output,
  per-consumer realizers (2026-07-20, supersedes the earlier
  "scheduling SSoT" direction).

## Typed `posix` Placement (`posix.rs`)

`sched_class: Option<String>` + `priority: i64` + `core: Option<u32>` made
illegal states representable and left every consumer re-deriving which fields
were live from a string. A task could carry `sched_class: "SCHED_OTHER"` beside
`priority: 10` — a state Linux cannot express, which shipped into
`system_model.yaml` and was fatal under strict mode.

```rust
pub enum PosixSched {
    Idle,
    Batch    { nice: i32 },
    Other    { nice: i32 },
    Fifo     { priority: i32 },
    Rr       { priority: i32 },
    Deadline { runtime_ns: u64, deadline_ns: u64, period_ns: u64, overrun: bool },
}

pub enum PosixAffinity { Inherit, Cpus { cpus: Vec<u32> }, Cpuset { path: String } }

pub struct PosixPlacement {
    pub sched: PosixSched,
    pub affinity: PosixAffinity,
    pub uclamp: Option<(u32, u32)>,
}
```

Each variant names only the parameters that policy actually has, so `Batch` has
no priority, `Fifo` has no nice, and `Deadline` has neither — it carries a
reservation. `PosixAffinity` is an enum rather than two optional fields because
a CPU mask and a cpuset are mutually exclusive *and* policy-dependent:
`SCHED_DEADLINE` may not use `sched_setaffinity(2)` at all, since a deadline
thread's affinity may not be narrower than the root domain it was created on
(`EPERM`). `PosixPlacement::validate` rejects the rest.

Two consequences worth stating, because both correspond to shipped defects:

- **`PosixSched::priority()` returns `None` for `Deadline`** — absent, not
  zero. A deadline thread preempts every fixed-priority thread regardless of RT
  priority, which is why the kernel gives it a reservation instead of a number.
  `band_violations` skips such tasks rather than comparing them against the RT
  band, the same way it skips the default task.
- **`requires_reset_on_fork()` is a method, not a field**, and true only for
  `Deadline`. `SCHED_FLAG_RESET_ON_FORK` reads as hygiene but the kernel resets
  scheduling in `sched_fork()`, which runs for *thread* creation as well — so
  setting it on `SCHED_FIFO` stops threads created after an apply sweep from
  inheriting the policy, leaving an arbitrary subset of a node's threads at
  `SCHED_OTHER`. Measured downstream, not theorised.

`overrun` is `SCHED_FLAG_DL_OVERRUN` (deliver `SIGXCPU` on an exhausted
reservation), set from `deadline_policy: fault`. The enum serializes with an
internal `policy:` tag in `snake_case`.

`ResolvedTask::posix: Option<PosixPlacement>` is **additive**: `sched_class`,
`priority` and `core` remain for one release so consumers migrate without a
lockstep bump. When present, the typed placement is authoritative. It is
filled by the v1 `resolve()` path for `posix`/`native` targets and by
`chain_aware`; `rate_monotonic` and `deadline_monotonic` leave it `None`
([above](#an-exact-tie-is-a-fact-and-every-mapper-treats-it-the-same-way)),
and no mapper in this crate ever emits `Deadline` — that is the consumer's
derivation ([Consumers](#consumers)).
