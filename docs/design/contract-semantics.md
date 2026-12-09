# Design proposal: a formal definition of the contract language

Status: draft for review.
Grounded in ros-launch-manifest v0.3.36. Companion to [grammar-schema.md](grammar-schema.md), which covers the grammar schema; this document covers everything the schema cannot state.

## 1. Summary

The contract language has four layers. Two of them are syntax, and the companion proposal makes them declarative. The other two are what a contract MEANS, and today they live in checker code and in prose (`docs/contract-theory.md`). The checker code is in two repositories: rlm's `check` crate (`check/src/rules/*.rs`, 21 rules, the per-manifest structural and timing rules) and play_launch's resolver (`ros-launch-resolve/resolve/src/ros/`, about 70 rule ids over the merged graph: the whole safety layer, among them `fault-reaction-time`, `degradation-level-time`, `chain-latency`, `independence-violated`, `arbiter-bypass`, and the `supervised-*` and `realization-*` rules). A semantics of the 21 alone would leave most of what a contract promises unspecified. This proposal writes them down formally, in a form precise enough to derive tests from and to answer "is this check right?" by reading a rule instead of reading Rust.

| Layer | What it fixes | Formalism | State today |
|---|---|---|---|
| L1 Lexical | The small languages inside YAML scalars | EBNF | Formal for rlx only |
| L2 Structural | Which keys, which value shapes, per context | Regular tree grammar (the schema) | Companion proposal |
| L3 Static semantics | Names, dimensions, kinds, graph well-formedness | Typing judgments + attribute grammar + Datalog rules | Code + prose |
| L4 Dynamic semantics | What a contract promises about a running system | Assume-guarantee contracts over timed traces | Prose, partly |

Deliverables: `docs/semantics/lexical.md`, `static.md` and `dynamic.md` in rlm; a conformance suite that every implementation of the language runs (rlm, play_launch, nano-ros); a reference implementation of L3 in Datalog used as a test oracle; and resolutions for five places where the language does not yet say what it means (section 6).

The semantics is normative. Its purpose is to find and fix the places where implementations disagree with each other or with the intended meaning, and to keep them from drifting again (section 7). Eight such places are already known (7.4).

## 2. L1: the lexical layer

YAML is the outer syntax and is not ours to define. Inside YAML scalars, rlm accepts several small languages. Each is context-free and gets an EBNF grammar. The grammars below are a first draft, to be checked against the helpers in `types/src/parse.rs`, `values.rs`, `duration.rs`, `subst.rs` and `cond.rs`. Where they disagree, the code is the current truth and the disagreement is reported.

```ebnf
quantity     = number , ws? , unit ;
number       = [ "-" ] , digit+ , [ "." , digit+ ] , [ exponent ] ;
unit         = unit-atom , { ( "/" | "*" ) , unit-atom } ;      (* ms, Hz, m/s, m/s^2 *)
unit-atom    = letter+ , [ "^" , digit+ ] ;

reference    = "$(" , ref-kind , ws , name , ")" ;
ref-kind     = "param" | "var" | "let" ;
ref-value    = reference , [ ws , unit ] ;                      (* unit rule: L3 *)

ratio        = count , ws? , "/" , ws? , count ;                 (* drop: 2 / 10 *)
count        = digit+ ;

condition    = reference | "true" | "false" ;                   (* if: / unless: *)
```

Predicates (`when:`, `guard.holds`) are YAML maps, not strings: `{ field: <path>, <op>: <value> }` with `op` in `equals, not_equals, lt, le, gt, ge`, plus `all_of` / `of` groups. They are L2 structure with L1 leaves. The rlx extension language already has a lexer and parser (`rlx/src/lexer.rs`, `parser.rs`). Its grammar is extracted into the same document, not redesigned.

## 3. L2: the structural layer

Covered by the companion proposal. One formal statement is added here: the schema defines a regular tree grammar G = (contexts, keys, forms), and a contract is structurally valid iff its YAML tree is in L(G). Every L3 and L4 definition below is stated over the syntax tree of L(G), never over raw YAML. That is what lets this document cite contexts and keys by name.

## 4. L3: the static semantics

### 4.1 Environments

Name resolution builds one environment per manifest scope, as an attribute grammar over the tree. Declarations are synthesized upward and visible names are inherited downward:

- `Γ.nodes`, `Γ.endpoints(n)` (pub, sub, srv, cli per node), `Γ.topics`, `Γ.services`, `Γ.actions`;
- `Γ.paths` (paths and event chains), `Γ.modes`, `Γ.capabilities`, `Γ.hazards`, `Γ.links`;
- `Γ.lets` (with their dimensions), `Γ.params(n)` (with declared types), `Γ.args`;
- `Γ.ext` (the keys extensions bring through `use:`).

A reference is well-formed iff it resolves in the inherited environment: `trigger` and `output` resolve to endpoints, `transitions[].to` to a mode, `requires[].lost` to a capability, `reaction` to a node or service, `$(let x)` to a `let`. The resolution order for bare names in rlx expressions is already specified in `rlx/src/typeck.rs` and is copied, not reinvented.

### 4.2 Dimension typing

Judgment: `Γ ⊢ v : D`, "value v has dimension D". The dimensions are rlx's (`rlx/src/dim.rs`).

```
          q = n u     dim(u) = D                    Γ.lets(x) = D
 (Q)   ─────────────────────────────       (Let) ───────────────────
            Γ ⊢ q : D                              Γ ⊢ $(let x) : D

          dim(u) = D                               key expects count
 (Ref) ──────────────────────────────      (Cnt) ──────────────────────────
         Γ ⊢ $(param p) u : D                     Γ ⊢ $(param p) : count

            Γ ⊢ v : D     expect(ctx, k) = D
 (Key) ───────────────────────────────────────
            Γ ⊢ ctx.k = v  ok
```

`(Ref)` states the documented rule that a parameter or variable carries no unit, so the reference must be written with one. `(Cnt)` is the exception for counts. `expect(ctx, k)` is the schema's `quantity: <dim>` for that key, so the companion schema is the single place a key's dimension is stated.

Predicate constants are the documented exception: a predicate's field has no dimension known to the grammar, so a predicate constant is typed `any` and is compared in SI units. The formal rule makes that exception visible rather than implicit.

### 4.3 Kind discipline

Judgment: `⊢ ctx.k : K` with K in {Meta, Requirement, Design, Fact, Consequence}, read from the schema. Requirement and Design are the designed constraints of 6.0 (a goal, and a choice made to reach it); Fact is a physical or system limit; Consequence is derived. Today's `Fact` is split: a key that states what the code was designed to do (a timer's period, QoS, a reservation) is `Design`, and `Fact` is kept for what is measured or given by the platform and the physics (jitter, execution time, loss, a link's clock, deceleration). Three rules give it force:

- By-endpoint: for `min_rate` and `max_rate`, `K = Design` when the key sits under `pub` and `K = Requirement` when it sits under `sub`. This is the only key whose kind depends on position, and the rule says so in one line.
- One source per key: a key is either designed or a fact, never both. Where one quantity has a designed bound and a measured value (a link's transport, a path's execution time), they are two keys, so the measurement never overwrites the intent (6.6, K11).
- Consequence: a live Consequence key (`nodes.criticality`, `topics.rate`) is a second copy of a derivable value. A written value must equal the derived one, which the checker can verify instead of trusting.

### 4.4 Graph rules as relations

From the syntax tree, extract base relations:

```
node(N).           pub(N, E, T).        sub(N, E, T).
srv(N, E, S).      cli(N, E, S).        topic(T).   service(S, Type).
path(P, Trig, Out).  hop(P, I, Step).   timer(N, E, Period).
rate(T, Hz).       drop(T, Max, In).    qos(T, Field, Value).
mode(M).           transition(M, M2).   cond(Entity, Formula).
```

Each checker rule, in rlm's `check` crate and in play_launch's resolver alike, is then a set of Datalog clauses over these relations (the resolver's rules add relations for hazards, levels, capabilities, processes and the platform plan). Three examples, written in the style the reference implementation would use:

```prolog
% wiring: every endpoint on a path is wired by a topic.
unwired(P, N, E) :- hop(P, _, endpoint(N, E)), \+ wired(N, E).
wired(N, E) :- pub(N, E, _).
wired(N, E) :- sub(N, E, _).

% causal_dag: the causal graph, without state edges, is acyclic.
reach(X, Y) :- causal_edge(X, Y).
reach(X, Z) :- reach(X, Y), causal_edge(Y, Z).
cycle(X)    :- reach(X, X).

% service_wiring: every client has a matching server.
orphan_client(N, E, S) :- cli(N, E, S), \+ srv(_, _, S).
```

The rules fall into four classes, which decides how each is specified:

| Class | Rules | Formalism |
|---|---|---|
| Pure relational | `wiring`, `endpoint_unique`, `endpoint_topic`, `service_wiring`, `service_type`, `dangling_entity`, `causal_dag`, `explicit_trigger`, `once_durability`, `state_consistency` | Plain Datalog with stratified negation |
| Relational + linear arithmetic | `rate_hierarchy`, `scope_budget`, `jitter_range`, `drop_sanity`, `drop_tightness`, `sync_feasibility`, `queue_drain_rate`, `links` | Datalog with aggregates (sum, max) and comparisons |
| Compatibility tables | `qos_compat`, `qos_match` | A finite relation (the DDS request/offer matrix) joined against the graph |
| Satisfiability | `satisfiability` (no argument assignment produces a dangling entity) | Propositional SAT over the `if:`/`unless:` conditions |

The classification is from each rule's own header comment and needs a reading of the code to confirm.

### 4.5 A reference implementation as a test oracle

The L3 rules are implemented a second time in a Rust Datalog engine. `ascent` supports aggregates and lattices; `crepe` and `datafrog` are smaller. The implementation lives in a test crate, not in the product. A differential test runs both the `check` crate and the Datalog oracle over the contract corpus (rlm's tests, play_launch, nano-ros, the safety island), and any disagreement fails the test. The checker keeps its hand-tuned diagnostics; the oracle only says accept or refuse, per rule.

This is what makes the written semantics trustworthy: a rule in `static.md` and its clause in the oracle are the same text in two notations, and the oracle is tested against the product.

## 5. L4: the dynamic semantics

### 5.1 The semantic domain

A run of the system is a timed trace σ: a set of events, each with a time.

- `pub(T, m, t)`: message m published on topic T at time t, with `stamp(m)`.
- `recv(N, E, m, t)`: message m received by endpoint E of node N at time t.
- `start(N, cb, t)` and `end(N, cb, t)`: a callback's execution interval.
- `mode(M, t)`: the system enters mode M at t.
- `fault(h, t)`, `detect(h, t)` and `react(h, t)`: a hazard's fault, detection and reaction.

A contract C = (A, G) denotes two sets of traces: the assumption A and the guarantee G. A component satisfies C iff its behaviours, intersected with A, lie within G. This is the reading `contract-theory.md` already gives, made exact. Refinement (C' refines C iff A ⊆ A' and G' ⊆ G) and composition (series, parallel, periodic) are the standard assume-guarantee operators, and the composition rules already in `contract-theory.md` become theorems that must be shown sound against these definitions.

### 5.2 The meaning of each timing key

One formula per key. These are the definitions the runtime monitors check, so the same text specifies the static rule, the runtime rule and the test.

| Key | Meaning over σ |
|---|---|
| `sub.max_age` | ∀ recv(N, E, m, t): t − stamp(m) ≤ max_age |
| `paths.max_latency` (event chain) | For every chain instance from trigger event at t₀ to output event at t₁: t₁ − t₀ ≤ max_latency. Which instance pairing is meant must be fixed (section 6.3) |
| `paths.max_jitter` | The spread of chain latencies: max − min over instances ≤ max_jitter |
| `pub.min_rate` / `sub.min_rate` | In every window of length 1/min_rate (with the stated tolerance), at least one event. Fact on pub, requirement on sub (section 4.3) |
| `arrival_curve { rate, burst, min_interarrival }` | ∀ s ≤ t: count(s, t) ≤ burst + rate·(t − s), and consecutive arrivals are at least min_interarrival apart. This is a network-calculus arrival curve |
| `drop { max: N, in: W, max_consecutive: K }` | See 6.4. As written: in every window of W consecutive messages, at most N are lost, and no run of more than K consecutive messages is lost |
| `miss { max, in, max_consecutive }` on a path | The same shape over deadline misses of the path's activations |
| `modes.dwell { min, max }` | For every visit to mode M from t_in to t_out: min ≤ t_out − t_in ≤ max (max only for a transitional level) |
| `transitions[].guard.holds` | The mode automaton moves from M to M' only when the guard holds: a timed automaton edge |
| `hazards.ftti`, `fdti` | fdti bounds detect − fault; the documented FTTI inequality is fdti + frti ≤ ftti |
| `fault_reaction.within` | ∀ violation at t: a reaction event follows by t + within |
| `safe_state.settle` | From the reaction, the safe state is reached within the settle duration (or the braking profile's derived time) |

Runtime monitors are then the metric temporal logic forms of these formulas, which gives one source for the static check, the runtime check and the test property.

## 6. Decisions that formalization forces

Writing the semantics exposes places where the language does not yet say what it means. Each is resolved below by one principle.

### 6.0 The principle: designed constraints fitted to goals, within facts

The language serves practical systems, so every value a contract carries comes from one of two sources, and the checker treats them differently.

- **Designed constraints** are what the user decides and can change: goals (`max_latency`, `ftti`, `drop`, `max_age`, a subscriber's `min_rate`) and the design choices made to reach them (a timer's period, QoS reliability and depth, a budget, a priority assignment, a reservation, a mode's dwell). They are the knobs, and the user fits them to the wanted goal.
- **Physical and system facts** are what nobody can change by editing the contract: measured execution time and loss, timer jitter, a link's transport and clock, the platform's CPUs and scheduling classes, a vehicle's deceleration and jerk. They are limits.
- **Consequences** are computed from the two (a derived rate, a route's cost, criticality from hazards); they are never a third source (6.5).

The rules that follow:

1. A designed constraint is accepted as written, in the unit the user thinks in. The checker never silently relaxes it.
2. The checker's question is whether the designed constraints fit inside the facts. When they do not, the finding names the limiting fact AND the constraints that could move to fit it, with the amount where the arithmetic gives one: "`max_latency: 40 ms` is below the 50 ms the 20 Hz timer on `lidar` adds; raise the timer to 25 Hz or more, or the bound to 50 ms or more". It is not refused at parse time and not quietly weakened.
3. A fact is never overridden by a constraint, and a checker constant never stands in for a fact. A tolerance, a sampling delay or a loss figure comes from facts.
4. Where a constraint and a fact are in different units (count against time, deterministic against statistical), the conversion uses facts, and it is refused when the facts it needs are missing.
5. Each key's source is part of its definition. The schema's `kind` states it (section 4.3), so the checker, the docs and an editor all know which values the user may tune and which they must measure.

rlm already works this way in one place: `chain-sampling-feasibility` reports when a chain's timer crossings alone, one period per boundary, already exceed its `max_latency`. That is a goal judged against design choices (the timer periods) and named by them. The resolutions below extend the pattern; rule 2's "what to change" is new, and it is where the derivation the checker already performs pays the user back.

Decided (2026-12-10): the `kind` set splits today's `Fact` into `Design` and `Fact` (4.3), one kind per key, rather than recording a source per value. A timer's period, QoS, a budget and a reservation are `Design`; measured values and platform and physical limits are `Fact`.

### 6.1 Units of a loss window

Users state loss both ways: "at most 2 of any 10 messages" and "never more than 200 ms of loss".

Resolution:

- `drop.in` and `miss.in` are counts of messages or activations. That is the unit the monitor can observe exactly, whatever the rate.
- A time window is accepted as the user's intent, `in: 1 s`, and converted to a count with the stream's rate fact: count = ⌊rate · W⌋, using the derived rate of the topic or path. If no rate fact exists (an aperiodic stream), the time form is refused with a message saying so and pointing to `max_age` / `on_silence`, which are the keys that state a time gap directly.
- Gaps measured in time without counting messages stay what they are today: `sub.max_age`, `min_rate` and `external.on_silence.after`.

### 6.2 Rate tolerance

A user writes `min_rate: 10 Hz` and means "every 100 ms". A real timer fires with jitter, clocks drift, and transport adds delay variation, so a literal 100 ms window fails on systems that are working.

Resolution:

- The tolerance is a fact, not part of the requirement. It is the sum of the producer timer's declared `trigger.timer.jitter`, the transport delay variation of the link (`links.<n>` facts) and the clock relation (`links.<n>.clock`).
- `min_rate: f` means: in every window of length 1/f + tol, at least one event, where tol comes from those facts.
- If the facts are missing, the checker uses the platform file's default and says that it did, so the assumption is visible.
- If a user's requirement is tighter than the facts allow (for example a `max_jitter` below the producer timer's own jitter), that is a feasibility finding naming the timer, the same as `jitter-feasibility` today.

### 6.3 Which end-to-end latency

The cause-effect chain literature distinguishes reaction time (from an input change to the first output that reflects it) and data age (from an input sample to the last output that still uses it).

What users want differs by use. A controller wants reaction time ("brake within 50 ms of the obstacle appearing"). Fusion and monitoring want data age ("never act on a scan older than 100 ms").

What the facts give: rlm's derived route cost already charges a full period per timer boundary, because a message arriving just after a tick waits a whole period. That is the worst-case reaction time.

Resolution:

- `paths.max_latency` on an event chain means worst-case reaction time. This matches what the derivation already computes, so no checker changes, only the definition is written down.
- `sub.max_age` stays data age at one subscriber, measured against the header stamp.
- End-to-end data age, a different requirement, is not covered by either key. If users need it, it becomes its own key on a path (for example `paths.max_age`), derived with the data-age composition, which counts boundaries differently. The removed `reaction` / `age` tag of the old `chains:` vocabulary showed the need was real. A separate key states it without bringing back a hand-written route.

### 6.4 The meaning of `drop`

What users want: a bound they can design against. "At most N lost in any W, and never more than K in a row" is what they already write.

What the facts give: loss is physical. A best-effort UDP link loses messages in bursts, and no software can promise a deterministic bound over it. A reliable transport with enough history, or redundancy, can.

Resolution:

- The requirement keeps its deterministic, weakly-hard meaning: in every window of W consecutive messages at most N are lost, and no run of more than K consecutive messages is lost. The runtime monitor checks exactly that, per window and per run, not a long-run ratio.
- Static composition along a chain is deterministic and conservative: for a series chain over one message stream, the chain loses at most Σ Nᵢ in any W. Rate changes along the chain (decimation at a timer boundary) are converted with the 6.1 rule. Consecutive-loss composition uses the weakly-hard results and needs a written proof (stage F5).
- Measured loss is a fact, stated under `source: { measured: ... }` with its sample count, and may be statistical: an observed loss rate and the longest observed run.
- The checker compares the requirement with the facts. A deterministic `drop` on a topic routed over a best-effort link whose measured loss or longest run already exceeds the bound is a feasibility finding, naming the link and the measurement. The Bernoulli and Poisson formulas in `contract-theory.md` move from being the meaning of `drop` to being one way of estimating whether a link can meet it, used only when the measured facts include no run lengths.

### 6.5 Keys that are derivable

`topics.rate` is derivable from the timers that drive the topic, and `nodes.criticality` from the hazards and their integrity levels. Users still like to write them, because it documents what they expect.

Resolution:

- The derived value is the fact and is authoritative.
- A written value is kept as an assertion of the user's expectation: the checker compares it with the derived value and reports a mismatch, with the derivation that produced the other number. It never feeds the analysis.
- A written value that cannot be checked, because the derivation lacks the facts, is reported as unverified, not trusted.

### 6.6 Findings over the engineering cycle

Designed constraints are written first and facts arrive later, so the same contract is judged several times, and the findings change as it moves along. That is the purpose of keeping the two sources apart: a finding that appears late is the design meeting the system, not an error in the contract.

Example. Early in the design, the designer sets the transport bound of the link between the planner's host and the vehicle controller to 5 ms, because the control chain's 50 ms `max_latency` is budgeted with it. The checker accepts it: the bound is a goal and the chain fits with it. When the system is evaluated, a run measures the link at 12 ms in the worst case. The measurement is a fact, written beside the goal and not over it, and the checker now reports that the link cannot meet its designed bound, names the measurement, and names what depends on it: the control chain no longer fits its 50 ms, by 7 ms. The designer then chooses: a faster transport (change the fact by changing the system), a looser link bound with the 7 ms found elsewhere in the chain (change the design), or a looser chain bound (change the goal).

The findings fall into four classes, which the checker keeps apart in its output:

| Class | Meaning | What the user can do |
|---|---|---|
| Unverified | A goal or design choice has no fact to judge it by yet (nothing measured, no platform file) | Measure, or state the platform; the finding names what is missing |
| Design misfit | The facts allow the goal, but the design choices do not reach it | Change a design choice; the finding gives the choice and the amount |
| Infeasible | No design choice within the facts reaches the goal | Change the goal, or change the system so the facts move |
| Fact against design | A measured fact contradicts a design value (a link slower than its bound, a callback longer than its budget) | Fix the implementation, or revise the design value from the evidence |

The early stages see mostly the first class; evaluation turns them into the other three. A finding is therefore not a verdict on the contract alone but on the contract with the facts known at that point, and the output says which facts those were.

## 7. The semantics is normative: finding and fixing implementation errors

The point of writing the semantics down is to make the implementations answerable to it. Today the meaning of a key is whatever the code that reads it does, and several pieces of code read the same key. Once this document exists, the order reverses: the semantics is the authority, and every implementation either conforms or carries a recorded, temporary deviation.

### 7.1 Who must conform

Every place that gives a key meaning:

| Implementation | What it does with a contract |
|---|---|
| rlm `types` (parser) | Accepts or refuses values (L1, L2) |
| rlm `check` (21 rules) | Static semantics (L3) and feasibility against facts (6.0) |
| rlm `derive` | Derived quantities: rates, sampling cost, route cost |
| rlm `sched` | Scheduling realization from bounds |
| play_launch resolver | Merges the launch tree; runs the cross-scope rules (`consistency`, the global half of `drop-tightness`), the derivations' checks (`rate-mismatch`, `criticality-mismatch`) and the whole safety layer (about 70 rule ids, 4.4); ports `sampling_cost` |
| play_launch runtime engine | Runtime monitors (`--enforce-rules`) |
| nano-ros | Sizing descriptor, generated code, RTOS realization of bounds |

### 7.2 How an error is found

A semantic error is a place where an implementation's behaviour differs from the definition. Four mechanisms find them, each tied to a layer:

1. **Conformance suite.** A versioned set of contracts and timed traces, each with the expected verdict per key: accepted or refused (L1/L2), each rule's finding (L3), each monitor's verdict on each trace (L4). Every implementation in 7.1 runs it. The suite is the executable form of the semantics, published with each rlm grammar version so play_launch and nano-ros test against the same expectations at the version they pin.
2. **Differential oracles.** The Datalog oracle (4.5) against `check`; the generated walker and the JSON Schema export against the hand parser (companion proposal); for derived quantities, a reference computation from the section 5 formulas against `derive` and against play_launch's port. Two implementations of one quantity must agree on the whole corpus, or one of them is wrong.
3. **Trace properties.** For each timing key, generated traces that satisfy and that violate the formula, run through the runtime monitor (L4). A monitor that accepts a violating trace, or refuses a satisfying one, is wrong by definition.
4. **Audit.** A one-time, key-by-key reading of every implementation against its formula (stage F1a below). The mechanisms above catch drift from now on; the audit catches what is already wrong.

### 7.3 How an error is fixed

Each finding goes into one register in rlm (issues labelled `semantics`), with: the key, the definition, the implementation, the observed behaviour, and the evidence (a failing conformance case).

There are exactly two ways to close one:

- **Fix the implementation** to the definition. The failing conformance case becomes a passing one and stays in the suite.
- **Amend the definition**, when the implementation was right and the definition wrong. That is a design decision recorded in this document's history, following the 6.0 principle, with a grammar version bump if users can observe the change.

A third state is allowed but bounded: a **recorded deviation**, for a fix that needs a release cycle. It names the implementation, the deviation and the release that removes it, and the conformance suite marks that case expected-to-fail for that implementation only. A deviation that outlives its release fails the suite.

What is not allowed: an implementation that silently differs, or a definition edited to match code without a recorded decision.

### 7.4 Known inconsistencies today

Reading `contract-theory.md` for this proposal surfaced K1 to K8. They were then checked against the code at rlm `43baba7` and play_launch `d77acc68`, which corrected K7 and added K9 and K10. They seed the register.

| # | Key or quantity | Inconsistency, as found in the code | Resolution path |
|---|---|---|---|
| K1 | `drop` | Confirmed. Written as a deterministic window bound; composed in the theory as an independent-loss probability; checked at run time by `drop-rate-runtime` (play_launch `runtime_enforcement/mod.rs`, `check_drop_rate`) as a long-run ratio, (published − taken) / published per subscriber, recomputed every 256 takes. Three meanings for one key | 6.4: one deterministic meaning, all three implementations conform |
| K2 | `drop.max_consecutive` | Confirmed. The runtime view reads it (`runtime_enforcement/view.rs`) and no rule reads it from there: a written requirement is never checked at run time | Implement the run check in the runtime engine, or report the key as unmonitored until it is |
| K3 | Drop composition | `contract-theory.md` Appendix A gives composition formulas that the static checker does not use (it checks local consistency only), so the document describes a check nobody runs | 6.4 composition becomes a `check` rule, or the appendix is marked as non-normative |
| K4 | Sampling cost | Confirmed. Two implementations: `derive/src/view.rs` (`sampling_cost_ms`) in rlm and `resolve/src/ros/manifest_graph.rs` (`sampling_cost_ms`) in play_launch, each with its own tests | Differential test across both on the corpus; long-term, one implementation consumed by both |
| K5 | `drop-tightness`, `consistency` | Split between rlm (one manifest's topics) and play_launch's merge layer (the global graph), so one rule has two halves in two repos | The conformance suite states the rule once; both halves run its cases |
| K6 | Rate tolerance | Not defined anywhere. The static comparisons use none; K9 is the runtime one | 6.2: tolerance from facts; audit every rate comparison for constants |
| K7 | `topics.rate`, `nodes.criticality` | Corrected: a written value IS checked against the derivation. play_launch's resolver reports `derivable-rate` / `rate-mismatch`, `derivable-min-rate` / `min-rate-mismatch` and `derivable-criticality` / `criticality-mismatch`, the last an error since play_launch phase 90 G5. What remains is K10 | 6.5 holds for these rules already; record it as the definition |
| K8 | `paths.max_latency` | The derivation computes worst-case reaction time, but no document says that is the meaning; a consumer could read it as data age | 6.3: define it as reaction time; add a separate key if data age is needed |
| K9 | `pub.min_rate` at run time | The runtime rate rule (`runtime_enforcement/mod.rs`) compares the MEAN rate since the first publish, after 0.5 s of data, with a strict `<` and no tolerance. 5.2's meaning is per window: at least one event in every window of 1/min_rate plus the tolerance. A mean over the whole run hides a late stall that the earlier traffic outweighs, and with no tolerance a timer running at exactly its rate can read a hair under it | Check per window with the 6.2 tolerance, so a stall is a violation when it happens, not when the average falls |
| K10 | Declared rates feeding a rule | `sync_feasibility` in rlm's `check` crate reads the topic's DECLARED rate (`t.rate_hz`) and skips when none is declared, while play_launch's resolver runs the same comparison on the derived rate where only that exists. A written copy feeds an analysis, against 6.5, and the two halves read different inputs | Read the derived rate where one exists and the written one never (6.5): one rule, one input |
| K11 | `links.<n>.max_transport` | One key holds both the designer's bound (kind `Requirement`) and the measured value (`source: { measured: { max, n, margin, run } }`, required by `link-unsourced`). Once measured, the intent is gone: a link that measures 12 ms where 5 ms was designed reads as a 12 ms bound, and the chains budgeted on 5 ms are judged against the new number with no finding that the link missed its design | Split into the designed bound and the measured fact (4.3, one source per key); `transport-exceeded` and the chain rules judge the fact against the bound (6.6) |

### 7.5 Keeping it fixed

- rlm CI runs the conformance suite, the Datalog differential, the walker differential and the trace properties on every change. A change that alters a verdict must change the suite in the same commit, which makes every semantic change visible in review.
- play_launch CI runs the suite at the rlm version it pins, for its resolver and runtime engine.
- nano-ros runs the cases that apply to it (sizing, realization) at its pinned rlm version. A grammar bump in nano-ros then fails loudly when a semantic change reaches it, instead of compiling and meaning something else.

## 8. Where the documents live, and how they stay true

- `docs/semantics/lexical.md`: section 2, with the EBNF tested by a grammar-based fuzzer against the parser helpers. Every generated string the grammar accepts must parse, and every string the parser accepts must be in the grammar.
- `docs/semantics/static.md`: section 4. Every rule has a clause in the Datalog oracle, and the differential test of 4.5 keeps them equal.
- `docs/semantics/dynamic.md`: section 5. Every formula has a property test that generates traces satisfying and violating it and runs the runtime monitor on them.
- The companion schema gains one optional attribute per key, `semantics: <anchor>`, linking the key to its formula, and the generated format reference prints the link.

## 9. Plan

| Stage | Work | Exit criterion |
|---|---|---|
| F0 | Confirm the resolutions in 6.1 to 6.5 (design decisions, no code) | Each resolution is accepted or amended and recorded |
| F1 | Write `lexical.md`; add the grammar fuzzer | The fuzzer agrees with the parser |
| F1a | Audit every implementation in 7.1 against the definitions, key by key; file each disagreement in the register; start the conformance suite from K1 to K8 | Every live key has an audit entry; every known inconsistency has a failing conformance case or a recorded deviation |
| F2 | Write `static.md`; build the Datalog oracle for the relational class | Differential test green on the corpus |
| F3 | Extend the oracle to the arithmetic and QoS classes, and SAT for `satisfiability`; then to play_launch's resolver rules (4.4) | All 21 `check` rules covered; every resolver rule classified, and each relational or arithmetic one covered |
| F4 | Write `dynamic.md`; add trace-property tests for the runtime monitors | Every timing key has a formula and a test |
| F5 | Prove, or correct, the composition rules in `contract-theory.md` against section 5 | Each composition rule cites its proof or is marked conservative |
| F6 | Close the register: fix each implementation or amend the definition (7.3); turn on the suite in play_launch and nano-ros CI | No open finding without a recorded deviation and a target release |

F0 comes first because two of its answers (6.3, 6.4) change what F4 and F5 prove. The resolutions in section 6 follow the principle in 6.0; F0 confirms them; the `kind` split of 6.0 is already decided.

## 10. Open questions

1. Is a mechanised proof (Lean, Coq or Isabelle) for the composition theorems worth its cost, or are written proofs plus property tests enough? Recommendation: written proofs first; mechanise only the drop and latency composition if option 1 of 6.4 is taken.
2. Should the Datalog oracle eventually replace the checker's rule logic, keeping only diagnostics in Rust? Possible, but not proposed: the checker's messages and spans are the user-facing product.
3. Does the safety island, or any other consumer, already depend on the probabilistic reading of `drop`? The 6.4 resolution keeps that model as an estimator, so such a consumer moves from reading it as the meaning to reading it as evidence. This must be checked before F0 closes.
4. Which default tolerance (6.2) the platform file carries when a producer declares no jitter, and whether a default should exist at all or the rate check should report the fact as missing.
