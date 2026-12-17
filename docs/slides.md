---
marp: true
theme: default
paginate: true
---

# Launch Manifest
## Communication Contracts for ROS 2 Launch Files

---

# The Problem

ROS 2 launch files declare **what to run** — but not what communicates.

- Topics are created in source code — invisible until runtime
- No reference specification for the expected communication graph
- A code change can silently break timing or remove a topic

**Example:** Autoware planning_simulator — 110 nodes, 500+ topics.
Who checks that the perception pipeline meets its 100ms latency budget?

---

# What is a Launch Manifest?

A sidecar YAML file that describes what one launch file **contributes
to the communication graph**.

| Launch file says | Manifest adds |
|-----------------|--------------|
| Which nodes to run | Named endpoints (pub/sub/srv/cli) |
| How to remap names | First-class topic wiring with type + QoS |
| Which files to include | Child scopes with their own manifests |
| *(nothing)* | Timing contracts: latency, outage, loss |
| *(nothing)* | Hazards, reactions and operational modes |

One manifest per launch file. The tree of manifests mirrors the tree
of launch file includes.

---

# From Launch Files to Manifests

![w:900](img/manifest-mapping.png)

---

# Nodes and Endpoints

Nodes declare named **endpoints** — logical ports for communication.

```yaml
nodes:
  controller:
    pub:
      cmd:
        min_rate: 30Hz           # I produce at least 30 Hz
    sub:
      trajectory:
        min_rate: 10Hz           # I need at least 10 Hz
      map:
        sampled: true               # polled, not causal
        required: true            # must receive at least once
```

- `sampled: true` — read-latest (breaks feedback cycles in the graph)
- `required: true` — node can't operate without initial data

---

# Topics: First-Class Wiring

Topics wire endpoints together with type, QoS and rate; loss is stated
in time on the subscribers (`max_latency`, `max_outage`).

```yaml
topics:
  control_cmd:
    type: autoware_control_msgs/msg/Control
    pub: [controller/cmd]
    sub: [validator/input]
    rate: 30Hz
    lossless: false               # `true` needs a link `loss` bound
    qos:
      reliability: reliable
      durability: transient_local
```

In launch files, this information is split across `<remap>`, source
code, and convention. The manifest makes it **explicit and checkable**.

---

# Rate Hierarchy and Outage

The publisher produces, the subscriber demands:

```
pub.min_rate  >=  rate  >=  sub.min_rate
     30                30         29
```

**supply ≥ channel ≥ demand**

Loss is stated **in time**, not as a count (v0.3.48): a subscriber's
`max_outage` bounds its longest silence with no on-time sample. Along an
event chain a hop's outage reaches the end one route latency later:

$$	ext{hop.max\_outage} + 	ext{latency(hop} \to \text{end)} \le \text{end.max\_outage}$$

---

# Timing Contracts: Latency and Outage

**`max_latency: 30ms`** — processing time (trigger input → output publish)

```
sensor → [cropbox: 5ms] → [ground_filter: 15ms] → [detector: 30ms]
         ├── 5ms ──┤      ├──── 15ms ────┤         ├── 30ms ──┤
         └──────────── scope: 50ms ─────────────────────────────┘
```

- **Node**: `rcl_take` → `rcl_publish` (processing only)
- **Scope**: first take → last publish (includes internal transport)

**`max_latency: 20ms`, `max_outage: 200ms`** on a subscriber — one hop,
publish to take (a later sample is lost), and the longest silence with
no on-time take. The data age at the consumer is at most their sum:

$$\text{age} = \text{now} - \text{header.stamp} \le \text{max\_latency} + \text{max\_outage}$$

Causal paths preserve `header.stamp`. Periodic nodes reset the chain.

---

# Composition: No Scope Interface

Scopes compose through **ROS topic names**, not through export/import
blocks. Each manifest declares the topics it touches; the checker merges
declarations of the same resolved name across the tree.

```yaml
# tracking.contract.yaml — ns /perception/.../tracking
topics:
  objects:                              # relative → .../tracking/objects
    type: autoware_perception_msgs/msg/TrackedObjects
    pub: [multi_object_tracker/tracked]
```

```yaml
# prediction.contract.yaml — a different scope, the same topic
topics:
  /perception/object_recognition/tracking/objects:
    type: autoware_perception_msgs/msg/TrackedObjects
    sub: [map_based_prediction/tracked]
```

Each manifest stays checkable **standalone** — that is why both declare
the `type:`, and why `consistency` (a *cross-scope* rule, emitted by the
consumer's merge layer) requires them to agree.

**Opaque scope** (has budget) → parent trusts the declared value
**Transparent scope** (no budget) → parent looks through to children

---

# Facts, Requirements, Consequences

A contract states **what the code does** (facts) and **what it must
achieve** (requirements). Anything computable from those is a
**consequence** — derived, never written.

```yaml
nodes:
  detector:
    sub:
      scan:
        max_latency: 20ms       # REQUIREMENT: one hop, publish to take
        max_outage: 100ms       # REQUIREMENT: longest silence
    pub:
      boxes: {}
    paths:
      detect:
        trigger: { input: [scan] }   # FACT: what causes the output
        output: [boxes]
        max_latency: 30ms       # REQUIREMENT: this path's budget
```

Derived from those: the **route** between two topics (an event chain
names two ends and a budget — the route is the graph's answer), the
**total** along it, a topic's **rate** (propagated from the timers that
drive it), and a node's **criticality**.

A second copy of a consequence can disagree with the graph. Where one is
written anyway, `derivable-*` says they agree and `*-mismatch` says they
do not.

---

# Criticality Is a Consequence

`criticality: high | medium | low` is not a free label. It is allocated
**inward from the hazards**, the way every safety standard does it:

- a node that **feeds** a guard (its publishers, and their upstream
  causal closure, state edges included),
- one that **detects** one (a subscriber carrying `fault_reaction:`),
- or one that **reacts** (on the walk to the safe state)

takes that hazard's severity — **max** over the hazards that reach it.
`use:` of a profile names the scale (`iso26262`:
`QM, ASIL_A..ASIL_D`).

The mapper reads the derivation **before** any written label.
`derivable-criticality` (info) and `criticality-mismatch` (warning)
compare the two; a node no hazard reaches keeps its label — that is the
underivable case, and the reason the key still exists.

---

# Faults, Reactions, Modes

A rate that *must* hold and no statement of what happens when it does
not is a performance wish. ISO 26262's number is the **fault-tolerant
time interval**.

```yaml
hazards:
  drive_blind:
    integrity: ASIL_D
    monitors: [/scan]              # what is watched
    on: omission                 # omission | late | loss | reported
    ftti: 300ms                  # REQUIREMENT: fault -> hazardous event
    reaction: stop_now           # the event chain reaching the safe state
event_chains:                           # an event chain: two ends and a budget
  stop_now:
    trigger: { input: [/scan] }  # `input:` alone is the v1 spelling
    output: [/brake]
    max_latency: 80ms
    safe_state: { emits: brake/cmd, settle: 400ms }
```

**FDTI** (detect) and **FRTI** (react) are *derived*: the fastest
detector among the guard's subscribers that react, plus the walk over
reaction edges, plus the plant's settle time. `fault-reaction-time`
names every term of the sum.

`modes:` make the reaction a **fallback sequence** rather than one step — each degradation level
is checked against the ftti in its own right, and the last degradation level must
require nothing losable.

---

# Verification Rules

**24 single-manifest checks** + cross-scope checks in the consumer,
all at authoring time, before any code runs:

| Rule | What it catches | Severity |
|------|----------------|----------|
| `rate-hierarchy` | pub rate < topic rate < sub rate, and the upper bounds too | Error |
| `latency-bound-overflow`* | Child path budget > ancestor path budget (part > whole) | Error |
| `chain-latency` | Flat sum > scope budget (cross-scope: derived critical path) | Warning |
| `link-exceeds-latency` | The link is designed slower than the subscriber's `max_latency` | Error |
| `outage-tightness` | A hop's outage plus its latency to the chain's end exceeds the end's | Warning |
| `causal-dag` | Feedback cycle (sampled: true breaks it) | Error |
| `satisfiability` | Arg combo produces dangling entities (Z3) | Error/Warning |
| `dangling-entity` | Topic with 0 publishers after filtering | Warning/Error |

Plus: `endpoint-unique`, `wiring`, `qos-compat`, `qos-match`,
`service-wiring`, `service-type`, `state-consistency`,
`explicit-trigger`, `inherited-rate`, `once-durability`,
`sync-feasibility`, `queue-drain-rate`, `jitter-range`
(\* = cross-scope, in the consumer's merge layer — with `consistency`,
`chain-sampling-feasibility`, `jitter-feasibility`, `lifespan-age`,
`fault-reaction-time`, `reaction-*`, the mode and `fallback sequence-*` rules,
the `derivable-*` / `*-mismatch` comparisons, …)

---

# Partial Decomposition

You don't need contracts on every node. Start top-down:

```
scope S: max_latency: 100ms
  ├── sub-scope P: max_latency: 50ms     (opaque — black box)
  │     ├── node A: max_latency: 20ms
  │     └── node B: max_latency: 25ms
  ├── sub-scope Q: (no budget)            (transparent — look through)
  │     └── node C: max_latency: 30ms
  └── node E: (no budget)                 → 20ms residual
```

- P checks: 20 + 25 = 45 ≤ 50 ✓ (5ms transport headroom)
- S checks: P(50) + C(30) = 80 ≤ 100 ✓ (20ms residual for E)

Those flat sums are the **standalone** check — conservative on purpose,
since one manifest cannot see the topology. Across the merged tree the
consumer computes the **critical path** instead: `max` over parallel
branches, `sum` along one. A lidar branch of 50ms beside a camera branch
of 30ms feeding a 20ms fusion node costs `max(50, 30) + 20 = 70`, not
the sum 100 — so the precise check accepts trees the sum would reject.

Fill in per-node budgets as you measure them.

---

# Composition Summary

| Topology | Latency | Rate | Drop | Age |
|----------|---------|------|------|-----|
| **Series** | sum | preserved | multiply $\mathcal{R}$ | sum along chain |
| **Fan-in** | max over branches + fusion | **sum**, or **min** with `sync:` | user-declared | max + fusion |
| **Periodic** | +P+J (wait) | 1000/P | resets consecutive | resets stamp chain |

Fan-in rate is the one people get backwards: a callback registered on
two inputs fires once per message on *each*, so the rates **add**. Only
a synchronizer (`sync:`) emits one output per matched set, and that is
paced by its **slowest** input. Taking the min in both cases understates
a fan-in node's load by exactly the factor that decides whether it fits.

Loss, stated in time (v0.3.48):
- **`max_outage`** on a subscriber — the longest silence with no on-time
  take; an event chain's is its last subscriber's
- **`availability: { min, over }`** beside it — many short outages add up
- **`lossless: true`** on a topic, against a link's `loss: { max, in }`

---

# Conditional Configurations (Z3)

Args with `type: bool` or `choices:` enable exhaustive checking:

```yaml
args:
  launch_validator:
    type: bool                    # 2 valid values
  pose_source:
    choices: [ndt, eagleye, gnss] # 3 valid values
```

The checker uses **Z3 SMT solver** to verify: no valid arg combination
produces a structurally broken manifest (0 publishers, 0 servers).

Example: `pose_source: gnss` but no `gnss_node` declared →
*"topic 'pose' has 0 publishers when pose_source=gnss"*

---

# Status

**Grammar**: enumerable — `types/src/field_table.rs` is the single
source, `docs/format-reference.md` is generated from it, and an unknown
key is a **parse error**
**Checker**: 24 single-manifest rules (incl. Z3 satisfiability) +
cross-scope rules in the consumer (`consistency`, `latency-bound-overflow`,
critical-path `chain-latency`, `chain-sampling-feasibility`,
`fault-reaction-time`, the mode and `fallback sequence-*` rules, the
`derivable-*` comparisons, …)
**Runtime**: rate/latency/outage/availability enforcement via RCL interception
(`--enforce-rules`, default `warn`), plus the live fault observer —
`hazard-detected`, `hazard-reaction`, `hazard-recovered`,
`mode-availability`
**Scheduling**: 4 mappers (`manual`, `rate_monotonic`,
`deadline_monotonic`, `chain_aware`) deriving per-node RT priorities
from these contracts
**Derivation**: one shared `derive/` crate — both consumers build the
mapper's input from the resolved model through the same function
**Autoware contracts**: 76 contract files covering the full
planning_simulator tree

**Capture**: shipped in part — `scripts/capture_manifest.py` writes a
run's **structure** (`nodes:`, endpoints, `topics:` with types and
wiring) and `play_launch measure` its **costs**; requirements are
deliberately never captured, since a run observes facts and a contract
states requirements. Measured numbers are emitted as comments for a
human to promote (`contract-theory.md` Appendix C)

Open items: burstiness detection metrics

---

# Links

(paths relative to the `ros-launch-manifest` repo root)

- **Docs index**: `docs/README.md`
- **Manifest spec**: `docs/launch-manifest.md`
- **Contract theory**: `docs/contract-theory.md`
- **Checker implementation**: `docs/contract-verification.md`
- **Scheduling**: `docs/scheduling.md`
- **Design issues**: `docs/design-issues.md`
- **Autoware contracts**: the `autoware-contract` repository
  (76 contract files for the planning_simulator tree)
