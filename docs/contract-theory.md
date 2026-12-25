# Contract Theory for Launch Manifests

*This is the formal theory behind manifest timing contracts. For the
manifest format itself, see [launch-manifest.md](launch-manifest.md).*

## Motivation

Consider a perception pipeline with five nodes:

```
sensor → cropbox (5ms) → ground_filter (15ms) → detector (30ms) → tracker (20ms)
```

The pipeline has a 100ms latency budget. Today it takes 70ms — plenty of
headroom. Then a developer upgrades the detector model. It now takes 45ms.
The pipeline takes 85ms — still under budget. But add one more node to the
chain, or a bad scheduling day, and you silently break the 100ms contract.

**Without contracts**, you discover this at integration time (or in
production). **With contracts**, each node declares its own budget, and the
checker verifies that the sum fits the scope budget — at authoring time,
before any code runs.

The manifest's contract system makes these budgets explicit, composable,
and statically checkable. This document describes the formal foundations.

For the manifest format itself, see [launch-manifest.md](launch-manifest.md).

## Notation

Symbols used throughout this document:

| Symbol | Meaning |
|--------|---------|
| $C = (A, G)$ | Contract: assumption $A$ + guarantee $G$ |
| $M$ | Component (a node or scope that satisfies a contract) |
| $L_{\text{node}}(X)$ | Worst-case processing time of node $X$ (from `max_latency`) |
| $L_{\text{transport}}(X \to Y)$ | Worst-case transport time between nodes $X$ and $Y$ (the receiving subscriber's `max_transport`, else the topic's; 0 when neither is declared) |
| $L_{\max}$, $L_{\min}$ | Worst / best case end-to-end latency of a path or scope |
| $O_{\max}$ | Longest outage at a subscriber (ms): no on-time take for longer than this (`max_outage`, since v0.3.48); the data age is at most `max_latency` + $O_{\max}$ |
| $A_{\text{pub}}$ | Publish age at a subscriber (ms): how old a sample already is when it is published (`max_publish_age`, since v0.3.55); the data age at the take is at most $A_{\text{pub}}$ + `max_latency` + $O_{\max}$ |
| $f$ | Frequency (Hz) |
| $P$ | Timer period (ms) |
| $J$ | Timer jitter — max deviation from the ideal period (ms) |
| $S$ | Sampling cost of a route: one full period per timer boundary it crosses |
| $d$ | Drop rate: fraction of messages lost, $n/w$ from `drop.max`, range 0-1 |
| $\mathcal{R}$ | Delivery rate: $\mathcal{R} = 1 - d$ (fraction that survives) |
| $K$ | Max consecutive drops (from `drop.max_consecutive`) |
| $\ell_{\max}$ | Observed longest consecutive drop run (runtime) |
| $T_{\text{FTTI}}$ | Fault-tolerant time interval — fault to hazardous event, absent any reaction (declared, `hazards.<h>.ftti`) |
| $T_{\text{FDTI}}$ | Fault-detection time interval — derived from the monitors' detectors |
| $T_{\text{FRTI}}$ | Fault-reaction time interval — derived from the reaction route plus the plant's settle |
| `latency-bound-overflow` | Verification check: descendant budget exceeds ancestor budget (error) |
| `chain-latency` | Verification check: sum of children exceeds scope budget (warning) |

## What is a Contract?

A **contract** is a pair $C = (A, G)$:

- **Assumption** ($A$) — constraints on inputs that must hold for the
  guarantee to be valid. "I need sensor data at 10 Hz or faster."
- **Guarantee** ($G$) — constraints on outputs that the component
  promises, given the assumption holds. "I will produce a result within
  30ms."

A component **satisfies** its contract when: if the assumption holds
on the inputs, the guarantee holds on the outputs. "If you give me what
I asked for, I'll deliver what I promised." *(Formally: $M \cap A \subseteq G$
— the component's behaviors, intersected with the assumed inputs, are
all within the guaranteed outputs.)*

### Three Levels

The manifest defines contracts at three levels. To make this concrete,
consider a perception pipeline:

```
pointcloud → [cropbox: 5ms] → [ground_filter: 15ms] → [detector: 30ms]
```

**Topic contract** — for the channel between cropbox and ground_filter:
- *Assumption:* cropbox publishes at ≥ 10 Hz
- *Guarantee:* the channel delivers at 10 Hz with `drop: 1 / 100`

**Node contract** — for ground_filter:
- *Assumption:* receives filtered points at ≥ 10 Hz
- *Guarantee:* output within 15ms

**Scope contract** — for the whole perception pipeline:
- *Assumption:* parent scope wires the pointcloud input
- *Guarantee:* end-to-end latency ≤ 50ms

Summary:

| Level | What it describes | Assumption | Guarantee |
|-------|-------------------|------------|-----------|
| **Topic** | A communication channel | Publisher produces at `rate` | Channel delivers at `rate` with drops ≤ `drop.max` |
| **Node** | A single computation | Inputs arrive per `min_rate`, `state`, `required` | Output within `max_latency` |
| **Scope** | An entire launch file | Topic declarations consistent across tree | E2E `max_latency`, `drop:` |

These compose hierarchically: topic contracts constrain the channels,
node contracts describe per-node timing, scope contracts abstract the
internal graph into an end-to-end budget.

### Example: NDT Scan Matcher

Now that we've seen the three levels, let's look at one node's contract
in detail — both the YAML declaration and its formal interpretation:

```yaml
nodes:
  ndt_scan_matcher:
    sub:
      input_points:
        min_rate: 10Hz
      initial_pose:
        sampled: true
        required: true
      map:
        sampled: true
        required: true
    pub:
      ndt_pose:
        min_rate: 10Hz
    paths:
      main:
        trigger:
          input: [input_points]
        output: [ndt_pose]
        max_latency: 30ms
```

(From `tests/fixtures/manifest_ndt/manifest.yaml`. `trigger:` is the
canonical spelling of the causal fact; the bare `input:` list it replaced
still parses, and `explicit-trigger` emits an info wherever a path has no
explicit trigger.)

**Assumption** ($A$):
- `input_points` arrives at $f \geq 10$ Hz (the causal trigger)
- `map` and `initial_pose` have each been received at least once
  (`required`) and are polled rather than reacted to (`state`)

**Guarantee** ($G$):
- `ndt_pose` published at $f \geq 10$ Hz
- $L_{\max} \leq 30$ ms (trigger to output)

(Drops are declared on the topics that carry `ndt_pose`, not on the
node path — see [Drop Budgets](#drop-budgets).)

The **assumption/guarantee separation** is what makes contracts useful
for diagnosis. At runtime:

| Assumption | Guarantee | Diagnosis |
|------------|-----------|-----------|
| met | met | Nominal |
| met | violated | **Node bug** — computation exceeds its declared budget |
| violated | met | Upstream problem, but this node is robust |
| violated | violated | Upstream problem — not this node's fault |

## Composition

A single node's contract says what it promises in isolation. But a
pipeline's guarantee depends on how nodes are connected. The composition
rules below show how to compute the pipeline's end-to-end latency
from the individual node contracts.

### Understanding Worst-Case Latency

A message traverses a pipeline by passing through nodes and the
transport channels (topics) between them. At each stage, time is spent:

- **Node processing** — the time a node takes to receive an input,
  compute, and publish the output. This is the node's `max_latency`.
- **Transport** — the time for a published message to reach the next
  subscriber via DDS. On the same machine this is typically < 1ms;
  across machines it depends on the network.

The **worst-case latency** of a path is the total time assuming every
stage takes its maximum. This is a pessimistic bound — the real latency
is usually lower, but the bound is what the contract guarantees.

We write:
- $L_{\text{node}}(X)$ — worst-case processing time of node $X$
  (from the node's `max_latency`)
- $L_{\text{transport}}(X \to Y)$ — worst-case transport time between
  node $X$ and node $Y$ (the receiving subscriber's `max_transport`, else
  the topic's; 0 when neither is declared)

### Series (Pipeline)

Nodes connected in sequence. Each message passes through every node,
spending time in processing and transport at each hop:

```
in → [A: 5ms] —transport→ [B: 15ms] —transport→ [C: 30ms] → out
```

The worst case is when every node and every transport takes its maximum
time. Latencies simply add up:

$$L_{\max} = L_{\text{node}}(A) + L_{\text{transport}}(A \to B) + L_{\text{node}}(B) + L_{\text{transport}}(B \to C) + L_{\text{node}}(C)$$

In this example with same-machine transport (~0):

$$5 + 0 + 15 + 0 + 30 = 50 \text{ ms}$$

**Why it's the sum:** the message cannot be in two nodes at once. It
arrives at A, waits for A to finish, travels to B, waits for B to
finish, and so on. Each delay is sequential.

**Transport is declared per topic, and per subscriber where the topic's
value does not hold.** Each topic can declare `max_transport` — the
worst-case time for a published message to reach the subscriber via DDS —
and a subscriber can declare its own, which wins on the edges that end
there (see [Latency and Data Freshness](launch-manifest.md#latency-and-data-freshness);
the same topic is a pointer handoff to one subscriber and the network to
another). Hops with neither contribute 0 to the budget sum; their
transport is absorbed into the scope's residual headroom. On the same
machine, transport is typically < 1ms and can be omitted. For
cross-machine hops (sensor ECUs, network bridges), declare
`max_transport` to make the budget explicit.

**Age accumulates** along the chain — each node and transport hop adds
to the total time since the original sensor reading. A subscriber bounds
how old a sample may be when it is published (`max_publish_age`), its own
hop (`max_latency`) and its longest silence (`max_outage`); its data age is
at most their sum. See [Data Age](#data-age).

### Parallel (Fork-Join)

Two branches merging at a fusion node. The fusion node waits for inputs
from both branches before producing output:

```
      ┌→ A (50ms) →┐
in →  │             ├→ C (20ms) → out
      └→ B (30ms) →┘
```

The worst case: the **slower branch** determines how long the fusion
node waits. Then add the fusion node's own processing time:

$$L_{\max} = \max(L_{\max}(\text{branch } A),\; L_{\max}(\text{branch } B)) + L_{\text{node}}(C)$$

where $L_{\max}(\text{branch } A)$ is the end-to-end latency of branch A
— which may itself be a series pipeline of multiple nodes.

Example: $\max(50, 30) + 20 = 70$ ms — `tests/fixtures/manifest_parallel_pipeline/`,
where the flat sum a topology-unaware check takes would be 100. The
route derivation is fork-join correct by construction: `critical_path`
(`derive/src/graph.rs`) is a forward DP over the path-level graph that
sums along a branch and takes the **max** at a join, and a test pins this
example at 70.

Note: the best-case latency $L_{\min}$ also uses $\max$ — the fusion
barrier waits for the slowest branch even when both are fast.

**Rate depends on `sync:`, and the two cases differ by more than a
detail.** With `sync:` the fusion node emits one output per matched set, so
it is paced by its slowest input: $f = \min(f_A, f_B)$. Without `sync:` the
callback fires once per message on *each* topic it is registered for, so the
output rate is the **sum**: $f = f_A + f_B$. Taking the min in both cases is
the natural-looking mistake, and it understates a fan-in node's load by
exactly the factor that decides whether it fits. This is the rule
`derive_topic_rates` applies (`resolve/src/ros/manifest_graph.rs`) — see
[Derived Quantities](#derived-quantities).

**Age depends on whether the inputs are synchronised (`sync:`):**

- With `sync:` — the output stamp is the **oldest** input stamp of the
  matched set. Age = max of branch ages + fusion processing:

$$A_{\max} = \max(A_{\max}(\text{branch } A),\; A_{\max}(\text{branch } B)) + L_{\text{node}}(C)$$

- Without `sync:` — the output stamp is the **triggering input's** stamp;
  `sampled: true` inputs are polled. Age follows only the triggering branch:

$$A_{\max} = A_{\max}(\text{primary branch}) + L_{\text{node}}(C)$$

The unsynchronised form is how most Autoware fusion nodes work: one causal
input triggers the callback, the rest are polled state. The output inherits
the triggering input's provenance.

Drop at the barrier is **not composed statically** — the user declares
the fusion node's observed drops directly, combining all causes
(upstream propagation, correlation mismatch, computation) into one value.

### Periodic (Timer-Driven)

A timer-driven node runs at fixed intervals (period $P$), reading the
latest state from a buffer. It does not react to individual messages —
it wakes up on the timer and processes whatever is available.

```
upstream → [state buffer] → [periodic node, P=100ms, J=5ms] → out
```

**Worst-case latency through a periodic node.** The worst case happens
when new data arrives just *after* the timer fires. The data sits in the
buffer for nearly one full period before the next timer tick processes it:

$$L_{\max}(\text{periodic}) = P + J + L_{\text{node}}(\text{periodic})$$

Where:
- $P$ — one full timer period of waiting (worst case)
- $J$ — timer jitter (the timer itself may be late)
- $L_{\text{node}}(\text{periodic})$ — the periodic node's processing time

Upstream processing time is **not** included — it is already accounted
for by the upstream node's own `max_latency` in series composition.
The periodic node's contribution to the chain is the buffer wait plus
its own processing.

**Best case:** the timer fires right as data arrives (zero wait):

$$L_{\min}(\text{periodic}) = L_{\text{node}}(\text{periodic})$$

**Rate is independent of upstream:** $f = 1000 / P$ (where $P$ is in ms). The periodic node
produces output at its own timer rate regardless of how fast or slow
the upstream is.

**Periodic nodes reset the consecutive drop chain.** Upstream
consecutive drops don't propagate because the timer fires regardless
of whether new data arrived. Each segment (before and after the
periodic node) is checked independently.

### Loss: Outage Composition

Since v0.3.48 (nano-ros #6880) loss is stated **in time**, on subscribers,
so it does not depend on the publisher's rate: a sample later than the
subscriber's `max_latency` counts as lost, and `max_outage` bounds the
longest interval with no on-time take. A topic's and an event chain's
`drop:` count are refused. The definitions are
[design/contract-semantics.md](design/contract-semantics.md) section 4.3.

An event chain's end-to-end loss is the `max_outage` of its last
subscriber $E$. A hop subscriber $H$ on the route that may stay silent
$O(H)$ makes the end silent up to $O(H)$ plus the latency from $H$'s take
to $E$'s, so each such hop must satisfy

$$O(H) + L(H \to E) \leq O(E)$$

with $L(H \to E)$ the node paths' `max_latency` and the hops' transport
along the route (the terms `chain-latency` sums). A hop that does not is a
part looser than its whole: `outage-tightness`, a warning. This crate
checks the topics of the chain's own manifest; a consumer that merges the
launch tree checks the route on the global graph with `judge_outage_hop`.

A topic that must lose nothing states `lossless: true`, checkable only
against the (m, k) loss bound of the link each subscriber crosses
(`links.<l>.loss: { max, in }`); without one it is
`lossless-unbounded-link`. `availability: { min, over }` bounds the share of
each window the subscriber spends past `max_outage`; it is monitored at run
time and reported as not proven at build time.

### Composition Summary

| Topology | Latency | Rate | Age | Outage |
|----------|---------|------|-----|------|
| **Series** | sum of nodes + transport | preserved | sum along chain | hop outage + latency to the end |
| **Parallel, with `sync:`** | max(branches) + fusion | $\min$ of branches | max(branches) + fusion | any branch's outage + latency to the end |
| **Parallel, without `sync:`** | max(branches) + fusion | **sum** of branches | triggering branch + fusion | runtime monitoring |
| **Periodic** | $P$ + $J$ + node | $1000/P$ (independent) | resets stamp chain | hop outage + one period + latency |

## Verification Rules

The checker verifies that declared budgets are consistent across the
scope tree. Two separate checks apply to latency, drop, and age — each
with property-specific composition math but the same structural rules.

*As implemented:* Check 1 corresponds to the cross-scope
`latency-bound-overflow` rule and Check 2 to the `chain-latency` rule, each a
narrower slice of the theory below. `latency-bound-overflow` compares
**event-chain budgets only**: a child scope's path against an ancestor
scope's path with matching input/output endpoints — node
`max_latency` is not compared against scope budgets by any current
rule. For Check 2, the single-manifest checker
(`check/src/rules/scope_budget.rs`) runs a conservative flat sum: every
node contributes the **maximum** over its declared paths, plus declared
topic `max_transport` (inline includes included, external includes
skipped). The consumer's cross-scope layer
(`resolve/src/ros/manifest_loader.rs`) computes a topology-aware critical
path over the merged tree and then **deletes** the per-manifest warning
for every event chain a route was found for, so one path never carries two
different totals; a path with no traceable route keeps the flat sum,
which is then the only estimate there is. The residual INFO reporting
described below is design, not yet emitted. See
[contract-verification.md](contract-verification.md) for the full rule
inventory and where each rule runs.

For precise measurement point definitions, see
[Latency and Data Freshness](launch-manifest.md#latency-and-data-freshness) in the manifest spec.

### Opaque vs Transparent Scopes

A scope's behavior in the budget check depends on whether it declares
its own budget:

- **Opaque** (has budget declared): the parent uses the declared value.
  The scope is a black box — its internal decomposition is its own
  responsibility.
- **Transparent** (no budget declared): the parent looks through it
  and sees the children directly. It's just organizational grouping
  (namespacing), not a timing boundary.

### Check 1: Budget Overflow (Error)

No descendant's budget may exceed any ancestor's budget. A node with
20ms inside a scope with 10ms is always wrong — the part cannot be
bigger than the whole, regardless of transport or topology.

The checker walks the scope tree from root to leaves, tracking the
tightest ancestor budget seen so far. At each node or scope with a
declared budget, it verifies the budget fits within the ancestor's.
Transparent scopes (no budget) don't tighten the constraint — the
walk passes through them.

```
Implementation sketch:

check_overflow(node, ancestor_budget):
  if node.budget > ancestor_budget → ERROR
  effective = min(node.budget, ancestor_budget)
  for each child:
    check_overflow(child, effective)
```

This check is **topology-unaware** — it doesn't distinguish series from
parallel. For parallel branches, each branch is individually less than
the scope budget (since max(branches) < scope is a weaker constraint
than sum). The overflow check catches the trivially wrong case; the
sum check (below) catches composition errors.

### Check 2: Budget Sum (Warning)

For each scope with a declared budget, the sum of its direct children's
budgets must fit within the scope budget. Children without budgets
contribute to the **residual** — the unallocated portion of the scope
budget that covers transport, scheduling variance, and undeclared nodes.

For transparent scopes (no budget), the parent looks through and
collects grandchildren directly.

```
Implementation sketch:

check_sum(scope):
  if scope has no budget → skip
  declared_nodes = collect children with budgets (look through transparent scopes)
  undeclared_nodes = children without budgets
  declared_transport = sum of max_transport on topics within scope (0 when omitted)
  undeclared_transport_count = topics without max_transport
  total = sum(declared_nodes) + declared_transport
  if total > scope.budget → WARNING
  residual = scope.budget - total
  if undeclared_nodes or undeclared_transport_count:
    → INFO: "Xms residual across N undeclared nodes and M topics without transport budget"
```

The sum check is a **warning** (not an error) because the sum is a lower
bound — topics without `max_transport` contribute 0. The gap between
the sum and the scope budget is the allowance for undeclared transport,
scheduling variance, and undeclared nodes.

Like the overflow check, the sum check is **topology-unaware**. For
parallel branches, the sum is conservative (sum > max), so the check
may warn even when the actual composition fits. This is the right
direction — a false warning is better than a missed violation.

### Latency Example

```
scope S: max_latency: 100ms
  ├── sub-scope P: max_latency: 50ms    (opaque)
  │     ├── node A: max_latency: 20ms
  │     ├── topic T1: max_transport: 2ms  (A → B)
  │     └── node B: max_latency: 25ms
  ├── sub-scope Q: (no budget)            (transparent)
  │     └── node C: max_latency: 30ms
  ├── topic T2: (no transport budget)     (P → C)
  ├── topic T3: (no transport budget)     (C → E)
  └── node E: (no budget)
```

**Overflow check** — walk the tree with tightest ancestor:
- A(20) ≤ min(S:100, P:50) = 50. OK.
- B(25) ≤ 50. OK.
- C(30) ≤ min(S:100) = 100. OK. (Q has no budget, doesn't tighten.)

**Sum check on P** (opaque, checks its own children):
- A(20) + T1(2) + B(25) = 47 ≤ 50. Passes. 3ms residual.

**Sum check on S** (looks through transparent Q):
- P(50, opaque) + C(30, from Q look-through) = 80. E is undeclared.
  T2 and T3 have no transport budget (contribute 0).
- 80 ≤ 100. Passes. Residual: 20ms across 1 undeclared node (E) and
  2 topics without transport budget.

If E later gets a budget of 25ms: 50 + 30 + 25 = 105 > 100. Warning.

### Outage Example

```
event chain S: /raw -> A -> T1 -> B -> T2 -> C
  A.raw:      max_outage: 150ms
  B (T1):     max_outage: 190ms, link with max_transport 5ms
  C (T2):     max_outage: 200ms   (the chain's end)
  A: max_latency 10ms, B: max_latency 20ms
```

**Tightness check** (`outage-tightness`): A's 150 + (10 + 5 + 20) = 185
≤ 200: fits. B's 190 + 20 = 210 > 200: a part looser than its whole,
reported for B.

The check is necessary, not sufficient. Each hop's `max_outage` bounds how
long one silence lasts, not how often silences begin, so A and B can take
turns being silent, each within its own bound, and C stays silent for as
long as they alternate. `outages: { max, in }` (since v0.3.55) states how
many outage episodes may start in any window; with it on each hop, a
chain's silence and availability have a sufficient condition, whose proof is
rlm #36 (proof-plan.md, decision 2).

**Runtime monitoring** judges each subscriber's own `max_outage` on its
takes, from the subscription's creation. See contract-semantics.md 4.3.

### Partial Decomposition

A scope contract is valid without full node-level decomposition. Three
scenarios:

| Scope budget | Node budgets | Checker behavior |
|-------------|-------------|-----------------|
| Declared | All declared | Verify composition ≤ scope, check overflow |
| Declared | Some missing | Verify declared fit, report residual (latency) |
| Declared | None declared | Accept — runtime monitoring checks E2E |

This supports a **top-down workflow**: start with the E2E requirement,
fill in node budgets as you measure them. The residual (or gap report)
tells you what's unaccounted for.

## Data Age

The **age** of a message at a subscriber is the time since the original
sensor data was created:

$$\text{age} = t_{\text{take}} - \text{header.stamp}(\text{source})$$

This works because causal paths preserve `header.stamp` through the
chain — each node copies the input stamp to the output (see
[Timestamps and Data Flow](launch-manifest.md#timestamps-and-data-flow)).

A subscriber does not bound this age directly (`max_age` is refused since
v0.3.48). It states three requirements, each on one disjoint span of the
sample's life (since v0.3.55, rlm #23):

```
capture ─────────── publish ─────── take ──────── next on-time take
   max_publish_age      max_latency       max_outage
```

```yaml
links:
  lan: { max_transport: 8ms }
nodes:
  planner:
    sub:
      objects:
        link: lan
        max_publish_age: 50ms   # the sample is at most 50ms old when published
        max_latency: 20ms       # one hop: a later sample counts as lost
        max_outage: 180ms       # no on-time sample for at most 180ms
```

The age at the consumer is then at most
`max_publish_age + max_latency + max_outage` (here 250ms). No key is the sum
of others, so each stays a primitive requirement and the age itself stays
derived; `max_outage` needs no clock synchronisation.

**A requirement that names no source.** `max_publish_age` belongs to the
consumer, and the consumer often cannot name where its input comes from: an
EKF needs fresh IMU samples, but which topic carries them, and which driver
publishes it, differ from vehicle to vehicle. So the EKF's contract states
only its need:

```yaml
nodes:
  ekf:
    sub:
      imu: { max_publish_age: 20ms, max_latency: 5ms, max_outage: 15ms }
```

and the bound is judged once a launch tree binds `ekf/imu` to a topic,
usually by a remap to a driver another launch file starts. One walk
(`types::publish_age`) does it, on a single manifest in `check` and on the
resolved launch tree (`SystemModel`) in `derive::publish_ages`, which is
where the EKF case is judged. It goes upstream from that topic to where the
sample's stamp starts, following the stamp convention of
[Timestamps and Data Flow](launch-manifest.md#timestamps-and-data-flow):

| Upstream path | Its output's publish age |
|---|---|
| input-triggered: copies its causal input's stamp | the worst over its causal inputs of the upstream publish age + that hop's `max_latency` (the link's `max_transport` where the subscriber states none) + the path's `max_latency`; a `sync:` fan-in takes the worst input |
| timer or once: stamps its own output | the publisher's `source_latency`, else the path's `max_latency` |
| aperiodic: stamps its own output | the publisher's `source_latency`, else unbounded |
| a producer outside the launch tree | the topic's `external: { side: pub, source_latency }`, else unbounded |

A topic's publish age is the worst over its publishers. With a driver that
states its capture-to-publish time:

```yaml
nodes:
  imu_driver:
    pub: { data: { source_latency: 2ms } }
    paths: { read: { trigger: aperiodic, output: [data] } }
```

the EKF's IMU samples are at most 2ms old when published directly, or
2ms + the relay's hop + the relay's path when a relay forwards them. A
missing term makes the bound unbounded, and `publish-age-unbounded` names
each one by its contract path; a composed bound past the requirement is
`publish-age-exceeds` (exactly equal meets it). `source_latency` on a
publisher whose paths all copy an input's stamp is
`source-latency-forwarder`: no age starts there.

**Runtime checking:** each span is monitored on one clock, so no check
compares stamps across hosts. A take is on time when it lands within
`max_latency` of its publish (judged where the link's clocks are
synchronised; elsewhere every take counts as on time), and the gap since
the last on-time take is held to `max_outage`. The publish age is the sum of
spans each monitored where it happens: `source_latency` at the origin, which
stamps and publishes on its own clock, and each upstream hop by its own
monitors. A direct check of `now - header.stamp` at the consumer is an
extra, valid only where the clocks are known to agree.

**Static checking:** `link-exceeds-latency` compares `max_latency` with the
link's designed transport; `outage-tightness` composes outages along an
event chain; `publish-age-unbounded` and `publish-age-exceeds` compose the
publish age upstream; `lifespan-age` (cross-scope) compares the topic's
`qos.lifespan` with `max_latency`; and `max_outage` is one of the
mechanisms [FDTI](#fdti--detection) counts when a subscriber declares a
`fault_reaction`.

**For multi-input nodes:** the age at a subscriber depends on whether
the inputs are synchronised. With `sync:`, age reflects the oldest input
of the matched set. Without it, age follows the triggering input only. See
[Parallel composition](#parallel-fork-join) for the formulas.

## Cross-Scope Chains and Sampling Cost

Event chains compose budgets *within* one scope subtree, and the same
spelling names an end-to-end requirement that crosses scope boundaries:
two ends (`trigger: { input: [...] }` and `output:`) plus one E2E
`max_latency`. The cause-effect sequence between them is DERIVED from
the `trigger:`/`output:` facts the nodes already declare.

An earlier vocabulary wrote that sequence by hand — `chains:`, an
alternating list of `{scope, path}` segments joined by `via:` topics,
with a `reaction`/`age` semantics tag. It was removed in phase 68 W4: a
written route is a second copy of the graph, and the `chain-link` rule
existed only to catch the two disagreeing.

A derived route's hops divide into two kinds, following the periodic
composition rule above:

- **Causal hops** — runs of input-triggered paths. A message flows
  through them; their latency contributions add as in series
  composition (and a fork-join contributes `max` over its branches, not
  a sum).
- **Boundaries** — timer-triggered paths. A message arriving at an
  arbitrary point in the period waits up to a whole period for the
  callback that forwards it, so traversing boundary $i$ costs
  $P_i + C_i$: one full period plus the boundary's own processing
  (`traversal_latency_ms`, `derive/src/view.rs`).

**The route's two ends are paths, not nodes** (v0.3.45, the port of
play_launch #0116). A route starts at a path that publishes an input topic,
one that an input triggers, or, for an input the node samples
(`sampled: true`: it caches the message), a path that reads it: one whose
`reads:` names it, else one of the node's timer paths (v0.3.50, design
issue 65); it ends at a path that publishes an output topic. **A path that
publishes an input topic is the chain's stimulus** (v0.3.50,
ros-launch-manifest#18): the chain starts at its publication, so neither
its period nor its execution is charged, and nothing upstream of it is the
chain's. It stays on the route, marked `role: stimulus` on its chain
element: the ranking keeps it at the chain's head, it interferes with
everything else as any path does, and its absent WCET is not missing
evidence (`ChainFeasibleWithoutWcet` does not name it).
A node that is both a source and a sink also has paths that do neither: a
command gate's 10 Hz status timer, as both ends, made itself a one-vertex
"route" of one period plus its budget. Where no declared path accounts for
an end (a path without a trigger fact, or none declared for the endpoint),
every path of the node may be it, the node-level reading, which only
lengthens the route. A sampled read costs the wait for the reader's next
release (`consequence::read_wait_ms`): for a timer reader the boundary's
period plus jitter below, for an input-triggered reader the trigger's
worst gap, its `max_outage` where stated, else its derived period plus the
producer's jitter, else unknown, never zero.

**Of that, only the period is beyond scheduling's reach**, and the
route's **sampling cost** is therefore the period term alone:

$$S = \sum_{i \in \text{boundaries}} P_i \qquad P_i = 1000 / \texttt{rate\_hz}_i$$

summed over the boundaries of the *winning* route, not of the subgraph
(`sampling_cost_ms` in `derive/src/view.rs`, accumulated along the
back-walk from the sink in `derive/src/graph.rs`, and ported in
`resolve/src/ros/manifest_graph.rs`; a test pins it as one period per
boundary). Two cross-scope rules read $S$, and both state something no
priority assignment can fix:

- **`chain-sampling-feasibility`** — $S \geq L_{\text{budget}}$. The
  route spends its whole budget waiting for clocks before any callback
  runs. This is a different and worse claim than a total over budget, so
  it is emitted **before** `chain-latency`: the budget warning necessarily
  fires too, and on its own it invites an author to optimise callbacks
  that are not the problem.
- **`jitter-feasibility`** — $S > \texttt{max\_jitter}$. A clock crossing
  contributes its whole period to end-to-end *variation* as well, whatever
  the callback costs: a message arriving just after a tick waits a full
  period, one arriving just before waits none. This is the half of the
  jitter requirement that needs no best-case fact, unlike `jitter-range`
  (below), which needs a declared `min_latency`.

`chain-latency` compares the route's full total — causal hops, declared
transport, and $\sum (P_i + C_i)$ at the boundaries — against the declared
`max_latency`, and names the
sampling term separately in its message, because that is the part of the
overrun the author cannot schedule away.

The scheduling mapper applies the same distinction one level up, on the
chain it derives from the event chain: `chain_feasibility`
(`sched/src/chain_aware_mapper.rs`) sums $P_i + C_i$ over the chain's
boundaries and calls the chain infeasible when

$$L_{\text{controllable}} = L_{\text{budget}} - \sum_{i \in \text{boundaries}} (P_i + C_i) \leq 0$$

excluding it from priority shaping with a `ChainInfeasible` warning; its
members keep their local-fact priorities. An absent $C_i$ is counted as
zero — there is nothing better to count — but the absence is *recorded*
and reported as `ChainFeasibleWithoutWcet`, because a verdict that cannot
tell absent from zero claims headroom nobody measured. The same facts
drive priority derivation — see [scheduling.md](scheduling.md).

![Sampling cost, slack, and the order the remaining budget is spent in](img/chain-feasibility.png)

The figure is one route against two declared budgets. At 200 ms the two
boundaries spend 133.3 ms before any callback runs and the ranking has
66.7 ms to shape; at 120 ms they have spent the budget already, which is
the claim `chain-sampling-feasibility` and `ChainInfeasible` each make at
their own layer.

### Which route: `route:`

An input can reach an output along several routes. Where the routes are
**alternatives** (two paths that each read the input and each lead to the
output, joined at a path without `sync:`, or ending at two publishers of
the output), the output reflects the input as soon as the first route
delivers, and every route has delivered by the last. The two are different
requirements, and an event chain states which one its bound is (since
v0.3.54):

- **`route: latest`** (the default, and the reading before the key
  existed) bounds the time until every route has delivered: the longest
  route, `max` at every join and over the ends. This is the arithmetic of
  the sections above.
- **`route: earliest`** bounds the time until the first output that
  reflects the input: the route that delivers first, `min` wherever
  routes are alternatives and over the ends. A path with `sync:` emits
  once per matched set, so it still waits for its slowest input under
  either reading.

$$L_{\text{earliest}} = \min_{r \in \text{routes}} L(r) \qquad L_{\text{latest}} = \max_{r \in \text{routes}} L(r)$$

(with a `sync:` join contributing the `max` of its branches inside every
route through it). The route set is the same under both readings: the
routes from the chain's starts to its ends described above, with the
fewest sampled reads where reads are needed (#47). Only the choice among
them differs, so an earliest chain is never judged on a route the latest
reading would not consider.

Every chain verdict reads the selected route: `chain-latency` its total,
`chain-sampling-feasibility` and `jitter-feasibility` its sampling cost,
and the scheduling derivation (`derive::resolve_chains`) ranks its paths,
so on an earliest chain only the first route's members are shaped for its
deadline. The other routes still exist: a consumer that judges an earliest
chain reports its latest route beside it, the route and its total, as
`chain-latest-route` (info), so a slower full propagation stays visible.

Example (Autoware 2.1.0, autoware-contract #119): a velocity limit on
`/planning/scenario_planning/max_velocity` is read by the behavior path
planner on its 10 Hz tick, whose route runs through every planning stage
to `/planning/trajectory` (290 ms), and by the velocity smoother when the
next trajectory arrives (100 ms wait + 15 ms + 10 ms validator = 125 ms).
The first trajectory that obeys the limit is the smoother's; the
requirement is `route: earliest` and is judged at 125 ms, and the 290 ms
replanned route is reported for information.

## Derived Quantities

A contract states **facts** (what the code does) and **requirements** (what
it must achieve). Anything computable from those two is a **consequence**,
and a consequence written by hand is a second copy of something the tool
already knows — two copies that can disagree.
[format-reference.md](format-reference.md) carries the classification per
field in its `kind` column; this section is the arithmetic behind the
consequences.

### Rate Propagation

A topic's publication rate is derived by propagating from the timer paths
that ultimately drive it (`derive_topic_rates`,
`resolve/src/ros/manifest_graph.rs`):

- **Timer path** → its own `trigger.timer.rate`. This is the only
  source; nothing else creates messages.
- **Input-triggered, no `sync:`** → the **sum** of its inputs' rates. A
  subscription callback fires once per message on *each* topic it is
  registered for, so a path triggered by two 10 Hz topics runs 20 times a
  second.
- **Input-triggered, with `sync:`** → the **min**. A synchronizer emits one
  output per matched set, so it is paced by its slowest input.
- **Several paths producing one endpoint, or several nodes publishing one
  topic** → the sum, for the same reason: they publish independently.

$$f_{\text{out}} = \begin{cases}
\texttt{rate\_hz} & \text{timer} \\
\min_i f_i & \text{input, with \texttt{sync:}} \\
\sum_i f_i & \text{input, without \texttt{sync:}}
\end{cases}$$

Taking the min in both input cases is the natural-looking mistake, and it
understates a fan-in node's load by exactly the factor that decides whether
it fits.

A `once` or `aperiodic` trigger, an unclassified path, an externally
driven publisher and a feedback cycle each yield **`Unknown` with a
reason**, never 0 — and any unknown contributor makes the whole sum unknown,
because a partial sum would be a lower bound presented as a rate. A topic
whose rate is `Unknown` gets no verdict and its declared value stands: a
contract is then the only place that number can come from.

Where the rate *is* derivable, the declaration is graded against it:

| Verdict | Severity | Condition |
|---------|----------|-----------|
| `derivable-rate` | Info | declared `topics.<t>.rate` equals the derived rate — a deletable copy |
| `rate-mismatch` | Warning | they disagree (relative tolerance $10^{-6}$, since a derived rate is a quotient and an authored one a round number) |
| `derivable-min-rate` | Info | a publisher's `min_rate` equals the derived rate, attributed only where the topic has exactly **one** publisher (with several the derived rate is their sum, and dividing it back out would present a bound as a rate) |
| `min-rate-mismatch` | Warning | a publisher's `min_rate` **exceeds** the derived rate — it guarantees more than the timers driving it can produce. A promise *below* the derived rate is a loose but true bound and gets nothing |
| `derived-rate-hierarchy` | Error | a subscriber's `min_rate` (not a `state` one's) exceeds the derived rate, as certain a contradiction as `rate-hierarchy`'s `max_rate` below it. The subscriber side is a requirement, not a copy, so it is never "derivable" — but deleting the declared topic rate would otherwise leave it unchecked |

### Rate Hierarchy

The declared form is checked in **both** directions
(`check/src/rules/rate_hierarchy.rs`, all errors):

$$\texttt{pub.min\_rate\_hz} \;\geq\; \texttt{topic.rate\_hz} \;\geq\; \max_{\text{sub}} \texttt{sub.min\_rate\_hz}$$

$$\texttt{pub.max\_rate\_hz} \;\geq\; \texttt{topic.rate\_hz} \qquad \texttt{topic.rate\_hz} \;\leq\; \min_{\text{sub}} \texttt{sub.max\_rate\_hz}$$

The upper bounds matter for queue overrun, which is the failure the lower
bounds cannot see: a topic faster than a subscriber declares it can drain
backs up regardless of scheduling.

### Jitter

`max_jitter` is a requirement on the **spread** of a path's latency, and
`min_latency` exists so that it can be falsifiable — every other bound in
the vocabulary is an upper one. Endpoint-level `jitter` was removed in
phase 68: what destabilises a controller is how much the end-to-end latency
varies, which one publisher's spread does not determine.

`jitter-range` (`check/src/rules/jitter_range.rs`) has three verdicts:

- `min_latency > max_latency` — a contradiction, error.
- both declared and $L_{\max} - L_{\min} > \texttt{max\_jitter}$ — the
  declarations cannot all hold, error.
- `max_jitter` declared, `max_latency` above it, `min_latency` **absent** —
  the bound is unverifiable from declarations, **info**. An absent floor is
  not a floor of zero: an upper bound of 40ms says nothing about whether the
  latencies cluster at 38..40ms or range over 0..40ms. `play_launch measure`
  produces the floor.

A `max_latency` at or below `max_jitter` needs no floor at all — whatever
it is, the spread cannot exceed the ceiling — and is clean. The sampling
half of the same requirement is `jitter-feasibility`, above, which needs no
best-case fact.

### Criticality

Criticality is a consequence of the declared hazards, not a property of a
component: severity is allocated *inward* from an outcome, the way every
safety standard does it (`derive_criticality_from_hazards`,
`resolve/src/ros/manifest_loader.rs`). A node takes a hazard's severity when
it

- **feeds** it — publishes a guard topic, or lies in the upstream causal
  closure of one. State edges are included: a stale map produces a hazardous
  plan as surely as a stale scan does;
- **detects** it — subscribes to a guard and declares a `fault_reaction`;
- **reacts** to it — lies on the reaction walk to the safe state;
- **commands** for it — carries a degradation level's reaction output on to
  a topic the level `commands`, or is that topic's arbiter. Only what is
  downstream of the reaction counts, so a QM source feeding the same
  arbiter inherits nothing.

Over several hazards the node takes the **max**, never a sum.

The scale, ascending, is a profile named by `use:` (ISO 26262's
`[QM, ASIL_A, ASIL_B, ASIL_C, ASIL_D]` is `iso26262`); its first entry derives no
criticality. A `hazards.<h>.severity` outside the scale is
`integrity-unknown`, not a silent `None`. The scale folds into the mapper's
three buckets by rank: entry 0 is no requirement, and the rest split evenly
with the top third to `High` — under `iso26262` ASIL_A → low,
ASIL_B → medium, ASIL_C and ASIL_D → high.

The label a node may still carry is graded against the derivation:
`derivable-criticality` (info) when they agree — the label is redundant —
and `criticality-mismatch` (warning) when they do not, the derivation
winning for scheduling. A node no hazard reaches derives nothing and its
label stands: that is the underivable case, and it is why `criticality`
remains in the vocabulary as a consequence rather than being deleted.

## Fault Detection and Reaction

A rate floor says a rate must hold. It does not say what happens when it
does not, or how fast that must be noticed — and ISO 26262 requires both.
The vocabulary adds exactly one requirement, one reaction edge and one
fact, and derives the rest:

- **`hazards.<h>`** — `monitors:` (the monitored signals: topics watched; a bare name is one,
  `{ all_of: [...] }` a redundant set), `on:` (the fault classes, one or a
  list: `omission | late | loss | reported`; omitted means every class the
  detectors observe), **`ftti:`** (the requirement), and
  `reaction:` naming the event chain — or, since phase 75, the mode — that
  reaches the safe state.
- **`sub.<e>.fault_reaction`** — `{ on, reaction, within, mechanism }` on the
  subscriber that detects. This is the `cmd_vel` timeout of every mobile
  base, written down.
- **`event_chains.<c>.safe_state`** (and a node path's) — `{ emits, settle }`: what the reaction
  commands, and how long the plant takes to get there. Measured, not
  authored.

The budget is the interval declared on the hazard:

$$T_{\text{FDTI}} + T_{\text{FRTI}} \;\leq\; T_{\text{FTTI}}$$

emitted as `fault-reaction-time` — an error when it fails, an info naming
the slack when it holds, and in both cases naming every term.

### FDTI — detection

Per guard group, the detection interval is the **fastest detector among the
subscribers that REACT**: a subscriber that notices and does nothing has
not detected anything the system can use, so one without a `fault_reaction`
is not counted. Detection is **class-aware**: a mechanism counts only for
the fault classes it can actually observe, and within one class a
subscriber detects when any of its counting mechanisms fires, so its
interval for that class is the **min** over them
(`detector_interval_ms`, `resolve/src/ros/manifest_loader.rs`):

| Fault class | Mechanism read |
|-------------|----------------|
| `omission` | the effective `qos.lease_duration` and the effective `qos.deadline` (subscriber over topic); and `sub.max_outage`, but **only** under `fault_reaction.mechanism: diagnostics \| application` |
| `late` | the effective `qos.deadline`, `sub.max_latency` |
| `loss` | `sub.max_outage` (a run of lost or late samples is a silence; `drop.max_consecutive` × the topic's period before v0.3.48), **only** under `fault_reaction.mechanism: diagnostics \| application` (since v0.3.70) |
| `reported` | the guard **is** a detector's output: its period + the publishing path's `max_latency` |

A QoS deadline counts for `omission` as well as `late`. The requested
deadline bounds the gap between two samples, so the `deadline_missed` event
fires when a topic goes silent, one deadline after the last sample at the
latest; that is the same reading a path released by that event already has
(`trigger: { event: { deadline_missed } }`, which may react to `late` and
`omission`). Before v0.3.69 the deadline counted only for `late`, so a hazard
`on: omission` guarded by a deadline alone was refused as unguarded. Like a
lease, a deadline starts with the first sample: neither notices a publisher
that never sent one, which is a start-up requirement, not this hazard.

`max_outage` is gated on the mechanism, for `omission` and `loss` alike,
because under `qos`, the default, only middleware events fire;
`diagnostics` and `application` mean the node times the gap since its last
on-time take on its own clock, which does notice silence. Before v0.3.70
`loss` read `max_outage` under every mechanism, so a `qos` subscriber
stating only `max_outage` was counted as detecting a loss nothing in it
evaluates. A QoS deadline is not counted for `loss`: it sees a run of lost
samples longer than the deadline, but not a late take that `max_outage`
counts as lost.

**Across classes the direction reverses: it is the MAX.** A hazard's
interval must cover whichever fault occurs, so a hazard claiming several
classes is timed by the **slowest** class it claims
(`interval_over_kinds`). Omitting `on:` therefore buys no slack — the
omitted form claims `omission`, `late` and `loss`, and is timed by the
slowest of those some detector covers. With an explicit `on:`, a named
class that no detector counts for is `hazard-unguarded`; with `on:`
omitted, a class none covers is simply not claimed, and only an empty set
is unguarded. `reported` is never implied: it says the guard IS a
detector's output, which only the author can know.

**A rate floor is not a detector.** `min_rate` is a requirement;
nothing fires when a period passes unless a QoS deadline or an application
watchdog is declared. Counting the period here made a 50 Hz floor "detect"
a dead lidar in 20ms while the real lease was 100ms. A guard with no
reacting detector is `hazard-unguarded` (error) — nothing would ever
notice.

Within an `all_of` group the fault is the loss of *every* member, so the
group is detected when the **last** one is noticed gone — the slowest
member. Across groups the **worst** group governs, because the budget must
hold for whichever one faults.

### FRTI — reaction

The reaction time is a walk over **reaction edges**, not the critical path
(`walk_reaction`, same file). The distinction is arithmetic, not
presentation: the guard's publisher is the thing that failed, so a critical
path through the normal graph charges a clock boundary that will never tick
again and the nominal callbacks rather than the reactions.

The walk starts at the guard, where only a subscriber with an
`fault_reaction` moves — the nominal path there is waiting for a message that
will not come. Its first hop is the subscriber's `fault_reaction.reaction`.
When that path is a timer (a watchdog that checks the age on its tick), the
violation releases it at the next tick, so the hop is charged one period
plus the timer's release jitter on top of its `max_latency`, the same
sampling cost every timer boundary pays (v0.3.44, register K34). The
detection interval is not charged that period again: the detector's bound
says when the age is exceeded, the tick when it is seen. From the first reaction onward it follows `fault_reaction`
where one is declared and otherwise the ordinary input-triggered paths,
because a reaction is a real message and downstream nodes forward it the
way they forward anything. A fork-join takes the **longest branch**. The
walk ends at a path whose `safe_state.emits` publishes onto the hazard's
reaction sink, and

$$T_{\text{FRTI}} = \sum_{\text{hops on the longest branch}} \texttt{max\_latency} \;+\; \texttt{safe\_state.settle}$$

Missing evidence is reported rather than assumed: no route and no declared
budget gives `reaction-unbudgeted` (warning, "the FTTI check runs on
INCOMPLETE EVIDENCE"), a reaction nothing would run gives
`reaction-unreachable` (error), and a reaction sink no subscriber monitors
gives `reaction-unguarded` (warning) — a stalled reaction would otherwise
go unnoticed. `reaction-within` checks a subscriber's declared `within`
against its own reaction path's `max_latency`.

### Operational Modes

A hazard may name a **mode** it takes away, `leaves: <mode>`, and then that
mode's fallback sequence is the reaction. The single-path form above is the one-degradation level case, unchanged.

`capabilities.<c>` names a capability; `modes.<m>` carries `requires` (the
capabilities it needs), `fallback` (the ordered fallback sequence), `reaction` and
`overrides`. Four rules:

- **`degradation-level-time`** (error) — each degradation level is judged against the FTTI
  **in its own right**: $T_{\text{FDTI}} + \text{route} + \text{settle}$ for
  that degradation level's own reaction path. A graded reaction is a promise, not merely
  a step on the way to the minimal risk condition. The **last** degradation level is what
  `fault-reaction-time` measures, because it is the minimal risk condition the system is
  guaranteed to reach.
- **`fallback-without-mrc`** (error) — a mode with no `fallback:` reaches no
  safe state, and **a last degradation level that requires anything this hazard's own
  monitors lose is not a minimal risk condition**: losing the guard takes the whole fallback sequence
  with it.
- **`mode-requires-unguarded`** (warning) — a mode requires a capability no
  subscriber watches, so its loss would never be observed.
- **`leaves-not-removed`** (warning) -- the hazard must take away the mode it
  leaves: the capabilities its fault removes must include one the mode
  requires. A redundant group of $n$ members held while $m$ hold, losing
  $k$ of them, is removed only when $n - k < m$; so a hazard on one sensor
  of a 2-of-2 group removes it, and of a 1-of-2 group does not.
- **`level-within`** (error, v0.3.18) -- a level may state its own deadline,
  `modes.<m>.within`, from the fault to the level entered. Every level a
  hazard runs has one row,
  $T_{\text{FDTI}} + \sum_{\text{dwelling levels above}} (\text{route} +
  \text{dwell}_{\max}) + \text{route} + \text{settle}$; a level without a
  dwell is judged against the FTTI and its `within`, a dwelling level only
  against its `within`. The binding row is the judged pair with the largest
  share of its deadline. A level requiring a `{ lost: }` capability is run only by a
  hazard that removes one of the named functions; any other skips it
  (`launch-manifest.md`, "Which levels a hazard runs, and which rows are
  judged").

`modes.<m>.overrides` pins a requirement value for one mode by naming its
contract path, so every requirement keeps one value where it is declared
and no scalar becomes a map. An override naming nothing is
`override-target-missing`; targets are read section-from-front and
field-from-back, because event-chain names contain dots. The checker then
**re-runs** the requirement checks once per mode whose overrides differ and
diffs against the default run, reporting only what that mode introduces,
tagged `mode:<rule>`.

## Burstiness

**Historical (before v0.3.48).** Loss is stated in time since v0.3.48
(`max_outage`, `availability`); this section and Appendix A describe the
retired `drop:` count and are kept as estimators only.

The drop composition rules assume each drop is independent (Bernoulli
model). In practice, DDS transport drops are often **bursty** — network
congestion, scheduling jitter, or queue overflow cause drops to cluster.
When drops are bursty, the declared `max` / `in` and `max_consecutive`
thresholds may be violated more often than the Bernoulli model predicts.

*Implementation status:* the runtime rule engine (play_launch
`--enforce-rules`, fed by the Phase 29 interception layer) checks
`drop.max` as a delivery-rate ratio (`drop-rate-runtime`), plus
`rate-hierarchy-runtime`, `max-age-runtime`, `max-latency-runtime`,
`qos-match-runtime`, `consistency-runtime`, `graph-deviation-runtime` and
the DDS `deadline-runtime` / `liveliness-runtime` events. Since phase 73
it also carries the hazard vocabulary — `hazard-detected`,
`hazard-reaction`, `hazard-recovered` and `mode-availability` — so the
FTTI arithmetic above is checked live as well as statically.
`max_consecutive` and the burstiness *detection* metrics below are the
designed extension — not yet implemented — for diagnosing why drop
thresholds trip:

- **Lag-1 autocorrelation** ($\rho_1$) — measures whether a drop
  predicts the next drop. $\rho_1 \approx 0$: independent. $\rho_1 > 0.05$
  with 1000+ samples: significant burstiness.

- **Dispersion index** ($DI$) — variance-to-mean ratio of drops per
  window. $DI \approx 1$: Poisson-like. $DI > 1.5$: overdispersed (bursty).

When burstiness is detected, the monitor recommends increasing
`max_consecutive` or investigating the burst cause. See Appendix B
for the detailed metric formulas.

## Appendix A: Drop Composition Theory

**Non-normative.** This appendix models loss as independent Bernoulli
trials. That is an *estimator*: it says whether a link is likely to meet a
`drop` bound when no run lengths have been measured. It is not what `drop`
means, which is the deterministic window bound of
[design/contract-semantics.md](design/contract-semantics.md) section 4.3,
and no checker or monitor reads these formulas (register K1 and K3 there).
A composition rule over window bounds, if one is adopted, is stated and
proved there (stage F5), not here.

### A.1 Delivery Rate Composition

Each topic on the critical path declares a drop budget whose rate is
$d_i = n_i/w_i$ (`drop: { max: n, in: w }`). The delivery rate:

$$\mathcal{R}_i = 1 - d_i$$

For a series chain of independent transports, a message must survive
every hop:

$$\mathcal{R}_{\text{chain}} = \prod_i \mathcal{R}_i = \prod_i (1 - d_i)$$

In log form (convenient for implementation):

$$\ln \mathcal{R}_{\text{chain}} = \sum_i \ln(1 - d_i)$$

The scope's own `drop.max` gives $d_s$. The check:

$$d_s \geq 1 - \mathcal{R}_{\text{chain}}$$

### A.2 Consecutive Drop: Poisson Derivation

Model each message as an independent Bernoulli trial with drop
probability $d$ (the composed drop rate for the route, or a single
topic's own $n/w$). We want the probability of $K$ or more
consecutive drops in $W$ messages, where $W$ is a runtime monitoring
window.

**Run starts.** A run of $K$ consecutive drops can start at positions
$1, 2, \ldots, W - K + 1$. For position $i > 1$: messages $i$ through
$i+K-1$ must drop ($d^K$) and message $i-1$ must not drop ($1-d$).
Per-position probability: $\approx d^K \cdot (1-d)$.

**Poisson approximation.** When runs are rare ($d^K$ small), the
count of runs $\geq K$ is approximately Poisson with mean:

$$\lambda = (W - K + 1) \cdot d^K \cdot (1-d)$$

Probability of at least one such run:

$$P(\text{max run} \geq K) \approx 1 - e^{-\lambda}$$

### A.3 Scope Consecutive Check

The scope declares `drop.max_consecutive: K_s`. Using a monitoring window
of $W$ messages (runtime parameter), we require the probability of
violation to be below confidence threshold $\epsilon$ (default 0.01):

$$(W - K_s + 1) \cdot d^{K_s} \cdot (1-d) \leq -\ln(1 - \epsilon) \approx 0.01$$

### A.4 Example: Three-Topic Pipeline

Three topics in series, each `drop: 2 / 100` ($d = 0.02$).

Chain: $\mathcal{R} = (1 - 0.02)^3 = 0.98^3 = 0.941$, $d = 0.059$.

Scope declares `drop: { max: 6, in: 100, max_consecutive: 3 }`.

**Rate check:** $0.06 \geq d = 0.059$. Passes.

**Consecutive check** (monitoring window $W = 200$, $K = 3$):

$$198 \times 0.059^3 \times 0.941 = 0.038$$

$0.038 > 0.01$: **Fails.** Three consecutive drops are too likely (3.8%).

**Try** `max_consecutive: 4`:

$$198 \times 0.059^4 \times 0.941 = 0.002$$

$0.002 \leq 0.01$: **Passes.**

### A.5 Example: With Periodic Reset

Topics: T1 (`drop: 1 / 100`, cropbox→centerpoint) and
T2 (`drop: 2 / 100`, centerpoint→tracker). Tracker is periodic
(`drop: 1 / 100` on the output topic T3).

**Pre-tracker segment:** $\mathcal{R} = 0.99 \times 0.98 = 0.970$, $d = 0.030$.
**Post-tracker segment:** periodic resets the chain. $d = 0.01$ (T3 only).

Scope declares `drop.max_consecutive: 3`, monitoring window $W = 200$.

Pre-tracker: $198 \times 0.030^3 \times 0.970 = 0.005 \leq 0.01$. Passes.
Post-tracker: $198 \times 0.010^3 \times 0.990 = 0.0002 \leq 0.01$. Passes.

Both segments pass independently. The periodic node prevents upstream
bursts from propagating.

## Appendix B: Burstiness Metric Formulas

**Lag-1 autocorrelation.** Given binary trace $x[t] \in \{0, 1\}$
(1=delivered, 0=dropped):

$$\rho_1 = \frac{\sum_{t=1}^{N-1} (x[t] - \bar{x})(x[t+1] - \bar{x})}{\sum_{t=1}^{N} (x[t] - \bar{x})^2}$$

**Dispersion index.** Divide trace into windows of size $W$. Count
drops per window $d_i$:

$$DI = \frac{\mathrm{Var}(d_i)}{E(d_i)}$$

**Observed max run** $\ell_{\max}$ (longest consecutive drop sequence).
Compare to Bernoulli prediction:

$$E[\ell_{\max}^{\text{Bernoulli}}] \approx \frac{\ln(N \cdot (1-d))}{\ln(1/d)}$$

If $\ell_{\max} \gg E[\ell_{\max}^{\text{Bernoulli}}]$, drops are burstier
than the model predicts.

**Estimated mean burst length** (reported when $DI > 1.5$):

$$\hat{r} = 1 - P(\text{drop} \mid \text{previous drop})$$
$$\text{mean burst} = 1 / \hat{r}$$

## Appendix C: Capture, and the Line It Does Not Cross

When writing a manifest for an existing system with no documented timing
requirements, the blank file is the obstacle. A run can remove most of it —
but only the half of it that is a *fact*.

**What is captured (implemented).** `scripts/capture_manifest.py <run-dir>
--model <m.yaml>` in the `play_launch` repo writes a run's **structure** out
as a contract: `nodes:` with their publishers and subscriptions, and
`topics:` with `type:` and wiring, taken from the interception layer's record
of every endpoint *created* (`endpoints.tsv`) rather than from message
traffic — an endpoint exists whether or not a message ever crossed it, and
grading by traffic would report a subscription on an unexercised pipeline as
absent. Costs are the other implemented half: `play_launch measure <run-dir>
--model <m.yaml>` emits a platform-file `budget_us` per node, taken as the
observed **maximum** thread-CPU cost rather than a percentile (under CBS an
overrun is throttled to the next replenishment, so a p99 budget converts the
slowest 1% of invocations into a full-period stall), plus the measured
`nodes.<n>.paths.<p>.min_latency` floors that make `max_jitter` falsifiable —
those as comments, under a header saying they belong in the *contract*. Paths
neither tool can measure are printed with the reason (timer-triggered,
unstamped, not exercised), because omitting them would read as "costs
nothing".

**What is not captured, deliberately.** Neither tool emits `rate`,
`min_rate`, `max_latency`, `max_outage`, `max_jitter`, `event_chains:` or
`criticality`. A run observes that a topic published at 9.97 Hz; it cannot
observe whether 10 Hz was *required*. Every measured number is therefore
emitted as a **comment** for a human to promote, and until someone does, the
file is a description rather than a contract. The capture also emits no
conditions: a run is one branch of the launch file with every `if:`/`unless:`
already resolved, so a capture of the same system launched with different
arguments is a different capture.

**The technique this appendix originally proposed, and why it is not
applied.** The natural next step is to turn those observations into bounds
directly, with a safety margin $\alpha > 1$:

$$\hat{G}_L = \max(\text{observed latencies}) \times \alpha$$
$$\hat{A}_R = \min(\text{observed inter-arrivals}) / \alpha$$

and to argue the residual risk from the run's length: after $N$ observations
without violation, at confidence level $c$,

$$P(\text{violation per trial}) \leq 1 - (1 - c)^{1/N}$$

so $N = 1000$ at $c = 0.99$ gives $P \leq 0.0046$.

The mathematics is sound and the technique is a real one; the tool does not
apply it, and this is a ruling rather than a gap in the implementation.
Multiplying a measurement by a margin **manufactures a requirement out of a
measurement** — the one thing a contract must not contain (see *Derived
Quantities*). The resulting number is unfalsifiable in the direction that
matters: it was derived from the behaviour it would be used to check, so the
system passes by construction, and the margin $\alpha$ encodes a judgement
about acceptable risk that no run contains. The confidence bound
compounds the problem rather than fixing it — it quantifies how often the
*observed* workload violated the *observed* bound, which says nothing about
the operating conditions the run did not visit, and a bound over a hazard
belongs to the hazard analysis (`ftti`), not to a trace.

So the split is permanent, not provisional: **structure and cost are
captured, requirements are written.** The capture gives an author a file whose
node keys, endpoints and wiring are already right, and leaves exactly the
decisions that are theirs to make.

## References

- Benveniste et al., ["Contracts for System Design"](https://doi.org/10.1561/2500000017) (Foundations and Trends in EDA, 2018)
- de Alfaro & Henzinger, ["Interface Automata"](https://doi.org/10.1145/366927.366984) (POPL 2001)
- Casini et al., ["Response-Time Analysis of ROS 2 Processing Chains"](https://doi.org/10.4230/LIPIcs.ECRTS.2019.6) (ECRTS 2019)
- Becker et al., ["End-to-End Timing Analysis of Cause-Effect Chains"](https://doi.org/10.4230/LIPIcs.ECRTS.2017.9) (ECRTS 2017)
- [SAE AS5506C](https://www.sae.org/standards/content/as5506c/) (AADL) — flow latency analysis
- [AUTOSAR TIMEX R22-11](https://www.autosar.org/standards/r22-11) — event chain timing constraints
- [CARET](https://github.com/tier4/caret) — Chain-Aware ROS 2 Evaluation Tool
- Erdos & Renyi, "On a new law of large numbers" (*J. Analyse Math.* 1970) — longest runs in Bernoulli sequences
- Gilbert, "Capacity of a Burst-Noise Channel" (*Bell System Technical J.* 1960) — burst error model
