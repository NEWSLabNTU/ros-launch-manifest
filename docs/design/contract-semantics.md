# Design proposal: a formal definition of the contract language

Status: draft for review. Section 2.3's principle, the `Design` kind, the key definitions in section 4.3 and the split of a link's transport (K11, section 7) are decided (2026-12-10); stage F0 is closed.
Grounded in ros-launch-manifest v0.3.36. Companion to [grammar-schema.md](grammar-schema.md), which makes the grammar's shape declarative; this document defines what a contract means.

## 1. Summary

A contract's meaning lives today in checker code and in prose. The code is in two repositories: rlm's `check` crate (`check/src/rules/*.rs`, 21 per-manifest rules) and play_launch's resolver (`ros-launch-resolve/resolve/src/ros/`, about 70 rule ids over the merged graph, the whole safety layer among them: `fault-reaction-time`, `degradation-level-time`, `chain-latency`, `independence-violated`, `arbiter-bypass`, the `supervised-*` and `realization-*` rules). The prose is `docs/contract-theory.md`. Several implementations read the same key, and some read it differently (section 5.3).

This proposal starts from the language's primitives and the principles already decided for it (section 2), defines each layer over those primitives (sections 3 and 4), and makes the definitions normative: a conformance suite every implementation runs, and a register of disagreements that is closed by fixing the implementation or amending the definition (section 5).

## 2. Primitives and principles

Everything later in this document is stated in terms of this section. Nothing here is new except 2.3 and the amendments in 2.4; the rest is cited from the documents that decided it.

### 2.1 Primitives

**Entities.** The things a contract names: node, endpoint (`pub`, `sub`, `srv`, `cli` of a node), topic, service, action, path (a node's trigger-to-output, or an event chain across nodes), timer, mode, capability, hazard, link, and the scope (one manifest's part of the launch tree). The contract's structure is a set of relations over them:

```
node(N).            pub(N, E, T).       sub(N, E, T).       srv(N, E, S).     cli(N, E, S).
topic(T).           service(S, Type).   path(P, Trig, Out). hop(P, I, Step).  timer(N, E, Period).
mode(M).            transition(M, M2).  hazard(H).          capability(C).    link(L, From, To).
value(Entity, Key, V, Kind).            cond(Entity, Formula).
```

A name in a contract is well-formed iff it denotes an entity in these relations (a `trigger` an endpoint, `transitions[].to` a mode, `requires[].lost` a capability, `$(let x)` a `let`). Name resolution is nothing more than that, so it needs no environment of its own.

**Events.** A run of the system is a timed trace σ, a set of events each with a time: `pub(N, E, T, m, t)`, the publish of `m` on topic `T` by publisher `E` of node `N`, with `stamp(m)` (the publisher is part of the event because 4.3 judges an origin's `source_latency`, a publisher's `min_rate` and `max_rate`, and the `repetition` and `insertion` fault classes per publisher; `publish(m)` is the instant of `m`'s one `pub` event); `create(N, E, i, t)`, the instant the node's call that creates instance `i` of endpoint `E` returns successfully (an endpoint with `count` above 1 has several instances, each created by its own call; `i` tells them apart, counting from 0 in creation order); `spin(N, t)`, the instant node `N`'s executor first spins (the middleware's local reader or writer exists then; matching with a peer comes later, and the target's discovery allowance covers that wait); `recv(N, E, m, t)`, the arrival of `m` at endpoint `E`; `take(N, E, i, m, t)`, the instant `N`'s code takes `m` from instance `i` of `E`, which can be well after `recv`, or never when a queue that keeps only the latest samples overwrites it; `start(N, cb, t)` and `end(N, cb, t)`; `mode(M, t)`, the system entering level M (before the first `mode` event no level is entered and the base contract is current: every path not restricted by `in_mode` is active); `fault(h, t)`, `detect(h, t)` and `react(h, t)`. Every runtime meaning in section 4 is a formula over σ.

**Value kinds.** Every value a contract carries has one kind, which states where it comes from:

| Kind | Source | Examples | Written in |
|---|---|---|---|
| Requirement | The user's goal | `max_latency`, `ftti`, a subscriber's `max_outage` and `availability`, a topic's `lossless`, a subscriber's `min_rate`, a link's designed transport bound | The contract |
| Design, system | A choice the user made to reach the goals, the same on every target | A timer's period, QoS, a mode's dwell, a publisher's `min_rate`, transitions | The contract |
| Design, realization | A choice made for one target | A budget, a priority assignment, a reservation, CPUs, a supervision mechanism | The target's platform file (`realization:`, `overrides:`) |
| Fact, target | Measurement or the platform of one target | Execution time, timer jitter, measured loss and transport, a link's clock, the discovery allowance, the CPUs, the RTOS tick | The target's platform file (`resources:`, `measured:`) |
| Fact, plant | Physics of the controlled system | Deceleration, jerk | The contract, through an extension (section 7, question 5) |
| Consequence | Computed from the others | A topic's rate, a route's cost, criticality from hazards | Nowhere: derived |
| Meta | About the file, not the system | `rlm:`, `use:` | The contract |

Requirement and Design together are the **designed constraints**. The contract is platform-agnostic: nano-ros builds one contract into images for Zephyr, FreeRTOS, NuttX and several boards, and play_launch runs it on Linux, so nothing in it may hold for one target only. What varies with the target lives in that target's platform file, which play_launch phase 107 already made the home of `realization:`.

### 2.2 Principles already decided

| Principle | Decided in | What it fixes here |
|---|---|---|
| A contract states what the code does and what it must achieve; anything computable from those is derived, never written | play_launch `docs/design/contract-primitives.md` | The Consequence kind. Amended by 2.4 (1) |
| A configured number is read from the launch tree (`$(param …)`, the read form); a required number is written in the contract and the parameter is checked against it | [contract-values.md](contract-values.md) | Where a Design value's number comes from versus a Requirement's |
| The SystemModel carries only what every realizer reads with the same meaning | [../model-boundary.md](../model-boundary.md) | Which kinds reach the model |
| A best-effort link's transport is a measured bound with its source, checked against runs | [links.md](links.md) | Amended by 2.4 (2) |
| A meaning is stated once, in rlm; play_launch and nano-ros follow | play_launch phase 103 | Why the definitions live here and are normative |

### 2.3 The principle: designed constraints fitted to goals, within facts

The user chooses the designed constraints and tunes them toward the goals; the facts are limits nobody changes by editing the contract. So:

1. A designed constraint is accepted as written, in the unit the user thinks in. The checker never silently relaxes it.
2. The checker's question is whether the designed constraints fit inside the facts. When they do not, the finding names the limiting fact AND the constraints that could move, with the amount where the arithmetic gives one: "`max_latency: 40 ms` is below the 50 ms the 20 Hz timer on `lidar` adds; raise the timer to 25 Hz or more, or the bound to 50 ms or more".
3. A fact is never overridden by a constraint, and no checker constant stands in for a missing fact. A missing fact makes the finding *unverified*; it is never filled with a default.
4. Where a constraint and a fact are in different units (count against time, deterministic against statistical), the conversion uses facts, and it is refused when the facts it needs are missing.
5. One kind per key, stated in the schema. Where one quantity has both a designed bound and a measured value, they are two keys, so a measurement never overwrites the intent.
6. A verdict is per target. The checker judges the contract with ONE target's facts and realization, from that target's platform file, and every finding names the target. The same contract can fit one board and misfit another; without a platform file every finding that needs a target fact is *unverified*.

Designed constraints are written first and facts arrive later, so the same contract is judged several times and its findings change as it moves along. Each finding has one of four classes, kept apart in the output, and says which facts it was judged with:

| Class | Meaning | What the user can do |
|---|---|---|
| Unverified | A designed constraint has no fact to judge it by yet | Measure, or state the platform; the finding names what is missing |
| Design misfit | The facts allow the goal; the design choices do not reach it | Change a design choice; the finding gives the choice and the amount |
| Infeasible | No design choice within the facts reaches the goal | Change the goal, or change the system so the facts move |
| Fact against design | A measured fact contradicts a designed value | Fix the implementation, or revise the designed value from the evidence |

Each class is per target (rule 6): "design misfit on `nucleo_f767zi`" says nothing about `native_sim` or Linux.

Example. The designer sets, in the contract, the transport bound of the link between the planner's host and the vehicle controller to 5 ms, because the control chain's 50 ms `max_latency` is budgeted with it. Early on the checker reports the bound *unverified* and the chain fitting with it. At evaluation a run on the vehicle's board measures the link at 12 ms in the worst case, recorded in that board's platform file. The measurement is a Fact beside the Requirement, not over it, and holds for that board only; and for that target the checker reports *fact against design* for the link and *design misfit* for the chain, 7 ms over. The designer chooses: a faster transport (change the facts), 7 ms found elsewhere in the chain (change the design), or a looser chain bound (change the goal).

rlm works this way already in one place: `chain-sampling-feasibility` reports when a chain's timer crossings alone exceed its `max_latency`, naming the timers.

### 2.4 What this amends

1. **contract-primitives.md** called "what the code does" a fact. A timer's period, QoS and a reservation are what the code was *designed* to do: they are Design. Fact keeps only what is measured or given by the platform and physics. The rule that consequences are derived is unchanged. Contract-values' read form is how a Design value's number is taken from the configuration; its check form is how a Requirement is held against a parameter.
2. **links.md** made a best-effort link's measured bound the only thing the contract states. The measured bound stays a Fact, sourced and checked against runs as links.md decided; beside it the designer may state the transport the design was budgeted with, as a Requirement. Today `links.<n>.max_transport` holds both (K11); the split puts the designed bound in the contract and the measurement in each target's platform file (section 7, decision 4).

## 3. Syntax: the lexical and structural layers

**L1, lexical.** YAML is the outer syntax. Inside scalars rlm accepts a few small context-free languages; each has an EBNF grammar in [lexical.md](lexical.md), extracted from the code that reads it (`types/src/duration.rs`, `parse.rs`, `values.rs`, `subst.rs`, `cond.rs`, `types.rs`, and rlx's `lexer.rs` and `parser.rs`), and held by a grammar fuzzer. In outline:

```ebnf
number       = ( digits , [ "." , { digit } ] | "." , digits ) , [ exponent ] ;    (* YAML 1.2 float, no sign *)
quantity     = ows , [ "+" | "-" ] , number , { aws } , unit-word , ows ;         (* ASCII inside *)
duration     = quantity ;     (* unit: ns | us | ms | s | min | h; 12ms, 1.5 s *)
rate         = quantity ;     (* unit: Hz | kHz; 100Hz *)
ratio        = ows , count , ows , "/" , ows , count , ows ;                         (* miss: 2 / 10 *)

(* A quantity or count scalar containing "$(", and every entry of let: *)
value        = term , { ( "+" | "-" ) , term } ;
term         = factor , { ( "*" | "/" ) , factor } ;
factor       = [ "-" ] , number , [ unit ] | param-ref , [ unit ] | var-ref , [ unit ]
             | let-ref | "(" , value , ")" ;
param-ref    = "$(" , "param" , [ node ] , pname , ")" ;        (* words separated by whitespace *)
var-ref      = "$(var " , config-name , [ " @" , node ] , ")" ;   (* config-name: stock launch's *)
let-ref      = "$(" , "let" , pname , ")" ;                     (* takes no unit *)
unit         = unit-symbol , [ power ] , { ( "*" | "/" ) , unit-symbol , [ power ] } ;   (* m/s^2 *)
power        = "^" , [ "-" ] , digits ;

(* if: / unless:, after $(var …) substitution; total: text outside the grammar is true iff it is "true" *)
or-expr      = and-expr , { "or" , and-expr } ;
and-expr     = atom , { "and" , atom } ;
atom         = "(" , or-expr , ")" | word , [ ( "==" | "!=" ) , word ] ;   (* word: quoted, or bare *)
```

`unit-symbol` is one symbol of rlx's unit table (`rlx/src/units.rs`); a reference's unit rule is 4.1's. A predicate (`when:`, a mode's `commands`) is a YAML map `{ field: <dotted path>, <op>: <constant> }` with exactly one `op` of `equals, not_equals, lt, le, gt, ge`; the constant is typed by YAML, an upper-case name is a message constant, and a constant containing `$(` is a value expression of any dimension. Predicates are not combined: capabilities group them (`all_of`, `{ of, when }`), and a transition's `guard.holds` names a capability. The rlx extension language's grammar is lexical.md section 6. lexical.md section 7 lists where the code disagreed with itself and how each was settled; D6 (one number and unit grammar) and D10 (one launch-configuration name) were decided in v0.3.39.

**L2, structural.** The companion schema defines a regular tree grammar G (contexts, keys, forms); a contract is structurally valid iff its YAML tree is in L(G). The schema is also where each key's dimension (`quantity: <dim>`) and kind (2.1) are stated, once. Everything below is stated over the syntax tree, never over raw YAML.

## 4. Meaning: the static and dynamic layers

### 4.1 L3, static: typing

Two judgments, both read off the schema.

Dimension, `⊢ v : D`, with rlx's dimensions (`rlx/src/dim.rs`):

```
          q = n u     dim(u) = D                    let(x) has dimension D
 (Q)   ─────────────────────────────       (Let) ─────────────────────────
            ⊢ q : D                                 ⊢ $(let x) : D

          dim(u) = D                               key expects count
 (Ref) ──────────────────────────────      (Cnt) ──────────────────────────
         ⊢ $(param p) u : D                       ⊢ $(param p) : count

            ⊢ v : D     expect(ctx, k) = D
 (Key) ───────────────────────────────────────
            ⊢ ctx.k = v  ok
```

`(Ref)`: a parameter carries no unit, so a reference is written with one; `(Cnt)` exempts counts. A predicate constant is typed `any` and compared in SI units, since a message field's dimension is not known to the grammar.

Kind, `⊢ ctx.k : K` (2.1). One key's kind depends on position: `min_rate` and `max_rate` are Design under `pub` and Requirement under `sub`. A written Consequence key (`topics.rate`, `nodes.criticality`) is an assertion: it is compared with the derived value, a mismatch is reported with the derivation, and it is never an input to any rule.

### 4.2 L3, static: the rules as relations

Every checker rule, in rlm's `check` crate and in play_launch's resolver alike, is a set of Datalog clauses over the relations of 2.1. Three examples:

```prolog
% wiring: every endpoint on a path is wired by a topic.
unwired(P, N, E) :- hop(P, _, endpoint(N, E)), \+ wired(N, E).
wired(N, E) :- pub(N, E, _).
wired(N, E) :- sub(N, E, _).

% causal_dag: the causal graph, without sampled edges, is acyclic.
reach(X, Y) :- causal_edge(X, Y).
reach(X, Z) :- reach(X, Y), causal_edge(Y, Z).
cycle(X)    :- reach(X, X).

% service_wiring: every client has a matching server.
orphan_client(N, E, S) :- cli(N, E, S), \+ srv(_, _, S).
```

The class of a rule decides its formalism:

| Class | Formalism | rlm `check` rules (the resolver's are classified at F3) |
|---|---|---|
| Pure relational | Datalog with stratified negation | `wiring`, `endpoint_unique`, `endpoint_topic`, `service_wiring`, `service_type`, `dangling_entity`, `causal_dag`, `explicit_trigger`, `once_durability`, `state_consistency` |
| Relational with linear arithmetic | Datalog with aggregates and comparisons | `rate_hierarchy`, `scope_budget`, `jitter_range`, `outage_tightness`, `transmission`, `sync_feasibility`, `queue_drain_rate`, `links` |
| Compatibility table | A finite relation (the DDS request/offer matrix) joined with the graph | `qos_compat`, `qos_match` |
| Satisfiability | Propositional SAT over `if:` / `unless:` | `satisfiability` |

A rule judging designed constraints against facts emits a finding in one of 2.3's classes. The clauses are implemented a second time in a Rust Datalog engine (`ascent`, which has aggregates; `crepe` and `datafrog` are smaller) in a test crate, as the oracle of section 5.2. It answers accept or refuse per rule; the checker keeps its diagnostics.

### 4.3 L4, dynamic

A contract C = (A, G) denotes two sets of traces, its assumption and its guarantee; a component satisfies C iff its traces within A lie within G. Refinement (C' refines C iff A ⊆ A' and G' ⊆ G) and series, parallel and periodic composition are the standard assume-guarantee operators; the composition rules in `contract-theory.md` become theorems to be shown sound against the definitions below (stage F5).

Each timing key has one definition, here and nowhere else. The static rule, the runtime monitor (its metric temporal logic form) and the conformance case are all derived from it.

| Key | Kind | Meaning over σ |
|---|---|---|
| `sub.max_latency` (since v0.3.48) | Requirement | ∀ take(N, E, i, m, t): t − publish(m) ≤ max_latency for the take to be **on time**; a sample taken later counts as lost. One hop, publish to take. Where the link's clocks are not synchronised only arrivals can be timed: every take counts as on time, and `max_latency` is judged statically only (`link-exceeds-latency`: the link's `max_transport` ≤ it). It replaces the data age bound `max_age` (register K35) |
| `sub.max_outage` (since v0.3.48) | Requirement | On the receiver's own monotonic clock, no interval with no on-time take accrues more than max_outage. The clock starts when the subscription is **created** (`create(N, E, i, t)`, 2.1; each instance from its own), not at its first take, so a missing first sample counts; the target's platform file may state `discovery: { allowance }`, added to the FIRST interval only (creation to the first on-time take); with none stated the first interval is judged from creation, strictly, and a publisher that never appears is still charged. Outage **accrues only while the publisher is expected to send**, which is the contract's mode, not liveness: while the current mode's contract has a path publishing the topic active. A dead or hung publisher still accrues outage, because that silence is what `max_outage` exists to catch; outside such modes nothing accrues. Topics whose publishers are all `aperiodic`, `once`, or external with no rate are refused statically (`outage-aperiodic`), so at run time every judged topic has an expected rate. A silence (liveness) bound by definition: a breach is always a finding. A fault **reaction** happens only where `fault_reaction` is stated (register K16 stands). The data age at the consumer is at most `max_publish_age + max_latency + max_outage` |
| `sub.max_publish_age` (since v0.3.55) | Requirement | For every sample the subscriber takes, the time from the instant its data describes (where its `header.stamp` starts, by the stamp convention: an input-triggered path copies its causal input's stamp, a timer, once or aperiodic path stamps its own output) to its publication on the subscriber's topic is at most max_publish_age. It names no source and is judged on the launch tree that binds the subscriber: the composed bound is the origin's `source_latency` (a timer or once origin with none: its path's `max_latency`; an aperiodic or external one with none: unbounded) plus, per forwarding path, the hop's `max_latency` (the link's `max_transport` where the subscriber states none) and the path's `max_latency`, the worst over a topic's publishers and a path's causal inputs (register K38). The three spans `max_publish_age`, `max_latency` and `max_outage` are disjoint, so the data age stays derived. Monitored as its spans: `source_latency` at the origin on its own clock, each hop by its own monitors |
| `pub.source_latency`, `topics.external.source_latency` (since v0.3.55) | Fact | The most time from the instant a published sample's data describes to its publication, at an origin: a publisher one of whose producing paths stamps its own output, or an external producer. On a publisher whose producing paths all copy an input's stamp it states nothing and is refused (`source-latency-forwarder`) |
| down-time (since v0.3.48) | Consequence | For one subscriber, the time the current gap spends beyond `max_outage`: from the instant the gap (from creation, or the last on-time take) has accrued more than `max_outage` (plus the allowance in the first gap) until the next on-time take, counting only time that accrues. So a subscriber is down exactly while it is in breach of `max_outage`; the instant is the accrued one, as for an `outages` episode, not the gap's start plus `max_outage` on the clock, which differ when the gap crosses a mode where nothing accrues |
| `sub.availability { min, over }` (since v0.3.48) | Requirement | In **every** window of length `over` (sliding), measured from the subscription's creation: down-time ≤ (1 − min) · over. A breach can be reported as soon as a window's down-time exceeds the budget, before the window ends. Requires `max_outage`. Proven at build time only against a stated link loss and outage model; otherwise reported as monitored, not proven (`availability-unproven`) |
| `sub.outages { max, in }` (since v0.3.55, rlm #38) | Requirement | An **outage episode** is a gap between on-time takes, on the receiver's monotonic clock, longer than the topic's **nominal gap**: the longest gap a healthy topic shows at the receiver: the fastest producing timer's period plus its release jitter (a target fact, `measured.timers`), plus the subscriber's `max_latency`, `min_i (T_i + J_i) + max_latency`. Not the inverse of the summed rates: two timers in phase publish together. A topic's written `rate` is a consequence, never an input (K10), so it gives no nominal gap. If a producing timer's jitter is unstated, or the subscriber states no `max_latency`, the bound is not judged (`outages-unverified`, reported once), never filled with a constant (2.3 rule 3, K12). It starts at the instant the gap has accrued more than the nominal gap; as for `max_outage`, the first gap runs from the subscription's creation and adds the discovery allowance, and time accrues only while the mode has a path publishing the topic. In **every** half-open window `[s, s + in)`, at most `max` episodes start. `max_outage` bounds each episode's length, this key how often episodes begin: per-hop `max_outage` alone does not compose along a chain, since hops can take turns being silent (proof-plan.md, decision 2); with both, silence and availability compose (the theorem is rlm #36). Refused on a topic with no nominal gap (`outage-aperiodic`). Proven at build time only against a stated link loss and outage-frequency model; otherwise reported as monitored, not proven (`outages-unproven`) |
| `topics.lossless` (since v0.3.48) | Requirement | No sample of the topic is settled as lost at any subscriber: every publish is taken, within the subscriber's `max_latency`. A sample published at tp is settled at a subscriber at tp + that subscriber's own `max_latency`: taken on time by then, it is delivered; otherwise it is lost (a later take is late, and late counts as lost). A subscriber that states no `max_latency` is not judged (`lossless-unverified`, reported once per subscription), never given a constant bound (2.3 rule 3). A sample published inside the target's discovery allowance (from the subscription's creation) may precede the match and is not charged, as the first `max_outage` interval is not. Monitored at run time (any loss is a violation) and checked statically against the `loss` bound of each subscriber's link (`lossless-unbounded-link`) |
| `links.<n>.loss { max, in }` (since v0.3.48) | Fact | Across the link, at most `max` of any `in` consecutive messages are lost: the weakly-hard (m, k) form |
| `topics.depends_on` (since v0.3.48) | Fact | A sample of the topic is usable only after the latest sample of the named topic. Static: the topic exists (`depends-on-unknown`) and the relation has no cycle (`depends-on-cycle`). Reassembly is the application's |
| `count`, `created` on an endpoint (since v0.3.48) | Fact | The node's code creates this endpoint, the same (kind, type, name), `count` times (absent: 1, at least 1). `created: init` (the default): exactly `count` exist at the node's first spin, `spin(N, t)`: the instances created by then are 0 to `count` − 1; `created: deferred`: at most `count` are created in all, any of them after the first spin: every instance has an index below `count`. Every key judged at a subscriber (`max_outage`, `availability`, `outages`, `lossless`) is judged per instance: each instance's first gap runs from its own creation and only its own takes count, so a dead instance is not hidden by a live one. Enforced by a consumer that can count the code's creations (a census at build time, a creation hook at run time): an over-count and, for `init`, an under-count are refused (register K36) |
| `sub.max_age` | Superseded (v0.3.48) | Refused; it was ∀ recv(N, E, m, t): t − stamp(m) ≤ max_age, the data age at one subscriber. Its two halves are `max_latency` and `max_outage` (register K35) |
| `paths.max_latency` (event chain) | Requirement | For every chain instance from an input change at t₀ to t₁: t₁ − t₀ ≤ max_latency, where t₁ depends on the chain's `route` (amended v0.3.54, register K37). `latest` (the default): t₁ is the first time by which every route from the input has delivered an output reflecting the change, the latest of the routes' first outputs. `earliest`: t₁ is the first output reflecting the change along any route. A `sync:` path waits for its matched set under either reading. Worst-case reaction time: what the derivation computes on the selected route, charging a full period per timer boundary (composition-proofs.md theorem 3). End-to-end data age is a different requirement, not a second reading of this one: at a subscriber it is bounded by `max_publish_age + max_latency + max_outage` |
| `event_chains.route` (since v0.3.54) | Requirement | Which t₁ the chain's `max_latency` and `max_jitter` are stated over, `earliest` or `latest` (above). Refused on a node path. Static: the derivation selects the route (`min` or `max` where routes are alternatives); a consumer reports the latest route beside an earliest one it judges (`chain-latest-route`, info). Run time: an output carrying the input's stamp is one route's delivery; under `earliest` only the first per stamp is judged |
| `paths.in_mode` (since v0.3.59) | Fact (node path), Requirement (event chain) | On a node path P of node N: P is released only while each named internal mode of N has the stated value; in any other mode no activation of P occurs. On an event chain C: C's `max_latency` and `max_jitter` are stated over the executions in which each named mode has the stated value, so a node path whose `in_mode` gives a named mode another value is on none of C's routes; a mode C does not name constrains nothing (every mode's routes, the reading before the key). Static: the derivation leaves such paths out of C's route graph. Not read by hazard reaction routes or the scheduling derivation, which take every mode's paths (an over-approximation, sound for them) |
| event chain input naming a service (since v0.3.59) | Requirement | t₀ is the take of a request by the service's server; the route continues from the server paths the request triggers, else from the server node's timer paths (a latched request, one period of sampling). The request leg before t₀ is not charged |
| endpoint `if` / `unless` (since v0.3.59) | Meta | An endpoint whose condition is false in a launch configuration is not declared there, with every reference to it; as a node's `if:` |
| `paths.max_jitter` | Requirement | max − min of the chain latencies (over the chain's `route`) over instances ≤ max_jitter |
| `min_rate: f` | Design on `pub`, Requirement on `sub` | In every window of length 1/f + tol, at least one event. `tol` is a Fact: the producer timer's `trigger.timer.jitter` plus the link's transport variation and clock relation, all from the target's platform file. Without those facts the check is unverified (2.3 rule 3), not judged with a default |
| `arrival_curve { rate, burst, min_interarrival }` | Requirement | ∀ s ≤ t: count(s, t) ≤ burst + rate·(t − s), and consecutive arrivals at least `min_interarrival` apart. A network-calculus arrival curve |
| `drop { max: N, in: W, max_consecutive: K }` | Superseded (v0.3.48) | Refused on a topic and an event chain (register K35). It was: in every window of W consecutive messages at most N are lost, and no run of more than K. Loss is stated in time instead: `max_outage` on the subscribers, and for an event chain on its last subscribers, composed over the hops by `outage-tightness`: hop.max_outage + latency(hop → end) ≤ end.max_outage, the latency being the node paths' `max_latency` and the hops' transport along the route |
| `miss { max, in, max_consecutive }` on a path | Requirement | In every window of `in` consecutive activations of the path at most `max` miss their deadline, and no run of more than `max_consecutive`: a deterministic weakly-hard bound (a scheduling property, not a transmission one) |
| `modes.dwell { min, max }` | Design | For every visit to mode M from t_in to t_out: min ≤ t_out − t_in ≤ max (`max` only on a transitional level). An absent `max` is no ceiling: the visit may last indefinitely, never `min` read again as one (register K29) |
| `transitions[].guard.holds` | Design | The mode automaton moves from M to M' only while the guard holds: a timed automaton edge |
| `hazards.ftti` | Requirement | fdti + frti ≤ ftti, where fdti bounds detect − fault and frti bounds react − detect plus settle |
| `fault_reaction.within` | Requirement | ∀ violation at t: a reaction event follows by t + within. The reaction event is the release of the reaction path plus its `max_latency`, so for a timer reaction `within` covers the wait for the next tick too (`consequence::reaction_hop_ms`) |
| `fault_reaction.reaction` | Fact | The path the violation starts, on the subscriber's own node. Either its trigger includes the subscription, and the detection releases it; or it is a timer path, and the node evaluates the subscription on that timer's tick (a watchdog): the violation detected at t releases it by t + one period + the timer's release jitter; or (v0.3.61, register K42) it is an input-triggered path that `reads:` the subscription, and the node evaluates the subscription when the path's own trigger releases it: by t + the read wait (the triggering input's `max_outage`, else its period plus its producers' jitter). That wait is charged to the reaction hop, once; the detection time (fdti) stays the detector's bound. Any other path is never started by the violation (`reaction-unreachable`). v0.3.44, register K34 |
| `safe_state.settle` | Fact | From the reaction, the safe state is reached within settle (or the braking extension's derived time) |
| `links.<n>.max_transport` | Requirement | Each message's publish-to-take time across the link ≤ max_transport |
| platform file `measured.links.<n> { max, n, run }` | Fact, target | The largest publish-to-take time observed over n messages in the named runs on this target. No margin: a margin is a design choice and lives in `max_transport`. `max` > `max_transport` is *fact against design* on this target |
| `paths.<p>.max_latency` (node path) | Requirement | ∀ activation of P: its output publish follows its release within L(P): for an input trigger, from the take of the triggering message to the publish reflecting it; for a timer, from the timer's release. Executor queueing is included (composition-proofs.md A1). This is the term the route sums (theorems 1 to 3) |
| `max_rate: f` | Design on `pub`, Requirement on `sub` | The endpoint's long-run event rate (theorem 4's rate) never exceeds f. For a subscriber, the rate of the topic it takes, derived where the manifest determines it, else written: above f it is overrun whatever the schedule. For a publisher, its own publish rate, which is the topic's only when it is the topic's one publisher. A gap bound from above is `arrival_curve.min_interarrival`, not this key |
| `srv.<e>.max_response` | Requirement | ∀ request the server takes at t: its response is sent by t + max_response. Transport on both legs is the client's link. A route through a blocking call charges request leg + `max_response` (else the request-triggered path's `max_latency`) + response leg. `response-blocking`: a `max_response` under the node's longest mutually exclusive callback cannot hold |
| `cli.<e>.timeout` | Fact | For every request sent at t, either its response is taken by t + timeout, or the client stops waiting at t + timeout and runs `on_timeout`. Absent, the client may wait forever: a reaction route through the call is unbounded (`call-unbounded`) unless its level is supervised |
| `cli.<e>.on_timeout { enters \| reaction }`, `{ retry: { attempts, backoff }, then }` | Fact | What the client does at the timeout: enter a mode, or run an event chain. With `retry`, it sends the request `attempts` times in all, `backoff` apart, then runs `then`. Its failure branch takes `attempts · timeout + (attempts − 1) · backoff` plus the reaction's route, and a route through the call is charged the worse of the success and failure branches. A retry is sound only on an `idempotent` server (`call-retry-not-idempotent`) |
| `sync { policy: exact \| approximate, max_interval }` | Design | The synchroniser emits a set holding one message per input whose stamps lie within `max_interval` of one another (`exact`: equal stamps). An approximate window under the slowest input's period can fail to find any set (`sync-feasibility`). An exact join emits a set only for stamps every input carries, so it is feasible iff the inputs carry the stamp of one source message, whatever their periods (v0.3.61, register K43): judged on the launch tree by a common upstream topic, not by a window |
| `sync { policy: timeout_any, timeout }` | Design | From the first arrival of a set, the synchroniser waits at most `timeout` for the other inputs, then emits what has arrived. A timeout under the slowest input's period always expires before that input can arrive (`sync-feasibility`) |
| `qos.deadline: d` | Design | The DDS deadline period. On a publisher, offered: consecutive publishes on the writer at most d apart. On a subscriber, requested: consecutive takes at most d apart; a miss is reported by DDS (`on_deadline_missed`, the fault class `late`). DDS matches a pair only when offered ≤ requested (`qos-match`) |
| `qos.lease_duration: d` | Design | The DDS liveliness lease. A publisher asserts it is alive at least every d (a publish or an assertion; only `manual_by_topic` can lapse for a silent publisher). A subscriber treats the writer as not alive when no assertion comes within its d: the fault class `omission`. DDS matches a pair only when offered ≤ requested (`qos-match`) |
| `modes.<m>.within` | Requirement | For every hazard h whose walk reaches level m: `□ (fault(h) → ◇_[0, within] in(m))`, charged as detection + each dwelling level waited out above m (its route and its charged dwell) + m's route + its settle (`level-within`). Judged beside `ftti`, not instead of it. A level h skips is not judged for h |
| `<bound>.supervise { reaction \| enters }` | Design | The bound's own definition is checked while the system runs; a miss is detected within the platform mechanism's detection delay and starts the named fallback, whose `reaction` runs or whose level is entered. Statically the overrun case, bound + detection + the fallback's route and settle, must fit the hazard's `ftti`. On a settle, `observes { input, reached }`: the safe state is seen when a message on `input` satisfies the predicate `reached`, and is seen late by at most the input's period plus its transport |

The safety model's keys are judged by relations over the trace as much as by timing (register K26):

- **Fault classes (`hazards.on`).** Per guard topic and its detectors: `omission`, no message for the detector's bound (a reacting subscriber's `max_outage` past its last on-time take, or the lease); `late`, a message taken later than `max_latency`, or a DDS deadline miss; `loss`, a run of lost or late samples longer than `max_outage`, or any loss on a `lossless` topic; `reported`, a message on the guard (a detector's output) satisfying the hazard's `when`, or any message where it states none; `repetition`, a stamp equal to the same publisher's previous one; `resequencing`, an earlier one; `insertion`, a message from a publisher the contract does not name on the topic; `overrun`, a supervised bound missed (never written in `on:`). An omitted `on:` is `FaultKind::DEFAULT`: omission, late, loss, reported and overrun.
- **Predicates (`hazards.when`, `capabilities.when`, `modes.commands`).** `{ field, <op>: c }` holds of a message m iff `m.field <op> c`, the field a dotted path to a scalar, a number compared in SI units, a string by equality, a constant name by its value in the message type. A hazard's `when` is the fault: it occurs at a guard message satisfying it. A capability's `when` loses the capability at a message satisfying it; a value capability is also lost by silence. A level's `commands` hold from its entry plus its settle while it stays active: every message on each named topic satisfies every predicate (`safe-state-violated`).
- **Availability (`modes.requires`).** A capability holds at t while none of its topics is silent past its detector and no `when` holds of its latest message; a redundant group with `m` holds while at least m of its members do. Level M is available at t iff every plain item of its `requires` holds and, where it lists `{ lost }` items, at least one of those is lost.
- **Fallback (`modes.fallback: [l₁, …, lₙ]`).** When M stops being available, the system takes l₁ to lₙ in order, each by its own reaction, skipping a level that is not available; it stays in a level with a dwell for that dwell (`modes.dwell`) unless a transition's guard holds first, and leaves a level without one at once. lₙ is the minimal risk condition and is always available (`requires-lost-at-mrc`).

## 5. Normative: conformance and the register

### 5.1 Who conforms

| Implementation | What it does with a contract |
|---|---|
| rlm `types` | Accepts or refuses (L1, L2) |
| rlm `check` | 21 per-manifest rules (L3) |
| rlm `derive`, `sched` | Consequences (rates, sampling cost, route cost) and scheduling from bounds |
| play_launch resolver | The merged graph's rules (about 70 ids, the safety layer included), the consequence assertions (`rate-mismatch`, `criticality-mismatch`), a port of `sampling_cost` |
| play_launch runtime engine | Runtime monitors (`--enforce-rules`) |
| nano-ros | Sizing, generated code, RTOS realization of bounds |

### 5.2 How the definitions are kept true

One mechanism per layer. Each runs in rlm CI; play_launch and nano-ros run the cases that apply to them at the rlm tag they pin, so a semantic change reaching them fails loudly instead of compiling and meaning something else. A change that alters a verdict changes the suite in the same commit.

| Layer | Written in | Held by |
|---|---|---|
| L1 | [lexical.md](lexical.md) | A grammar fuzzer against the parser helpers: every string the grammar generates parses, every string the parser accepts is in the grammar |
| L2 | The schema | The companion proposal's differential corpus (walker against JSON Schema export) |
| L3 | `docs/semantics/static.md` | The Datalog oracle (4.2) against `check` and the resolver on the corpus (rlm's tests, play_launch, nano-ros, the safety island); for each consequence, a reference computation against `derive` and play_launch's port |
| L4 | `docs/semantics/dynamic.md` | For each key in 4.3, generated traces that satisfy and violate it, run through every monitor of it |

The conformance suite is these cases, versioned with the grammar: contracts and traces with the expected verdict per key and rule. The schema gains one optional key attribute, `semantics: <anchor>`, linking each key to its definition, and the format reference prints the link.

### 5.3 The register

A disagreement between an implementation and a definition goes into one register in rlm (issues labelled `semantics`): the key, the definition, the implementation, the observed behaviour, a failing conformance case. It closes one of two ways: **fix the implementation**, and the case stays in the suite as passing; or **amend the definition**, a recorded design decision under 2.3, with a grammar version bump if users can observe it. A fix that needs a release cycle may be a **recorded deviation**, naming the implementation and the release that removes it; the suite expects that case to fail for that implementation only, until the release, and then fails it. An implementation that silently differs, or a definition edited to match code without a recorded decision, is not allowed.

The register starts with these entries, checked against the code at rlm `43baba7` and play_launch `d77acc68`. Each resolution is conformance to the definition cited.

| # | Key or quantity | As found in the code | Conform to |
|---|---|---|---|
| K1 | `drop` | Three meanings: a deterministic window bound as written; an independent-loss probability in `contract-theory.md`'s composition; a long-run ratio at run time (`drop-rate-runtime`, play_launch `runtime_enforcement/mod.rs` `check_drop_rate`: (published − taken) / published per subscriber, every 256 takes) | 4.3 `drop` |
| K2 | `drop.max_consecutive` | Read into the runtime view (`runtime_enforcement/view.rs`) and checked by nothing | 4.3 `drop`; until then reported as unmonitored |
| K3 | Drop composition | `contract-theory.md` Appendix A gives composition formulas no checker uses | F5: a proved rule, or the appendix marked non-normative |
| K4 | Sampling cost | Two implementations, rlm `derive/src/view.rs` and play_launch `resolve/src/ros/manifest_graph.rs` (`sampling_cost_ms` in both) | One implementation; the L3 reference computation meanwhile |
| K5 | `drop-tightness`, `consistency` | Each split between rlm (one manifest) and play_launch's merge layer (the merged graph) | One clause set; both halves run its cases |
| K6 | Rate tolerance | Undefined; the static comparisons use none | 4.3 `min_rate` |
| K7 | Written consequences | Already conform: the resolver compares a written `topics.rate` and `nodes.criticality` with the derivation (`derivable-rate` / `rate-mismatch`, `derivable-min-rate` / `min-rate-mismatch`, `derivable-criticality` / `criticality-mismatch`, the last an error) | 4.1 kind; recorded so the suite keeps it |
| K8 | `paths.max_latency` | The derivation computes worst-case reaction time; no document says that is the meaning | 4.3 `paths.max_latency` |
| K9 | `pub.min_rate` at run time | The runtime rate rule compares the MEAN rate since the first publish, after 0.5 s, with a strict `<` and no tolerance: a late stall that earlier traffic outweighs goes unreported | 4.3 `min_rate` |
| K10 | Declared rates as input | rlm's `sync_feasibility` reads the declared `topics.rate` and skips without one; the resolver runs the same comparison on the derived rate | 4.1 kind: a written consequence is never an input |
| K11 | `links.<n>.max_transport` | One key holds both the designed bound (kind `Requirement`) and the measured value (`source: { measured }`, required by `link-unsourced`); once measured the intent is gone, and a link measured at 12 ms where 5 ms was designed reads as a 12 ms bound with no finding | 2.4 (2), 4.3 `links.<n>` |
| K12 | Target facts written in the contract | A timer's `jitter` (measured release jitter), and any bound in map form with `source: { measured }` (a link's transport, a path's `max_latency`, a `max_age`) hold for the board they were measured on, yet the contract is read for every target; a nano-ros image for another board inherits them as if they were its own | 2.1 value kinds, 2.3 rule 6 |
| K13 | Unmonitored timing keys | `paths.max_jitter`, `sub.min_rate`, `arrival_curve`, `miss`'s window and `modes.dwell` have a definition and no run-time monitor (found at F4, [dynamic.md](dynamic.md)) | 4.3; a monitor with a trace test, or a recorded static-only decision |
| K14 | `pub.min_rate` at run time, nano-ros | `nr::monitor::check_rate` (monitor.rs:1256-1335) counts publishes over a window of `RATE_CHECK_INTERVAL_US` = 5 s (monitor.rs:426) and fires when fewer than `floor(min_rate · window)` arrived: the mean-rate check K9 removed from play_launch. A 400 ms stall after on-time publishes at 20 Hz passes a 10 Hz bound | 4.3 `min_rate` (a gap of 1/f + tol, unverified without tol); the `k9-*` trace cases run through nano-ros's monitor |
| K15 | Run-time attribution to one endpoint (`pub.min_rate`, `sub.max_age`, `arrival_curve`), play_launch | `rt::rate_gap_bound` (mod.rs:876-901) takes the WEAKEST declared `min_rate` among a topic's publishers and judges every publisher handle on the topic with it (mod.rs:537-545), including publishers that declare no rate or `aperiodic: true`: a stalled 100 Hz publisher beside a 1 Hz one is judged against 1 Hz, and an undeclared publisher's silence is a violation. `rt::check_max_age` ignores the taking subscription (`let _ = sub_handle`, mod.rs:971) and compares one take's age with every declared subscriber's `max_age`. `arrival-curve-runtime` uses the most permissive curve among the topic's subscribers (dyn records this, the register does not), and so does `sub-rate-runtime` (v0.3.40) | 4.3: each definition quantifies over one endpoint's events (`pub_p`, `recv(N, E, …)`) |
| K16 | Fault detection (FDTI) in nano-ros | `nr::ftti_budget::detector` (ftti_budget.rs:458-513) offers as detectors every subscriber with a `max_age`, reacting or not, and every publisher with a `min_rate` (bound `RATE_DETECTION_MS` = 10 s, :94). The field table's `min_rate` row says `min_rate` "never counts as a hazard's detector", and 4.3 takes fdti as the fastest REACTING detector (play_launch's `res::ml::detector_interval_ms` reads only subscribers with a `fault_reaction`). Relatedly `nr::monitor::check_age` reports `silence-runtime` when a subscriber with `max_age` takes nothing for `max_age`; 4.3 defines `max_age` only over receive events | 4.3 `hazards.ftti` and `sub.max_age`; or amend 4.3 to state whether `max_age` implies a liveness bound |
| K17 | Written consequences read as inputs, play_launch resolver | `res::supervision::observation` (supervision.rs:256-262) takes a supervised settle's observation period from the WRITTEN `topics.<t>.rate_hz` only, never the derived rate (a topic with no written rate falls through to `min_rate`). `res::sched_loader::declared_rate_facts` (sched_loader.rs:1168-1180) feeds written `topics.<t>.rate_hz` into `rate_priority_contradictions`, deliberately (play_launch issue #0056). Both read a Consequence as an input | 4.1 (a written consequence is never an input) and K10's `effective_topic_rate`; for the second, a recorded decision if the promise is to stay the subject |
| K18 | `drop-tightness` against theorem 5 | `check::drop_tightness::judge_route`, the one clause set both repositories call, compares the RATIOS `N/W` of hops with different windows; theorem 5 composes counts over a COMMON window. A chain `{ max: 1, in: 10 }` over a hop `{ max: 10, in: 100 }` has equal ratios and no finding, yet the hop may lose 10 consecutive messages. `route_topics` also does not stop at a resampling node (a timer path or a `sync:` path), where theorem 5 says the bound does not compose | composition-proofs.md theorem 5 and its "What this changes" note |
| K19 | Target facts still written in the contract | `links.<n>.clock` is listed in 2.1 as a target fact ("a link's clock") and lives in the contract; no rule reads it. `paths.<p>.min_latency` is a measured best case (`play_launch measure` prints it with "these belong in the CONTRACT", commands/measure.rs:708-724); only `jitter-range` reads it | 2.3 rule 6, as K12 did for `jitter` and `source: { measured }` |
| K20 | Target facts in the SystemModel | `res::ml::fold_measured` folds the resolve target's `measured.timers` into each timer path before `res::model_builder` lowers `timer_jitter_ms`, so the model carries one target's jitter; `nr::ftti_budget::release` reads it for whatever board it builds | model-boundary.md (the model carries only what every realizer reads with the same meaning) and 2.3 rule 6: the model names the target it was resolved for, or nano-ros reads its own target's `measured:` |
| K21 | Unmonitored keys missing from K13 | An event chain's `drop` (`rt::view::ScopePathView` carries no drop; only topics are monitored), a service's `arrival_curve.min_interarrival` (only subscribers are read), and `fault_reaction.within` (K31) have a 4.3 definition and no monitor | 4.3; a monitor with a trace test, or a recorded static-only decision, as K13 |
| K22 | `drop.in` as a time | 4.3 defines `in: 1 s` (converted with the stream's rate); the parser reads `in` only as a count (`types::parse::weakly_hard_count`, parse.rs:4598) | amend 4.3 to the count form, or accept a duration |
| K23 | `max-latency-runtime` without a carried stamp | `rt::check_max_latency` (mod.rs:1067-1145) judges an event chain only when its output carries the input's `header.stamp`; for a chain whose nodes restamp, or that crosses a timer, it judges nothing and says nothing | 2.3 rule 3: report the bound unverified once, as `rate-unverified` and `drop-unmonitored` do |
| K24 | Rows in unreachable contexts | `Exit.holds`, `Exit.to`, `Advance.holds`, `DwellRange.min`, `DwellRange.max` are `Live` rows of contexts whose parent keys are `Removed` since v0.3.36; the format reference prints them as current | delete the rows (or mark them `Removed`) |
| K25 | The table's status and kind columns | (a) `trigger.timer.jitter`, a budget's `source: { measured }` and every `Measured`/`MeasuredTerm` row are deprecated by the parser (`note_deprecated`, parse.rs:1495 and :4260) but `Status::Live`. (b) `links.<n>.max_transport`'s doc still tells the author to state the bound with `source: { measured: … }`. (c) `Kind` has no `Design`, although 2.1 decides it and 2.3 rule 5 puts the kind in the schema; consequently QoS, triggers, `sync`, `concurrency`, a publisher's rates are `Fact`, and `modes.dwell`, `modes.transitions` are `Requirement` and `guard.holds` `Fact` where 4.3 says Design | 2.1, 2.3 rule 5, section 7 decision 4 |
| K26 | Judged keys with no definition | Rules or monitors judge these and no document defines them over σ or over the relations: `max_rate`, `max_response`, `cli.timeout`/`on_timeout`/`retry`, `sync.max_interval`, `sync.timeout`, `qos.deadline`, `qos.lease_duration`, `hazards.on` (the fault classes), `hazards.when`/`capabilities.when`/`modes.commands` (predicates over messages), `modes.requires`, `modes.fallback`, `modes.within`, a budget's and a settle's `supervise`, and a node path's `max_latency` (defined only in composition-proofs.md's notation) | 4.3 (or static.md for the relational ones): a definition, then a conformance case |
| K27 | Keys read by nothing | `version` (manifest root; `rlm:` superseded it) and `topics.<t>.external.on_silence.after` (only its presence is tested, view.rs:845-849; the duration is never compared with anything) | delete, or write the rule each waits for |
| K28 | Hazard detection without a stated detector, play_launch | `rt` judges a guard silent after `(median_gap · 10).max(50 ms)` when no reacting subscriber states `max_age` or `lease_duration` (mod.rs:1976-1978): a checker constant standing in for a missing fact | 2.3 rule 3: the detection is unverified without a detector, as `check` already says statically |
| K29 | `modes.dwell` at run time | `rt::tick_levels` (mod.rs:1833-1870) fires `dwell-runtime` when the OBSERVER's level has been active past `max`, but the observer enters and leaves levels only on availability and exits (`rt::recheck_modes`, mod.rs:1593, 1617, 1643): it never moves to the next level when the dwell ends, nor observes the system doing so. Every fall to a dwelling level whose mode is not back within `max` is reported, whatever the system did. An absent `max` is read as `min` (`view::from_model`, `max_ms.unwrap_or(duration_ms)`), which 4.3 does not say | dyn's formula over the system's `leave(M)`; 4.3 to state what an absent `max` means |
| K30 | `transitions[].guard.holds` at run time | dyn lists the levels observer as its monitor, but the observer infers levels from availability and never sees a `move(M, M')`, so `□ (move(M, M') → holds(guard))` is not judged; it follows only an exit whose target lies in some fallback sequence (view.rs:874-882), not a downward transition or an exit out of every sequence | dyn: mark it unmonitored (K13) or observe the system's mode |
| K31 | `fault_reaction.within` at run time | dyn names `hazard-reaction` as its monitor; `rt` never reads `within` (`rt::reaction_of` judges `react + settle` against `ftti`) | correct dyn and add it to K13, or monitor it |
| K32 | `link-unsourced` and a configuration bound | Section 7 decision 4 says a link whose transport a target's configuration guarantees "states that in the same file instead of a measurement", and `link-unsourced` fires only on a best-effort link; `Measured` has no such form (`deny_unknown_fields`), and `check::links::judge_links_on_target` fires on every link without a measurement | section 7 decision 4 |
| K33 | `measured.paths` and `measured.ages` | Parsed (`types::measured::Measured`), read only by `is_empty`, and written by nothing (`play_launch measure` writes `links` and `timers`). The *fact against design* finding for a path's response or a subscriber's age, which 2.3 promises, does not exist | 2.3 (the four finding classes), or remove the two sections until a rule reads them |
| K34 | `fault_reaction.reaction` | play_launch's `reaction-unreachable` (`manifest_loader.rs`, the per-subscriber check) refuses a reaction path whose trigger does not include the subscription, so a watchdog that detects on its timer (Autoware 2.1.0: `vehicle_cmd_gate`'s heartbeat check on its 10 Hz timer, `mrm_handler`'s availability timeout) can only be written as an input-triggered path, a false nominal edge with the tick folded into `max_latency` by hand. The walk takes the named path but charges no tick; `reaction-within` compares `within` with `max_latency` alone | 4.3 `fault_reaction.reaction`, amended (v0.3.44): a timer path is a polled reaction; `consequence::reaction_start` and `reaction_hop_ms` |
| K35 | `drop`, `max_age` (nano-ros #6880) | A loss bound counted in messages depends on the publisher's rate, and `max_age` mixed one hop's latency with the silence between samples; neither could be enforced or monitored without the other's facts | 4.3 amended (v0.3.48): `max_latency`, `max_outage`, `availability`, `lossless`, `depends_on`, a link's `loss`; `drop` and `max_age` refused, `outage-tightness` in place of `drop-tightness` |
| K36 | an endpoint the code creates more than once (nano-ros #7030) | A contract entry was one endpoint created once before the first spin, so a node whose code creates the same subscription from two helpers (upstream Autoware `control_command_gate`) could state neither one entry, which a consumer refused as an over-count, nor two, which is a duplicate (kind, type, name) | 4.3 amended (v0.3.48): `count` and `created` on an endpoint |
| K37 | `paths.max_latency` (event chain) on alternative routes (autoware-contract #119) | 4.3 defined t₁ as the FIRST output reflecting the change, and the derivation charged the latest route at an unsynchronised fan-in (composition-proofs.md theorem 3(b): an upper bound, not tight). A requirement about the first reflection (the first trajectory that obeys a velocity limit) was judged on the slowest route, and one about full propagation had no definition saying so | 4.3 amended (v0.3.54): `event_chains.route`, `latest` (the default, what the derivation computed) or `earliest` |
| K38 | data age from a source the consumer cannot name (rlm #23) | A consumer's freshness requirement could not be written: `max_age` was refused in v0.3.48 for mixing two spans, and `max_latency + max_outage` covers only the last hop, so the age a sample already has when it is published (a driver's capture to publish, every forwarding hop upstream) was in no key. An event chain could not carry it either: it names its start, and an EKF's IMU topic differs per vehicle | 4.3 amended (v0.3.55): `sub.max_publish_age` (requirement) and `source_latency` (fact) on an origin's publisher or an external producer; the age splits into three disjoint spans
| K40 | an event chain on a route that exists in one node-internal mode only (autoware-contract #122) | A node that publishes one output from two paths, each running in one of its internal modes (Autoware's vehicle_cmd_gate: `forward_auto` in AUTO, `forward_external` in EXTERNAL), put both on every chain's routes, so a chain stated for autonomous driving was judged on the EXTERNAL route (992 ms through the external command's 990 ms outage against a 40 ms bound); `if:` is a launch condition and `modes:` are system fallback modes, neither a node's run-time mode | 4.3 amended (v0.3.59): `paths.in_mode` on a node path (fact) and an event chain (the modes it is judged at) |
| K41 | an event chain whose stimulus is a service request (autoware-contract #121) | An event chain named topics only, so a requirement from a request (the AD API's MRM request to the MRM state) had no route: its only topic effect was a message on `/diagnostics`, which every node publishes | 4.3 amended (v0.3.59): an event chain's input may name a service; t₀ is the server's take of the request |
| K42 | `fault_reaction.reaction` by a path that reads the input (autoware-contract #123) | A node that checks a polled queue in another input's callback (Autoware's distortion corrector drains its twist and IMU queues in the cloud callback) could name neither that callback (not triggered by the subscription, not a timer) nor a path triggered by the sampled subscription without a false nominal edge (`sampled-triggering`); a second path reading the queue is `reads-queue-shared` | 4.3 `fault_reaction.reaction` amended (v0.3.61): an input-triggered path that `reads:` the subscription is a reaction, released at its next trigger; `consequence::ReactionStart::Read`, `reaction_hop_reading_ms` |
| K43 | `sync-feasibility` on an exact join (autoware-contract #124) | The window test (the window spans the slowest input's period) was applied to `exact` as to `approximate`, so an exact join of a scan and the cloud it was cut from (Autoware's laserscan-based grid, `max_interval: 0ms`) was reported as a window that can never span a 10 Hz input, while it matches every period by construction; and an exact join of independent streams was not reported at all once its window was written wide | 4.3 `sync` amended (v0.3.61): an exact join is feasible iff its inputs carry one source message's stamp |
| K44 | `args.<n>.default` (autoware-contract #34) | Not in the grammar, accepted in silence and applied nowhere: a contract could state a default that never took effect | Refused since v0.3.61; `args.<n>` is a closed map (`type`, `choices`) |
| K45 | a launch file included N times (design issue 62, autoware-contract #29) | Its one contract is bound to every include, but a node key could not read the include's argument, so a node named `topic_state_monitor_$(var node_name_suffix)` could be declared only in the parent's contract, once per include, with absolute keys | Node keys take `$(var)` since v0.3.61, as topic, service and action keys since v0.3.59 |
| K39 | silence along a chain (rlm #38, proof-plan.md decision 2) | Per-hop `max_outage` bounds each silence's length but not how often silences begin, so two hops can take turns being silent and the end of a chain stays silent without bound; `outage-tightness` was a necessary check only, and a chain's silence and `availability` had no sufficient condition | 4.3 amended (v0.3.55): `sub.outages { max, in }`, how many outage episodes may start in any window |

### 5.4 Register status

| # | Status |
|---|---|
| K1 | Fixed (play_launch, rlm v0.3.37): the run-time monitor judges the window bound per subscription; `contract-theory.md` Appendix A marked non-normative. Cases `k1-*` (v0.3.40) Superseded (v0.3.48): `drop` is refused, K35; its cases are retired |
| K2 | Fixed (play_launch): `drop-consecutive-runtime`. Cases `k2-*` (v0.3.40) Superseded (v0.3.48): K35; the cases are retired |
| K3 | Closed: Appendix A is an estimator, non-normative; the sound composition is [composition-proofs.md](composition-proofs.md) theorem 5 |
| K4 | Fixed (v0.3.37): `types::consequence::sampling_cost_ms`, called by `derive` and the resolver. A quantity, not a verdict, so no suite case: the function's own tests and the resolver's critical-path test (`manifest_graph.rs`, sampling term) hold it |
| K5 | `drop-tightness`: one clause set, `check::rules::drop_tightness::judge_route` (v0.3.38), with theorem 5's sum clause. `consistency` stays the consumer's alone (rlm registers no rule of that id), so there is no split left Superseded (v0.3.48): the clause set is `outage_tightness::judge_hop`, K35 |
| K6 | Closed with K9: the tolerance is a target fact; without one the bound is unverified |
| K7 | Conforms; kept as suite cases |
| K8 | Closed: 4.3 defines it; composition-proofs.md theorems 1 to 3 prove the derivation sound |
| K9 | Fixed (play_launch): a gap bound, `1 / min_rate` plus the producing timer's jitter, on every publish and on silence. Cases `k9-*` (v0.3.40); not yet in nano-ros (K14) |
| K10 | Fixed (v0.3.37): `types::consequence::effective_topic_rate` |
| K11 | Fixed (v0.3.37): `measured.links` in the platform file, `judge_links_on_target` |
| K12 | Fixed (v0.3.37): `measured:` in the platform file; a contract's observations deprecated, reported by `migrate`. The fold of a target's measured timers is one function, `Measured::fold_timers` (v0.3.40). Cases `k12-*`; open remainders K19, K20 |
| K13 | Fixed (play_launch, v0.3.40): `max_jitter`, `arrival_curve`, the `dwell` ceiling, `sub.min_rate` (a gap bound at the take, tolerance `consequence::sub_rate_tolerance_ms`: the producing timers' jitter plus the link's measured transport, which bounds its variation; judged per topic by the most permissive subscriber, as K15 records) and an event chain's `miss` window (an activation misses when no output carrying its stamp comes within `max_latency`, counted from the chain's first matched output). Decided static-only: the `dwell` floor, and a node path's `miss` on Linux, where rcl hooks see neither a timer's tick nor a take that publishes nothing (nano-ros realizes it in the image). Cases `k13-*`; keys K13 did not list are K21, K30, K31 |
| K14 | Open in nano-ros, recorded deviation: `nr::monitor::check_rate` counts publishes per 5 s window, where 4.3 defines a gap bound. Passed to nano-ros 2026-12-14 with K16 and K20; target: its next rlm bump, which runs the `k9-*` trace cases through its monitor |
| K15 | Fixed (play_launch 78584f1a): a publish or take is matched to its declared endpoint through the node that created it, and judged by that endpoint's own `min_rate`, `max_age` or `arrival_curve`; an undeclared endpoint by nothing; with no owner known, by the weakest bound on the topic |
| K16 | Decided (v0.3.43): 4.3's `sub.max_age` implies no liveness bound; only a subscriber with a `fault_reaction` judges silence, and only it is a detector. play_launch conforms (`detector_interval_ms`, K28). Open in nano-ros: `ftti_budget::detector` offers non-reacting subscribers and publishers' `min_rate`, and `monitor::check_age` reports `silence-runtime` on any `max_age`. Amended (v0.3.48, K35): `max_age` is refused, and its successor `max_outage` IS a silence bound, a breach always a finding; a fault reaction still happens only where `fault_reaction` is stated, so the rule that nothing reacts without one stands |
| K17 | Fixed (play_launch 78584f1a): a supervised settle's observation reads `effective_topic_rate`. Decided: `declared_rate_facts` keeps the written rate, since its subject is the author's promise compared with an override's priority and it feeds no derivation; a written rate the graph contradicts is judged by `rate-mismatch` |
| K18 | Fixed (v0.3.42): `judge_route` composes counts over the chain's window, each hop's `losses_in(W)` = min(W, ⌈W/w⌉·n), and the union bound over them; a route through a resampling path (`PathDecl::resamples`: a timer or `sync:`) is not judged. Cases `k18-*`; play_launch's merged-graph rule skips resampling routes from its bump Superseded (v0.3.48): K35 |
| K19 | Fixed (v0.3.42): a contract's `min_latency` and a link's `clock` are deprecated. A best case is `measured.paths.<node>/<path>.min`, folded by `Measured::fold_paths` for `jitter-range`; `clock` has no reader and no replacement until one needs it |
| K20 | Fixed in rlm (v0.3.42): `meta.target` names the target whose `measured:` facts the model folded in ([model-boundary.md](../model-boundary.md)). play_launch writes it (its v0.3.42 bump). Open in nano-ros: read its own target's `measured:` when the names differ |
| K21 | Fixed (play_launch, rlm v0.3.42): an event chain's `drop` is judged over its activations (`drop-rate-runtime`, `drop-consecutive-runtime`), a server's `min_interarrival` on the requests it takes (`arrival-curve-runtime`), and `fault_reaction.within` as K31; [dynamic.md](dynamic.md). Superseded for `drop` (v0.3.48): an event chain's loss is its last subscribers' `max_outage`, K35 |
| K22 | Fixed (v0.3.42): 4.3 amended to the count form; a window is never a time Superseded (v0.3.48): `drop` is refused; the count form stays `miss`'s, K35 |
| K23 | Fixed (play_launch 78584f1a): `latency-unverified`, once, after 20 outputs with no input's stamp |
| K24 | Fixed (v0.3.42): the five rows are `removed`, naming the parent key that replaced them and `migrate` |
| K25 | Fixed (v0.3.42): (a) the measured rows and `trigger.timer.jitter` are `deprecated` in the table since v0.3.37, naming the platform file's `measured:`; (b) `links.<n>.max_transport` says the measurement goes in each target's platform file; (c) `Kind::Design` exists, and QoS, triggers, `sync`, `concurrency`, a mode's `dwell` and `transitions` and a guard's `holds` are Design, a publisher's rates Design and a subscriber's Requirement |
| K26 | Fixed (v0.3.43): 4.3 defines each judged key, the safety model's relations included. Two rules found short of their definition were fixed with it: `qos-match` matches `deadline` as it matched the lease, and `rate-hierarchy` judges a `max_rate` against a derived rate too (a publisher's only on a one-publisher topic). Cases `k26-*` for the rules rlm's `check` runs; the resolver's (`response-blocking`, `judge_calls`, `level-within`, overrun rows) are held by play_launch's tests |
| K27 | Fixed (v0.3.42): `version` deprecated, `migrate` deletes it; `external.on_silence.after` is the silence a level's commanded topic is judged against (`final-element-silent`, a warning past it; [dynamic.md](dynamic.md)) |
| K28 | Fixed (play_launch 78584f1a): without a stated detector the silence is not judged; `detection-unverified`, once |
| K29 | Fixed (v0.3.42, play_launch 78584f1a): `dwell` static-only on Linux by decision (no topic carries the system's mode); `dwell-runtime` deleted; 4.3 states an absent `max` is no ceiling |
| K30 | Fixed (v0.3.42): `guard.holds` static-only on Linux by decision, as K29 |
| K31 | Fixed (play_launch 78584f1a): `reaction-within-runtime`, from the detector's bound running out, including no reaction at all |
| K32 | Fixed (v0.3.42): `measured.links.<n>.configured` names what guarantees a configured bound; such a link is sourced, and judged against the design as a measured one is |
| K33 | Fixed in rlm (v0.3.42): `path-measured-exceeds` and `age-measured-exceeds` (`judge_measured_on_target`), cases `k33-*`. play_launch (its v0.3.42 bump): `measure` writes `measured.paths` (with `min`) and `measured.ages`, and the loader calls the rule. Since v0.3.48 a measured age (the age at the take, one hop) is judged against the subscriber's `max_latency`, K35 |
| K34 | Amended in rlm (v0.3.44): 4.3 defines `fault_reaction.reaction`; a timer path is a polled reaction, its hop one period plus jitter plus `max_latency`, computed by `consequence::reaction_start` and `reaction_hop_ms`. Open in play_launch (`reaction-unreachable` accepts a timer path; the walk's first hop and `reaction-within` charge the sampling) and in nano-ros (its FTTI budget's reaction hop), each at its v0.3.44 bump. Design issue 60 |
| K35 | Amended in rlm (v0.3.48, nano-ros #6880): 4.3 defines `max_latency`, `max_outage`, down-time, `availability`, `lossless`, `depends_on` and a link's `loss`; `drop` and `max_age` are refused (`migrate` rewrites them), `outage-tightness`, `link-exceeds-latency`, `outage-aperiodic`, `lossless-unbounded-link`, `depends-on-unknown`, `depends-on-cycle` and `availability-unproven` are rlm's rules, and the platform file states `discovery: { allowance }`. Cases `k35-*`, static and run time. Open in both consumers until their bump: play_launch's monitors (`drop-rate-runtime`, `drop-consecutive-runtime` and the age monitor give way to the outage, availability and lossless monitors) and nano-ros's rename of its run-time `max_age` enforcement to `max_outage` |
| K36 | Amended in rlm (v0.3.48, nano-ros #7030): 4.3 defines `count` and `created`; cases `k36-*` (parse refusals). The census join is the consumer's (nano-ros `contract_join`) |
| K37 | Amended in rlm (v0.3.54, autoware-contract #119): 4.3 defines `event_chains.route`; `derive::critical_path` and `loop_path` take the route (`min` where routes are alternatives, `max` at a `sync:` path), so `resolve_chains` ranks the selected route; cases `k8-route-*` (the key's parse). play_launch (its v0.3.54 bump): `chain-latency`, `chain-sampling-feasibility` and `jitter-feasibility` on the selected route, `chain-latest-route` (info) beside an earliest one, and the run-time stamp monitor judging only the first output per stamp of an earliest chain |
| K38 | Amended in rlm (v0.3.55, rlm #23): 4.3 defines `sub.max_publish_age` and `source_latency`; one walk (`types::publish_age`) composes the publish age over the stated budgets, filled from one manifest by `check` (`publish-age-unbounded`, `publish-age-exceeds`, `source-latency-forwarder`) and from the resolved launch tree by `derive::publish_ages`, where a subscriber bound by a remap across launch files is judged; cases `k38-*`. Open in the realizers: calling `derive::publish_ages` on the model and reporting its findings, refining hop and path terms with computed response times (play_launch's engine), and the `source_latency` monitor at an origin
| K40 | Amended in rlm (v0.3.59, autoware-contract #122): `PathDecl::in_mode` and `PathDecl::runs_in`; an empty `in_mode: {}` is refused. Consumers: play_launch (its v0.3.59 bump) leaves a path off a chain's routes for `chain-latency`, `chain-sampling-feasibility` and `jitter-feasibility`. Open: `derive` (scheduling chains) and hazard reaction routes take every mode's paths, an over-approximation recorded in 4.3 |
| K41 | Amended in rlm (v0.3.59, autoware-contract #121): the definition; the route is the consumer's (play_launch starts its chain walk at the server, as a reaction walk crosses a call) |
| K42 | Amended in rlm (v0.3.61, autoware-contract #123): 4.3 `fault_reaction.reaction`; `consequence::reaction_start` returns `Read` for an input-triggered path that reads the subscription, and `reaction_hop_reading_ms` adds the consumer's read wait (`read_wait_ms`). No conformance case: the rules that judge it (`reaction-unreachable`, `reaction-within`, the walk) are the consumers'. Open in play_launch and nano-ros until their v0.3.61 bump |
| K43 | Amended in rlm (v0.3.61, autoware-contract #124): 4.3 `sync`; rlm's per-manifest `sync-feasibility` no longer applies the window test to an exact join, and leaves the common-source condition to the consumer that holds the launch tree (play_launch at its v0.3.61 bump). Cases `k43-*` |
| K44 | Fixed (v0.3.61, autoware-contract #34): `parse_arg_decl` rejects an unknown key; `default` is a refused row naming the launch file's argument. Case `k44-args-default-refused` |
| K45 | Fixed (v0.3.61, design issue 62): `substitute_manifest` re-keys `nodes:` like `topics:`; a value's `node` follows its key; two keys that substitute to one name are `DuplicateKey`. Consumers that read a node key before substitution (play_launch's value lookup) substitute it with the scope's arguments at their bump |
| K39 | Amended in rlm (v0.3.55, rlm #38): 4.3 defines an outage episode, the nominal gap (`consequence::outage_nominal_gap_ms`, over `consequence::topic_timer_producers`: the fastest timer's period plus jitter plus `max_latency`; corrected in review from the inverse of the summed rates) and `sub.outages`; `outage-aperiodic` refuses it on a topic with no nominal gap, `outages-unproven` reports it monitored, not proven; cases `k39-*`, static and run time. The composition (a chain's silence and availability from its hops' `max_outage` and `outages`) is M9, rlm #36; until then `outage-tightness` stays a necessary check only. Open in the realizers: the run-time monitor (dynamic.md) at their v0.3.55 bump |

## 6. Plan

| Stage | Work | Exit criterion |
|---|---|---|
| F0 | Confirm or amend the definitions marked *proposed* in 4.3 | Done 2026-12-10: all three confirmed as written; K11's split decided (section 7) |
| F1 | [lexical.md](lexical.md) and the fuzzer | Done 2026-12-10: the fuzzer agrees with the parser; the five parser bugs it found are fixed in v0.3.38 |
| F1a | Audit every implementation of 5.1 against the definitions, key by key; file each disagreement; start the suite from K1 to K12 | Done 2026-12-10: [audit.md](audit.md) covers the 213 live keys and the platform file's `measured:`, `realization:` and `supervision:`, and filed K14 to K33. The suite has run-time trace cases (v0.3.40), which rlm judges with a reference judge and play_launch feeds to its monitor; every fixed entry has a case or, for K4, a recorded reason |
| F2 | `static.md`; the oracle for the relational class | Done: [static.md](static.md), Datalog in `oracle/`; the differential test agrees on the corpus, the conformance cases and 3000 seeded manifests |
| F3 | The oracle for the arithmetic, table and SAT classes; classify and cover the resolver's rules | Partly: every rule of both repositories classified ([static.md](static.md) 5); arithmetic rules covered by conformance cases as they are filed; the resolver's relational rules await a public merged-index shape |
| F4 | `dynamic.md`; trace-property tests for every monitor | Done for every monitored key ([dynamic.md](dynamic.md)); unmonitored keys are K13 |
| F5 | Prove or correct the composition rules of `contract-theory.md` against 4.3 | Done: [composition-proofs.md](composition-proofs.md) |
| F6 | Close the register; turn the suite on in play_launch and nano-ros CI | No open entry without a recorded deviation and a target release. The suite is `conformance/` with `check::conformance::run_all()` (v0.3.38) and `trace_cases()` (v0.3.40). play_launch runs both; nano-ros runs `run_all` from its rlm v0.3.38 bump and has no run-time adapter yet. rlm and play_launch closed K14 to K33 by v0.3.43; open, all in nano-ros: K14, K16's and K20's nano-ros halves; K34 (v0.3.44) is open in both consumers until their bump |

F0 comes first because the loss (`max_outage` since v0.3.48) and `max_latency` definitions decide what F4 and F5 prove.

## 7. Open questions

1. Mechanised proofs (Lean, Coq, Isabelle) for the composition theorems, or written proofs plus property tests? Recommendation: written first; mechanise only `drop` and latency composition if the written proofs prove fragile.
2. Should the oracle eventually replace the checker's rule logic? Not proposed: the checker's messages and spans are the product.

Decided 2026-12-10:

3. No consumer reads `drop` probabilistically. Neither nano-ros nor either safety-island repository reads a contract's `drop` at all, so the 4.3 definition holds and the Bernoulli and Poisson models stay estimators.
4. K11 is split: the designed bound stays in the contract, the measurement goes to each target's platform file (2.3 rule 6). The split, the homes and the platform file's `measured.` prefix are decided (2026-12-10): every measured target fact lives under `measured:`, keyed by what it measures (`measured.links.<n>`, and K12's facts the same way).

   ```yaml
   # contract: the same for every target
   links:
     planner_to_controller:
       max_transport: 5ms                       # Requirement

   # rt_demo.system.nucleo_f767zi.yaml: one target
   measured:
     links:
       planner_to_controller: { max: 12ms, n: 4800, run: <run> }   # Fact, this board only
   ```

   - `max_transport` is the designed bound. Its `source:` keeps `requirement`, `derived`, `analysed` and `allocated`; `source: { measured: … }` on it is deprecated at R and refused at R+1, and `budget-rule` no longer applies to a link.
   - The platform file's `measured.links.<n>: { max, n, run }` is the Fact for that target. `play_launch measure` writes it into the platform file for the target the run was on, never into the contract. A link whose transport a target's configuration guarantees (TSN, a fixed CAN schedule, one process) states that in the same file instead of a measurement: `measured.links.<n>: { max, configured: <what guarantees it> }` (v0.3.42, register K32).
   - `link-unsourced` keeps its id and fires, per target, on a best-effort link that target's file neither measures nor bounds by configuration: the bound is *unverified* there.
   - A new rule, `link-measured-exceeds` (a warning), reports *fact against design* on a target whose `measured.max` > `max_transport`. The chain rules charge `max_transport` where it is stated and the target's `measured.max` where only the fact is.
   - `migrate` reports (rewrite `contract-measured`) every `source: { measured: { max, n, margin, run } } }` and every timer `jitter` with the `measured:` entry to write in the platform file of the target the run was on, since a contract does not know which target that was; the bound keeps its number as the designed value. Implemented in v0.3.37, with `link-unsourced` and `link-measured-exceeds` judged by `check::judge_links_on_target`.
   - K12 applies the same rule to every other target fact a contract carries today (a timer's `jitter`, any bound's `source: { measured }`); F1a audits each.
5. Plant facts (deceleration, jerk) vary with the vehicle, not the compute target, and stay in the contract through an extension for now. If one contract must serve two vehicles, they move to a per-vehicle file the same way; not proposed until a user has two.
