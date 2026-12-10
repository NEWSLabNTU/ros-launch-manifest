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

**Events.** A run of the system is a timed trace σ, a set of events each with a time: `pub(T, m, t)` with `stamp(m)`; `recv(N, E, m, t)`; `start(N, cb, t)` and `end(N, cb, t)`; `mode(M, t)`; `fault(h, t)`, `detect(h, t)` and `react(h, t)`. Every runtime meaning in section 4 is a formula over σ.

**Value kinds.** Every value a contract carries has one kind, which states where it comes from:

| Kind | Source | Examples | Written in |
|---|---|---|---|
| Requirement | The user's goal | `max_latency`, `ftti`, `drop`, `max_age`, a subscriber's `min_rate`, a link's designed transport bound | The contract |
| Design, system | A choice the user made to reach the goals, the same on every target | A timer's period, QoS, a mode's dwell, a publisher's `min_rate`, transitions | The contract |
| Design, realization | A choice made for one target | A budget, a priority assignment, a reservation, CPUs, a supervision mechanism | The target's platform file (`realization:`, `overrides:`) |
| Fact, target | Measurement or the platform of one target | Execution time, timer jitter, measured loss and transport, a link's clock, the CPUs, the RTOS tick | The target's platform file (`resources:`, `measured:`) |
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
ratio        = ows , count , ows , "/" , ows , count , ows ;                         (* drop: 2 / 10 *)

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
| Relational with linear arithmetic | Datalog with aggregates and comparisons | `rate_hierarchy`, `scope_budget`, `jitter_range`, `drop_sanity`, `drop_tightness`, `sync_feasibility`, `queue_drain_rate`, `links` |
| Compatibility table | A finite relation (the DDS request/offer matrix) joined with the graph | `qos_compat`, `qos_match` |
| Satisfiability | Propositional SAT over `if:` / `unless:` | `satisfiability` |

A rule judging designed constraints against facts emits a finding in one of 2.3's classes. The clauses are implemented a second time in a Rust Datalog engine (`ascent`, which has aggregates; `crepe` and `datafrog` are smaller) in a test crate, as the oracle of section 5.2. It answers accept or refuse per rule; the checker keeps its diagnostics.

### 4.3 L4, dynamic

A contract C = (A, G) denotes two sets of traces, its assumption and its guarantee; a component satisfies C iff its traces within A lie within G. Refinement (C' refines C iff A ⊆ A' and G' ⊆ G) and series, parallel and periodic composition are the standard assume-guarantee operators; the composition rules in `contract-theory.md` become theorems to be shown sound against the definitions below (stage F5).

Each timing key has one definition, here and nowhere else. The static rule, the runtime monitor (its metric temporal logic form) and the conformance case are all derived from it.

| Key | Kind | Meaning over σ |
|---|---|---|
| `sub.max_age` | Requirement | ∀ recv(N, E, m, t): t − stamp(m) ≤ max_age. Data age at one subscriber |
| `paths.max_latency` (event chain) | Requirement | For every chain instance from an input change at t₀ to the first output reflecting it at t₁: t₁ − t₀ ≤ max_latency. Worst-case reaction time: what the derivation already computes, charging a full period per timer boundary. End-to-end data age is a different requirement; if wanted it is its own key (for example `paths.max_age`), not a second reading of this one |
| `paths.max_jitter` | Requirement | max − min of the chain latencies over instances ≤ max_jitter |
| `min_rate: f` | Design on `pub`, Requirement on `sub` | In every window of length 1/f + tol, at least one event. `tol` is a Fact: the producer timer's `trigger.timer.jitter` plus the link's transport variation and clock relation, all from the target's platform file. Without those facts the check is unverified (2.3 rule 3), not judged with a default |
| `arrival_curve { rate, burst, min_interarrival }` | Requirement | ∀ s ≤ t: count(s, t) ≤ burst + rate·(t − s), and consecutive arrivals at least `min_interarrival` apart. A network-calculus arrival curve |
| `drop { max: N, in: W, max_consecutive: K }` | Requirement | In every window of W consecutive messages at most N are lost, and no run of more than K consecutive messages is lost: a deterministic weakly-hard bound, monitored per window and per run. W counts messages; a time window `in: 1 s` is converted with the stream's rate, ⌊rate · W⌋, and refused where no rate exists (an aperiodic stream states a time gap with `max_age` or `on_silence` instead). Measured loss is a Fact (`source: { measured }`, a loss rate and the longest run); a bound a link's measurement already breaks is *fact against design*. The Bernoulli and Poisson models in `contract-theory.md` estimate whether a link can meet the bound when no run lengths are measured; they are not its meaning |
| `miss { max, in, max_consecutive }` on a path | Requirement | The `drop` definition over deadline misses of the path's activations |
| `modes.dwell { min, max }` | Design | For every visit to mode M from t_in to t_out: min ≤ t_out − t_in ≤ max (`max` only on a transitional level) |
| `transitions[].guard.holds` | Design | The mode automaton moves from M to M' only while the guard holds: a timed automaton edge |
| `hazards.ftti` | Requirement | fdti + frti ≤ ftti, where fdti bounds detect − fault and frti bounds react − detect plus settle |
| `fault_reaction.within` | Requirement | ∀ violation at t: a reaction event follows by t + within |
| `safe_state.settle` | Fact | From the reaction, the safe state is reached within settle (or the braking extension's derived time) |
| `links.<n>.max_transport` | Requirement | Each message's publish-to-take time across the link ≤ max_transport |
| platform file `measured.links.<n> { max, n, run }` | Fact, target | The largest publish-to-take time observed over n messages in the named runs on this target. No margin: a margin is a design choice and lives in `max_transport`. `max` > `max_transport` is *fact against design* on this target |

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

### 5.4 Register status

| # | Status |
|---|---|
| K1 | Fixed (play_launch, rlm v0.3.37): the run-time monitor judges the window bound per subscription; `contract-theory.md` Appendix A marked non-normative |
| K2 | Fixed (play_launch): `drop-consecutive-runtime` |
| K3 | Closed: Appendix A is an estimator, non-normative; the sound composition is [composition-proofs.md](composition-proofs.md) theorem 5 |
| K4 | Fixed (v0.3.37): `types::consequence::sampling_cost_ms`, called by `derive` and the resolver |
| K5 | `drop-tightness`: one clause set, `check::rules::drop_tightness::judge_route` (v0.3.38), with theorem 5's sum clause. `consistency` stays the consumer's alone (rlm registers no rule of that id), so there is no split left |
| K6 | Closed with K9: the tolerance is a target fact; without one the bound is unverified |
| K7 | Conforms; kept as suite cases |
| K8 | Closed: 4.3 defines it; composition-proofs.md theorems 1 to 3 prove the derivation sound |
| K9 | Fixed (play_launch): a gap bound, `1 / min_rate` plus the producing timer's jitter, on every publish and on silence |
| K10 | Fixed (v0.3.37): `types::consequence::effective_topic_rate` |
| K11 | Fixed (v0.3.37): `measured.links` in the platform file, `judge_links_on_target` |
| K12 | Fixed (v0.3.37): `measured:` in the platform file; a contract's observations deprecated, reported by `migrate` |
| K13 | Partly fixed (play_launch): `max_jitter`, `arrival_curve`, `dwell` ceiling monitored; dwell floor static-only by decision; `sub.min_rate` and `miss`'s window open ([dynamic.md](dynamic.md)) |

## 6. Plan

| Stage | Work | Exit criterion |
|---|---|---|
| F0 | Confirm or amend the definitions marked *proposed* in 4.3 | Done 2026-12-10: all three confirmed as written; K11's split decided (section 7) |
| F1 | [lexical.md](lexical.md) and the fuzzer | Done 2026-12-10: the fuzzer agrees with the parser; the five parser bugs it found are fixed in v0.3.38 |
| F1a | Audit every implementation of 5.1 against the definitions, key by key; file each disagreement; start the suite from K1 to K12 | Every live key has an audit entry; every register entry has a failing case or a recorded deviation |
| F2 | `static.md`; the oracle for the relational class | Done: [static.md](static.md), Datalog in `oracle/`; the differential test agrees on the corpus, the conformance cases and 3000 seeded manifests |
| F3 | The oracle for the arithmetic, table and SAT classes; classify and cover the resolver's rules | Partly: every rule of both repositories classified ([static.md](static.md) 5); arithmetic rules covered by conformance cases as they are filed; the resolver's relational rules await a public merged-index shape |
| F4 | `dynamic.md`; trace-property tests for every monitor | Done for every monitored key ([dynamic.md](dynamic.md)); unmonitored keys are K13 |
| F5 | Prove or correct the composition rules of `contract-theory.md` against 4.3 | Done: [composition-proofs.md](composition-proofs.md) |
| F6 | Close the register; turn the suite on in play_launch and nano-ros CI | No open entry without a recorded deviation and a target release. The suite is `conformance/` with `check::conformance::run_all()` (v0.3.38) |

F0 comes first because the `drop` and `max_latency` definitions decide what F4 and F5 prove.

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
   - The platform file's `measured.links.<n>: { max, n, run }` is the Fact for that target. `play_launch measure` writes it into the platform file for the target the run was on, never into the contract. A link whose transport a target's configuration guarantees (TSN, a fixed CAN schedule, one process) states that in the same file instead of a measurement.
   - `link-unsourced` keeps its id and fires, per target, on a best-effort link that target's file neither measures nor bounds by configuration: the bound is *unverified* there.
   - A new rule, `link-measured-exceeds` (a warning), reports *fact against design* on a target whose `measured.max` > `max_transport`. The chain rules charge `max_transport` where it is stated and the target's `measured.max` where only the fact is.
   - `migrate` reports (rewrite `contract-measured`) every `source: { measured: { max, n, margin, run } } }` and every timer `jitter` with the `measured:` entry to write in the platform file of the target the run was on, since a contract does not know which target that was; the bound keeps its number as the designed value. Implemented in v0.3.37, with `link-unsourced` and `link-measured-exceeds` judged by `check::judge_links_on_target`.
   - K12 applies the same rule to every other target fact a contract carries today (a timer's `jitter`, any bound's `source: { measured }`); F1a audits each.
5. Plant facts (deceleration, jerk) vary with the vehicle, not the compute target, and stay in the contract through an extension for now. If one contract must serve two vehicles, they move to a per-vehicle file the same way; not proposed until a user has two.
