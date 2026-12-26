# Contract Verification — Implementation

How manifest contracts are verified, as implemented by the `types/` and
`check/` crates in this workspace. For the manifest format see
[launch-manifest.md](launch-manifest.md); for the formal foundations see
[contract-theory.md](contract-theory.md).

> **Scope note.** This document describes the *per-manifest* checker that
> lives in this repository. Cross-file checks (cross-scope declaration
> agreement, cross-scope QoS reconciliation, the topology-aware
> critical-path budget check, route derivation for an event chain) run in
> the consumer's merge layer (`ros-launch-resolve`, invoked by
> `play_launch check`) because they need the merged launch tree. So does
> everything that DERIVES a consequence and grades a declaration against
> it — topic and endpoint rates, node criticality, the FDTI/FRTI
> arithmetic — for the same reason: the graph those walk spans files. The
> arithmetic itself is stated in
> [contract-theory.md](contract-theory.md#derived-quantities). See
> [Division of Labor](#division-of-labor-with-the-consumer).

## Pipeline

```
YAML file ──→ parse with spans ──→ Manifest AST ──→ build DataflowGraph ──→ run rules ──→ Diagnostics ──→ emit
              (types/, yaml-rust2)  (types::Manifest)  (check/src/graph.rs)   (check/src/rules/)            (terminal | codespan)
```

1. **Parse** (`types/src/parse.rs`) — a hand-rolled deserializer over
   plain `yaml-rust2` values (Serde is used for *serialization* only).
   Spans come from a second pass: `SpanIndex::build` re-scans the source
   with the event parser's `Marker`s and produces a YAML-path → byte-range
   index (`types/src/span.rs`) that diagnostics resolve against.
   Entry points: `parse_manifest`, `parse_manifest_str`, and the
   `*_with_spans` variants returning
   `ParseResult { manifest, source, spans }`.
2. **Filter & substitute** (`types/src/`) — `evaluate_condition` /
   `filter_manifest` apply `if:`/`unless:` conditions for a given arg
   assignment; `resolve_args` / `substitute_manifest` perform `$(var)`
   substitution.
3. **Graph** (`check/src/graph.rs`) — a `petgraph::DiGraph<GraphNode,
   GraphEdge>` over manifest nodes and include scopes, with edges from
   topic publisher → subscriber. Subscribers tagged `sampled: true` are
   skipped — that is how declared feedback loops break the causal cycle
   check.
4. **Rules** (`check/src/rules/`) — each rule is an independent module
   implementing:

   ```rust
   pub trait ValidationRule: Send + Sync {
       fn id(&self) -> &str;
       fn check(&self, manifest: &Manifest, graph: &DataflowGraph, ctx: &mut CheckContext);
   }
   ```

   `run_checks` / `run_checks_with_spans` (`check/src/check.rs`) build the
   graph, then run `rules::default_rules()` in registration order.
5. **Diagnostics** — rules emit into `CheckContext` (`emit` / `error` /
   `warning`), producing:

   ```rust
   pub struct Diagnostic {
       pub rule_id: String,
       pub severity: Severity,        // Info | Warning | Error
       pub message: String,
       pub path: String,              // YAML path, e.g. "topics.pointcloud.qos"
       pub span: Option<Range<usize>>, // resolved from SpanIndex when available
   }
   ```

## Why manual parsing (not Serde deserialize)

Serde's data model has no concept of source locations — by the time a
struct is populated, span information is gone. The manual `yaml-rust2`
layer keeps a `SpanIndex` from YAML path to byte range, so any rule can
point a diagnostic at the exact offending line, including in multi-file
output.

## Rule Registry

20 rules, in registration order (`check/src/rules/mod.rs::default_rules`).
Severity is what the rule emits; several rules emit at more than one
severity.

The registry is exactly these 20. **`consistency` is deliberately not one
of them**: the id is live, but it belongs to the cross-scope rule the
consumer emits ([below](#division-of-labor-with-the-consumer)), and
`--rule consistency` filters those diagnostics. What used to sit here was a
no-op body reserving the name, counted in this registry — so a reader of
the table, or of a `--rule consistency` run, was told a rule ran that did
nothing. It was removed in v0.1.38; a reserved id belongs in the docs, not
in `default_rules()`.

| # | Rule | Severity | What it catches |
|---|------|----------|-----------------|
| 1 | `endpoint-unique` | Error | Duplicate endpoint name across a node's pub/sub/srv/cli |
| 2 | `wiring` | Warning | Path input/output endpoint not wired by any topic |
| 3 | `qos-compat` | Error | Invalid QoS value token (`reliability`, `durability`, `history`, `liveliness`) at topic or endpoint level |
| 4 | `qos-match` | Error / Warning | Structural: `depth: 0` (E), `keep_all` with depth (W), `best_effort` + `transient_local` (W). DDS pub/sub compatibility on `reliability`, `durability`, `liveliness` and `lease_duration` (E) — offered ≥ requested, checked only when both sides specify (no implicit ROS defaults) |
| 5 | `rate-hierarchy` | Error | `pub.min_rate < topic.rate`; `topic.rate < sub.min_rate`; and since phase 70 the upper bounds `topic.rate > pub.max_rate` and `topic.rate > sub.max_rate` |
| 6 | `chain-latency` | Warning | Flat conservative sum: scope `max_latency` < Σ node latencies + declared topic `max_transport` (the deprecated topic-level value only; subscriber transports are read by the consumer's route), each node contributing the **max** over its declared paths. Per-manifest fallback — the topology-aware critical path is the consumer's cross-scope diagnostic, which deletes this warning for every event chain it resolves a route for |
| 7 | `causal-dag` | Error | An algebraic loop: a cycle in the causal dataflow graph with no delay element on it, named with its nodes and topics (`sampled: true` on the feedback input, read through `reads:`, is the delay element) |
| 9 | `service-wiring` | Warning | Service client with no matching server |
| 9a | `ceiling-caller-untimed` | Warning | A client with no `timeout` of a server whose platform file enforces its arrival curve (`arrival_ceiling: { enforce: drop \| defer }`): a dropped request gets no reply, so the call would wait forever (v0.3.72) |
| 10 | `service-type` | Error / Warning | Service without `type` (E); server/client ref not declared on its node (W) |
| 11 | `dangling-entity` | Warning / Error | Topic with 0 pubs or 0 subs (W); service/action with 0 servers (E) — unless that side is declared `external:` |
| 12 | `satisfiability` | Warning / Error / Info | **Z3-backed.** Node unreachable under all valid arg assignments (W); some valid arg assignment produces a dangling entity (E). Skips topics whose subscribers are all state-only. Built without the `smt` feature, a stub with the same id emits one Info saying the analysis was not run — checking less is never silent |
| 13 | `state-consistency` | Warning | Likely-missing `sampled: true` on a subscriber that is neither state-tagged nor referenced by any path trigger (two noise-gated heuristics) |
| 14 | `explicit-trigger` | Info | Path has no explicit `trigger:` — migration lint toward the Vocabulary v2 taxonomy; a timer whose rate is an unevaluated reference is explicit |
| 16 | `once-durability` | Warning | `once`-triggered path publishes to a topic whose effective durability is not `transient_local` |
| 17 | `sync-feasibility` | Warning | `sync.max_interval` / `sync.timeout` shorter than the slowest declared input period |
| 18 | `queue-drain-rate` | Warning | Timer path `rate` lower than the summed input rates of its `buffer: queue` subscriptions |
| 19 | `jitter-range` | Error / Info | `min_latency` above `max_latency` (E); `max_latency - min_latency > max_jitter` when both bounds are declared (E); `max_jitter` declared with no `min_latency`, so the bound cannot be checked (Info — an absent floor is unknown, not zero). A `max_latency` at or below `max_jitter` is clean without a floor: whatever it is, the spread cannot exceed the ceiling |
| 20 | `outage-tightness` | Warning | A hop subscriber on an event chain's route, within the chain's own manifest, whose `max_outage` plus its latency to the chain's last subscriber exceeds that subscriber's `max_outage` (v0.3.48; it compared loss counts before). The consumer checks the same on the global route with `judge_outage_hop` |
| 21 | `link-exceeds-latency` | Error | A subscriber's link designed slower than its `max_latency` (v0.3.48) |
| 22 | `outage-aperiodic` | Error | `max_outage`, or `outages` (v0.3.55), on a topic whose every publisher is `aperiodic`, `once`, or external with no rate (v0.3.48) |
| 23 | `lossless-unbounded-link` | Error | A `lossless` topic's subscriber on no link, or on a link with no `loss` bound (v0.3.48) |
| 24 | `depends-on-unknown`, `depends-on-cycle` | Error | A `depends_on` naming no topic, or leading back to its own (v0.3.48) |
| 25 | `availability-unproven` | Info | An `availability`: monitored at run time, not proven (v0.3.48) |
| 26 | `reads-unknown`, `reads-queue-shared` | Error | A `reads:` naming no sampled subscriber of the node, nor a server of it whose request triggers no path (K51, since v0.3.67); a queue read by two paths (v0.3.50) |
| 26a | `reads-selects-unknown` | Error | A selector read's `selects` names no subscriber of the node, or the entry itself (K56, since v0.3.68) |
| 27 | `sampled-triggering`, `sampled-unread` | Warning | A sampled subscription that also triggers a path (the triggered path is a triggering hop, its cache's readers sampled hops); one no path reads, on a node with no timer path (v0.3.50) |
| 28 | `loop-ends` | Error | An event chain whose input and output topics overlap without being one and the same topic, the only form of a feedback loop (v0.3.52) |
| 29 | `publish-age-unbounded`, `publish-age-exceeds` | Warning | A subscriber's `max_publish_age`, composed upstream from where each sample's stamp starts over the stated budgets: a fact it needs is not stated, each named by its contract path (unbounded); the composed bound is past the requirement, equal meeting it (exceeds). A publisher declared in another manifest leaves it to the launch tree: the same walk (`types::publish_age`) runs on the resolved `SystemModel` through `derive::publish_ages`, which a consumer calls and reports under the same rule ids (v0.3.55) |
| 30 | `source-latency-forwarder` | Error | `source_latency` on a publisher whose producing paths all copy an input's stamp, where no age starts (v0.3.55) |
| 31 | `outages-unproven` | Info | An `outages`: monitored at run time, not proven (v0.3.55) |
| 32 | `e2e-data-id-duplicate` | Error | Two topics of one contract with one `e2e.data_id` (v0.3.63) |
| 33 | `e2e-required-undeclared` | Error | A subscriber's `e2e: required` on a topic that declares no `e2e: { data_id }` (v0.3.63) |
| 34 | `outage-zero` | Error | A `max_outage` of zero, on a subscription created before the node's first spin, where this contract has no `modes:` and one of its publishers (or a stated rate) says the topic is sent: no run can meet it (v0.3.65) |
| 35 | `outage-below-take-period` | Error | A `max_outage` on a `sampled: true` subscription, in a contract with no `modes:`, on a topic the contract says is sent, where every path that takes the cache is a timer reader (`reads:`, else the node's timer paths) and none is triggered by it: the takes leave some gap of at least 1 / Σ(1/P_i) over the readers' periods, so a shorter `max_outage` is met by no run (*infeasible*). Release jitter is not added. Where the requirement is the data's age at use, it is `max_publish_age` (K50) |
| 35a | `outage-within-take-jitter` | Warning | The same, with one reader: a `max_outage` at least its period but under its period plus its stated release jitter can be missed (K50) |
| 36 | `event-trigger-unknown`, `event-trigger-qos-unstated` | Error | A `trigger: { event }` naming an endpoint that is no subscriber of the node, or a subscriber that states no matching QoS key on itself or its topic (`qos.deadline` for `deadline_missed`, `qos.lease_duration` for `liveliness_lost`): the event never fires (K54, v0.3.68) |
| 36a | `e2e-verdict-unprotected` | Error | A `trigger: { event: { e2e_verdict } }` listing a topic this contract declares without `e2e: { data_id }` (a topic it does not declare is judged where the tree is merged): only a protected topic's frames are checked, so no verdict of it ever comes. `topics: all` is not judged per contract: the consumer resolves it per unit (process or image) with `consequence::resolve_e2e_verdict_topics`, and `all` naming no protected topic a subscriber of the unit receives is `e2e-verdict-empty` (v0.3.70) |
| 37 | `export-violated`, `external-not-exported`, `visibility-and-exports` | Error | An endpoint outside a closed scope (one with `exports:`) using a topic, service or action declared inside it that the scope does not export on that side, or an endpoint outside a `visibility: private` topic's scope; a topic's `external:` side not exported by a closed scope around it, or on a private topic; a topic stating `visibility` in a scope whose `exports:` governs it (K55, v0.3.68) |
| 37a | `closure-unknown` | Warning | A non-public name in a scope where a name is unresolved (`$(...)` in a node, endpoint or key), so its closure is unknown and treated as open (K55) |
| 37b | `export-unused` | Info | An include's export that names nothing declared in it, or that nothing outside it in this contract uses on that side; the root's exports are not judged (K55) |

Shared helper: `rules/endpoint_topic.rs` resolves `node/endpoint`
references to their declaring topic (used by `once-durability`,
`sync-feasibility`, `queue-drain-rate`).

### Z3 and satisfiability

Args declared with `type: bool` or `choices:` define a finite
configuration space. The `satisfiability` rule encodes `if:`/`unless:`
conditions as SMT formulas (crate `z3`) and asks, per entity: *is there a
valid arg assignment under which this topic/service ends up with zero
publishers/servers?* Errors carry the witness assignment:
`"topic 'pose' has 0 publishers when pose_source=gnss"`.

Z3 is used only inside this rule — there is no SMT-LIB file output.

## Emitters

`check/src/emit/` has exactly two backends:

- **`terminal`** — plain stderr lines:
  `"{severity}[{rule_id}]: {message} (at {path})"` plus an
  error/warning count summary.
- **`diagnostic`** — `codespan-reporting` rendering with `rule_id` as the
  diagnostic code and the span as a primary label; falls back to an
  `at {path}` note when the manifest was parsed without spans.

Example codespan output:

```
error[qos-match]: incompatible reliability on topic 'pointcloud': pub best_effort < sub reliable
  ┌─ manifests/sensing/sensing.launch.contract.yaml:12:5
  │
12│     reliability: best_effort
  │     ^^^^^^^^^^^^^^^^^^^^^^^^ topics.pointcloud.qos.reliability
```

## Division of Labor with the Consumer

The checker in this repo is deliberately **single-manifest**. Checks that
need the merged launch tree run in the consumer's cross-scope layer —
the `ros-launch-resolve` resolve crate, which `play_launch check`
invokes. Cross-scope rule ids, emitted from
`resolve/src/ros/manifest_loader.rs` and `causal_dag_global.rs`:

| Rule | What it checks |
|------|----------------|
| `manifest-parse` | A contract file that could not be read at all. Counted and reported separately from the per-manifest tallies, because the file it names is absent from the index and would otherwise count as clean |
| `consistency` | Topic/QoS/rate declarations agree across the scopes that declare the same topic (the in-crate no-op of the same id was removed in v0.1.38 — this is the only `consistency` rule) |
| `latency-bound-overflow` | Cross-event chain budgets: a child scope's path budget must not exceed a matched ancestor path's budget (theory doc "Check 1") |
| `chain-latency` | Topology-aware critical path over the merged dataflow DAG, including per-sink `max_transport` overrides (the local flat-sum rule is the standalone fallback). The route is the one the chain's `route:` selects (since v0.3.54): the latest by default, the earliest for `route: earliest` |
| `chain-latest-route` | Info, on a `route: earliest` chain whose latest route is longer than its earliest: names the latest route and its total, so the slower full propagation stays visible beside the route the bound is judged on |
| `chain-sampling-feasibility` | The derived (selected) route's sampling cost alone already meets the budget — structurally infeasible, so no priority assignment can fix it. Emitted before `chain-latency`, so the structural verdict reads first |
| `jitter-feasibility` | An event chain's `max_jitter` is below the sampling jitter its derived route already carries (one whole period per clock boundary crossed) |
| `sync-budget` | A `sync:` window wider than the path's own `max_latency` — a contradiction in the declaration, not a performance problem |
| `causal-dag-global` | Cycles in the merged graph, including edges derived from launch-file remaps |
| `rate-hierarchy`, `qos-match`, `dangling-entity` | Cross-scope variants of the local rules, run after merge |
| `derivable-rate` / `rate-mismatch`, `derivable-min-rate` / `min-rate-mismatch`, `derived-rate-hierarchy` | A declared rate against the one derived from the timers that drive it: info when they agree, warning when they do not; a subscriber's `min_rate` above the derived rate is an error |
| `sync-feasibility` | The local rule's twin on DERIVED rates, run only where an input's rate is derived but not declared. Deleting a `rate` the `derivable-rate` info calls redundant must not silence the window check that reads it |
| `graph-from-remaps` | How many topics and endpoints the graph took from the launch file's own remaps rather than from a contract, and how many remaps were too ambiguous to give a direction (counted, never guessed) |
| `derivable-criticality` / `criticality-mismatch`, `integrity-unknown` | A declared `criticality` against the one derived from the hazards reaching the node; an `integrity:` outside the scale its profile declares |
| `fault-reaction-time`, `reaction-unreachable`, `reaction-within`, `reaction-unbudgeted`, `reaction-unguarded`, `hazard-unguarded` | FDTI + FRTI against a hazard's `ftti`, and the structural preconditions for deriving them |
| `degradation-level-time`, `fallback-without-mrc`, `mode-requires-unguarded`, `override-target-missing` | Operational modes: each fallback degradation level judged against the ftti in its own right, a minimal risk condition that requires nothing losable, and override targets that name a real contract path |
| `enters-not-removed` | A hazard enters a mode it does not take away: none of the functions its fault removes, a redundant group's `m` counted, is one the mode requires (warning) |
| `level-within`, `requires-lost-at-mrc`, `transition-unwired` | v0.3.18: a level's row past its own `within` (error); a minimal risk condition that is available only after a loss (error); a transition guard's capability no node of the level takes on a path trigger (error) |
| `lifespan-age`, `response-blocking`, `concurrency-decl`, `path-exclusion` | Declarations that contradict each other across the merged tree |

Two properties of that layer are worth stating, because neither follows
from the table. **Most rules have nothing to say without a declared
requirement, but some do**: `causal-dag-global` and `graph-from-remaps`
run even when the tree carries no manifest at all, because a cycle is a
defect whether or not anyone wrote a budget. And a mode with `overrides:`
makes the requirement checks **run again**: the pass clones the index,
applies the overrides to the declaration and to the resolved copies the
checks read, re-runs them and diffs against the default, reporting only
what that mode introduces under `mode:<rule>`.

Runtime monitors live in play_launch's interception layer (Phase 29), fed
by `rcl_publish`/`rcl_take` and the DDS QoS events:
`rate-hierarchy-runtime`, the outage, availability and lossless monitors of
v0.3.48 (contract-semantics.md 4.3; `drop-rate-runtime` and
`max-age-runtime` retire with their keys), `max-latency-runtime`,
`qos-match-runtime`, `consistency-runtime`, `graph-deviation-runtime`,
`deadline-runtime`, `liveliness-runtime`, and — since phase 73 — the
hazard rules `hazard-detected`, `hazard-reaction`, `hazard-recovered` and
`mode-availability`.

Invocation:

```bash
# Check the manifests of a launch tree (merged, cross-file checks included)
play_launch check <pkg> <launch_file>

# Filter to one rule, JSON output
play_launch check --rule qos-match --format json <pkg> <launch_file>

# Scheduling plan check with per-node provenance
play_launch check --sched <platform.yaml> --explain <pkg> <launch_file>
```

## Crate Choices (as shipped)

| Concern | Crate | Notes |
|---------|-------|-------|
| YAML parsing with spans | `yaml-rust2` | `MarkedYaml` gives line/col per node; converted to byte offsets |
| Diagnostic rendering | `codespan-reporting` | Multi-file, FileId-based |
| Graph analysis | `petgraph` | Dataflow DAG, cycle detection |
| Satisfiability | `z3` | Finite arg-space checking in the `satisfiability` rule |

Ideas from earlier drafts of this document that were **not** built: a
`Constraint`/`ConstraintKind` intermediate representation, a formal-notation
emitter, SMT-LIB output, `good_lp` budget optimization, and RTLola
monitors. The rule → `Diagnostic` path proved sufficient; revisit only
with a concrete need.
