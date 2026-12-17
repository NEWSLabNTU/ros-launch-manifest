# Static rules: classes, and the relational ones as Datalog

Status: stage F2 and F3 of [contract-semantics.md](contract-semantics.md)
section 5. The relational rules are written as Datalog in
`oracle/src/lib.rs` (crate `ros-launch-manifest-oracle`, test-only, built on
`ascent`), and `oracle/tests/differential.rs` checks the checker against it.

## 1. Why a second implementation

A rule in `check/src/rules/` is Rust that walks a manifest. What it decides
is spread over loops, early `continue`s and helper predicates, and a reader
cannot see the decision without reading all of them. A Datalog clause is the
decision and nothing else. Writing each relational rule twice, in two
formalisms, and running both on the same inputs turns every disagreement
into a defect report: either the clause states the rule wrongly, or the
Rust implements it wrongly. Neither copy is privileged by the test; the
clause is privileged by this document, since it is the one a reviewer can
read.

The oracle answers one question: which `(rule, path)` findings a contract
has. Messages, severities and spans stay the checker's.

## 2. The base relations

Extraction (`oracle::findings`) reads a parsed `Manifest` into these facts
and makes no decision a rule makes. It only splits references, merges a
topic's and an endpoint's QoS (`QosDecl::effective`, endpoint over topic),
and reads each path's effective trigger.

| Relation | Meaning |
|---|---|
| `node(n)`, `include(i)` | a declared node; an included scope |
| `ep(n, e, k)` | node `n` has endpoint `e` of kind `pub`, `sub`, `srv` or `cli` |
| `sampled(n, e)` | subscriber `e` of `n` is `sampled: true` |
| `topic(t)`, `topic_pub(t, r)`, `topic_sub(t, r)`, `topic_ext(t, side)` | topic wiring by reference `node/endpoint` |
| `service(s)`, `service_untyped(s)`, `service_server(s, r)`, `service_client(s, r)`, `service_server_external(s)` | service wiring |
| `action(a)`, `action_server(a, r)`, `action_client(a, r)`, `action_server_external(a)` | action wiring |
| `path(n, p)`, `path_input(n, p, e)`, `path_output(n, p, e)`, `path_once(n, p)`, `path_untriggered(n, p)` | a node path's effective trigger and outputs |
| `chain_untriggered(c)` | an event chain with no `trigger:` |
| `ref_split(r, a, b)` | `r` is `a/b`, split at the first `/` |
| `pub_durability(n, e, d)` | the effective durability of publisher `e` on the first topic listing it |

## 3. The rules

Each finding is `finding(rule, path)`. The clauses below are the ones in
`oracle/src/lib.rs`, in mathematical notation; `¬` is stratified negation.

**wiring.** A path's input or output endpoint is wired when some topic or
service names it.

    wired(r) ← topic_pub(_, r) ∨ topic_sub(_, r) ∨ service_client(_, r) ∨ service_server(_, r)
    finding(wiring, nodes.n.paths.p) ← (path_input(n, p, e) ∨ path_output(n, p, e)) ∧ ¬wired(n/e)

**endpoint-unique.** `ep(n, e, k₁) ∧ ep(n, e, k₂) ∧ k₁ < k₂`. The parser
refuses a duplicate name before any rule runs, so on parsed input this rule
cannot fire; the clause states what it would check.

**service-wiring.** A client is served when a service that lists it, or the
service of its own name, has a server or an external server.

**service-type.** A service with an empty type, or one whose listed server
(client) names a declared node without that `srv` (`cli`) endpoint.

**dangling-entity.** A topic with subscribers and no publisher (unless its
publisher side is external), or with publishers and no subscriber (unless
its subscriber side is external); a service with clients and no server; an
action with clients and no server.

**causal-dag.** Vertices are nodes and included scopes; a reference not
declared on a node maps to the node or scope its prefix names. There is an
edge `a → b` for each topic with a publisher on `a` and a subscriber on `b`
that is not sampled. `reach` is the transitive closure, and
`finding(causal-dag, graph) ← reach(x, x)`.

**explicit-trigger.** `path_untriggered(n, p)` and `chain_untriggered(c)`.

**once-durability.** A `once` path's output publisher whose effective
durability is not `transient_local`.

**state-consistency.** `unaccounted(n, e)` is a subscriber neither sampled
nor an input of one of `n`'s paths. It is a finding when it is the only one
on `n` and `n` has paths, or `n` has none and at least two sampled
siblings. (The count conditions use aggregation, which `ascent` stratifies.)

## 4. The differential test

`oracle/tests/differential.rs` runs both on

- the fixture corpus (`tests/fixtures/*/manifest.yaml`) and the conformance
  cases (`conformance/*/contract.yaml`);
- 3000 manifests from a seeded generator over three nodes, three endpoint
  names, three topics and two services, with random kinds, sampling, QoS
  durability, external sides, triggers and references to undeclared nodes.
  The seed is fixed, so a failure reproduces.

It requires exact agreement on the covered rules. A negative control was
run when it was written: weakening the clause for an external publisher side
(`pub` only, not `both`) failed it on the 12th generated manifest.

## 5. Classes (F3)

Every rule falls in one of four classes. The class says which formalism can
state it, and so which oracle can check it.

- **R, relational**: a property of the wiring graph, decidable by Datalog
  with stratified negation and counting. Oracle: this crate.
- **A, arithmetic**: compares numbers the contract states or the graph
  derives (sums, maxima, rates, bounds). Its meaning is a formula, proved in
  [composition-proofs.md](composition-proofs.md); checked by the
  conformance cases, which state inputs and the expected verdict.
- **V, value**: reads the launch tree's values or a message definition
  (`$(param)`, `.msg` fields); needs the resolver's evaluation.
- **M, meta**: about the contract as a document (spellings, locks,
  deviations, parse failures), not about the system.

### rlm (`check`)

| Rule | Class | Oracle |
|---|---|---|
| wiring, endpoint-unique, service-wiring, service-type, dangling-entity, causal-dag, explicit-trigger, once-durability, state-consistency | R | Datalog (this crate) |
| qos-match, qos-compat | R (a compatibility table over enum values) | not yet: the table is `types::qos::compatible`, shared |
| satisfiability | R over conditions | the evaluator itself (D9) |
| rate-hierarchy, outage-tightness, link-exceeds-latency, queue-drain-rate, sync-feasibility, jitter-range, chain-latency | A | conformance cases |

### Resolver (play_launch, merged graph)

| Class | Rules |
|---|---|
| R | causal-dag-global, dangling-entity (merged), endpoint-unwired, graph-from-remaps, action-as-service, hazard-unguarded, hazard-no-requirement, mode-requires-unguarded, reaction-unguarded, reaction-unreachable, reaction-cycle, fallback-without-mrc, arbiter-bypass, independence-violated, independence-unchecked, interference-shared-process, path-exclusion, concurrency-decl, override-target-missing, realization-unmatched |
| A | fault-reaction-time, degradation-level-time, latency-bound-overflow, level-within, reaction-within, reaction-unbudgeted, declared-not-charged, budget-rule, chain-latency, chain-sampling-feasibility, sync-budget, sync-feasibility, jitter-feasibility, rate-mismatch, derivable-rate, min-rate-mismatch, derivable-min-rate, derived-rate-hierarchy, rate-hierarchy (merged), drop-tightness (merged), period-range, response-blocking, lifespan-age, dwell-expiry, supervised-fit, supervised-early, supervised-executor-long-callback, criticality-mismatch, derivable-criticality, link-unsourced, link-measured-exceeds |
| V | when-field-unknown, commands-field-unknown, dwell-param, max-age-param, deadline-unresolved, node-identity-unknown, integrity-unknown, manifest-args |
| M | manifest-parse, deprecated-spelling, deviation-error, deviation-stale, lock-drift, lock-mismatch, measured-unsupervised, realization-unstated, realization-unusable, realization-overridden, supervised-unlowered |

The resolver's R rules run over the merged graph of a whole launch tree,
which the per-manifest `Manifest` type cannot express, so this crate does
not yet cover them. The step is mechanical: the same base relations,
extracted from `ManifestIndex` instead of one `Manifest`. It is left until
the merged index has a stable public shape outside play_launch.
