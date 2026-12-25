# Launch Manifest

*This is the manifest format specification. For the formal theory
behind timing contracts and composition rules, see
[contract-theory.md](contract-theory.md).*

## Introduction

ROS 2 launch files declare which nodes to run but not which topics they
create. Topic creation happens in source code — publishers and subscribers
are invisible until runtime.

A **launch manifest** is a sidecar YAML file that describes what one launch
file contributes to the communication graph: its nodes, their endpoints,
the topics and services that wire them, and optional timing contracts.
Where a launch file says *what to run*, the manifest says *what communicates
and at what quality*.

**Terminology:** "manifest" is the document; "contract file" is the file
that carries it on disk (`<stem>.contract.yaml`, matching the launch
file's stem). The two are used interchangeably — CLI surfaces
(`--contracts`, `--no-provider-contracts`) say "contract", the format
model says "manifest". They are one artifact, not two.

**How to read this document:**

- **[Manifest Elements](#manifest-elements)** — the building blocks: scope, node, topic, path, etc.
- **[Background](#background)** — design principles, dataflow patterns, contracts, timing, and timestamps.
- **[Worked Example](#worked-example)** — a complete multi-scope perception pipeline.
- **[Format Reference](#format-reference)** — field-level syntax lookup for writing manifests.
- **[Vocabulary v2](#vocabulary-v2)** — `trigger:`, `sync:`, `buffer:`, `event_chains:` and the derived route.
- **[Fault detection and reaction](#fault-detection-and-reaction)** — `hazards:`, `fault_reaction:`, `safe_state:`, and the FTTI arithmetic.
- **[Operational modes](#operational-modes)** — `capabilities:`, `modes:`, the fallback sequence and per-mode `overrides:`.
- **[Static Validation](#static-validation)** — checker rules and example diagnostics.

## From Launch Files to Manifests

A manifest mirrors the launch file it describes. Each launch file concept
maps to a manifest element. Matching colors show the correspondence:

![Launch file to manifest mapping](img/manifest-mapping.png)

| Launch XML | Manifest YAML | What the manifest adds |
|------------|---------------|------------------------|
| `<arg>` | `args:` | Typed parameters: bool, choices, string |
| `<node>` / `<group>` | `nodes:` | Named endpoints (pub/sub/srv/cli) |
| `<remap>` | `topics:` | First-class wiring: type + QoS + rate |
| `if="$(var ...)"` | `if:` / `unless:` | Conditions on any entity |
| `<include>` | `includes:` | Child scope with its own manifest |
| *(in source code)* | `paths:`, `event_chains:` | Timing contracts: latency, outage, loss |

The key difference: in launch files, topics are implicit in source code
and connected via `<remap>`. In manifests, topics are **first-class** —
declared with message type, QoS, and rate, and explicitly wired to node
endpoints.

### Directory Structure

Contracts are resolved through two channels, checked in order for every
scope (first hit wins): **overlay** then **provider**. Both derive the
same `<stem>` from the launch file — strip the `launch/` subdirectory and
`.launch.xml` / `.launch.py` extension, append `.contract.yaml`.

**Provider sidecar** (on by default) — the contract ships right next to
the launch file it describes, in the package's own install tree:

```
share/
├── tier4_control_launch/
│   └── launch/
│       ├── control.launch.xml
│       └── control.contract.yaml
├── tier4_system_launch/
│   └── launch/
│       ├── system.launch.xml
│       └── system.contract.yaml
└── autoware_launch/
    └── launch/
        ├── planning_simulator.launch.xml
        └── planning_simulator.contract.yaml
```

This is the natural home for a contract a package maintainer ships
alongside their own launch file: `<launch-file-dir>/<stem>.contract.yaml`.
Disable it with `--no-provider-contracts` (`play_launch check`/`launch`).

**User overlay** (`--contracts <dir>`) — a separate tree, keyed by
`package/launch/stem.contract.yaml`, for contracts a downstream user
supplies without touching (or having write access to) the installed
package:

```
<dir>/
├── tier4_control_launch/
│   └── launch/
│       └── control.contract.yaml
├── tier4_system_launch/
│   └── launch/
│       └── system.contract.yaml
└── autoware_launch/
    └── launch/
        └── planning_simulator.contract.yaml
```

The overlay channel is checked first, so an overlay entry always wins
over a provider sidecar for the same scope — useful for patching a
contract without rebuilding the package. `pkg: None` scopes (a launch
file referenced by raw path, not through a ROS package) use the `_`
convention in both channels: `<dir>/_/launch/<stem>.contract.yaml`.

The flat `<manifest-dir>/<pkg>/<stem>.yaml` layout (`--manifest-dir`) was
the original transitional channel and has been removed (Phase 40.6) now
that every known user has migrated to the provider/overlay layout above.

## The Manifest Model

A manifest describes a **scope** — one launch file's contribution to the
graph. Scopes contain nodes, topics, services, and child scopes.

![Manifest model: scopes, nodes, and wiring](img/manifest-model.png)

### Manifest Elements

- **Scope.** A manifest file describes one scope. A scope corresponds to
  one launch file (or one `<group>` block). Scopes form a tree that
  mirrors the launch file include hierarchy. The scope's namespace
  (from the launch tree) determines how relative topic keys are resolved.
  See [Scopes](#scopes), [Includes](#includes),
  [Directory Structure](#directory-structure).

- **Node.** A leaf execution entity — a ROS 2 node or composable node.
  Declares named **endpoints**: pub, sub, srv, cli. Optionally declares
  causal **paths** with timing constraints. Composable nodes appear as
  regular nodes — the container is a deployment detail. A composable node
  belongs to the manifest of the launch file that contains the
  `<load_composable_node>` tag, not the container's launch file.
  See [Nodes](#nodes).

- **Endpoint.** A named port on a node. Four kinds: `pub` (publishes),
  `sub` (subscribes), `srv` (serves a service), `cli` (calls a service).
  Endpoints can have properties: rate, state, required, max_latency,
  max_outage.
  See [Nodes](#nodes),
  [Subscriber Modes](#subscriber-modes-state-and-required).

  Endpoint names are **local to the node** within the manifest. The
  `topics:` section wires endpoints to ROS topics using `node/endpoint`
  refs:

  ```yaml
  nodes:
    controller:
      pub: [cmd]                   # "cmd" is the endpoint name

  topics:
    command/control_cmd:
      type: autoware_control_msgs/msg/Control
      pub: [controller/cmd]        # node_name/endpoint_name
  ```

  `pub:` / `sub:` appear at two levels — don't confuse them:
  - On a **node** — declares endpoint names (`pub: [cmd]`)
  - Inside a **topic** — lists which endpoints are wired (`pub: [controller/cmd]`)

- **Topic.** First-class wiring between endpoints. Topic keys are **ROS
  topic names** — either relative or absolute. See
  [Topic Name Resolution](#topic-name-resolution), [Topics](#topics),
  [Quality of Service](#quality-of-service),
  [Timestamps and Data Flow](#timestamps-and-data-flow).

  The same topic can appear in multiple manifests across the scope tree.
  Contract fields — `type:`, `rate:`, the topic-level `qos:` block,
  `lossless:` and `depends_on:` — must agree across all declarations; `pub:`
  and `sub:` endpoint lists are merged by the checker. Per-endpoint `qos:` overrides live on a node and are
  local to its declaring scope. Each scope only references its own nodes
  in endpoint lists.

- **Service / Action.** Request-response wiring. Service and action keys
  follow the same naming rules as topics — ROS names, relative or
  absolute. The same service can appear in multiple manifests; `type:`
  must agree, `server:`/`client:` are merged.
  See [Services and Actions](#services-and-actions).

- **Include.** A child scope. Maps to `<include>` in launch files. The
  include name is the ROS namespace (from `<push-ros-namespace>`). Each
  include references a child manifest file. See [Includes](#includes).

- **Args and Conditions.** Manifests can declare `args:` (named parameters
  resolved from the launch tree) and `if:` / `unless:` conditions on a
  node, topic, service, action or path — the five entities the grammar
  accepts them on; an include takes neither. These mirror `<arg>` and
  `if="$(var ...)"` in launch XML.
  See [Args](#args), [Conditions](#conditions).

  When args and conditions are used, the manifest goes through a pipeline
  before checking:

  1. **Substitute** — replace `$(var name)` with values from scope args
  2. **Filter** — remove entities where `if:` is false or `unless:` is true
  3. **Cleanup** — refs to removed conditional nodes are silently dropped;
     topics/services that lose all endpoints on both sides are removed
  4. **Check** — run validation rules on the filtered manifest

  Example: if `launch_validator` is `"false"`, the validator node is
  removed, and `[validator/input]` is dropped from the topic's sub list.
  If the topic still has publishers, it survives with a warning. If it
  loses both sides, it's silently removed.

- **Paths.** Named causal relations (trigger → output) with timing
  constraints: `max_latency`, `min_latency`, `max_jitter`,
  `miss:`, and `safe_state:` when the path is a hazard reaction. Declared on nodes
  (node-level paths, input/output are endpoint names) and scopes
  (scope-level paths, input/output are topic names). No launch file
  equivalent — this is the contract layer that manifests add.
  See [Paths](#paths), [Latency and Data Freshness](#latency-and-data-freshness),
  [Loss Bounds](#loss-bounds).

## Background

### Modularity and Standalone Checking

The manifest design is **modular** — each manifest is self-contained
and semantically valid regardless of where it sits in the launch
hierarchy. You can check the full `autoware.launch.xml` (all
subsystems), just `control.launch.xml` (one subsystem), or a single
leaf launch file. The checker produces valid results at every level.

This is why the same topic can appear in multiple manifests. When
`control.yaml` subscribes to `/localization/kinematic_state`, it
declares `type: nav_msgs/msg/Odometry` — even though `localization.yaml`
already declares the same type for the same topic. The duplication is
intentional: if you launch `control.launch.xml` alone (without
localization), the checker still knows the expected message type and
can validate the manifest independently.

The **`consistency` rule** is the mechanism that makes this work. It is a
cross-scope rule and runs only in the consumer's merge layer
(`resolve/src/ros/manifest_loader.rs`); there is no per-manifest half.

- When checking a single manifest, all declarations are local — no
  conflicts possible.
- When checking a manifest tree (multiple scopes), the checker merges
  declarations for the same resolved topic name. Five fields must agree
  where two scopes both declare them — `type:`, `rate:`, the topic-level
  `qos:` block, `lossless:` and `depends_on:` — and each is an error when
  they do not. (A topic's `drop:` and `max_transport:` were among them
  until each was refused.)
  Where only one scope declares a field, the merged topic takes it.
  `pub:` and `sub:` lists are merged. Per-endpoint `qos:` overrides are
  not merged — they apply to the endpoint they decorate.

This is the opposite of a centralized model where a parent manifest
"owns" topic declarations. A centralized model would break standalone
checking — a leaf manifest would be incomplete without its parent.

### Independence from ROS Launch

The manifest format is a **plain YAML specification** — it does not
parse launch files, evaluate substitutions, or depend on ROS
infrastructure. The manifest doesn't know its own namespace or args
until check time.

The **launch tree provides context** to the manifest:

- **Namespace**: from `<push-ros-namespace>` — used to resolve relative
  topic keys
- **Args**: from `<arg>` declarations and `<let>` assignments — used to
  substitute `$(var name)` and evaluate conditions
- **Parent-child relationships**: from `<include>` tags — used for
  scope-tree bound checks

This context is captured in the **scope table** (produced by the launch
parser; carried in the SystemModel's `structure.scopes` — the
`record.json` artifact that originally carried it is retired). The
checker receives the scope
table and applies it: substitute args, resolve relative names, filter
conditions. The manifest itself is inert.

This separation means manifests work with any tool that produces a
scope table — not just the ROS 2 launch system. A different build
system, a test harness, or a manual scope table all work the same way.

### Subscriber Modes: `sampled` and `required`

ROS 2 nodes subscribe to topics in two patterns:

- **Causal** (default) — the node reacts to each incoming message via a
  callback. If no messages arrive, the node does nothing. This creates a
  causal dependency in the dataflow graph.

- **Polled** (`sampled: true`) — the node reads the *latest* value when
  it needs it (e.g., on a timer tick), ignoring intermediate messages.
  Common pattern: `InterProcessPollingSubscriber` in Autoware. Polled
  subscriptions do **not** create causal dependencies.

The `required` flag is orthogonal — it says whether the node needs to
receive at least one message before it can operate.

**Example:** NDT scan matcher needs a pointcloud map before it can
localize, but reads the map once and polls for updates. Sensor points
drive the computation causally:

```yaml
nodes:
  ndt_scan_matcher:
    sub:
      sensor_points:
        min_rate: 10Hz          # causal — triggers alignment
      map:
        sampled: true              # polled — read latest, not every update
        required: true           # must receive at least one map
      initial_pose:
        sampled: true              # polled — feedback from EKF
    pub:
      ndt_pose:
        min_rate: 10Hz
```

**The four combinations:**

| `sampled` | `required` | Behavior | Example |
|---------|-----------|----------|---------|
| false | false | Causal, optional — callback on each message | Debug subscriber |
| false | true | Causal, must have data — node waits for first message | Sensor input |
| true | false | Polled, can be absent — reads latest or nothing | Velocity hint |
| true | true | Polled, needs initial value — reads latest, but must get one first | Map data |

**If omitted:** `sampled` defaults to `false` (causal). `required` defaults
to `false` (optional). An endpoint with no properties is causal and
optional — the most common case.

**Effect on the graph:** `sampled: true` is a feedback loop's delay
element. If EKF publishes a pose that NDT subscribes to as `sampled: true`,
the checker does not flag the cycle: NDT reads the latest pose on its own
release, so a message does not release the cycle again. A cycle with no
delay element on it is an **algebraic loop** (`causal-dag`, naming the
cycle). A loop with a delay element is well formed, and a requirement on
it is an event chain on one topic ([Feedback loops](#feedback-loops)).

**Which path reads it: `reads:`** (since v0.3.50, design issue 65). A path
names the sampled subscriptions it reads without being triggered by them:

```yaml
nodes:
  ndt_scan_matcher:
    sub:
      sensor_points: { min_rate: 10Hz }
      map: { sampled: true, required: true }
    pub:
      ndt_pose: {}
    paths:
      align:
        trigger: { input: [sensor_points] }
        reads: [map]
        output: [ndt_pose]
```

A route from a sampled input lands on the paths that read it, and waits
for the reader's next release: one period plus jitter for a timer path,
and for an input-triggered path the triggering input's worst gap (its
`max_outage`, else its derived period plus the producer's jitter;
`consequence::read_wait_ms`). A sampled subscription no path names is read
by the node's timer paths, the reading before v0.3.50. `trigger` and
`reads` are the two relations a path has to an input: one releases the
path and carries data, the other carries data only. With `buffer: queue`
a read drains the whole queue, so the reader's job handles every message
that arrived during the wait; that is the reader's cost, not the hop's.
A queue may have only one reader (`reads-queue-shared`).

A sampled subscription may also trigger a path, as an rclcpp callback that
stores the message does (`sampled-triggering`, a warning). That is two
facts (since v0.3.51, RFC-0155 D3): the triggered path is an ordinary
triggering hop, released by the producer's arrivals and on the nominal
route if it publishes, and the paths that read the cache are sampled hops.
On a route, `sampled: true` breaks a feedback loop only through the reads,
not through the triggered path; the `causal-dag` rules still treat every
sampled edge as breaking a cycle.

**Lifecycle (managed) nodes.** A ROS 2 lifecycle node has a state
machine (Unconfigured → Inactive → Active → Finalized) and only
publishes / runs callbacks in the Active state. Contracts on such
nodes apply to steady-state active operation; the runtime monitor
gates checks on the node being in the Active state, skipping
false violations during startup and state transitions.

Declare a lifecycle node with `lifecycle: true` on the node:

```yaml
nodes:
  lidar_driver:
    lifecycle: true
    pub:
      pointcloud: { min_rate: 10Hz }   # applies when driver is Active
```

Static checking is unaffected — the flag is purely a signal for runtime
monitoring. See [Nodes](#nodes) for the field definition.

See [Nodes](#nodes) for the full endpoint property tables.

### Topic Name Resolution

Topic keys, service keys, and event chain `input:`/`output:` follow the
same resolution rule:

- **Absolute** (`/localization/kinematic_state`): used as-is
- **Relative** (`command/control_cmd`): resolved by the checker as
  `<scope_ns>/<key>` using the scope's namespace from the launch tree

Example: scope ns `/control`, topic key `command/control_cmd`
→ resolved: `/control/command/control_cmd`

The scope namespace is **not** declared in the manifest — it comes from
the launch tree's scope table at check time. This means the same
manifest resolves to different absolute names depending on where it's
included in the launch hierarchy.

**When to use each:**
- **Relative** for topics you publish — they're naturally in your namespace
- **Absolute** for topics you subscribe to from other scopes — makes the
  cross-scope dependency explicit
- **Relative** for intra-scope wiring between your own nodes

See [Topics](#topics) for the full field table and consistency rules.

### Dataflow Topologies

Nodes connect in three basic topologies, each with different latency
and timing behavior:

**Pipeline (series)** — the most common pattern. Each node processes
and forwards to the next. Latencies add:

```
in → [cropbox: 5ms] → [ground_filter: 15ms] → [detector: 30ms] → out
                        total: 5 + 15 + 30 = 50ms
```

In Autoware, the perception pipeline (sensor → preprocessing →
detection → tracking → prediction) is a series chain.

**Fork-join (parallel)** — two branches merge at a fusion node. The
fusion node waits for both inputs. Latency = max(branches) + fusion:

```
      ┌→ lidar detection (50ms) →┐
in →  │                          ├→ fusion (20ms) → out
      └→ camera detection (30ms) →┘
                   total: max(50, 30) + 20 = 70ms
```

In Autoware, object merger and radar fusion follow this pattern —
multiple sensor streams converge at a fusion node. See
[Multi-Input Fusion](#multi-input-fusion)
for how timestamps are handled at the fusion point.

**Periodic (timer-driven)** — a timer-driven node polls the latest
state from a buffer. Breaks the causal chain:

```
upstream → [state buffer] → [EKF, period=100ms] → out
             worst case: data waits up to one full period
```

In Autoware, the EKF localizer runs on a timer, polling buffered pose
and twist measurements. The multi-object tracker can also run
periodically with delay compensation.

See [contract-theory.md](contract-theory.md#composition) for the formal
composition rules (latency, rate, outage) for each topology.

### Derived Rates

A topic's publication rate is a **consequence**, not a declaration. The
facts are already in the manifest — a timer path publishes at its own
rate, an input-triggered path publishes at the rate its inputs arrive — so
`topics.<t>.rate` written by hand is a second copy of something the
graph computes. The derivation is
`resolve/src/ros/manifest_graph.rs::derive_topic_rates`, memoised over the
merged topic index.

Per path:

| Trigger | Derived rate |
|---------|--------------|
| `timer: { rate: R }` | **R**. This is the only source; nothing else creates messages. |
| `input: [...]`, **no** `sync:` | the **SUM** of its inputs' rates |
| `input: [...]`, **with** `sync:` | the **MIN** of its inputs' rates |
| `once` | `Unknown` — it fires exactly once |
| `aperiodic` | `Unknown` — the contract says nothing about when |
| unclassified (no trigger, no `input:`) | `Unknown` — a path with no declared trigger |

The fan-in case is the one worth stating twice. A subscription callback
fires once per message on *each* topic it is registered for, so a path
triggered by two 10 Hz topics runs **20 times a second**. Taking the min
in both cases is the natural-looking mistake, and it understates a fan-in
node's load by exactly the factor that decides whether it fits. A
synchroniser is the other case: it emits one output per matched set, so it
is paced by its slowest input — which is what `sync:` present *is*.

Per topic: the rates of every path producing it **add**, across endpoints
and across publishing nodes alike, because they publish independently.

`Unknown` is a first-class answer carrying a **reason**, never zero and
never an error. A topic with no declared publisher, a publisher endpoint
no declared path produces, or a cycle in the dataflow graph each yield
`Unknown` with that reason, and **any unknown contributor makes the whole
sum unknown** — a partial sum would be a lower bound presented as a rate.
Reporting 0 Hz would be a claim; omitting the topic silently would read as
"nothing to say".

**What reads the derivation:**

- `derivable-rate` (info) / `rate-mismatch` (warning) — a declared
  `topics.<t>.rate` against the derived one. The info says the
  declaration is a deletable copy.
- `derivable-min-rate` (info) / `min-rate-mismatch` (warning) — the same
  for a publisher's `min_rate`, which is the topic rate one hop
  earlier. Attributed **only where the topic has exactly one publisher**:
  with several the derived rate is their sum, and dividing it back out
  would present a bound as a rate. A promise *below* the derived rate gets
  nothing — it is a true but loose lower bound.
- `derived-rate-hierarchy` (error, as `rate-hierarchy`) — a subscriber
  asking for more than the graph delivers; a `state` subscriber is exempt.
  This is the form that survives deleting the declared `rate`, which
  `rate-hierarchy` alone reads. The derived rate is exact (any unknown
  contributor leaves it unknown), so the requirement is certainly unmet.
- `sync-feasibility` runs a second time on derived rates
  (`manifest_loader.rs::check_sync_feasibility_on_derived_rates`), only
  where an input's rate is derived but not declared, so deleting the
  declared copy cannot silence a real warning.

**An on-demand publisher** (`pub: { <ep>: { aperiodic: true } }`, v0.1.49)
says the opposite of a rate: it publishes when asked -- a service call, an
operator's command -- and promises none. That is not what an omitted
`min_rate` says (nothing at all), and the difference is acted on. A
consumer derives no rate for the topic and generates no runtime rate
monitor for the endpoint; `rate-hierarchy` refuses a topic `rate`
beside it and, when every publisher of the topic is on demand, a
non-`sampled` subscriber's `min_rate`. The key is refused beside
`min_rate` and under `sub:`/`cli:`. The Autoware Safety Island's
comfortable-stop operator is the case: `max_velocity_candidates` is
published from the `operate` service callback, and the 10 Hz floor its
contract once had to give it became two `rate-hierarchy-runtime`
violations on the board at start-up.

Measured on `rt_workspace`: deleting all three `rate` **and** all five
`min_rate` left the derived schedule byte-identical — eight of that
file's nine copies of `100` were consequences of its one timer.

### Latency and Data Freshness

Latency and age serve different concerns:

- **Latency** constrains processing — declared on **paths**
- **Age** constrains data freshness — declared on **subscriber endpoints**

**`max_latency`** — the time from when the *triggering input arrives
at this node/scope* to when the output is published. Declared on node
paths and event chains.

```
sensor_points ──→ [cropbox: 5ms] ──→ [ground_filter: 15ms] ──→ [detector: 30ms]
                  ├── 5ms ──┤        ├──── 15ms ────┤          ├── 30ms ──┤
                  └────────────── scope max_latency: 50ms ─────────────┘
```

**Measurement points:**

- **Node `max_latency`**: from `rcl_take` of the trigger input to
  `rcl_publish` of the output. This is pure processing time — transport
  to the next node is NOT included.
- **Scope `max_latency`**: from the first `rcl_take` inside the
  scope to the last `rcl_publish` out of the scope. This INCLUDES
  internal transport between nodes within the scope.

A scope bound covers internal transport that individual node bounds do
not — but it is **not** required to exceed their sum, and the two checks
that read it differ on exactly this point. The per-manifest
`chain-latency` rule compares the bound against the flat sum Σ node
latencies + declared transport, which is conservative and wrong for
parallel branches; the consumer's topology-aware check compares it
against the critical path, where two branches contribute `max`, not their
sum. Where a route can be traced the second supersedes the first (see
[The derived route](#the-derived-route-and-what-it-costs)). Transport
latency is declared per subscriber, `max_transport` on a `sub:`
endpoint — a single ROS topic can have heterogeneous transport
(intra-process ~0ms, SHM <1ms, network 5-10ms), so the hop into each
subscriber has its own number. (The topic-level `max_transport`, read as
the default of every subscriber that states none, is deprecated since
v0.1.60, phase 90 G3; `play_launch migrate` copies it onto those
subscribers.) The per-manifest flat sum reads only that topic-level
value, so once it is moved onto the subscribers the flat sum carries no
transport; the topology-aware check reads each subscriber's (converging
the flat sum on it is design issue #55's third reader, and would change
the warnings of contracts that state subscriber transports today).
Hops without `max_transport` contribute 0 to the bound sum — the
undeclared transport is absorbed into the scope's residual headroom.

**Transmission quality** (since v0.3.48, nano-ros #6880) is stated on a
**subscriber endpoint** with two primitive keys, both in time, so neither
depends on the publisher's rate:

- **`max_latency`** — the longest delay of a delivered sample over this
  one hop, from the publish to the take. A sample later than this counts
  as lost. The link the subscriber names must be designed within it
  (`link-exceeds-latency`).
- **`max_outage`** — the longest interval, on the receiver's own monotonic
  clock, with no **on-time** take (one within `max_latency`). The clock
  starts when the subscription is **created**, so a missing first sample
  counts; the target's platform file may state `discovery: { allowance }`,
  added to that first interval only. A run on the target may write how long
  each subscriber took to match, `measured.discovery.<node>/<subscriber>:
  { max, n, run }` (an upper bound, since v0.3.70), and a measured `max`
  over the allowance is `discovery-measured-exceeds` (a warning). It accrues only while the current
  mode's contract has a path publishing the topic, so a dead or hung
  publisher still accrues it, and outside such modes nothing does. A
  topic whose every publisher is `aperiodic`, `once`, or external with no
  rate is refused (`outage-aperiodic`).

A third key bounds the span before the hop (since v0.3.55, rlm #23):

- **`max_publish_age`** — how old a sample may already be when it is
  published, from the instant its data describes to its publication. It
  names no source, so a consumer whose input topic differs between
  deployments (an EKF's IMU) still states it; it is judged once a launch
  tree binds the subscriber, by walking upstream to where the sample's
  stamp starts ([Timestamps and Data Flow](#timestamps-and-data-flow)).
  The origin states its capture-to-publish time as a fact,
  `source_latency`, on its publisher (or on an external topic's
  `external: { side: pub, source_latency }`).

The data age at the consumer is then at most
`max_publish_age + max_latency + max_outage`: three disjoint spans, so the
age itself is derived and no key is a sum of others.
Consecutive losses are `max_outage` times the publisher's rate, jitter is
the spread of latency, and the QoS reliability, depth and history are the
mapper's choice: none of them is a key. `max_age` is refused since
v0.3.48; `play_launch migrate` rewrites it (see the Nodes table).

**`availability: { min, over }`** bounds what `max_outage` cannot: many
short outages adding up. In every window of length `over` (sliding, from
the subscription's creation) the **down-time** — the time each gap spends
past `max_outage` — is at most `(1 - min) × over`. It needs a
`max_outage`, is monitored at run time, and is reported "monitored, not
proven" at build time (`availability-unproven`), since proving it needs a
model of the link's losses.

**`outages: { max, in }`** (since v0.3.55) bounds how often silences
begin. An **outage episode** is a gap between on-time takes longer than
the topic's nominal gap, the longest gap a healthy topic shows: the
fastest producing timer's period plus its release jitter and its
publishing path's response spread, plus the subscriber's `max_latency` (a written topic `rate` is a consequence, never
an input, so it gives none; with a jitter or the `max_latency` unstated the
bound is not judged, `outages-unverified`); in
any window of length `in`, at most `max` episodes start. `max_outage`
bounds each episode's length and `outages` their frequency: per-hop
`max_outage` alone does not compose along a chain, since two hops can take
turns being silent, so a chain's silence and availability need both. It is
monitored at run time and reported "monitored, not proven" at build time
(`outages-unproven`).

```yaml
links:
  lan: { max_transport: 8ms }
nodes:
  planner:
    sub:
      objects:
        min_rate: 10Hz
        link: lan
        max_latency: 20ms       # one hop; a later sample is lost
        max_outage: 200ms       # no on-time sample for at most 200ms
        availability: { min: 0.999, over: 60s }
      map:
        sampled: true
        required: true           # no outage bound: map data may be old
```

**Runtime monitoring** times each take against `max_latency` (where the
link's clocks are synchronised; otherwise every take counts as on time
and `max_latency` is judged statically only), and tracks the current gap
against `max_outage`. A breach of `max_outage` is always a finding; a fault
reaction happens only where `fault_reaction` is stated.

**Static checking** compares `max_latency` with the transport of the link
the subscriber names (`link-exceeds-latency`), refuses `max_outage` where
no publisher is expected to send (`outage-aperiodic`), and composes the
outages along an event chain (`outage-tightness`). It composes a
subscriber's publish age upstream and names each missing fact
(`publish-age-unbounded`) or a bound past the requirement
(`publish-age-exceeds`), and refuses `source_latency` on a publisher that
only copies an input's stamp (`source-latency-forwarder`). `lifespan-age` compares
a topic's QoS `lifespan` with `max_latency + max_outage`. The
fault-reaction derivation reads `max_outage` as a detector's interval
where the node evaluates it (`fault_reaction.mechanism: diagnostics` or
`application`)
(see [Fault detection and reaction](#fault-detection-and-reaction)).

See [Nodes](#nodes) for the subscriber field table and
[Paths](#paths) for the `max_latency` field table. See
[Verification Rules](contract-theory.md#verification-rules) for the
full composition and checking rules.

**Heterogeneous transport on a single topic.** The same ROS 2 topic can
have subscribers with very different transport latency: an
intra-process subscriber sees ~0ms, a same-machine SHM subscriber sees
< 1ms, and a cross-network subscriber sees 5–10ms. To express this,
each subscriber endpoint names the **link** its hop crosses, and the
link's `max_transport` is that subscriber's. The checker uses it as the
edge weight from the publisher to that subscriber in critical-path
computation:

```
edge[pub → sub].transport = links[sub.link].max_transport ?? 0
```

(A topic-level `max_transport` was refused in v0.3.15, one written on the
subscriber itself in v0.3.17; `play_launch migrate` rewrites both.)

Critical path becomes per-sink:
`latency = max_pred( pred.latency + edge[pred → node].transport )
         + node.processing`.

```yaml
topics:
  /sensor/pointcloud:
    type: sensor_msgs/msg/PointCloud2
    pub: [lidar/output]
    sub: [perception/input, debug_recorder/input, remote_viz/input]

links:
  in_process: { max_transport: 0ms }   # intra-process
  shm: { max_transport: 1ms }          # same-machine SHM
  network: { max_transport: 10ms }     # the network

nodes:
  perception:
    sub:
      input: { link: in_process }
  debug_recorder:
    sub:
      input: { link: shm }
  remote_viz:
    sub:
      input: { link: network }
```

The transport is sub-side only — a publisher does not know which
subscriber receives data over which transport, but a subscriber knows
how it consumes. Pub-side `max_transport` is not part of the format.

**Links (since v0.3.4).** A transport that several subscribers cross, or
one that is an assumption about a platform rather than a promise, is
stated once as a named link, with where its number comes from
(design: `docs/design/links.md`):

```yaml
links:
  host_serial:
    max_transport:
      duration: 56ms
      source: { measured: { max: 46.42ms, n: 12, margin: 0.2, run: "board runs fr-a1..3" } }
    clock: unsynced                  # the default: only arrivals can be timed

nodes:
  handler:
    sub:
      availability: { link: host_serial }
```

A subscriber's `link:` puts the link's `max_transport` on that
subscriber, so the walk, the derivation and the chain sums read it
exactly as a written one (the precedence above is unchanged). Writing
both `link:` and `max_transport:` on one subscriber is refused. A
best-effort link (serial, TCP, DDS between processes or hosts) has no
derivable worst case; its bound is measured, and a link with no
`source:` is `link-unsourced` (a warning). A `max_transport` written on
a subscriber instead is refused since v0.3.17 (the info
`transport-inline` from v0.3.4, deprecated in v0.3.16); `play_launch
migrate` writes the link.
A link whose bound is the deployment's (the same contract launched on a
single host and across a network) reads it from the launch tree, as any
duration may (since v0.3.53): `max_transport: $(var hop_same_host) ms`.
The reference is its provenance, so it takes no `source:`; until a
consumer evaluates it the link stands with no number.
No runtime monitor holds a link: the bound is measured and sourced, and
`play_launch check --against <run>` holds it (`transport-exceeded`, an
error, when a message in the run took longer). `monitor:` is parsed and
not read (play_launch phase 97 P5, not adopted).

### Node and Scope Contracts

Contracts are defined at two levels, serving different roles:

**Node contract** — owned by the component developer. Declares what the
node needs (assumption) and what it promises (guarantee):

```yaml
nodes:
  ground_filter:
    sub:
      input: { min_rate: 10Hz }        # assumption: 10 Hz input
    pub:
      output: { min_rate: 10Hz }       # guarantee: 10 Hz output
    paths:
      main:
        trigger: { input: [input] }
        output: [output]
        max_latency: 15ms              # guarantee: 15ms processing
```

A node contract is testable in isolation — give it input at the assumed
rate and verify the output meets the guarantee. The
assumption/guarantee separation helps diagnosis at runtime:

| Assumption | Guarantee | Diagnosis |
|------------|-----------|-----------|
| met | met | Nominal |
| met | violated | **Node bug** — exceeds its declared bound |
| violated | met | Upstream problem, but this node is robust |
| violated | violated | Upstream problem — not this node's fault |

**Scope contract** — owned by the system integrator. Declares an E2E
bound across a subtree of nodes:

```yaml
event_chains:
  perception:
    trigger: { input: [/sensing/pointcloud] }
    output: [/perception/objects]
    max_latency: 85ms                  # E2E bound for the whole pipeline
```

The event chain uses topic names as entry/exit points. The checker
traces the dataflow between them, considering only nodes within the
scope's subtree.

**Partial decomposition** connects the two levels: start with the scope
bound (top-down), fill in node bounds as you measure them (bottom-up).
A node with no `max_latency` contributes nothing to either the flat sum
or the critical path, so an undeclared node is *transparent* rather than
free — the headroom it consumes is real and simply unaccounted. The
**residual** (how much of the scope bound remains after subtracting the
declared node bounds) is specified in
[contract-theory.md](contract-theory.md#partial-decomposition) but is
**not emitted today**; the only verdicts a checker gives on an event chain
are `chain-latency`, `chain-sampling-feasibility` and
`jitter-feasibility`.

See [contract-theory.md](contract-theory.md#what-is-a-contract) for
the formal contract definitions and
[Partial Decomposition](contract-theory.md#partial-decomposition) for
checker behavior with incomplete bounds.

### Loss Bounds

Messages can be lost in transport between nodes — DDS queue overflow,
network congestion, or QoS mismatch. Since v0.3.48 (nano-ros #6880) loss
is stated **in time**, on the subscribers: a late sample counts as lost
(`max_latency`), and `max_outage` bounds how long a subscriber may go
without an on-time sample, which covers loss and lateness together. An
event chain's end-to-end loss is the `max_outage` (and `availability`) of
its last subscribers; each hop subscriber on its route that states its own
`max_outage` must satisfy `hop.max_outage + latency(hop -> end) <=
end.max_outage` (`outage-tightness`, a warning: a part looser than its
whole), the latency being the node paths' `max_latency` and the hops'
transport along the route.

A topic that must lose **nothing** states `lossless: true`. That is
checkable only against a stated link loss bound, the (m, k) form on the
link: `links.<l>.loss: { max, in }`, at most `max` lost in any `in`
consecutive messages. A `lossless` topic whose subscriber names no link,
or a link that states no `loss`, is refused (`lossless-unbounded-link`):
no transport can promise delivery within a deadline over a link whose
losses are unbounded. The mapper may realise it with retransmission
inside the subscriber's `max_latency`, or refuse.

A topic whose samples must travel **E2E protected** states its Data ID,
once, on the topic: `e2e: { data_id: 0x0101 }` (since v0.3.63). Every
sample is then framed with that Data ID, a counter, a timestamp and a CRC,
and a receiver refuses a frame that carries another Data ID; two topics of
one contract may not share one (`e2e-data-id-duplicate`). A subscriber that
must take only protected samples says so, `e2e: required`, and its topic
must then declare a Data ID (`e2e-required-undeclared`). How a target
carries the protection is not the contract's: the target's platform file
states it, `realization: { topics: { <t>: { e2e: { carrier: companion |
native } } } }`. `companion` sends a framed copy of each sample on
`/si/e2e<topic>` (`std_msgs/msg/UInt8MultiArray`), which is what a stock
ROS 2 publisher can do under play_launch's E2E library; `native` uses the
transport's own header (nano-ros RFC-0028). Since v0.3.70 a target that
carries every protected topic one way states it once, `realization: { e2e:
{ carrier: companion } }`; a topic's own entry wins over it. A protected
topic whose carrier the platform file does not state cannot be realized,
and the consumer reports it.

A stream split across topics (key frames on one, delta frames on another)
states the dependency: `depends_on: <topic>` — this topic's samples are
usable only after the latest sample of that one. An unknown topic is
`depends-on-unknown`, a cycle `depends-on-cycle`. Putting the stream back
together is the application's: ROS gives no ordering across topics.

```yaml
links:
  lan: { max_transport: 8ms, loss: { max: 1, in: 50 } }

topics:
  /video/key:
    type: sensor_msgs/msg/CompressedImage
    rate: 1Hz
    lossless: true
  /video/delta:
    type: sensor_msgs/msg/CompressedImage
    rate: 30Hz
    depends_on: /video/key

nodes:
  viewer:
    sub:
      key: { link: lan, max_latency: 40ms }
      delta: { link: lan, max_latency: 40ms, max_outage: 200ms }
```

`topics.<t>.drop` and an event chain's `drop` are refused since v0.3.48:
a count of messages depends on the publisher's rate. `play_launch migrate`
writes `max_outage: (max_consecutive + 1) / rate` on the topic's
subscribers where both are known, and otherwise deletes the block naming
the subscribers that need a `max_outage`.

### Quality of Service

QoS can be declared at two levels:

- **Topic-level** (`topics.<name>.qos`): default profile applied to every
  publisher and subscriber on the topic that does not specify its own.
- **Endpoint-level** (`nodes.<n>.pub.<ep>.qos` and
  `nodes.<n>.sub.<ep>.qos`): per-endpoint override of one or more fields.

**Allowed values:**

| Field            | Allowed values                 | Meaning |
|------------------|--------------------------------|---------|
| `reliability`    | `reliable`, `best_effort`, `system_default`, `best_available`      | Delivery guarantee |
| `durability`     | `volatile`, `transient_local`, `system_default`, `best_available`  | What a late joiner receives |
| `depth`          | integer                        | History depth |
| `history`        | `keep_last`, `keep_all`, `system_default`                          | History kind |
| `lifespan`       | duration (`500ms`, `2s`, …)    | How long a message stays valid after publication |
| `liveliness`     | `automatic`, `manual_by_topic`, `system_default`, `best_available` | Who asserts the publisher is alive |
| `deadline`       | duration                       | Maximum time DDS allows between consecutive messages before reporting a violation |
| `lease_duration` | duration                       | Liveliness lease: how often a publisher must assert it is alive |

An omitted field is **unspecified**, not defaulted. The checker does not
fill in the ROS 2 profile defaults, because a real deployment uses
several profiles (sensor data, services, parameters) whose defaults
differ — an assumed default would be a claim the manifest never made.
What the *middleware* then uses is the profile the node picked in its
own source, which the manifest does not see.

The sets are the ROS 2 (rmw) policy values, `UNKNOWN` and the deprecated
`manual_by_node` excepted (`types/src/qos.rs`). A value outside its set is a
**parse error** naming the key, the value and the set, so a typo
(`durability: transient-local`) never reaches a check.

An enum field may instead read a contract arg, written exactly
`$(var <arg>)`, for a launch file that picks the policy from an argument:

```yaml
args:
  operation_mode_durability:
    choices: [volatile, transient_local]
topics:
  /system/operation_mode/state:
    type: autoware_adapi_v1_msgs/msg/OperationModeState
    qos: { durability: $(var operation_mode_durability) }
```

The parser refuses a reference to an undeclared arg, to a `type: bool` arg,
or to an arg with a choice outside the set, so every launch configuration is
checked at parse time. The consumer evaluates the reference per scope, from
the arg the launch file passes (`substitute_manifest`), before any rule runs;
a free-string arg is tested once evaluated, and a value outside the set is an
error at the key's path. Any other reference (`$(param …)`, `$(var x @n)`,
text around a reference) is refused: the launch-tree reads of contract
values evaluate to numbers. The `qos-compat` rule still errors on an invalid
value in a manifest built in code, and warns on a `$(var …)` read alone
(no launch scope passes the arg).

**Override semantics (field-level):**

The effective QoS for an endpoint is computed per-field:

```
effective.<field> = endpoint.qos.<field>
                 ?? topic.qos.<field>
                 ?? unspecified
```

Endpoint declarations override topic-level on a per-field basis — an
endpoint that overrides only `reliability` still inherits `depth` and
`durability` from the topic. `qos: {}` on an endpoint inherits the
topic default in full. Overrides are silent — they are an intentional
DDS-level pattern (e.g., a reliable logger and a best-effort visualizer
on the same sensor topic).

Topic-level QoS is subject to the cross-scope `consistency` rule: when
the same topic is declared in multiple scopes, the topic-level `qos:`
blocks must agree. Endpoint-level overrides live on a node and are local to the
declaring scope — they do not participate in cross-scope merge.

**Pub/sub compatibility (`qos-match` rule):**

After cross-scope merge, the checker computes the effective QoS for
every publisher and subscriber on each merged topic and checks DDS
compatibility for every (pub, sub) pair. The compatibility rule is
**offered ≥ requested**:

| Field         | Pub                | Sub                | Compatible? |
|---------------|--------------------|--------------------|-------------|
| `reliability` | `reliable`         | `reliable`         | yes |
| `reliability` | `reliable`         | `best_effort`      | yes |
| `reliability` | `best_effort`      | `reliable`         | **no** |
| `reliability` | `best_effort`      | `best_effort`      | yes |
| `durability`  | `transient_local`  | `transient_local`  | yes |
| `durability`  | `transient_local`  | `volatile`         | yes |
| `durability`  | `volatile`         | `transient_local`  | **no** |
| `durability`  | `volatile`         | `volatile`         | yes |
| `liveliness`  | `manual_by_topic`  | `automatic`        | yes |
| `liveliness`  | `manual_by_topic`  | `manual_by_topic`  | yes |
| `liveliness`  | `automatic`        | `automatic`        | yes |
| `liveliness`  | `automatic`        | `manual_by_topic`  | **no** |

`best_available` on either side matches (the endpoint takes the strictest
value the other side still matches). `system_default` on either side is the
middleware's value, not the contract's: the pair is not checked, and the
rule warns so (state the value to have it checked). A value outside the set
is never compatible: the pair is an error naming the value and the set.

`lease_duration` is checked as a number rather than a token, on the same
offered ≥ requested principle: the publisher's lease is how often it
promises to assert, the subscriber's is how long it waits before
declaring the publisher dead, so `pub.lease_duration > sub.lease_duration`
is an error — that is exactly a publisher the subscriber will
periodically declare dead. Both were parsed and dropped until phase 70,
while the other policies were checked (`check/src/rules/qos_match.rs`).

A field is checked only when both sides have it specified (directly or
inherited from topic-level). Fields specified on only one side are
skipped — the checker does not assume ROS 2 defaults, because real
deployments use multiple QoS profiles (sensor data, services,
parameters) with different defaults.

`history`, `depth`, `lifespan` and `deadline` are not checked pairwise by
`qos-match`. `lifespan` is read by the consumer's cross-scope
`lifespan-age` rule (a lifespan shorter than a subscriber's `max_latency`
discards samples that could still be taken on time); `deadline` is derived onto the
running node by the resolver rather than compared between endpoints.

Arg conditions are handled by **filtering, not by enumeration**:
`if:`/`unless:` are evaluated and the removed endpoints are gone from the
manifest before any rule runs, so `qos-match` only ever sees a (pub, sub)
pair that exists in the configuration being checked. Whether some *other*
arg assignment would produce a broken graph is the `satisfiability`
rule's question, and it is the only rule that enumerates arg models.

**Example:**

```yaml
topics:
  /sensor/pointcloud:
    type: sensor_msgs/msg/PointCloud2
    pub: [lidar_driver/output]
    sub: [perception/input, debug_recorder/input]
    qos:                          # default for all endpoints on this topic
      reliability: best_effort
      depth: 5

nodes:
  perception:
    sub:
      input:
        qos: { reliability: reliable }   # override → qos-match error
  debug_recorder:
    sub:
      input: {}                          # inherits topic default — ok
```

The pub `lidar_driver/output` (effective `reliability: best_effort`)
against sub `perception/input` (effective `reliability: reliable`)
produces a `qos-match` error.

### Timestamps and Data Flow

Timestamps (`header.stamp`) are the thread that connects latency, age,
and fan-in synchronisation. The manifest imposes rules on how timestamps flow
through the graph.

**Causal paths should preserve timestamps.** When a node has a causal
path `input → output`, the output message's `header.stamp` should equal
the input's `header.stamp`. The manifest assumes this convention for age
tracking. Nodes that reset the stamp (e.g., using current time) should
be modeled as periodic paths (`trigger: { timer: { rate: ... } }`)
even if they are callback-driven. This is how data provenance is tracked
through a pipeline:

```
sensor (stamp=T) → cropbox (stamp=T) → detector (stamp=T) → planner
                                                                │
                                         age = now - T ─────────┘
```

At any point in the chain, a sample's age is `now - header.stamp`, and
the stamp traces back to the original sensor reading. A subscriber does
not bound that age directly: it states `max_publish_age` (how old the
sample is when published), `max_latency` (its one hop) and `max_outage`
(its longest silence), and the age at the consumer is at most their sum.

The convention is also what tells the checker where an age STARTS
(since v0.3.55): an input-triggered path copies its causal input's stamp,
so it forwards the age, and a timer, once or aperiodic path stamps its own
output, so it is an origin. An origin states how old its data is when it
publishes it, `source_latency` on its publisher (a driver's capture to
publish); a producer outside the launch tree states it on the topic,
`external: { side: pub, source_latency }`. No key says whether a path
originates or forwards: its trigger does.

**Periodic nodes reset the timestamp chain.** A timer-driven node
(a `trigger: { timer: ... }` path) generates its own timestamps — the output
`stamp` is the current time, not propagated from an input. For example,
the EKF localizer runs on a 10 Hz timer, polls buffered pose/twist
measurements (`sampled: true`), and publishes with `stamp = now`.
Subscribers downstream see age relative to the EKF's timer, not the
original sensor.

**State subscribers don't contribute timestamps.** A `sampled: true`
subscriber reads the latest value regardless of its timestamp. The
state data's `stamp` is *not* propagated to the output — only causal
inputs contribute. EKF reads map data (`sampled: true`, stamp from minutes
ago) and sensor data (causal, `stamp=T`). The output pose has `stamp=T`,
not the map's ancient timestamp.

### Multi-Input Fusion

When a node fuses multiple inputs (the fork-join topology from
[Dataflow Topologies](#dataflow-topologies)), the manifest states how the
callback treats them with `sync:` on the node path. Analysis of 9 Autoware
fusion nodes shows two dominant patterns:

**Pattern 1: Timestamp synchronization** (object merger, radar fusion,
cluster merger, image projection fusion). Inputs are matched by stamp via
`message_filters::ApproximateTimeSynchronizer`; one output per matched set.

```yaml
nodes:
  object_merger:
    sub:
      lidar_objects: { min_rate: 10Hz }
      radar_objects: { min_rate: 10Hz }
    pub:
      merged: { min_rate: 10Hz }
    paths:
      main:
        trigger: { input: [lidar_objects, radar_objects] }
        output: [merged]
        sync: { policy: approximate, max_interval: 50ms }   # stamp spread still one set
        max_latency: 20ms
```

**Pattern 2: Primary input with polled secondaries** (map-based prediction,
BEVFusion, distortion corrector). The node triggers on one causal input and
reads the latest value of `sampled: true` subscriptions; no `sync:` at all.

```yaml
nodes:
  map_based_prediction:
    sub:
      tracked: { min_rate: 10Hz }
      vector_map: { sampled: true, required: true }
      traffic_signals: { sampled: true }
    pub:
      predicted: { min_rate: 10Hz }
    paths:
      main:
        trigger: { input: [tracked] }   # only causal inputs are in the path
        output: [predicted]
        max_latency: 15ms
```

`sync-feasibility` checks the window against the inputs' rates — declared
or derived — and `sync-budget` checks it against `max_latency`. The
presence of `sync:` is also what decides fan-in rate derivation: the
**min** of the inputs with it, the **sum** without (see
[Derived Rates](#derived-rates)).

> `correlation: timestamp | latest` used to sit beside `sync:`. Phase 70
> removed it: it was parsed, exported and lowered into the model, and no
> check, mapper or monitor ever branched on it. `sync:` present/absent is
> the same distinction, and it is read.

## Worked Example

A perception pipeline with tracking and prediction stages.

**Launch files:**

```xml
<!-- perception.launch.xml (ns: /perception/object_recognition) -->
<push-ros-namespace namespace="perception/object_recognition"/>
<include file="tracking/tracking.launch.xml"/>
<include file="prediction/prediction.launch.xml"/>

<!-- tracking/tracking.launch.xml (ns: .../tracking) -->
<push-ros-namespace namespace="tracking"/>
<node pkg="autoware_multi_object_tracker" exec="tracker"/>

<!-- prediction/prediction.launch.xml (ns: .../prediction) -->
<push-ros-namespace namespace="prediction"/>
<node pkg="autoware_map_based_prediction" exec="predictor"/>
```

**Manifest files:**

Each manifest declares topics using ROS topic names as keys. Relative
keys are resolved by the checker using the scope's namespace from the
launch tree. Each scope only references its own nodes in endpoint lists.

```yaml
# tier4_perception_launch/tracking.contract.yaml
# scope ns (from launch tree): /perception/object_recognition/tracking

nodes:
  multi_object_tracker:
    sub:
      detected: { min_rate: 10Hz }
    pub:
      tracked: { min_rate: 10Hz }
    paths:
      main: { trigger: { input: [detected] }, output: [tracked], max_latency: 20ms }

topics:
  # relative → /perception/object_recognition/tracking/objects
  objects:
    type: autoware_perception_msgs/msg/TrackedObjects
    pub: [multi_object_tracker/tracked]
    rate: 10Hz
```

```yaml
# tier4_perception_launch/prediction.contract.yaml
# scope ns (from launch tree): /perception/object_recognition/prediction

nodes:
  map_based_prediction:
    sub:
      tracked:
        min_rate: 10Hz
        max_latency: 10ms         # one hop, publish to take
        max_outage: 150ms         # no on-time tracked objects for at most 150ms
      vector_map: { sampled: true, required: true }
    pub:
      predicted: { min_rate: 10Hz }
    paths:
      main: { trigger: { input: [tracked] }, output: [predicted], max_latency: 15ms }

topics:
  # absolute — subscribes to tracking's output topic
  /perception/object_recognition/tracking/objects:
    type: autoware_perception_msgs/msg/TrackedObjects
    sub: [map_based_prediction/tracked]

  # absolute — subscribes to map data from outside perception
  /map/vector_map:
    type: autoware_map_msgs/msg/LaneletMapBin
    sub: [map_based_prediction/vector_map]

  # relative → /perception/object_recognition/prediction/objects
  objects:
    type: autoware_perception_msgs/msg/PredictedObjects
    pub: [map_based_prediction/predicted]
```

```yaml
# tier4_perception_launch/perception.contract.yaml
# scope ns (from launch tree): /perception/object_recognition
# The child scopes (tracking, prediction) come from the launch tree's
# <include>s; each has its own contract file beside its launch file.

event_chains:
  main:
    trigger: { input: [/perception/obstacle_segmentation/pointcloud] }
    output: [prediction/objects]       # relative → /perception/object_recognition/prediction/objects
    max_latency: 50ms
```

Key points:
- **No scope interface** — each manifest declares topics directly using
  ROS topic names. No `pub:`/`sub:` export/import groups.
- **Topic keys are ROS names** — `objects` in tracking.yaml resolves to
  `/perception/object_recognition/tracking/objects`. prediction.yaml
  subscribes using the absolute name.
- **Consistency across scopes** — the topic
  `/perception/object_recognition/tracking/objects` appears in both
  tracking.yaml (pub) and prediction.yaml (sub). The `type:` must agree;
  the checker merges `pub:` and `sub:` lists.
- **Each scope is self-contained** — prediction.yaml can be checked
  standalone (e.g., when launching prediction.launch.xml directly).

### Example: Args, Conditions, and State

A control scope with one always-present controller and an optional
validator gated by a boolean launch arg:

```yaml
# tier4_control_launch/control.contract.yaml
# scope ns (from launch tree): /control

args:
  launch_validator:
    type: bool                   # enables satisfiability checking

nodes:
  controller:
    sub:
      trajectory:
        min_rate: 10Hz          # causal — triggers control loop
      operation_mode:
        sampled: true              # polled — read latest, not every update
        required: true           # must know mode before operating
    pub:
      control_cmd:
        min_rate: 30Hz
    paths:
      main:
        trigger: { input: [trajectory] }
        output: [control_cmd]
        max_latency: 10ms

  validator:
    if: $(var launch_validator)  # only present when arg is "true"
    sub:
      control_cmd: {}
      predicted_trajectory: {}

topics:
  # relative → /control/command/control_cmd
  command/control_cmd:
    type: autoware_control_msgs/msg/Control
    pub: [controller/control_cmd]
    sub: [validator/control_cmd]  # auto-optional: validator is conditional
    rate: 30Hz

  # absolute — subscribes to topic from planning subsystem
  /planning/trajectory:
    type: autoware_planning_msgs/msg/Trajectory
    sub: [controller/trajectory]

  # absolute — subscribes to topic from system subsystem
  /system/operation_mode/state:
    type: autoware_system_msgs/msg/OperationModeState
    sub: [controller/operation_mode]

event_chains:
  control:
    trigger: { input: [/planning/trajectory] }
    output: [command/control_cmd]   # relative → /control/command/control_cmd
    max_latency: 15ms
```

Key features demonstrated:
- **Topic keys are ROS names** — relative `command/control_cmd` resolves
  to `/control/command/control_cmd`; absolute `/planning/trajectory`
  reaches outside the scope
- **`args:` with `type: bool`** — enables Z3 satisfiability checking
  across all valid configurations
- **`if:`** — validator only exists when `launch_validator` is `"true"`;
  its topic refs are automatically dropped when it's filtered out
- **`sampled: true`** — operation_mode is polled, doesn't create a causal
  dependency in the dataflow graph
- **`required: true`** — controller needs at least one operation_mode
  message before it can operate
- **Event chain** — E2E latency bound; `input:`/`output:` reference
  topic names (same resolution rules as topic keys)

## Format Reference

> **The exhaustive key list is [format-reference.md](format-reference.md)**,
> generated from `types/src/field_table.rs` and checked by a test. That file
> is normative: a key it does not list is a parse error. This section stays as
> the *tutorial* pass — syntax, defaults, and when to use each construct — and
> may lag on completeness where the generated table cannot.
>
> The split exists because prose could not be kept complete by hand. Measured
> on 2026-09-04, this section was missing 22 of 66 fields, six of which
> appeared nowhere in this document at all.

Use this section as a lookup reference. Each subsection shows the YAML
syntax, field table with defaults, and when to use.

### Metadata

| Field     | Required | Description | If omitted |
|-----------|----------|-------------|------------|
| `version` | no       | Format version (currently `1`) | `1` — `parse.rs` reads `yaml_u32("version").unwrap_or(1)` |
| `rlm`     | no       | The grammar release the file needs: `v0.1.49`, `0.1.49` or `>=0.1.49` (since v0.1.49) | no check: an older checker meets the first key it does not know |

`rlm:` is read BEFORE any other key. A checker whose grammar
(`ros_launch_manifest_types::GRAMMAR_VERSION`) is older refuses the file
with both releases named -- "this contract needs rlm >= v0.1.50; this
checker reads rlm v0.1.49" -- instead of refusing a key it has never heard
of as if it were the author's typo. A checker older than the header itself
(before v0.1.49) refuses `rlm:` as an unknown key; that is the fallback no
header can avoid, and still better than a refusal for some key deep in the
file. `version` stays the file FORMAT (1); `rlm` is the vocabulary. The
format reference marks every key added since v0.1.49 with its release, so
an author can choose the header from the keys a file uses.

Every other manifest-level key opens one of the sections below. The
complete top-level vocabulary, and nothing else, is:

| Key | Section |
|-----|---------|
| `args` | [Args](#args) |
| `nodes` | [Nodes](#nodes) |
| `topics` | [Topics](#topics) |
| `services`, `actions` | [Services and Actions](#services-and-actions) |
| `includes` | [Includes](#includes) |
| `event_chains` | [Paths](#paths) — event chains (`paths:` before v0.3.20) |
| `external_topics` | [External Topics](#external-topics) |
| `hazards` | [Fault detection and reaction](#fault-detection-and-reaction) |
| `capabilities`, `modes` | [Operational modes](#operational-modes) |
| `deviations` | [Deviations](#deviations) |

> `exclude_patterns` was accepted here until phase 70. It had three
> mentions in the entire codebase — the grammar row, the struct field and
> the parse line — so it excluded nothing. A side that is expected to be
> absent is declared with `external:` on the topic, service or action.

### Args

Declare args when your launch file has `<arg>` declarations that affect
the graph topology or topic names.

```yaml
args:
  input_topic:                     # free string (default)
  launch_feature:
    type: bool                     # "true" or "false" only
  pose_source:
    choices: [ndt, eagleye, gnss]  # enum — explicit valid values
```

| Field | Description | If omitted |
|-------|-------------|------------|
| *(bare name)* | Free string, no constraint | — |
| `type: bool` | Only `"true"` or `"false"` accepted | Free string |
| `choices: [...]` | Only listed values accepted | Free string |

An argument has no default of its own: its value in each scope is the
launch file's argument, which carries the launch file's `default`. Since
v0.3.61 any other key under `args.<n>` is refused (`default:` was
accepted in silence and applied nowhere, autoware-contract #34).

`$(var name)` substitutions work in any string field. Resolved before
condition evaluation and static checks. Since v0.3.59 that includes the
keys of `topics:`, `services:` and `actions:`, an entity's name, which a
launch file builds from its arguments like any other string
(`/sensing/camera/$(var camera)/camera_info`), and a deviation's `at:`,
which names such a key. Two keys that substitute to one name are an error
naming the key that substituted. Since v0.3.61 node keys are substituted
too (design issue 62): a launch file included N times names its node from
an argument, and its one contract, bound to every include, names the node
the same way. The key stays the node's name relative to the scope:

```yaml
# beside load_topic_state_monitor.launch.xml, included once per monitored topic
args:
  node_name_suffix:
nodes:
  topic_state_monitor_$(var node_name_suffix):
    sub: [monitored]
```

Typed args (`bool`, `choices`) enable satisfiability checking — the
checker can verify all valid arg combinations produce sound manifests.

### Conditions

Use `if:` when a node or topic only exists in certain launch configurations.

```yaml
args:
  launch_validator: { type: bool }
  use_new_mode: { type: bool }
  mode:
nodes:
  validator:
    if: $(var launch_validator)         # boolean: true when "true"
  legacy:
    unless: $(var use_new_mode)         # included when NOT "true"
  sensor:
    if: $(var mode) == 'velodyne'       # string comparison
```

Supports `==`, `!=`, `and`, `or`, parentheses. All comparisons are
string equality.

A condition reads only arguments the contract declares under `args:`
(since v0.3.66). One that reads an undeclared argument is refused, naming
the argument: a realizer that substitutes the declared arguments would
otherwise be left with `$(var main)`, which is not `true`, and drop the
entity in silence. A condition that still holds `$(` when it is evaluated
is an error, never false.

After filtering, refs to conditional nodes that were removed are
silently dropped. Refs to unconditional nodes are always required.

An endpoint takes `if:`/`unless:` too (since v0.3.59), for an endpoint
the code creates only under some launch arguments while the node itself
always runs:

```yaml
args:
  detection03_enabled: { type: bool }
nodes:
  tracker:
    sub:
      detection01: {}
      detection03: { if: $(var detection03_enabled) }   # created only when enabled
topics:
  /perception/detection03:
    type: autoware_perception_msgs/msg/DetectedObjects
    sub: [tracker/detection03]
    external: pub
```

Where the condition is false the endpoint is not declared: the topic,
service and action entries that name it lose the reference, an entry left
with no endpoint and no `external:` side goes too, and no deviation under
it is judged. The node's own paths lose it too (since v0.3.60): it leaves
their `reads`, `output` and `trigger.input`, so a path that reads two
optional subscriptions is written once, not once per combination of
conditions. A path whose every trigger input is dropped can never run and
is not declared either. Before v0.3.60 such a path had to carry the
endpoint's condition itself, or the endpoint was reported unknown; a name
no endpoint declares, under any condition, still is.

```yaml
args:
  gnss_enabled: { type: bool }
  stop_check_enabled: { type: bool }
nodes:
  pose_initializer:
    srv:
      initialize: {}
    sub:
      gnss_pose_cov: { if: $(var gnss_enabled), sampled: true }
      stop_check_twist: { if: $(var stop_check_enabled), sampled: true }
    paths:
      on_initialize:                 # reads what exists in this launch
        trigger: { input: [initialize] }
        reads: [gnss_pose_cov, stop_check_twist]
        output: [state]
```

### Scopes

Each manifest file describes one scope — one launch file's contribution
to the graph. The scope's properties come from the launch tree, not the
manifest:

- **Namespace**: from `<push-ros-namespace>` in the launch file. Used
  to resolve relative topic/service keys at check time.
- **Parent/child relationships**: from `<include>` tags. Determines the
  scope tree for bound checks.
- **Args**: from `<arg>` declarations and `<let>` assignments, captured
  in the scope table.

<!-- yaml-check: skip — a shape sketch: `{ ... }` is an ellipsis, not YAML -->

```yaml
# tracking.yaml
# Scope properties (from launch tree, not declared here):
#   ns: /perception/object_recognition/tracking
#   parent: perception.yaml
#   args: { ... }

nodes: { ... }
topics: { ... }
```

A scope can contain nodes, topics, services, includes (child scopes),
and paths. When the checker loads a manifest tree, it walks the scope
hierarchy for latency-bound-overflow and chain-latency checks.

### Nodes

Declare a node for each ROS 2 node or composable node in the launch file.
The manifest node name must match the ROS 2 **node name** — the `name=`
attribute in the launch XML (or `__node:=` remap). This is the name that
appears in `ros2 node list`.

```yaml
nodes:
  controller:
    pub:
      cmd:
        min_rate: 30Hz
    sub:
      trajectory:
        min_rate: 10Hz
      map:
        sampled: true
        required: true
    srv:
      trigger:
        max_response: 100ms
    cli:
      operate: {}
    paths:
      main:
        trigger: { input: [trajectory] }
        output: [cmd]
        max_latency: 10ms

  lidar_driver:
    lifecycle: true              # managed node — contracts apply when Active
    pub:
      pointcloud: { min_rate: 10Hz }
```

Endpoints can be a list (`pub: [a, b]`) or a map with properties.

**Node properties:**

| Field         | Meaning                                       | If omitted |
|---------------|-----------------------------------------------|------------|
| `lifecycle`   | True if ROS 2 lifecycle (managed) node — contracts are runtime-gated on Active state | `false` — regular node |
| `if` / `unless` | Condition                                   | Always included |
| `criticality` | `high` \| `medium` \| `low`, and **nothing else** — the set is closed and any other value is a parse error. A **consequence**, not a hint: since phase 72 it is derived from the hazards a node feeds, detects or reacts for, and the derivation is what the mapper reads. Written on a node a hazard reaches it is an error (delete it); it stands only where no hazard reaches the node | Derived from the hazards; if none reaches this node, it buckets below all criticality-tagged nodes |

`criticality` used to accept any string, and its one reader answered an
unknown value with a debug log and `None` — so `criticality: urgent`
scheduled a node exactly as if nothing had been declared. Where a hazard
does reach the node, a written label is an error (v0.1.59): the consumer
reports `derivable-criticality` when it agrees with the derivation and
`criticality-mismatch` when it does not, and the fix is the same, delete
it. See
[Fault detection and reaction](#fault-detection-and-reaction)
for `hazards:`, and the integrity scale they draw from (a profile named
by `use:`).

**Subscriber properties:**

| Field              | Meaning                                       | If omitted |
|--------------------|-----------------------------------------------|------------|
| `min_rate`      | Minimum expected receive rate                 | Not checked |
| `max_rate`      | Maximum expected receive rate                 | Not checked |
| `max_latency`   | Longest delay of a delivered sample over this hop, publish to take; a later one counts as lost (since v0.3.48) | Not checked |
| `max_outage`    | Longest interval with no on-time take, from the subscription's creation (since v0.3.48) | Not checked |
| `availability`  | `{ min, over }`: least available share of each window, where down-time is the time past `max_outage` (since v0.3.48) | Not checked |
| `outages`       | `{ max, in }`: at most `max` outage episodes (gaps longer than the topic's nominal gap) start in any window `in` (since v0.3.55) | Not checked |
| `max_publish_age` | How old a sample may already be when it is published, from the instant its data describes; composed upstream once a launch tree binds the subscriber (since v0.3.55) | Not checked |
| `max_age`       | **Refused** since v0.3.48. `play_launch migrate` writes `max_latency: L` and `max_outage: max_age - L` (L the link's transport), or `max_outage: max_age` with a warning that the latency is unbudgeted when no link is named | — |
| `sampled`          | Polled (read-latest), not causal              | `false` — causal |
| `required`         | Must receive at least once before operational | `false` — optional |
| `qos`              | Per-endpoint QoS override (see [QoS](#quality-of-service)) | Inherits topic-level `qos:` |
| `max_transport` | Transport latency into this subscriber (a duration) — the edge weight from publisher to this subscriber in critical-path computation | 0, or the deprecated topic-level `max_transport` |
| `buffer`           | Buffering discipline for a `sampled: true` subscriber: `latest` \| `queue` | `latest`; a parse error without `sampled: true` |
| `fault_reaction`     | The reaction this subscriber owes when its assumption is violated (see [Fault detection and reaction](#fault-detection-and-reaction)) | This subscriber detects nothing |

**Publisher properties:**

| Field         | Meaning                                   | If omitted |
|---------------|-------------------------------------------|------------|
| `min_rate` | Minimum publish rate — a **fact** on a publisher, and derivable (`derivable-min-rate`) | Not checked |
| `max_rate` | Maximum publish rate — checked by `rate-hierarchy` since phase 70 | Not checked |
| `source_latency` | Most time from the instant the published data describes to its publication — a **fact** where an age starts, on a timer, once or aperiodic path's publisher; refused where every producing path copies an input's stamp (`source-latency-forwarder`, since v0.3.55) | A timer or once origin's publish age is its path's `max_latency`; an aperiodic one's is unbounded |
| `qos`         | Per-endpoint QoS override (see [QoS](#quality-of-service)) | Inherits topic-level `qos:` |

`pub:`, `sub:` and `cli:` share **one** grammar
(`pub/sub/cli.<endpoint>` in
[format-reference.md](format-reference.md)), so the split above is by
meaning, not by what parses. The same key is a *fact* on a publisher and a
*requirement* on a subscriber: `min_rate` on a `pub:` is what the node
promises to produce, on a `sub:` it is what the node needs to receive, and
`rate-hierarchy` reads the two ends against the channel between them.

**`jitter:` on an endpoint was removed** (phase 68). It was declared, copied
into the model, and read by nothing — its own row in this table said *"Not
checked"* for its whole life. Jitter is a property of a ROUTE, not of one
endpoint: what destabilises a controller is how much the end-to-end latency
varies, and a single publisher's spread does not determine that. Declare
`max_jitter:` on the path or event chain you mean; `jitter-feasibility` checks
it against the sampling jitter the route already carries.

**Service-server properties (`srv:`):**

| Field          | Meaning                      | If omitted |
|----------------|------------------------------|------------|
| `max_response` | Deadline for answering a request on this service | The node's deadline is taken from its paths alone |

`max_response` is the **only** key `srv.<endpoint>` accepts; anything else
is a parse error. It is a deadline, so it is read like one: the derivation
takes a node's `deadline_us` as the **min over its paths' `max_latency` and
its services' `max_response`** (`derive/src/view.rs`,
`derive/src/lib.rs`), which is why a node declaring nothing but
`srv: { lookup: { max_response: 5ms } }` is still schedulable. The
cross-scope `response-blocking` rule reads the same number against the
node's own callback declarations.

A **client** endpoint (`cli:`) is an ordinary endpoint and takes the
`pub/sub/cli.<endpoint>` keys, not `max_response` — a client does not
promise a response time, it consumes one.

**Declared parameters (`params:`)** — the parameters the node declares,
by name and ROS 2 type, and nothing else. A string's capacity or an
array's bound is a board fact, not a contract one:

```yaml
nodes:
  mrm_handler:
    params:
      update_rate: { type: integer }
      timeout_operation_mode_availability: { type: double }
      use_emergency_holding: { type: bool }
      turning_hazard_on.emergency: { type: bool }
```

`type:` is required under each name and the set is closed — `bool`,
`integer`, `double`, `string`, `byte_array`, `bool_array`,
`integer_array`, `double_array`, `string_array`
(`rcl_interfaces/msg/ParameterType` less `NOT_SET`). An unknown spelling
is a parse error, not a skipped entry.

`params: {}` and a missing `params:` are **different statements**:
the first says the node declares no parameters, the second says the
contract does not state. The distinction survives into the model as an
empty `contracts.node_params` entry versus no entry at all, so a consumer
sizing a parameter store from the declarations can tell them apart.

**Path exclusion (`concurrency:`)** — which of a node's paths may **not**
run at the same time:

```yaml
nodes:
  detector:
    sub: { image: { min_rate: 30Hz } }
    pub: { boxes: {}, masks: {} }
    concurrency:
      exclusive:
        - [to_boxes, to_masks]
    paths:
      to_boxes:
        trigger: { input: [image] }
        output: [boxes]
        max_latency: 20ms
      to_masks:
        trigger: { input: [image] }
        output: [masks]
        max_latency: 35ms
```

`exclusive:` is a list of groups of path names. Groups sharing a member
are merged transitively, so `[[a, b], [b, c]]` is the one group
`{a, b, c}`: exclusion is not transitive by intent, but a shared member
makes all three serialise in any realization that maps a group to one
thread. A maximal mutually exclusive set **is** a callback group, which is
why the group is derived from the relation rather than written.

The default is the load-bearing part. An **absent** `concurrency:` means
every path of the node is in one group — which is what both realizations
already do (`rclcpp`'s implicit per-node callback group is
`MutuallyExclusive`, and nano-ros's `default_cbg_type` is the same), so an
author writes nothing unless claiming *more* concurrency than the safe
answer. An explicit `exclusive: []` is therefore **not** the same as
omitting the section: it says every path may run concurrently. The two
stay distinct through parsing (`types/src/parse.rs::parse_concurrency`)
and into the model, and the derivation reads the difference —
`claims_concurrency` is true unless one merged group covers every declared
path (`derive/src/lib.rs`). Summing a route's latencies is sound only
under the serialising default; the cross-scope `concurrency-decl` and
`path-exclusion` rules report declarations that contradict each other.

### Topics

Declare a topic when your scope publishes or subscribes to it. Topic
keys are **ROS topic names** — relative or absolute. See
[Topic Name Resolution](#topic-name-resolution) for the resolution rule
and guidance on when to use each.

The same topic can appear in multiple manifests across the scope tree.
Contract fields (`type:`, `rate:`, topic-level `qos:`, `lossless:`,
`depends_on:`) must agree; endpoint lists (`pub:`, `sub:`) are merged by
the checker. Per-endpoint
`qos:` overrides on a node's `pub:`/`sub:` entries are local to the
declaring scope and not subject to cross-scope agreement.

```yaml
topics:
  # relative — resolved using scope ns
  command/control_cmd:
    type: autoware_control_msgs/msg/Control
    pub: [controller/cmd]
    sub: [validator/input]
    rate: 30Hz
    qos:
      reliability: reliable
      durability: transient_local
      depth: 1

  # absolute — cross-scope subscription
  /planning/trajectory:
    type: autoware_planning_msgs/msg/Trajectory
    sub: [controller/trajectory]
```

| Field              | Required | Description | If omitted |
|--------------------|----------|-------------|------------|
| `type`             | yes      | ROS message type (`pkg/msg/Name`) | Error |
| `pub`              | no       | Publisher endpoint refs (`node/endpoint`) | Empty list |
| `sub`              | no       | Subscriber endpoint refs | Empty list |
| `rate`          | no       | Negotiated channel rate. A **consequence** — derivable from the timers that drive it (see [Derived Rates](#derived-rates)) | Rate hierarchy not checked against a declared rate; `derived-rate-hierarchy` still checks the derived one |
| `lossless`         | no       | `true`: no sample may be lost; needs a `loss` bound on each subscriber's link (since v0.3.48) | Loss stated per subscriber, as `max_outage` |
| `depends_on`       | no       | A topic whose latest sample this topic's samples need (since v0.3.48) | Independent |
| `drop`             | —        | **Refused** since v0.3.48: state `max_outage` on the subscribers, or `lossless: true`. `play_launch migrate` writes `max_outage: (max_consecutive + 1) / rate` where both are known | — |
| `max_transport`    | no       | Deprecated (v0.1.60, phase 90 G3): state it on each `sub:` endpoint. Still read for one release as the default of every subscriber of this topic that states none; `play_launch migrate` copies it onto them | 0 — absorbed into scope residual |
| `qos`              | no       | QoS profile | QoS not validated |
| `external`         | no       | Mark one side as provided outside the tree: `pub` \| `sub` \| `both` | Both sides expected internally |
| `if`/`unless`      | no       | Condition | Always included |

`type` is required in every topic declaration so each manifest is
self-contained for standalone checking. The cross-scope `consistency`
rule validates that all declarations of the same resolved topic agree.

**Rate hierarchy:**

```
pub.min_rate  >=  rate  >=  sub.min_rate
     30                30         29
```

The publisher must produce at least as fast as the channel rate, and the
channel must meet every subscriber's minimum demand: supply ≥ channel ≥
demand. Loss is not a rate here: it is stated in time, as each
subscriber's `max_outage`.

`max_rate` bounds the same hierarchy from above, and since phase 70
`rate-hierarchy` checks it: `pub.max_rate >= rate` and
`rate <= min(sub.max_rate)`. This is the half that matters for
queue overrun — the OVER-fast publisher is the one that overruns a
subscriber, and a topic faster than a subscriber can drain backs up
regardless of scheduling.

When a topic is declared across multiple scopes, the checker merges
all declarations before running rate checks. The publisher's
`rate` in one scope is checked against the subscriber's `min_rate`
in another.

### Services and Actions

Service and action keys follow the same naming rules as topics — **ROS
names**, either relative or absolute. The same service can appear in
multiple manifests; `type:` must agree, `server:`/`client:` are merged.

```yaml
services:
  # relative → /system/mrm/operate
  mrm/operate:
    type: tier4_system_msgs/srv/OperateMrm
    server: [operator/operate]
    client: [handler/operate]

  # absolute — cross-scope service call
  /system/mrm/comfortable_stop:
    type: tier4_system_msgs/srv/OperateMrm
    client: [mrm_handler/comfortable_stop_operate]

actions:
  # relative → resolved via scope ns
  navigate:
    type: nav2_msgs/action/NavigateToPose
    server: [navigator/navigate]
    client: [planner/navigate]
```

### Includes

Child scopes declared in the same file. The name is the ROS namespace.

A child contract *file* is never named here: the launch tree's own
`<include>` structure determines the child scopes, and each child's
contract file is resolved per launch file through the overlay/provider
channels (see [Directory Structure](#directory-structure)). The
file-reference form `includes.<name>: { manifest: <file> }` was removed
in v0.1.59 (phase 90 G7): nothing ever loaded the file it named, so it
declared nothing, and it is now a parse error naming the inline form.

An include (for a `<group>` block) embeds the manifest structure
directly. The value is a whole manifest, and takes manifest-level keys
only:

```yaml
includes:
  sensor_group:
    nodes:
      lidar_driver:
        pub: [pointcloud]
    topics:
      pointcloud:
        type: sensor_msgs/msg/PointCloud2
        pub: [lidar_driver/pointcloud]
```

#### Conditions on an include

An include carries `if:` / `unless:` like every other declaration here.
The contract mirrors the launch file's structure: a `<group>` with an
`if=` on it produces a child scope only on one branch, and the contract
has to be able to say so.

An include **is** a nested manifest, so the condition sits at that
manifest's root, beside `nodes:` and `topics:`:

```yaml
includes:
  sensor_group:
    unless: use_sim_time
    nodes:
      lidar_driver:
        pub: [pointcloud]
```

`if:` / `unless:` at the root of a *standalone* manifest is a parse
error naming the include entry the condition belongs on. Such a file is
not pulled in by anything, so a condition there would select nothing,
and phase 69 established that a key which cannot act is an error rather
than something discarded quietly.

A false condition removes the whole include, and the refs pointing into
it — a topic names a child scope's group as `scope_name/group_name`,
and those refs are dropped the way refs into a filtered-out conditional
*node* are. A ref into an include that is **unconditional** and missing
is kept, so the checker still errors on it: that is the difference
between resolving a condition and swallowing a typo.

### Paths

Named causal relations with timing constraints. Declared on nodes and
scopes. See [Latency and Data Freshness](#latency-and-data-freshness) for definitions.

```yaml
# Node-level path
nodes:
  centerpoint:
    sub: [pointcloud]
    pub: [objects]
    paths:
      main:
        trigger: { input: [pointcloud] }
        output: [objects]
        max_latency: 30ms

# Scope-level path (end-to-end latency)
# input/output are topic names (relative or absolute)
# The checker traces dataflow between these topics, considering
# only nodes within this scope's subtree (from includes: tree)
event_chains:
  perception:
    trigger: { input: [/perception/obstacle_segmentation/pointcloud] }
    output: [/perception/object_recognition/prediction/objects]
    max_latency: 85ms
```

Node paths (`nodes.<n>.paths.<name>`) and event chains
(`event_chains.<name>`, `paths:` before v0.3.20) share **one** grammar (in
[format-reference.md](format-reference.md)); what differs is what the
names in `input:`/`output:` refer to — endpoint names on a node,
topic names on a scope. The fields below are the common ones:

| Field          | Meaning | If omitted |
|----------------|---------|------------|
| `trigger`      | What causes the output: `{ timer: { rate } }`, `{ input: [...] }`, `once`, `aperiodic` | Derived from `input:`; see below |
| `input`        | Deprecated in v0.1.59 (phase 90 G3): the legacy spelling of `trigger: { input: [...] }`; the checker warns (`deprecated-spelling`) and `play_launch migrate` rewrites it | See `trigger` |
| `output`       | Result endpoint(s) or topic(s) | Required |
| `max_latency`  | Worst-case input-to-output time (see definition above) | Not checked; parent looks through (transparent) |
| `min_latency`  | Best-case latency. Exists so `max_jitter` is falsifiable — usually measured, not authored | `max_jitter` reported unverifiable |
| `max_jitter`   | Permitted variation in this path's latency | Not checked |
| `sync`         | Fan-in policy: `exact`, `approximate` or `timeout_any` with its window | Inputs unsynchronised; each fires the callback |
| `tolerance`    | Removed in v0.3.16: the same quantity as `sync.max_interval`, which is where it is written; `play_launch migrate` folds it into an existing `sync:` | See `sync` |
| `drop`         | **Refused** (an event chain's since v0.3.48, a node path's since v0.1.60): a chain's loss is the `max_outage` of its last subscribers, composed over its hops by `outage-tightness`; `play_launch migrate` deletes it naming them | — |
| `miss`         | What a missed deadline costs: `{ max: N, in: W, max_consecutive: K }`; what the executor then does is the platform file's `deadline_policy` (since v0.3.34; `action:` here is refused since v0.3.36) | Not checked |
| `safe_state`   | What this path emits when it is a hazard reaction, and the plant's settle time | Path is not a reaction |

**An empty `input:` is not a timer.** With no `trigger:` and no
non-empty `input:`, the path is **unclassified**: no trigger fact is
derived, and it is never silently assumed to be periodic
(`PathDecl::effective_trigger`). Say `trigger: { timer: { rate: 10 } }`
when you mean periodic — that rate is a real scheduling input, and an
unclassified path gives the mapper nothing.

Latency of one hop and outage are declared on **subscriber endpoints**
(see [Latency and Data Freshness](#latency-and-data-freshness)), not on
paths, and so is loss: an event chain's is its last subscribers'
`max_outage`, and `outage-tightness` checks that no hop subscriber on its
route may stay silent longer than the end allows, latency included.

The checker traces the dataflow between the input and output topics,
considering only nodes within this scope's subtree. A chain whose ends or
route need a node outside it has no route (the derivation's `NoEndpoints`
or `NoRoute`, K49): declare it at the scope that holds the whole route.
A hazard in a child scope may name it from there (K48). When a parent scope
and child scope declare paths with the same resolved (input, output)
topics, `latency-bound-overflow` checks that the child's bound ≤ the parent's.

### External Topics

Topics produced or consumed by systems outside the loaded manifest tree
(hardware bridges, separate-package map loaders, joystick / teleop
sources, rviz consumers) cannot be expressed by `topics:` alone —
declaring them there would leave one side empty and trip
`dangling-entity`.

Mark the external side on the topic's own entry, with `external:`:

```yaml
topics:
  /sensor/raw:
    type: sensor_msgs/msg/PointCloud2
    external: pub                  # consumed by us, external producer
    sub: [lidar_processor/input]
  /tf:
    type: tf2_msgs/msg/TFMessage
    external: pub                  # nothing here publishes or subscribes yet
  /passthrough/relay:
    type: std_msgs/msg/String
    external: both                 # passthrough we don't model
    qos: { reliability: best_effort }
```

> The top-level `external_topics:` block (`<name>: { side, type, qos }`)
> was the second place for the same fact. It is **deprecated** in v0.1.59
> (phase 90 G3): it still parses for one release, with a
> `deprecated-spelling` warning, and is removed in the next.
> `play_launch migrate` moves each entry under `topics:` (`side:` becomes
> `external:`; an entry whose topic is already declared adds `external:`
> to it). An entry with no `type:` is left for a hand edit, because a
> topic needs one.

**Semantics:**

- `external: pub` — producer is external. `dangling-entity` won't fire
  on "no publishers" for this FQN. Internal subscribers may still be
  declared and are checked normally.
- `external: sub` — consumer is external. `dangling-entity` won't fire
  on "no subscribers". Internal publishers may still be declared.
- `external: both` — both sides external (passthrough).

**Override and merge:**

- Several `external:` marks for the same FQN across scopes merge by
  taking the more permissive side (`Both` ≥ either single).
- An internal `pub:`/`sub:` declaration anywhere in the merged tree
  takes precedence over the external mark on that same side — when a
  team adds the missing producer manifest later, the external mark
  becomes a no-op automatically.
- The `type:` of every scope's entry for the same FQN must agree
  (`consistency`); mismatches are reported as errors.

**When to put it where:**

| Boundary | Put the `external:` mark here |
|----------|-------------------------------|
| Repo edge (e.g. truly external to your contract repo) | Top-level manifest of the launch tree |
| Subsystem edge (e.g. perception's sensor inputs) | Subsystem manifest |
| One-off case in a single leaf | That leaf's manifest |

For a typical autonomous-vehicle launch tree, ~10–50 entries at the
top-level manifest cover the entire repo. Per-leaf duplication is not
required — the loader resolves every scope's contract across the whole
launch tree (via the overlay/provider channels), so a single external
declaration in any ancestor suffices.

### Deviations

A warning the author has read and decided to keep (a reaction that nothing
guards, say, because the guard is out of scope) is named once, with why,
in a root `deviations:` list (MISRA Compliance:2020's deviation record;
since v0.2.3, renamed in v0.3.32):

```yaml
deviations:
  - rule: reaction-unguarded
    at: hazards.lost_pose.reaction
    reason: the MRM operator is supervised by the vehicle's own watchdog
```

`rule` is the rule id the diagnostic prints and `at` the dotted path it
reports; all three keys are required and non-empty, and two entries naming
the same rule and path are refused. The list is the file's: it is refused
in an inline include.

The grammar carries the list; the consumer matches it. In play_launch's
`check`, a warning or info whose rule and path match an entry is printed
as a deviation with the reason and counted apart from the warnings; an
entry matching an error is itself an error, since there is no deviating
from an error; and an entry that matches nothing is a warning, so a
deviation cannot outlive its finding. An entry whose `at` lies under an
item an `if:`/`unless:` drops in the launch configuration being checked
(`at: event_chains.lidar_to_control_cmd` where that chain's `if:` is
false) is not judged there: the finding cannot occur where the item is not
declared, and the entry is judged in the configurations that declare it
(since v0.3.53).

### Values read from the launch tree

A number that is the system's CONFIGURATION is read from the launch tree,
never retyped; a number that is a REQUIREMENT stays written, with the
parameter that enforces it checked against it (since v0.2.4; design
`docs/design/contract-values.md`):

```yaml
let:
  lidar_rate: $(var lidar_hz) Hz          # stated once
nodes:
  lidar_driver:
    paths:
      sample:
        trigger: { timer: { rate: $(param rate_hz) Hz } }   # read
        output: [scan]
  obstacle_detector:
    sub:
      scan:
        min_rate: $(let lidar_rate)
        qos: { lease_duration: $(param watchdog_ms) ms }
        max_outage: 3 / $(let lidar_rate)
```

`$(param [<node>] <name>)` reads a node's effective parameter (one
argument: the node the key sits under; a bare node: a node key of this
contract; `/<fqn>`: any node of the launch tree), `$(var <name>)` a launch
configuration, `$(let <name>)` an entry of the root `let:`. A `$(param)`
or `$(var)` takes a unit, always: a parameter carries none, and
`watchdog_ms: 100` read in SI would be a 100 s lease. The one exception
is a count: a reference without a unit reads a dimensionless number, accepted
where the rest of the expression gives the value its dimension
(`max_outage: $(param steps) / ($(param rate) Hz)`, v0.3.44). `params.<p>.default`
is what a `$(param)` reads when no launch source sets the parameter.
`source:` beside a reference is refused: the reference is the source, and
the model records it (`sources:`).

The consumer that holds the launch tree evaluates every reference per
scope instance, before any rule reads the contract, and hands each rule a
plain number. A contract read alone leaves the value unknown, never zero.
The resolution rules (`param-unset`, `param-node-unknown`,
`param-node-missing`, `param-not-number`, `param-dimension`,
`var-ambiguous`) are the consumer's. A value under an item an
`if:`/`unless:` drops is not read, and a `let:` entry is evaluated
lazily: one the launch tree cannot answer is an error only where a value
that is read uses it, directly or through another entry (since v0.3.53;
`Resolution::let_readers`, `Resolution::errors_where`).

## Vocabulary v2

*Phase 44.1. All fields below are additive and optional — existing
contracts (75+ Autoware files, rt_workspace) parse unmodified. See the
play_launch repo's
`docs/superpowers/specs/2026-07-17-contract-vocabulary-v2-design.md`
for the full design rationale; this section is the field reference.*

### Path triggers (`trigger:`)

Every node path and event chain may declare an explicit,
closed-taxonomy `trigger:` — what causes the path's output:

```yaml
event_chains:
  forward:                                  # message-driven
    trigger: { input: [control_cmd_in] }
    output: [control_cmd_out]
    max_latency: 5ms
  status_tick:                              # periodic, self-clocked
    trigger: { timer: { rate: 10Hz } }
    output: [gate_status]
  publish_map:                              # one-shot at startup
    trigger: once
    output: [map]
  operator_cmd:                             # externally caused, irregular
    trigger: aperiodic
    output: [external_cmd]
```

| Form | Meaning |
|------|---------|
| `{ timer: { rate: <f64> } }` | Periodic self-clocked callback. `rate` must be > 0. |
| `{ timer: { rate: <f64>, jitter: <dur> } }` | The same, with the timer's measured release jitter (v0.1.49): a tick may be released up to `jitter` late, less than one period. |
| `{ timer: { period: <dur> } }` | The same timer stated by its period (v0.3.31): one of `rate` and `period`. A timer whose node reads the period from a parameter writes `period: $(param period_s) s`; one that reads the rate, `rate: $(param update_rate) Hz`. A parameter binding beside a written rate (deprecated in v0.3.31) is refused since v0.3.36; `migrate` rewrites it to these. |
| `{ input: [ep, ...] }` | Message-driven; caused by these input endpoint/topic names. |
| `once` | Published once (startup latch); scheduling-irrelevant. |
| `aperiodic` (`spontaneous` before v0.3.7) | Caused outside the graph (operator, network, hardware); event-like. | <!-- terms: allow -->

**Release jitter** (v0.1.49). A timer's period is not all a message waits
for it: the executor releases a tick late when something else holds the
thread, and on a small board the lateness is the same order as the work.
`jitter:` states it, measured (the Autoware Safety Island's handler: ticks
up to 114.84 ms apart at 10 Hz, so `jitter: 18ms` with the margin). What
waits for the tick is then charged `period + jitter` instead of a bare
period: play_launch's reaction walk on a sampling hop, and `dwell-expiry`
for the dwell owner's notice of a deadline. The model carries it as
`PathContract.timer_jitter_ms`, beside the trigger. Without the key the
island had to fold its 18 ms into a path's `max_latency`, where it also
became nano-ros's node deadline.

**Legacy derivation.** When `trigger:` is absent: a non-empty `input:`
list derives an input trigger (today's contracts parse identically under
this rule); an empty or missing `input:` with no `trigger:` is
**unclassified** — no trigger fact is derived, never silently assumed to
be a timer. `PathDecl::effective_trigger()` implements this rule and is
the single source of truth for downstream consumers (checker rules,
mapper).

**Compatibility validation** (parse-time): when both an explicit
`trigger: { input: [...] }` and the legacy `input:` list are present,
they must agree as sets — disagreement is a parse error; a
redundant/reordered restatement is fine.

### Fan-in sync (`sync:`)

`sync:` declares the fan-in matching policy for an input-triggered path
with 2 or more endpoints:

```yaml
event_chains:
  fuse:
    trigger: { input: [cloud_top, cloud_left, cloud_right] }
    sync:
      policy: approximate        # exact | approximate | timeout_any
      max_interval: 50ms        # match window (exact/approximate)
      timeout: 100ms             # timeout_any: publish partial set after this
    output: [cloud_fused]
    max_latency: 30ms
```

| Field | Meaning | Required when |
|-------|---------|----------------|
| `policy` | `exact` (message_filters ExactTime), `approximate` (ApproximateTime), or `timeout_any` (collect-until-timeout, publish partial) | Always |
| `max_interval` | Match window (`0ms` under `exact`: equal stamps) | `policy: exact` or `policy: approximate` |
| `timeout` | Collect-until-timeout duration | `policy: timeout_any` |

**Parse-time validation:** `sync:` is only meaningful on a path whose
[effective trigger](#path-triggers-trigger) is `input` with at least 2
endpoints (explicit `trigger.input` or legacy `input:` — either
satisfies this); otherwise a parse error. `exact`/`approximate` require
`max_interval`; `timeout_any` requires `timeout`.

**Feasibility** (`sync-feasibility`). An `approximate` window, and a
`timeout_any` timeout, must span the slowest input's period, or the
synchroniser can miss that input every time. An `exact` join matches
equal stamps only (since v0.3.61, register K43): no window spans anything,
and the join is feasible exactly where the inputs carry the stamp of one
source message (a scan cut from the cloud it is joined with, two clouds
split from one). That is a fact of the whole graph, which one contract
does not hold, so rlm's rule does not judge an exact join; a consumer that
holds the launch tree checks that the inputs have a common upstream topic.

### Buffer discriminator (`buffer:`)

`buffer:` on a `sampled: true` subscriber selects the buffering discipline:

```yaml
nodes:
  vehicle_cmd_gate:
    sub:
      control_cmd: { sampled: true }                 # buffer: latest is the default
      twist:       { sampled: true, buffer: queue }  # drained batch-wise per tick
```

- `latest` (default) — read-latest; staleness is the failure mode.
- `queue` — bounded queue, drained batch-wise by the consuming timer
  callback; backlog is the failure mode.

**Parse-time validation:** `buffer:` is only meaningful alongside
`sampled: true` — a parse error otherwise.

### Cross-scope event chains

An end-to-end requirement is stated as a top-level `event_chains:` entry naming
its two ends and a bound. The route between them is **derived** from
the `trigger:`/`output:` facts the nodes already declare, joined through
the topic graph:

```yaml
event_chains:
  sensing_to_actuation:
    trigger: { input: [/perception/points] }   # where the requirement starts
    output: [/control/cmd]                     # where it ends
    max_latency: 150ms                         # end-to-end bound
```

| Field | Meaning |
|-------|---------|
| `trigger` | What starts the requirement. `{ input: [<topic>] }` for a route beginning at a topic. |
| `output` | The topic(s) the requirement ends at. |
| `max_latency` | End-to-end bound the derived route must fit within. |

#### The derived route, and what it costs

The route is the **critical path** of the subgraph between those ends,
computed by forward dynamic programming over a topological order
(`resolve/src/ros/manifest_graph.rs::critical_path`; the subgraph is
`subgraph_for_scope_path`, restricted to the scope's own subtree via
`subtree_scope_ids`).

The arithmetic, one rule per topology:

- **Series** — latencies **sum** along a branch.
- **Fork-join** — a node with several incoming edges waits for the
  slowest, so the join takes the **max over predecessors**, not the sum.
  `max(50, 30) + 20 = 70`, not 100; there is a test pinning exactly that
  (see [Dataflow Topologies](#dataflow-topologies)).
- **Transport** — each edge carries a weight, the per-sink
  `sub.max_transport ?? topic.max_transport ?? 0`, added on arrival.
- **State edges** — a `sampled: true` subscription does not propagate
  latency, so it is not on any route.
- **Timer hops** — a `timer`-triggered hop costs `1000 / rate` of
  **sampling cost** *plus* its own `max_latency`: a message arriving just
  after a tick waits a whole period. That is `traversal_latency_ms`; the
  period alone is `sampling_cost_ms`, and it is summed over the winning
  route only, not over the whole subgraph.

**Granularity is per PATH, not per node.** A route through a node is
charged the latency of the path that actually produced the traversed
topic, so a second, unrelated output of the same node no longer inflates
it. Where a hop matches no declared path, the node-wide maximum still
applies — never less conservative than charging by node.

**Rule severities** (see [Static Validation](#static-validation)), all
warnings, all cross-scope:

- **`chain-sampling-feasibility`** — `sampling_cost >= max_latency`. This
  is a different and worse claim than a total over its bound: it is the time
  the route spends *waiting for clocks* rather than running, so no
  priority assignment can reduce it. The only fixes are a faster boundary
  rate or a looser bound. It is emitted **before** `chain-latency`, so the
  structural verdict reads first — the bound warning necessarily fires
  too, and on its own it invites an author to go optimise callbacks that
  are not the problem.
- **`chain-latency`** — `critical_path > max_latency`. The message names
  the route and, when there is one, splits the total into
  `event-segment + sampling_cost`, because the second half is the part the
  author cannot reduce. Computing a route here also **supersedes** the
  per-manifest flat-sum `chain-latency` for that event chain: the local
  warning is retracted from the tally, and kept only where no route could
  be traced and the flat sum is the sole estimate available.
- **`jitter-feasibility`** — `sampling_cost > max_jitter`, strictly. A
  clock crossing contributes its *whole* period to end-to-end jitter
  whatever the callback costs, so sampling jitter alone can exceed a
  declared bound. This is the half of the jitter requirement that needs no
  best-case fact; the other half needs `min_latency` and is
  `jitter-range`.
- **`chain-latest-route`** (info) — on a `route: earliest` chain, the
  latest route and its total when it is longer than the earliest one.

**Which route** (`route:`, since v0.3.54). Where the input reaches the
output along alternative routes, `route: latest` (the default) judges the
route that delivers last, every route having carried the input, and
`route: earliest` the route that delivers first, the first output that
reflects the input: `min` instead of `max` where routes are alternatives
and over the ends, while a `sync:` path still waits for its slowest input.
The three rules above and the derived scheduling chain all read the
selected route. A requirement about the first output that obeys a new
input (a velocity limit, a mode request) is `earliest`; one about the
whole system having taken it in is `latest`:

```yaml
event_chains:
  velocity_limit_to_trajectory:
    trigger: { input: [/planning/scenario_planning/max_velocity] }
    output: [/planning/trajectory]
    route: earliest          # the first trajectory that obeys the limit
    max_latency: 100ms
```

**Which mode** (`in_mode:`, since v0.3.59). A node may run a path only
in one of its own internal modes: a command gate forwards the autonomous
command in AUTO and the operator's in EXTERNAL, and in AUTO its external
path publishes nothing. `in_mode:` on a node path states that fact, a
mapping of mode name to value; on an event chain it states the modes the
chain is judged at. A path whose `in_mode` gives a mode the chain names
another value is not on the chain's routes (for `max_latency`,
`max_jitter` and the three rules above); a mode the chain does not name
excludes nothing, so a chain without the key is judged over every mode's
routes, the reading before it. Another mode's routes are judged by a
second chain that names it. The names are the author's, matched as
written; a node-internal mode is neither a system mode (`modes:`) nor a
launch condition (`if:`). Hazard reaction routes and the scheduling
derivation still take every mode's paths:

```yaml
nodes:
  vehicle_cmd_gate:
    sub: [auto_control_cmd, external_control_cmd]
    pub: [control_cmd]
    paths:
      forward_auto:
        trigger: { input: [auto_control_cmd] }
        output: [control_cmd]
        max_latency: 2ms
      forward_external:
        trigger: { input: [external_control_cmd] }
        output: [control_cmd]
        max_latency: 2ms
        in_mode: { gate_mode: EXTERNAL }   # publishes nothing in AUTO
event_chains:
  odometry_to_command:
    trigger: { input: [/localization/kinematic_state] }
    output: [/control/command/control_cmd]
    max_latency: 40ms
    in_mode: { gate_mode: AUTO }          # judged as the vehicle drives itself
```

**A chain that starts at a service request** (since v0.3.59). An event
chain's input may name a service instead of a topic: the stimulus is a
request's arrival at the server, and the route continues from the server
paths the request triggers (a path whose `trigger.input` names the `srv:`
endpoint), else from the server node's timer paths, which take a latched
request at their next tick. The client's request leg comes before the
stimulus and is not charged. A request whose only effect is a message on a
topic every node publishes (`/diagnostics`) has no topic that can stand
in for it, and before v0.3.59 such a chain had no route.

**`chains:`/`segments:` were removed** (phase 68 W4). A written route
was a second copy of the graph, and the `chain-link` rule existed
solely to catch the two disagreeing; a contract still carrying `chains:`
is now a parse error naming this replacement. A `semantics:` line can be
dropped with it — nothing ever branched on `reaction` vs `age`, and a
subscriber's `max_latency:` and `max_outage:` are what state staleness
today.

What that looks like — this **does not parse**, and the error names
`event_chains:`:

<!-- yaml-check: expect-error — `chains:` was removed in phase 68; the error is the point -->

```yaml
chains:
  sensing_to_actuation:
    segments:
      - { scope: sensing, path: capture }
      - { scope: control, path: main }
    max_latency: 150ms
```

Every other retired spelling behaves the same way — a parse error naming
the typed duration or the replacement field, never a silently ignored
key. That is the whole list, and there is no sixteenth:

| Removed | Write instead |
|---------|---------------|
| `chains:`, `segments:` | an event chain: two ends and a bound, route derived (phase 68) |
| `jitter`, `jitter_ms` on an endpoint | `max_jitter` on a path or event chain (phase 68) |
| `correlation` | `sync:`, present or absent (phase 70) |
| `exclude_patterns` | `external:` on the topic, service or action (phase 70) |
| `max_latency_ms`, `max_age_ms` (and `max_age` since v0.3.48: `max_latency` and `max_outage`), `max_transport_ms`, `max_response_ms`, `tolerance_ms`, `timeout_ms`, `max_interval_ms`, `lifespan_ms` | the same key with a typed duration: `<n>ns \| us \| ms \| s` (phase 70) |

#### Feedback loops

A feedback loop (since v0.3.52, [design](design/feedback-loops.md)) is an
event chain whose one input topic is its one output:

```yaml
event_chains:
  localization.loop:
    trigger: { input: [/localization/ekf/pose] }
    output: [/localization/ekf/pose]
    max_latency: 300ms        # the loop's latency
    max_jitter: 50ms
```

The longest gap between publications is the `max_outage` of the loop's
subscriber, here NDT's sampled read of the pose
(`nodes.ndt_scan_matcher.sub.initial_pose: { sampled: true, max_outage: 100ms }`).

- **Meaning.** `max_latency` bounds the time from a publication of the
  topic to the first later publication that depends on it **or on any
  newer publication of the topic** (the immediate-forward reading). A loop's
  delay element is usually a `latest` read, which overwrites a publication
  the reader was too slow to take; the bound holds through that, and means
  the same as the age of the topic's information when it is published
  again. Through a `queue` read every publication is read, and the plain
  reading holds too.
- **Route.** The paths that publish the topic are split into a start, the
  stimulus, charged nothing, and an end, charged its traversal, so the route
  runs once around the loop. It crosses at least one sampled read, charged
  as any read is (the reader's next release). Among the routes, the ones
  with the fewest reads are kept.
- **A loop needs a delay element.** A loop of triggering hops alone is an
  algebraic loop: `causal-dag` names it, and the chain is not routed.
- **Ends.** Only one topic at both ends states a loop; input and output
  topics that overlap otherwise are an error (`loop-ends`).
- **No new key.** `max_jitter`, `miss`, availability and modes apply as to
  any chain. A bound in iterations (frames) is the duration divided by the
  period. Stability needs a model of the plant and is outside the contract;
  the contract carries the latency, jitter and miss bounds a control design
  produces.

A loop closed through the physical plant (sensor, controller, actuator) is
acyclic in software, and an ordinary event chain from the sensor to the
actuator states it.

`semantics:` was deleted with `chains:` rather than migrated: nothing ever
branched on `reaction` versus `age`, so the two produced identical
results, and a subscriber's `max_latency:` and `max_outage:` are what
state staleness today.

The generated [format-reference.md](format-reference.md) marks every one
of these **removed** and carries its replacement text; the unit in a NAME
is what let a value be 1000× wrong and still parse.

## Fault detection and reaction

A rate or age requirement says what must be true. It does not say what
happens when it is not, how fast that must be noticed, or how long until
the system is safe. ISO 26262 calls that number the **fault-tolerant time
interval** (FTTI), and splits it into detection (FDTI) and reaction (FRTI).
Detection is something the contract already declares — a liveliness lease,
a QoS deadline, `max_outage`, `min_rate` — so the vocabulary here is small:
one requirement on a hazard, one reaction edge on the subscriber that
detects, one fact on the reaction path. FDTI and FRTI are derived.

```yaml
capabilities:
  pose_estimation: { all_of: [/loc/ndt, /loc/gnss] }   # a redundant set

hazards:
  drive_blind:
    integrity: ASIL_D                      # from the HARA; consumed, never computed
    monitors:
      - /safety/scan                      # any guard faulting is the hazard …
      - pose_estimation                   # … a capability by name: this one faults when ALL its members do
    on: omission                          # omission | late | loss | reported, or a list of them
    ftti: 500ms                           # physics: fault → hazardous event, absent reaction
    reaction: safety.stop                 # the event chain whose route reaches the safe state

nodes:
  brake_controller:
    sub:
      obstacles:
        max_latency: 10ms
        max_outage: 50ms
        fault_reaction:                     # the WdgM "expired → reaction" edge
          on: [late, omission]
          reaction: emergency_stop        # a path on THIS node
          within: 20ms                    # this hop's share of the reaction time
    paths:
      emergency_stop:
        trigger: { input: [obstacles] }
        output: [brake_cmd]
        max_latency: 5ms
        safe_state: { emits: brake_cmd, settle: 200ms }   # plant fact; measured
```

**A watchdog reacts on its timer** (v0.3.44). Many nodes do not react in
the callback that takes the message: they store it, and a timer checks its
age on every tick (Autoware's `vehicle_cmd_gate` checks the heartbeat on its
10 Hz timer, `mrm_handler` its operator's availability). The reaction is
then that timer path, and `reaction:` names it directly:

```yaml
nodes:
  vehicle_cmd_gate:
    sub:
      heartbeat:
        max_outage: 1s
        fault_reaction: { on: omission, reaction: on_timer, within: 120ms }
    paths:
      on_timer:
        trigger: { timer: { rate: 10Hz } }
        output: [control_cmd]
        max_latency: 5ms
```

The violation releases a timer reaction at its next tick, so its hop costs
one period plus the timer's release jitter on top of its `max_latency`
(105 ms here, which `within` must cover); `types::consequence::reaction_start`
and `reaction_hop_ms` compute it for every consumer.

Name the path that evaluates the timeout, not the callback that stores the
message. Where the platform file's mechanism is `application`, the node
itself has to notice the silence, and an input that went silent releases
nothing. So since v0.3.65 a path the input triggers is
`reaction-unreachable` for `omission` and `loss` there. When you rewrite
such a path as a timer path, its `max_latency` must cover only the work after
the tick: the wait for the tick is added to it. It stays a reaction
to the classes noticed on a message that arrives (`late`, `reported`,
`repetition`, `resequencing`, `insertion`), and under `qos` or
`diagnostics`, where an event callback or the updater can start it.

A node may also check a sampled input when another input releases it, as a
callback that drains a polled queue does (Autoware's distortion corrector
takes the twist and IMU queues in its cloud callback). Since v0.3.61
(register K42) the reaction is then the input-triggered path that `reads:`
the subscription, and its hop costs the reader's read wait (its triggering
input's `max_outage`, else that input's period plus jitter: design issue
65's `read_wait_ms`) on top of its `max_latency`;
`consequence::reaction_hop_reading_ms` takes the wait the consumer
computes from the topics' rates. A reaction path that is none of these
(triggered by the subscription, a timer, or a reader of it) is
`reaction-unreachable`.

Which mechanism detects the fault (`qos`, the default, `diagnostics` or
`application`) is the target's choice, so since v0.3.34 its platform file
states it: `realization: { nodes: { brake_controller: { fault_reaction: {
obstacles: { mechanism: qos } } } } }` (`docs/scheduling.md`). A contract
alone is therefore not complete evidence for a hazard detected by an
evaluated `max_outage` (an application or `diagnostic_updater` timestamp
check): its FDTI needs the target's platform file, and a check run without
one reports `realization-unstated` and, for an omission, `hazard-unguarded`,
rather than assume the detector (design issue 64). A
`mechanism:` written here is refused since v0.3.36 (it read with a warning
from v0.3.34). The same holds for a supervision's `mechanism`, `early` and
`resume`, for `miss.action` (the platform file's `deadline_policy`), and
for a subscriber's or server's `budget` + `budget_period` (the platform
file's `reservations: { <sub|srv>.<endpoint>: { budget, period } }`, since
v0.3.35, the server for that one input's callback). `play_launch migrate`
prints the platform-file entry for each.

`on: reported` names an application detector's *output* topic as the guard
— the fault is whatever that node checks (a covariance monitor, a
plausibility check). The contract never inspects a value; it accounts for
the node that does.

### The arithmetic

`FDTI + FRTI <= ftti`. Everything in that inequality but `ftti` is
derived, in `resolve/src/ros/manifest_loader.rs::check_fault_reaction`.

**FDTI — detection.** For one fault class, a subscriber's detection
interval is the **min** over the mechanisms it declares that count for that
class, because it notices when *any* of them fires (`detector_interval_ms`),
and a guard topic's interval is the **min** over its subscribers — the
fastest detector wins:

| `on:` class | Mechanism read |
|-------------|----------------|
| `omission` | the effective QoS `lease_duration`; the subscriber's `max_outage` only under `fault_reaction.mechanism: diagnostics` or `application` |
| `late` | the effective QoS `deadline`, and the subscriber's `max_latency` |
| `loss` | the subscriber's `max_outage` (a run of lost or late samples is a silence; `drop.max_consecutive × period` before v0.3.48) |

`hazards.<h>.on` is a **set** (since v0.1.43): `on: omission` and
`on: [omission, late]` both parse, and `on: []` is an error. The interval
must cover every class the hazard claims, so it is the **max** over the
claimed classes of the per-class interval, and a claimed class that no
mechanism counts for is `hazard-unguarded` for that class. An omitted `on:`
claims every class the guard's detectors can observe (omission, late,
loss; never `reported`, which only the author can know) and takes the max
over those some detector covers -- so saying less about a fault never buys
slack.

> **An outage bound detects an omission only where something evaluates it.**
> Under `mechanism: qos`, the default, only DDS liveliness and deadline
> events fire. Under `diagnostics` or `application` the node times the gap
> since its last on-time take on its own clock, and that notices silence.

Only subscribers that **react** count — a subscriber with no
`fault_reaction` is a bystander, and a guard none of whose subscribers
declares one is `hazard-unguarded` (error): nothing would ever notice.
(A guard naming a topic no manifest in the tree declares is the same
error.)

`on: reported` is the one class computed from the *publisher* side: the
guard topic **is** a detector node's output, so detection is that node's
publish period plus its own path `max_latency`, minimised over the
publishers. The period is the guard topic's rate — **derived first**, the
declared `rate` only as a fallback — so the same number is used here
that [Derived Rates](#derived-rates) computes.

> **A rate floor is not a detector.** `min_rate` is a requirement;
> nothing fires when a period merely passes unless a QoS deadline or an
> application watchdog is declared. Counting the period as a detection
> interval made a 50 Hz floor "detect" a dead lidar in 20ms while the real
> lease was 100ms.

Across a guard **group**: a bare topic is one member; an `all_of:` function
faults only when every member does, so it is detected when the **last**
one is noticed gone — the **max** over members. Across a hazard's several
guard groups, FDTI is again the **max**, because the hazard must cover
its slowest fault. Four levels: min over a subscriber's mechanisms for
one class, min over a member's reacting subscribers, max over the claimed
classes, max over members and over groups.

**FRTI — reaction.** `walk_reaction` follows the route that actually
runs, which is *not* the critical path of the nominal graph: the guard's
publisher is the thing that failed, so a nominal route would charge a
clock boundary that will never tick again and callbacks that will never
fire. The walk is:

1. At the guard topic, only a subscriber with a `fault_reaction` moves,
   and it moves along the path that `fault_reaction.reaction` names.
2. From there onward it follows a `fault_reaction` where one is declared
   and otherwise the ordinary **input-triggered** paths — a reaction is a
   real message, and downstream nodes forward it the way they forward
   anything.
3. It ends at a path that publishes onto one of the reaction event chain's
   output topics; a `safe_state` whose `emits` lands there contributes its
   `settle`, and a path that merely publishes there ends the walk with no
   settle -- unless a path upstream on the same branch declared a
   `safe_state` of its own, whose settle is then carried to the sink
   (v0.1.46).
4. Fork-join takes the **longest branch**. The walk is depth-bounded (16)
   rather than cycle-detected: a reaction that re-triggers itself is a
   declaration error worth a wrong number, not a hang.

`FRTI = route + settle`. Both halves can be missing, and each absence is
reported rather than assumed:

| Rule | Severity | When |
|------|----------|------|
| `fault-reaction-time` | Error / Info | `FDTI + FRTI > ftti` (error, naming every term); otherwise an info stating the slack |
| `reaction-unreachable` | Error | An `fault_reaction.reaction` naming no path on its own node, or one that is neither triggered by the subscription, nor a timer path (which polls it, since v0.3.44), nor an input-triggered path that `reads:` it (since v0.3.61): the violation would never start it; a hazard `reaction:` naming no event chain in its scope or an enclosing one (an enclosing scope since v0.3.66, K48: found nearest first); or no chain of `fault_reaction` reactions leading from the guards to that path's output — the declared `max_latency` is then used as the route |
| `reaction-unbudgeted` | Warning | No route **and** no declared `max_latency`, or a route that reaches the sink with no `safe_state` settle — the check runs on INCOMPLETE EVIDENCE |
| `reaction-unguarded` | Warning | No subscriber of the reaction's output declares a `fault_reaction` — a stalled reaction would go unnoticed |
| `reaction-within` | Error | An `fault_reaction.within` smaller than the reaction path's own `max_latency` |
| `hazard-unguarded` | Error | A guard no reacting subscriber detects |

`fault_reaction.within` is one hop's declared share of the reaction time; it
does not enter the FRTI sum, which is derived from the route.

Design of record: `docs/design/fault-reaction-primitives.md` (in the
play_launch repository).

### Integrity scale

The scale `hazards.<h>.integrity` draws from, ascending, is a **profile**,
named by `use:`: `iso26262` (`[QM, ASIL_A, ASIL_B, ASIL_C, ASIL_D]`),
`iec61508` (`[none, SIL_1, SIL_2, SIL_3, SIL_4]`), another bundled one, or
a local `<name>.profile.yaml` beside the contract for a scale none of them
has. The **first entry is "no safety requirement"** and derives no
criticality. An `integrity:` outside the scale is `integrity-unknown`, an
explicit diagnostic rather than the silent `None` the parser used to
produce.

<!-- yaml-check: skip — a fragment showing one manifest-level key -->

```yaml
use: { iec61508: "^1" }
```

`integrity_levels:` (an inline list) was deprecated in v0.3.24 and is <!-- terms: allow -->
refused since v0.3.27: a scale is a profile, and a profile is named by
`use:`, so one form remains. `migrate` writes the `use:` entry when the
list is a reference profile's scale.

### Criticality is derived

`nodes.<n>.criticality` is a **consequence**, not a hint. A bare
`high | medium | low` label is an ordering with no meaning attached to
it; every safety standard allocates severity *inward from an outcome*,
and since phase 71 the outcomes are declared. The derivation is
`manifest_loader.rs::derive_criticality_from_hazards`.

A hazard reaches a node four ways:

- **feeds** — a publisher of a guard topic is an element whose fault *is*
  the hazard, and the severity propagates **upstream** from it along every
  causal edge, transitively, **state edges included**: a stale map
  produces a hazardous plan as surely as a stale scan does.
- **detects** — a subscriber of a guard topic that declares an
  `fault_reaction`.
- **reacts** — every node on the reaction walk to the safe state.
- **commands** — every node that carries a degradation level's reaction
  output on to a topic the level `commands`, and that topic's arbiter (its
  one publisher). The reaction ends where the level is committed; the
  command it puts on the actuator still runs through these nodes. Only
  hops downstream of the reaction's output count: a node that feeds the
  same arbiter from elsewhere (a QM controller beside the fallback) is not
  on the path and inherits nothing.

A node takes the **max** over the hazards that reach it, ranked by
position in the scale — never a sum. `sched_derive` reads the
derivation before any label.

The scale and the map from an integrity level to a criticality are a
profile's, named in `use:` (format reference, "Integrity level to
criticality"); no scale is part of the core grammar (v0.3.31). The scale's
first entry derives nothing, and a profile states each other level's
criticality. `iso26262` maps QM to none, ASIL_A to `low`, ASIL_B to
`medium`, ASIL_C and ASIL_D to `high`: the split into thirds by
`ceil(3 rank / n)` (`types/src/integrity.rs`).

Where a hazard reaches the node, a written label is an **error** (v0.1.59;
info and warning before): `derivable-criticality` when it agrees with the
derivation (a second copy), `criticality-mismatch` when it does not (one of
the two is wrong, and the derivation wins for scheduling). Either way the
fix is to delete the label. Where **no** hazard reaches the node the label
stands: that is the underivable case, the same absence of information the
rate derivation reports as `Unknown`; there it is the scheduler mapper's
only input, and it is why the key stays live.

The label's own grammar is closed — `high`, `medium`, `low`, and nothing
else. It used to accept any string, and its one reader answered an unknown
value with a debug log and `None`, so `criticality: urgent` scheduled a
node exactly as if nothing had been declared.

## Operational modes

A hazard may **leave a mode** instead of reacting by one event chain, and
then the mode's fallback sequence *is* the reaction: `leaves: <mode>`. Phase
71's single-path form, `reaction: <event chain>`, is the one-degradation
level case, byte-identical. A hazard writes exactly one of the two. So
`reaction` names a path wherever it appears: an event chain on a hazard, on
a mode and on a client's `on_timeout`/`on_rejected`, a path of the
subscriber's own node on `fault_reaction`; and a mode is named by `leaves:`
(the mode a fault takes away) or `enters:` (the mode or level a miss or a
failed call falls to, `supervise.enters` and a client's `enters:`).

Before v0.3.19 a hazard's `leaves:` was spelled `enters:`, the word
`supervise.enters` uses in the opposite direction, and a client's mode was
written `reaction: <mode>`. The hazard's `enters:` read for one release
and is refused since v0.3.27, naming `leaves:`; `play_launch migrate`
rewrites both;
the client's case is told from an event chain by the checker's lookup (a
mode of the scope first). Before v0.1.59 a hazard wrote its mode as
`reaction: <mode>`, refused since v0.3.15. `leaves:` naming something that
is not a mode of the scope is `leaves-unknown-mode` (error).

**A hazard leaves a mode it takes away.** `leaves-not-removed` (warning)
fires when none of the capabilities the hazard's fault removes is one the
mode `requires`: the hazard would then name a fallback sequence its own
fault never starts. A capability is removed when the hazard monitors it by
name, or when the fault reaches one of its topics and its kind (a value
capability under `reported` or silence, a plain one under silence); a
redundant group `{ all_of, m }` of n members that loses k of them is
removed only when `n - k < m`. So a 2-of-2 group (`m: 2`) is removed by the
loss of either member, and a 1-of-2 group (`m: 1`, the default) is not: a
hazard on one member of a 1-of-2 group that `leaves:` a mode requiring only
that group is the warning. A bare topic in `requires:` is removed by
silence on it.

- `capabilities.<c>` (`functions:` before v0.3.19) names a **capability**:
  what a set of topics together provides, available while they are and
  lost when a fault removes them. The three shapes are a bare topic, a list
  (any member lost is the fault) and `{ all_of: [...] }` (lost only when
  every member is, which needs at least two members). The word is the
  automated-driving literature's (capability monitoring); IEC 61508's
  "safety function" is a detect-and-react function, which a capability is
  not.
- `modes.<m>` carries `requires:` (the capabilities, or bare topics, the
  mode needs — it is available while every one holds), `fallback:` (the
  ordered fallback sequence to fall down when it is lost), `reaction:` (the
  event chain reaching this mode's safe state), `overrides:` and
  `description:`.

```yaml
capabilities:
  pose_estimation: { all_of: [/loc/ndt, /loc/gnss] }
  trajectory: [/planning/trajectory]
  scan: /sensing/scan
modes:
  autonomous:
    description: full autonomy
    requires: [pose_estimation, trajectory]
    fallback: [comfortable_stop, emergency_stop]
  comfortable_stop:
    requires: [pose_estimation]
    reaction: system.comfortable_stop
    overrides:
      event_chains:
        lidar_to_brake: { max_latency: 100ms }
      nodes:
        detector:
          sub: { scan: { min_rate: 10Hz } }
  emergency_stop:
    requires: []
    reaction: system.emergency_stop
hazards:
  lost_pose:
    monitors: [pose_estimation]
    ftti: 2s
    leaves: autonomous
```

**Each degradation level is judged in its own right.** A graded reaction is a promise,
not merely a step toward the minimal risk condition, so `degradation-level-time` (error) checks
every degradation level but the last with the same arithmetic the terminal one gets:
`FDTI + degradation level route + settle <= ftti`. The last degradation level is what
`fault-reaction-time` measures, because it is the minimal risk condition the system is
guaranteed to reach. Autoware's real four-mode fallback sequence proves
`comfortable_stop` cannot cover a 2 s interval (500 + 4000 = 4500 ms) that
the emergency stop beneath it, the minimal risk condition, can.

**A fallback sequence must terminate.** `fallback-without-mrc` (error) fires two ways:
a mode a hazard leaves with no `fallback:` at all, and — the one worth
stating — a **last degradation level that requires something the hazard's own monitors
can take away**. That is not a minimal risk condition: losing the guard takes the whole
fallback sequence with it. A degradation level naming a mode that does not exist, or a degradation level with
no `reaction:` path of its own, is `reaction-unreachable`.

**A mode that cannot fall is not a mode.** `mode-requires-unguarded`
(error) fires when a mode requires a capability no subscriber of which
declares a `fault_reaction`: nothing would notice it was lost, so the mode
can never be declared unavailable and the fallback sequence below it can never be
taken.

### Which levels a hazard runs, and which rows are judged (v0.3.18)

This is the normative statement every consumer implements (play_launch's
checker, its run-time observer and `measure`, and nano-ros's build-time
bound), so that all of them report the same verdict and the same binding
row. The arithmetic of the last two steps is
`ros_launch_manifest_derive::levels`.

1. **The sequence.** A hazard that `leaves: <mode>` runs that mode's
   `fallback:` levels in order, each by its own `reaction:`. A hazard with
   `reaction: <event chain>` runs one level, which is its minimal risk
   condition.
2. **Skipped levels.** The hazard skips a level when the level `requires` a
   capability the fault removes, or when the level requires a `{ lost: }`
   capability and the fault removes none of those capabilities. A skipped level is neither
   judged nor charged, and it is not in the model's `degradation_levels`
   for that hazard.
3. **One row per level run**: detection + every dwelling level run above
   it (its route plus its charged dwell) + the level's route + its settle.
   A dwelling level's charged dwell is its range's `max`, or its single
   duration. A dwelling level's own row has a settle when its route ends at
   a `safe_state` (a constraint the vehicle must be seen to comply with),
   else none.
4. **Judged pairs.** Every level without a dwell, the minimal risk
   condition included, is judged against the hazard's `ftti`
   (`degradation-level-time`; `fault-reaction-time` for the minimal risk
   condition) and against its own `within` when stated (`level-within`).
   A dwelling level is judged against its `within` only: it is
   transitional, and its time is charged to the levels below, which carry
   the `ftti`. A row with no deadline is not judged.
5. **The binding row** is the judged pair whose total takes the largest
   share of its deadline (total / deadline; above 1 is a miss), ties to
   the earlier level and, on one level, to `ftti` before `within`. A share
   rather than slack in milliseconds, because one hazard's deadlines run
   from tens of milliseconds (taking authority) to minutes (reaching the
   minimal risk condition). `--explain` and a build-time bound print this
   row with each level's deadline.

So one fault carries every time the safety concept states: the island's
`within: 70ms` on the level that takes authority, the `ftti` of the
minimal risk condition on the floor, without a second hazard on the same
monitor.

**A level entered on a loss (`{ lost: }` in `requires:`).** `requires: [g,
{ lost: f }, ...]` makes a level available only while at least one of the
capabilities named `lost` is lost (and every other item holds;
renamed in v0.3.33). A level that holds the lane while the
main computer is gone lists that computer's capability: a hazard that leaves
the computer running (an operating-domain condition) skips the level and
is charged nothing for it, and the run time selects the level only while
the capability is lost. A name may not be both held and lost (a parse error), and
the minimal risk condition may not have one: it must always be available
(`requires-lost-at-mrc`).

**A dwell as a range, and leaving it early.** `dwell: { min: 8s, max: 15s,
param: <node>.<parameter> }` states a dwell whose length is chosen per
configuration (per operating-domain class, from a parameter file the launch
selects). `min` is the promise to whoever the level waits for (the level
below starts no sooner); `max` is the longest the level lasts while
available, and every level below is charged `max`. The parameter's launch
value must lie in `[min, max]` (`dwell-param`). A transition whose `to` is
the level's next level, `transitions: [{ to: <next level>, guard: { holds:
<capability> } }]`, lets the level go DOWN early: while the level is active,
the capability holding takes the next level at once, before `min` (a
deadline the situation shortens). It only shortens the level, so no charge
changes; some node implementing the level must take the capability's topic
on a path trigger (`transition-unwired`). Before v0.3.33 both were keys of their own, refused since v0.3.36.

**A transition back to a level above.** A transition's `to` may
name a level above the exiting one in a fallback sequence that lists both:
the one reversible step, handing authority back to a constrained mode
rather than to the top. Taking the exit re-enters that level: its dwell
restarts, and what it commands applies again. A consumer adds no row and
no term for a re-entry. The exit is taken only when its capability holds,
which ends the episode the fault opened; a fault after the re-entry is
walked from the top like any other, and its rows already bound it (the
re-entered level's remaining dwell is at most its `max`, which the rows
charge in full). `to` naming a level below the exiting one other than its
next level, or a level of a sequence that does not list the exiting level,
is `transition-target`.

### Per-mode requirement values (`overrides:`)

`overrides:` is a nested mapping mirroring the contract's own shape,
flattened at parse time to dotted `(target, value)` pairs —
`event_chains.lidar_to_brake.max_latency`,
`nodes.detector.sub.scan.min_rate`. This is how a requirement takes a
different value in a degraded mode **without any scalar becoming a map**,
so no reader changes: every requirement keeps one value where it is
declared, and a mode pins another by naming its contract path.

An override naming no requirement that exists is `override-target-missing`
(error) — with nothing to pin over, it would be silently ignored. Such an
entry is also **not applied**, or one override would get two answers:
rejected by the rule and honoured by the arithmetic.

The checker then **runs per mode**. For each mode whose `overrides:`
change something, it clones the merged index, applies them to both the
declaration and the resolved copies the checks read, re-runs the
requirement checks (critical path, sync budget, rate hierarchy,
lifespan/age, fault reaction) and **diffs against the default**. Only what
the mode introduces is reported, under `mode:<rule>` — a
`mode:chain-latency`, say, with the message prefixed `in mode '<m>':`.
A degraded mode's `max_latency: 200ms` is a different contract, and the
arithmetic that clears the default one says nothing about it.

> Target paths are read **section-from-front, field-from-back**, because a
> event-chain name may itself contain dots (`safety.stop`). Splitting
> positionally fired `override-target-missing` on a correct contract.

### The takeover keys: a value fault, a timed degradation level, an exit, a derived settle

Four keys (v0.1.46) make a Drive Pilot-style takeover checkable without a
transition language: a fault by **value**, a degradation level that lasts at most a
**window**, the driver's answer as an **exit**, and a **settle derived** from
the braking profile and the operating domain's speed bound. Since v0.2.0 the
last is not core grammar: `entry_speed`, `decel` and `jerk` are keys of the
bundled extension `vehicle.braking`, which the contract names in `use:`.

```yaml
use: { vehicle.braking: "^1" }
capabilities:
  hpc_alive: [/system/operation_mode/availability]
  hpc_in_odd:                                  # a VALUE capability
    of: [/system/operation_mode/availability]
    when: { field: autonomous, equals: false } # the predicate that LOSES it
  driver_took_over:
    of: [/vehicle/status/control_mode]
    when: { field: mode, not_equals: MANUAL }  # lost unless MANUAL: holds on MANUAL
hazards:
  odd_exit:
    monitors: [/system/operation_mode/availability]
    on: reported                               # `when:` needs `reported`
    when: { field: autonomous, equals: false }
    entry_speed: 30 km/h                       # the speed bound (vehicle.braking)
    ftti: 30s
    leaves: l3_engaged
modes:
  l3_engaged:
    requires: [hpc_alive, hpc_in_odd]
    fallback: [takeover_request, comfortable_stop, emergency_stop]
  takeover_request:
    requires: [hpc_alive]
    reaction: island.tor
    dwell: { min: 10s, param: mrm_handler.takeover_request_timeout }
    transitions: [{ to: manual, guard: { holds: driver_took_over } }]
  comfortable_stop:
    requires: [hpc_alive]
    reaction: island.comfortable_stop
  emergency_stop:
    requires: []
    reaction: island.emergency_stop
  manual:
    requires: []
nodes:
  mrm_emergency_stop_operator:
    params:
      target_acceleration: { type: double }
      target_jerk: { type: double }
    paths:
      on_timer:
        trigger: { timer: { rate: 30Hz } }
        output: [emergency_control_cmd]
        safe_state:
          emits: emergency_control_cmd
          settle: { decel: target_acceleration, jerk: target_jerk }
```

**`when: { field, <op>: <constant> }`** names one scalar field (a dotted
path reaches into nested messages) and exactly one operator of `equals`,
`not_equals`, `lt`, `le`, `gt`, `ge`; an ordering operator needs a number.
The constant is a bool, a number, a string, or -- in upper snake case -- a
message constant name (`MANUAL`), resolved against the `.msg` that declares
the field. There are no conjunctions: a second condition is a second
capability. On a hazard it is the value that IS the fault; on a capability
(`{ of: [...], when: {...} }`) it is the predicate that LOSES the capability,
which is also lost by silence. So a capability that should HOLD on a value is
written with the negated operator, as `driver_took_over` is above.

**Which fault removes which capability.** A `reported` fault removes the value
capabilities on its topic; an omission, late or loss fault removes both kinds,
because silence also means "not known to be in range". The fallback sequence a hazard
takes skips every degradation level that requires a removed capability, and neither checks
nor charges it: above, `hpc_loss` (omission) lands straight on
`emergency_stop`, while `odd_exit` waits out the takeover request.

**`dwell:`** is `{ min, max, param: <node>.<parameter>, source }` (the
switched-systems dwell time; renamed in v0.3.3 and v0.3.33); without `param` it is unbound.
A degradation level with a dwell is transitional: while it stays available the system stays
AT LEAST `min`, then takes the next degradation level even if this one is still
available. The duration is a guarantee to whoever the degradation level waits for -- a
driver's takeover time, Drive Pilot's 10 s -- so the degradation level below must not
start before the deadline (the degradation level's own route to its output, then
`duration`). How late it may start is not a second number: it is the degradation level
below's own reaction route, charged from the deadline, whose first hop is
the node that owns the window noticing that the deadline has passed. A node
that evaluates the deadline on a timer notices it up to one period late, so
that hop must hold the period (`dwell-expiry`); a node that arms a one-shot
timer at the deadline needs only its call. When a timer path of the owner
reaches the level below, that path is the route from the deadline, its
first hop charged the tick (period plus release jitter) on top of its
`max_latency`, whichever node detected the fault: the detector starts the
fallback sequence, the owner ends the dwell. The window ends where the
deadline is, not where the node notices it, which is why the notice is never
charged twice. A degradation level left early because a capability it requires is lost
(the fault that removes it) is not waited out; its fallback sequence falls to the degradation level
that fault lands on. It is never a safe state, so it is never the minimal risk condition, and
it has no settle; what it costs -- its route plus its window -- is charged to
every degradation level below it. Written out: the degradation level below starts no sooner than
`min` after the degradation level went on, and no later than
`route + max + route below` after the fault was detected.

**`transitions: [{ to: <mode>, guard: { holds: <capability> } }]`** are the
ways out of a dwelling degradation level other than losing it: a statechart's
transitions, each taken when its guard holds (Harel 1987). They are allowed
only on a level with a dwell (a parse error otherwise), so the grammar still
has no general transitions. A guard tests a capability holding; what losing
one does is the `fallback:` sequence. A transition whose `to` is the level's
next level in the fallback sequence leaves the dwell early (above). Any
other `to` ends the fallback sequence there: a mode outside every
`fallback:` list, or (since v0.3.18) a level above this one in a sequence
that lists both, re-entered (see "Which levels a hazard runs" above). A
level has at most one transition of each kind, and a level that is the
next level of two different ones in two sequences cannot say which kind a
transition to one of them is (a parse error). Before v0.3.33 the two kinds
were `exit: { holds, to }` and `advance: { holds }`; both are refused since
v0.3.36, naming the new form, and `play_launch migrate` rewrites them,
naming an advance's `to` from the file's `fallback:` lists.

**`entry_speed`** (a velocity, `30 km/h`) on a hazard, and **`settle: { decel,
jerk }`** naming two parameters of the path's node, derive the settle per
hazard: they are the keys of the bundled `vehicle.braking` extension
(`types/extensions/vehicle.braking.rlx`; the arithmetic was core from v0.1.46
to v0.1.71). With a = |decel| and j = |jerk|, the ramp to full deceleration
sheds `v_r = a^2 / (2 j)`; a vehicle at `v0 <= v_r` stops inside the ramp,
`t = sqrt(2 v0 / j)`, otherwise `t = a/j + (v0 - v_r)/a`. At a = 2.5 and
j = 1.5 that is 2033.33 ms from 3.0 m/s and 2525.33 ms from 4.23 m/s. A
measured value may sit beside the profile as `settle: { decel, jerk,
duration: 2517ms }`: it is the fallback when the hazard states no entry
speed, and it is compared with the derivation. A contract that writes
these keys without `use:` is refused (`deprecated-implicit-extension`, an
error since play_launch 0.20; 0.19 warned and loaded `vehicle.braking`
implicitly); `migrate` adds the line and gives a plain-number
`entry_speed` its unit, m/s.

The settle has one map form (phase 90 G6), `settle: { duration ; response ;
source }` plus the keys of an extension that derives it, and `settle: 2s`
is shorthand for `settle: { duration: 2s }`. `response` is the vehicle's response, from the braking
command to the deceleration it then holds; it is added to the settle
whether that is a written `duration` or derived from a profile, and
omitted means 0 (a written duration that already includes the response
omits it). `source` says where a written `duration` comes from (a bound's
`source:`); a profile-only settle has none. With both a duration and a
profile, the comparison (`settle-conflict`) is of the two totals, each
with the response. A safe state commanded
upstream of the sink -- a velocity limit the planner then carries to the
actuator -- keeps its settle unless a hop nearer the sink declares one.

The consumer's rules for these keys:

| Rule | Severity | When |
|------|----------|------|
| `when-requires-reported` | Error | A hazard's `when:` without `reported` among its `on:` classes |
| `when-field-unknown` | Error / Warning | The field is not in the topic's `.msg`, is not a scalar, or the constant is not declared there (error); the `.msg` is not on the ament index, so nothing was checked (warning) |
| `dwell-at-mrc` | Error | The last degradation level of a fallback sequence has a `dwell` |
| `dwell-param` | Error | The named parameter's resolved launch value, in seconds, is not the dwell (outside `[min, max]` for a range), or it has none |
| `dwell-unbound` | Warning | A `dwell` with no `param:` |
| `dwell-expiry` | Error / Warning | The route of a degradation level below a dwelling level does not start at the node the dwell's `param:` names and no timer path of that node reaches the level's output, or it starts there with an input path that charges the node less than the period of its timer that publishes the dwelling level's output, so the late notice of the deadline is charged nowhere (error); no timer of that node publishes the dwelling level's output and none reaches the level below, so when the deadline is noticed is undeclared (warning). A timer path of the owner that reaches the level below is its route from the deadline, the tick charged on its first hop, whichever node detected the fault |
| `transition-target` | Error | `to:` is not a mode, or is a degradation level of a fallback sequence that does not list the exiting level above it (v0.3.18: a level above the exiting one in the same sequence is a re-entry) |
| `transition-unwired` | Error | No node publishing the dwelling level's reaction output takes a transition guard's capability's topic on a path trigger, so there is no take to trace (renamed in v0.3.33) |
| `requires-lost-at-mrc` | Error | The last degradation level of a fallback sequence requires a `{ lost: }` capability (v0.3.18) |
| `level-within` | Error | A level's row (detection + the dwelling levels above + route + settle) exceeds its own `within` (v0.3.18) |
| `degradation-level-time` | Error | Now cumulative: detection + every degradation level with a `dwell` passed (route + dwell, a range's `max`) + the degradation level's route + settle, against the interval. Not on a dwelling level, which is judged against its own `within` only |
| `settle-derived` | Info | The derivation's trace, printed (any extension's settle) |
| `settle-entry-missing` | Warning | A derived settle reached by a hazard that writes no value for a key the derivation needs (a braking profile and no `entry_speed`) |
| `settle-param-unresolved` | Error | A parameter the derivation reads with no numeric launch value on the node |
| `settle-conflict` | Warning | A measured settle and the derivation differ by more than 1 % |
| `deprecated-implicit-extension` | Error | `vehicle.braking`'s keys without `use:`, or hazard integrity levels with no profile (a warning in play_launch 0.19) |

## Static Validation

The table below is the rule set registered in this crate's
`default_rules()` (`check/src/rules/mod.rs`), in registration order —
**24 rules**, one row each (the two loss-count rules left in v0.3.48,
with the `drop:` keys they read). The cross-scope rules that need the merged
`ManifestIndex` live in the consumer's merge layer and follow in a
second table.

| # | Rule                | What it catches                                                | Severity      |
|---|---------------------|----------------------------------------------------------------|---------------|
| 1 | `endpoint-unique`   | Duplicate endpoint names within a node                         | Error         |
| 2 | `wiring`            | Path endpoints not connected by any topic                      | Warning       |
| 3 | `qos-compat`        | Invalid QoS values                                             | Error         |
| 4 | `qos-match`         | Publisher and subscriber QoS incompatible per DDS offered ≥ requested, on `reliability`, `durability`, `liveliness` and `lease_duration` | Error |
| 5 | `rate-hierarchy`    | Lower bounds `pub.min_rate >= rate >= sub.min_rate`, and (phase 70) upper bounds `pub.max_rate >= rate <= sub.max_rate` | Error |
| 6 | `chain-latency`      | Conservative flat sum: scope bound < Σ node latencies + each topic hop's declared transport (its largest edge, by the one precedence; v0.3.4) (the consumer runs the topology-aware version) | Warning |
| 7 | `causal-dag`        | Cycles in the dataflow graph (`sampled:` breaks cycles)          | Error         |
| 9 | `service-wiring`    | Service client with no matching server across tree             | Warning       |
| 10 | `service-type`     | Service with no type; server/client not on node                | Error/Warning |
| 11 | `dangling-entity`  | Topic with 0 publishers or 0 subscribers (warning); service/action with 0 servers (error) — **unless** the missing side is declared `external:`, which for a service is the normal case, a client and its server often being two images | Error/Warning |
| 12 | `satisfiability`   | Arg combination produces dangling entities; unreachable nodes. Built without the `smt` feature it becomes a stub emitting one Info saying the analysis was not run | Error/Warning |
| 13 | `state-consistency` | Node has ≥2 sibling subs tagged `sampled: true` and *exactly one* other sub is neither tagged `sampled:` nor referenced as a path `input` — likely a missed `sampled:` tag | Warning |
| 14 | `explicit-trigger` (44.1/44.2) | Path has no explicit `trigger:` — authoring-hygiene nudge toward the four-way taxonomy, fires regardless of legacy `input:` derivation. A timer whose `rate` is a reference not evaluated here (`$(param rate) Hz` without a launch tree) is explicit: only its period is unknown | Info |
| 16 | `once-durability` (44.1/44.2) | A `once`-triggered path's output topic is not `durability: transient_local` — late joiners lose the startup-latch message | Warning |
| 17 | `sync-feasibility` (44.1/44.2) | `sync:` `max_interval`/`timeout` too narrow for the slowest declared input's inter-arrival period | Warning |
| 18 | `queue-drain-rate` (44.1/44.2) | Sum of `buffer: queue` producer `rate` exceeds the consuming `timer` path's rate — backlog accumulates every period (warning); the timer's rate is a reference not evaluated here, so the comparison was not made (info) | Warning/Info |
| 19 | `jitter-range` (70 W2) | `min_latency` above `max_latency`; both bounds declared and `max_latency - min_latency > max_jitter` (errors); `max_jitter` with no `min_latency`, so the bound is unverifiable (info — an absent floor is unknown, not zero) | Error/Info |
| 20 | `outage-tightness` (v0.3.48) | A hop subscriber on an event chain's route (in the same manifest) whose `max_outage` plus the latency from it to the chain's last subscriber (node paths' `max_latency` and hop transport) exceeds that subscriber's `max_outage`: a part looser than its whole. The consumer checks the route across scopes with `judge_outage_hop` | Warning |
| 22 | `link-exceeds-latency` (v0.3.48) | A subscriber names a link whose `max_transport` exceeds its `max_latency` | Error |
| 23 | `outage-aperiodic` (v0.3.48) | A `max_outage` (or, since v0.3.55, an `outages`) on a topic whose every publisher is `aperiodic`, `once`, or external with no rate: no one is expected to send | Error |
| 24 | `lossless-unbounded-link` (v0.3.48) | A `lossless` topic's subscriber names no link, or a link that states no `loss` | Error |
| 25 | `depends-on-unknown` (v0.3.48) | A `depends_on` naming no topic of the manifest | Error |
| 26 | `depends-on-cycle` (v0.3.48) | A `depends_on` chain that returns to its own topic | Error |
| 27 | `availability-unproven` (v0.3.48) | An `availability`: monitored at run time, not proven without a link loss model | Info |
| 28 | `reads-unknown` (v0.3.50) | A path's `reads:` names no `sampled: true` subscriber of its node, nor (since v0.3.67, K51) a server of it whose request triggers no path | Error |
| 29 | `reads-queue-shared` (v0.3.50) | A `buffer: queue` subscription read by two paths: the first read drains it | Error |
| 29a | `reads-selects-unknown` (v0.3.68, K56) | A `reads: [{ ep, selects }]` entry whose `selects` names no subscriber of the node, or the entry itself | Error |
| 30 | `sampled-triggering` (v0.3.50) | A `sampled: true` subscription that is also a path's trigger input: the triggered path is an ordinary triggering hop (v0.3.51), the cache's readers are sampled hops, and `sampled` does not break a loop through the triggered path | Warning |
| 31 | `sampled-unread` (v0.3.50) | A `sampled: true` subscription that no path `reads:`, on a node with paths but no timer path: a route through it reaches no path | Warning |
| 32 | `outages-unproven` (v0.3.55) | An `outages`: monitored at run time, not proven without a link outage-frequency model | Info |
| 33 | `outage-zero` (v0.3.65) | A `max_outage` of zero on a topic this contract's publishers promise to send, in a contract with no `modes:`: two samples are always some time apart, so no run can meet it | Error |
| 34 | `outage-below-take-period` (v0.3.67) | A `max_outage` on a sampled subscription below the shortest longest-gap its timer readers allow, 1 / Σ(1/P_i), where every take is a reader's: no run can meet it. One reader whose stated jitter could stretch a gap past it is a warning, `outage-within-take-jitter`. The data's age at use is `max_publish_age` | Error |
| 35 | `event-trigger-unknown`, `event-trigger-qos-unstated` (v0.3.68) | A `trigger: { event }` names an endpoint that is no subscriber of the node, or a subscriber with no matching QoS key on itself or its topic (`qos.deadline` for `deadline_missed`, `qos.lease_duration` for `liveliness_lost`): the event never fires, so the path never runs (K54) | Error |
| 35a | `e2e-verdict-unprotected` (v0.3.70) | A `trigger: { event: { e2e_verdict } }` lists a topic this contract does not declare with `e2e: { data_id }`: no verdict of it ever comes. `topics: all` is the consumer's, per unit (`consequence::resolve_e2e_verdict_topics`); resolving to no protected topic is `e2e-verdict-empty` | Error |
| 36 | `export-violated`, `external-not-exported`, `visibility-and-exports` (v0.3.68) | An endpoint outside a closed scope uses a topic, service or action the scope does not export on that side, or uses a private topic from outside its scope; an `external:` side a closed scope around it does not export; a topic with both `visibility` and its scope's `exports:` | Error |
| 37 | `closure-unknown` (v0.3.68) | A non-public name in a scope with an unresolved name: its closure is unknown, treated as open | Warning |
| 38 | `export-unused` (v0.3.68) | An include's export naming nothing declared in it, or used by nothing outside it in this contract | Info |
| 21 | `link-unsourced` (v0.3.4) | A link (`links:`) whose `max_transport` states no `source:`: a best-effort transport has no derivable worst case, so its number is evidence only with the measurement it came from | Warning |

The cross-scope rules run in the consumer's merge layer
(`ros-launch-resolve`, invoked by `play_launch check`), which has the
merged `ManifestIndex` needed to resolve names, bounds and routes
across manifest files. The ones that bear on this document:

| Rule | What it catches | Severity |
|------|-----------------|----------|
| `manifest-parse` | A contract file that could not be read at all. Counted and reported separately from the per-manifest tallies, because the file it names is absent from the index and would otherwise count as clean | Error |
| `consistency` | Same resolved topic/service has conflicting `type:`, `rate:`, topic-level `qos:`, `lossless:` or `depends_on:` across scopes; or an `external_topics:` `type:` contradicting the internal `topics:` one | Error |
| `latency-bound-overflow` | Descendant path bound exceeds a matched ancestor path bound (part > whole) | Error |
| `chain-latency` | An event chain's DERIVED route total (critical path, `max` over fork-join branches; under `route: earliest`, `min` over alternative routes) exceeds its declared `max_latency`; supersedes the per-manifest flat sum where a route was traced. The route lies within the chain's scope's subtree, as the scheduling derivation's does (K49, v0.3.66): a chain whose ends or route need a node outside it has no route, and is reported unrouted, never judged over the whole tree | Warning |
| `reaction-chain-shadowed` | A hazard's `reaction:` names an event chain that its own scope and an enclosing scope both declare: the nearer one is taken (K48, v0.3.66). Names both chains and both files | Info |
| `chain-latest-route` | A `route: earliest` chain's latest route, named with its total, where it is longer than the route the bound is judged on | Info |
| `chain-sampling-feasibility` | An event chain's sampling cost (clock boundaries alone) already meets or exceeds its bound — structurally infeasible, no scheduling assignment can fix it. Emitted before `chain-latency` | Warning |
| `jitter-feasibility` | An event chain's declared `max_jitter` is below the sampling jitter its route already carries — one whole period per clock boundary crossed | Warning |
| `sync-budget` | A `sync:` window wider than the path's own `max_latency` — the synchroniser may wait that long before the callback starts | Warning |
| `causal-dag-global` | Cycles in the merged graph, including edges derived from launch-file remaps | Error |
| `lifespan-age` | A topic's `lifespan` is shorter than a subscriber's `max_latency` — samples are discarded that could still be taken on time | Warning |
| `response-blocking`, `concurrency-decl`, `path-exclusion` | A service `max_response` promised beside a callback that would block it, and `concurrency:` declarations that contradict each other across the merged tree | Warning |
| `derivable-rate`, `rate-mismatch` | A declared `topics.<t>.rate` agrees with (info) or contradicts (warning) the rate derived from the timers that drive it | Info/Warning |
| `derivable-min-rate`, `min-rate-mismatch`, `derived-rate-hierarchy` | The same comparison for a publisher's `min_rate`, and a subscriber asking for more than the derived rate delivers (an error) | Info/Warning/Error |
| `derivable-criticality`, `criticality-mismatch`, `integrity-unknown` | A declared `criticality` agrees with (info) or contradicts (warning) the one derived from the hazards reaching the node; an `integrity:` outside the scale its profile declares | Info/Warning/Error |
| `fault-reaction-time`, `reaction-unreachable`, `reaction-within`, `reaction-unbudgeted`, `reaction-unguarded`, `hazard-unguarded` | FDTI + FRTI against a hazard's `ftti`, and the structural preconditions for computing them | Error/Warning/Info |
| `degradation-level-time`, `fallback-without-mrc`, `mode-requires-unguarded`, `override-target-missing` | Operational modes: each fallback degradation level against the ftti in its own right, a minimal risk condition that requires nothing losable, and override targets that name a real contract path | Error |
| `leaves-not-removed` | A hazard `leaves:` a mode none of whose `requires:` its fault removes, a redundant group's `m` counted (`n - k < m`) | Warning |
| `rate-hierarchy`, `qos-match`, `dangling-entity` | Cross-scope variants of the local rules, re-run after merge | Error/Warning |

A mode with `overrides:` re-runs the requirement checks on the modified
contract and reports only what that mode introduces, under a `mode:`
prefix — `mode:chain-latency`, `mode:fault-reaction-time`, and so on. See
[Per-mode requirement values](#per-mode-requirement-values-overrides).

`consistency` has only one implementation. A no-op body of the same id
used to sit in `default_rules()`, reserving the name and being counted in
the registry, so a reader of the registry — or of a `--rule consistency`
run — was told a rule ran that did nothing; it was removed in v0.1.38 and
the id now belongs entirely to the consumer's merge layer.
`chain-latency` genuinely does exist on both sides: in-crate a
conservative flat sum, in the consumer a topology-aware critical path
that **supersedes** it — where a route is computed, the local warning for
that event chain is retracted from the tally.

**Loss checking** (since v0.3.48) is split between static and runtime:
- **Static**: `link-exceeds-latency`, `outage-aperiodic`, `outage-zero`,
  `outage-below-take-period`,
  `lossless-unbounded-link` and the composition of outages along an
  event chain (`outage-tightness`). `availability` is reported as
  monitored, not proven.
- **Runtime monitoring**: each take is on time or lost by `max_latency`;
  the gap since the last on-time take (from the subscription's creation,
  plus the target's discovery allowance for the first) is judged against
  `max_outage` while the mode has a path publishing the topic; the
  down-time past it is summed per sliding window for `availability`; and
  any sample settled as lost on a `lossless` topic is a violation. The
  definitions are contract-semantics.md 4.3; the conformance suite's
  `k35-*` trace cases hold them.

**Satisfiability checking**: when args have `type: bool` or `choices:`,
the checker uses Z3 to verify no valid arg combination produces a
structurally broken manifest. A passing manifest is **variant-complete**.

**Consistency**: when checking a manifest tree, the checker merges all
declarations for the same resolved topic or service name. `type:` must
match across all scopes, as must `rate:`, the topic-level `qos:` block,
`lossless:` and `depends_on:` wherever two scopes both declare them. Endpoint lists (`pub:`/`sub:`, `server:`/`client:`) are merged.
Endpoint-level `qos:` overrides live on a node and are local to the
declaring scope — they do not need to agree across scopes.

**Dangling entities**: after condition filtering and cross-scope merge,
topics with 0 publishers across the entire manifest tree (warning —
may be published by an external system), services/actions with 0 servers
(error), and empty entities (silently removed) are flagged.

**Example diagnostics**, in the wording the rules actually emit:

```
error[endpoint-unique]: duplicate endpoint name 'cmd' across pub/sub/srv/cli
  --> control.contract.yaml:5:9                      nodes.controller

warning[wiring]: path input 'trajectory' is not wired by any topic
  (expected 'controller/trajectory' in a topic's sub list)
  --> control.contract.yaml:12:9         nodes.controller.paths.main

error[rate-hierarchy]: publisher 'controller/cmd' min_rate (10 Hz) < topic
  rate (30 Hz)
  --> control.contract.yaml:20:5         topics.command/control_cmd

error[link-exceeds-latency]: subscriber 'tracker/input' requires a sample
  within 10ms of its publish (`max_latency`), but the link 'lan' it names is
  designed for 20ms (`links.lan.max_transport`): ...
  --> perception.contract.yaml:15:5      nodes.tracker.sub.input.max_latency

error[qos-match]: incompatible QoS on topic '/sensor/pointcloud' field
  'reliability': pub 'lidar_driver/output' offers 'best_effort', sub
  'perception/input' requests 'reliable'

error[qos-match]: incompatible QoS on topic '/safety/scan' field
  'lease_duration': pub 'lidar/scan' asserts every 200.00ms, sub
  'brake/obstacles' declares it dead after 100.00ms

warning[dangling-entity]: topic '/sensor/imu' has no publishers (no data source)

error[satisfiability]: topic 'ndt_pose' has 0 publishers when pose_source=gnss
```

And from the consumer's merge layer, where the route is known:

```
warning[chain-sampling-feasibility]: event chain 'perception' (scope 3) is
  structurally infeasible: sampling cost alone (100.00ms, one period per
  clock boundary crossed: ekf → tracker) meets or exceeds the declared
  max_latency (85ms). No priority assignment can reduce this — raise the
  boundary's rate or the bound

warning[chain-latency]: event chain 'perception' (scope 3) max_latency_ms (85)
  is less than critical path: cropbox → ground_filter → detector = 125.00ms
  (25.00ms event-segment + 100.00ms sampling_cost)

error[latency-bound-overflow]: event chain 'detect' (scope 7) max_latency_ms (60)
  exceeds ancestor path 'perception' (scope 3) max_latency_ms (50) — child
  bound cannot exceed parent bound on the same (input, output) topics

error[consistency]: topic '/localization/kinematic_state' type mismatch:
  'nav_msgs/msg/Odometry' (existing) vs 'geometry_msgs/msg/PoseStamped' in
  scope 4 (tier4_control_launch/control.launch.xml)

info[fault-reaction-time]: hazard 'drive_blind': detection 100.00ms
  (/safety/scan -> brake/obstacles detects within 100.00ms) + reaction
  205.00ms (reaction route brake/emergency_stop = 5.00ms + settle 200.00ms)
  = 305.00ms fits the fault-tolerant time interval 500.00ms with 195.00ms
  of slack
```

`fault-reaction-time` is an **error** when the sum exceeds the interval
and an **info** when it fits; the fitting case is shown because it is the
one that states the whole derivation in a single line.

## References

- **AUTOSAR Timing Extensions** (R22-11): event chains, age/reaction constraints
- **CARET**: cause-effect chain latency measurement for ROS 2
- **ROS 2 message_filters**: ApproximateTimeSynchronizer algorithm
- Contract theory foundations: [contract-theory.md](contract-theory.md)

## Non-Goals

- Discovery beyond the provider sidecar / overlay channels (e.g. scanning
  `AMENT_PREFIX_PATH` for contracts outside those two layouts)
- Blocking enforcement via RCL interception (future)
- Semantic component extraction — manifests are user-authored
