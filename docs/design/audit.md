# Audit of every live key against its definition (stage F1a)

Status: stage F1a of [contract-semantics.md](contract-semantics.md), first
half: one entry per live contract key, and per platform-file key that holds a
target fact or a realization (section 2.3 rule 6). The second half of F1a, a
failing conformance case or a recorded deviation for every register entry,
is separate work; this document proposes the new register entries (section
5) it needs.

## 1. Scope and method

**Revisions.** rlm at `6af6f59` (v0.3.39) plus the v0.3.40 work done
alongside this audit (the run-time conformance cases `k1-*`, `k2-*`, `k9-*`,
`k12-*` and `Measured::fold_timers`; they are cited where they exist). The
K13 monitors added in v0.3.40 (`sub.min_rate`, an event chain's `miss`
window) came after the audit; the K13 rows below describe v0.3.39. play_launch at `12d9da43`. nano-ros at
`~/repos/nano-ros-pl`, `827476390f` (branch `work/rlm-v0.3.38`; the only
uncommitted change is under `third-party/`), read only.

**The key list** is generated, not transcribed: every row of
`types/src/field_table.rs` `FIELDS` whose status is `Live`. There are 282
rows: 213 live, 69 removed, and no `DeprecatedAlias` or `Deprecated` rows
(`DEPRECATED_IN` and `DEPRECATED_USES` are empty). Keys the parser deprecates
through `note_deprecated` without a table status are marked *deprecated* in
the entries below (finding K25).

**Readers.** For each key the Rust field it parses into (`types/src/types.rs`)
and the model field it lowers to (`model/src/lib.rs`) were searched as
`.<field>` reads in every implementation of section 5.1, excluding tests and
`third-party/`, with the enclosing function named. The field census
(`play_launch/scripts/field_census.py --all`, run against these two
checkouts) was the starting list; it matches field names across structs, so
each hit was checked by reading it. As in the census, a read is one of:

- **transport**: parsing, substitution and condition filtering
  (`types::subst`, `types::cond`), `migrate`, `bound.rs`'s accessors,
  lowering into the model (`model_builder`), graph export
  (`causal_graph::build_export`), printing;
- **consuming**: a check rule, a derivation, a mapper, a runtime monitor, or
  code generated into an image.

Only consuming reads are listed. "Transport only" means nothing consumes the
key. Where a key's only use is that its presence is tested, that is said.

**Abbreviations.**

| Prefix | Implementation | Path |
|---|---|---|
| `types::` `check::` `derive::` `sched::` `rlx::` | rlm crates | `types/src`, `check/src` (`check::<rule>` is `check/src/rules/<rule>.rs`'s `check`), `derive/src`, `sched/src`, `rlx/src` |
| `res::` | play_launch resolver | `src/ros-launch-resolve/resolve/src/ros/`; `ml::` is `manifest_loader.rs` |
| `rt::` | play_launch runtime engine | `src/play_launch/src/runtime_enforcement/`. The production view is `view::from_model`; `view::from_manifest_index` is called only from tests |
| `nr::` | nano-ros | file name under `packages/` (for example `ftti_budget` is `core/nros-orchestration-ir/src/ftti_budget.rs`, `monitor` is `core/nros-node/src/executor/monitor.rs`). nano-ros reads the SystemModel, so a key reaches it as its lowered model field |

**Definitions** are cited as: *4.3* (contract-semantics.md section 4.3, the
normative definitions), *dyn* (dynamic.md), *T1* to *T7* (the theorems of
composition-proofs.md, which also define a node path's `L(P)`, a timer's
period and jitter, and a hop's transport), *rel* (the base relations of
static.md section 2, which define the structural keys), *lex §n*
(lexical.md, syntax only). "No definition" means none of these states what
the key means; it is not by itself a defect, but for a key that some rule or
monitor judges it is (finding K26).

**Covering test** names a case in `conformance/`, the Datalog oracle
(`oracle/`, the relational rules of static.md), an `f4_*` trace test in
play_launch's `runtime_enforcement/mod.rs`, or another trace test that
dynamic.md names. "None" means no suite case; most keys have unit tests in
the crate that reads them, which the suite does not count.

**Verdicts.** *conforms*; *disagrees* (with the finding that states how);
*unmonitored* (no run-time monitor, said whether that is decided);
*unread* (no consuming read); *no definition*.

## 2. Summary

All 213 live keys have an entry in section 3 (rows that share every column
are written once, `if`/`unless` for example), and the platform file's
`measured:`, `realization:` and `supervision:` keys have entries in section 4.
In outline:

- The structural keys (wiring, triggers, outputs, sampling, externals,
  includes) are defined by static.md's relations and conform; the oracle
  covers them.
- Of the keys 4.3 defines, `paths.max_jitter`, `drop.max_consecutive`,
  `safe_state.settle`, `links.<n>.max_transport`, `measured.links` and
  `measured.timers` conform everywhere they are read. `min_rate`, `max_age`,
  `arrival_curve`, `drop`, event-chain `max_latency`, `modes.dwell`,
  `transitions`, `hazards.ftti` and `fault_reaction.within` each have at least
  one disagreement or an unmonitored half (findings K14 to K18, K21 to K23,
  K28 to K31).
- Most Fact, Design and safety keys are consumed by rules and have no
  definition (K26 lists the ones a rule or monitor judges).
- Two keys are read by nothing (K27), two platform-file sections are read by
  nothing (K33), five rows sit in contexts no contract can reach (K24), and
  the table marks eight parser-deprecated keys `Live` (K25).

## 3. Entries by context

### 3.1 Manifest root (`manifest`, also each inline `includes:` entry)

| Key | Kind | Definition | Consuming readers | Verdict | Test |
|---|---|---|---|---|---|
| `version` | Meta | none | none: parsed at `types::parse::parse_manifest_str` (parse.rs:608), read by nothing | unread (K27) | none |
| `use` | Meta | lex §3.4 | `res::extensions::prepare` (resolution, lock) | no definition (meta; needs none) | none |
| `rlm` | Meta | lex §3.4 | `types::parse::check_grammar_header` (refuses a newer grammar before the body) | conforms to lex §3.4 | lexical fuzz |
| `args` | Meta | lex §3.5 | `types::parse::check_qos_args`; `check::satisfiability`; `res::contract_values::var` | no definition (meta) | none |
| `nodes` | Meta | rel `node` | every rule; `oracle` | conforms | oracle |
| `topics` | Meta | rel `topic` | every rule | conforms | oracle |
| `services` | Meta | rel `service` | `check::service_wiring`, `check::service_type`; `res::ml::resolve_services` | conforms | oracle |
| `actions` | Meta | rel `action` | `check::dangling_entity`; `res::ml::resolve_actions` | conforms | oracle |
| `includes` | Meta | rel `include` | `types::cond::filter_manifest`; `check::graph::build`, `check::scope_budget` | conforms | oracle |
| `event_chains` | Meta | 4.3 (`paths.max_latency` event chain) | container; see 3.9 | conforms | see 3.9 |
| `hazards` | Meta | 4.3 (`hazards.ftti`) | container; see 3.14 | see 3.14 | see 3.14 |
| `capabilities` | Meta | none | container; see 3.17 | see 3.17 | see 3.17 |
| `modes` | Meta | 4.3 (`modes.dwell`, `transitions`) | container; see 3.15 | see 3.15 | see 3.15 |
| `independence` | Requirement | none | `res::independence::check_independence`, `check_cpus`; `res::ml::resolve_hazards` | no definition | none |
| `if` | Meta | lex §3.6 | `types::cond::filter_manifest`; `check::satisfiability` | conforms to lex §3.6 (D9 fixed) | lexical fuzz |
| `unless` | Meta | lex §3.6 | as `if` | conforms | lexical fuzz |
| `links` | Fact | 4.3 (`links.<n>.max_transport`) | container; see 3.24 | see 3.24 | see 3.24 |
| `deviations` | Meta | none | `res::acknowledge::apply` | no definition (meta) | none |
| `let` | Meta | lex §4 | `types::values::resolve_values`, `check_static`; `res::contract_values::parse_scope_instance` | conforms to lex §4 | lexical fuzz |

### 3.2 `nodes.<n>`

| Key | Kind | Definition | Consuming readers | Verdict | Test |
|---|---|---|---|---|---|
| `if`, `unless` | Meta | lex §3.6 | `types::cond::filter_manifest`; `check::satisfiability::build_node_condition` | conforms | lexical fuzz |
| `lifecycle` | Fact | none | lowered OR-ed with the launch file's (`res::model_builder`, lowering); `rt::view::from_model` (`lifecycle_nodes`, gates every monitor until Active) | no definition | none |
| `pub` | Meta | rel `ep(n,e,pub)` | every wiring rule | conforms | oracle |
| `sub` | Meta | rel `ep(n,e,sub)` | every wiring rule | conforms | oracle |
| `srv` | Meta | rel `ep(n,e,srv)` | `check::service_type`; `nr::callback_record` (sizing) | conforms | oracle |
| `cli` | Meta | rel `ep(n,e,cli)` | `check::service_wiring`; `res::ml::judge_calls` | conforms | oracle |
| `paths` | Meta | rel `path(n,p)` | every path rule | conforms | oracle |
| `criticality` | Consequence | 4.1 (a written consequence is an assertion) | `res::ml::derive_criticality_from_hazards` (`derivable-criticality`, `criticality-mismatch`); where no hazard reaches the node it stands: `derive::lib::mapper_node`, `sched::chain_aware_mapper::chain_aware_rank` | conforms (K7) | none |
| `concurrency` | Fact (Design, 2.4) | none | `derive::lib::claims_concurrency`; `res::ml::check_concurrency_declaration`, `check_response_against_blocking`, `check_route_exclusion_blocking`; `res::manifest_graph::exclusion_groups`; `res::sched_loader::derive_reservations`; `nr::planner::declared_concurrency_from_record` | no definition | none |
| `params` | Fact | none | `res::param_check::check_declared_params`; `res::contract_values::param`; `nr::declared_params::declared_params` | no definition | none |

### 3.3 `pub/sub/cli.<endpoint>`

| Key | Kind | Definition | Consuming readers | Verdict | Test |
|---|---|---|---|---|---|
| `min_rate` (pub) | ByEndpoint (4.1: Design) | 4.3 `min_rate`, dyn | `check::rate_hierarchy` (pub ≥ topic ≥ sub); `res::ml::derive_and_check_endpoint_rates` (`derivable-min-rate`, `min-rate-mismatch`), `check_cross_scope_rate_hierarchy`; `res::sched_loader::declared_rate_facts` (K17); `res::supervision::observation`; `rt::rate_gap_bound`, `check_rate_gap`, `tick_rate_gaps` (`rate-hierarchy-runtime`, `rate-unverified`); `nr::contract_monitors::monitor_rows` → `nr::monitor::check_rate`; `nr::ftti_budget::detector` | **disagrees**: rt judges every publisher on the topic against the weakest declared bound (K15); nr counts publishes per 5 s window (K14) and counts `min_rate` as an omission detector (K16) | `f4_min_rate_gap_bound`, `f4_min_rate_catches_a_late_stall_the_mean_hides`, `f4_min_rate_without_jitter_is_unverified_not_violated`; `conformance/k9-*` |
| `min_rate` (sub) | ByEndpoint (Requirement) | 4.3 `min_rate`, dyn | `check::rate_hierarchy::resolve_sub_min_rate`, `check::drop_sanity::resolve_sub_min_rate`; `res::ml::check_cross_scope_rate_hierarchy`; `nr::ftti_budget::detector` (via topic detectors) | static conforms; **unmonitored, open** (K13) | none |
| `max_rate` | ByEndpoint | none | `check::rate_hierarchy::check` (upper bounds); `nr::callback_record::callback_records` (sizing), `nr::mode_variants::apply_mode` | no definition (K26); unmonitored | none |
| `max_age` | Requirement | 4.3 `sub.max_age`, dyn, T6 | `res::ml::detector_interval_ms`, `check_lifespan_against_age` (`lifespan-age`), `hazard_unguarded`; `res::silence_margins::judge`; `res::value_rules::check_param_bindings` (`max-age-param`); `res::period_range::age_limits`; `rt::check_max_age` (`max-age-runtime`), `rt::view::from_model` (hazard silence threshold); `nr::monitor::check_age` (`max-age-runtime`, `silence-runtime`), `nr::ftti_budget::detector` | **disagrees**: rt attributes one take's age to every declared subscriber of the topic (K15); nr reads it also as a liveness bound and counts non-reacting subscribers as detectors (K16) | `max_age_runtime_fires_when_stamp_too_old` |
| `sampled` | Fact | rel `sampled`, T6 (cache read) | `check::state_consistency`, `check::graph::is_state_endpoint` (causal-dag), `check::queue_drain_rate`, `check::rate_hierarchy::check_on_demand`, `check::satisfiability::all_state_only_subs`; `derive::view::from_model`; `res::ml::from_topic` (sampling hop), `res::manifest_graph::build_global_graph`, `res::safety_function::check_reaction_waits_on_traffic` | conforms | oracle |
| `required` | Fact | none | `check::satisfiability::all_state_only_subs` | no definition | none |
| `qos` | Fact (Design) | none | see 3.12 | see 3.12 | oracle (durability) |
| `link` | Fact | 4.3 `links.<n>`, T1 (`T(e)`) | `types::transport::apply_links` (resolves into the hop's transport); `res::ml::walk_terms`, `charged`, `route_after_deadline_ms`, `note_declared_not_charged`; `res::supervision::overrun_rows`; `res::link_samples::check_against` (`check --against`) | conforms | `conformance/k11-*` |
| `fault_reaction` | Requirement | 4.3 `fault_reaction.within` | see 3.16 | see 3.16 | see 3.16 |
| `arrival_curve` | Requirement | 4.3 `arrival_curve`, dyn | see 3.18 | see 3.18 | see 3.18 |
| `call` (cli) | Fact (Design) | none | `res::ml::call_cross` (a blocking call charged on the route); `nr::blocking_calls::check_model` | no definition | none |
| `timeout` (cli) | Fact (Design) | none | `res::ml::judge_calls` (`call-unbounded`) | no definition (K26) | none |
| `on_timeout` (cli) | Fact (Design) | none | `res::ml::judge_calls` | no definition | none |
| `on_rejected` (cli) | Fact (Design) | none | `res::ml::judge_calls` | no definition | none |
| `buffer` | Fact | none | `check::queue_drain_rate`; `nr::entity_inventory::buffer_diagnostics` | no definition | none |
| `aperiodic` | Fact | none | `check::rate_hierarchy::check_on_demand`; `res::ml::check_cross_scope_on_demand` | no definition | none |

### 3.4 `srv.<endpoint>`

| Key | Kind | Definition | Consuming readers | Verdict | Test |
|---|---|---|---|---|---|
| `max_response` | Requirement | none | `derive::view::from_model` (folded into the node's deadline); `res::ml::check_response_against_blocking` (`response-blocking`), `call_cross`; `nr::callback_record::callback_records` | no definition (K26); unmonitored | none |
| `arrival_curve` (`{ min_interarrival }`) | Requirement | 4.3 `arrival_curve` (second clause) | lowered to `SrvContract.min_interarrival_ms`; `nr::callback_record::input_release` (sizing). No static rule, no play_launch monitor (`rt::view::from_model` reads only subscribers') | **unmonitored, not in K13** (K21) | none |
| `idempotent` | Fact | none | `res::ml::judge_calls` (`call-retry-not-idempotent`) | no definition | none |
| `stale_after` | Fact | none | `res::ml::judge_calls`; `nr::service_facts::stale_after_warnings_with` | no definition | none |

### 3.5 `topics.<name>`

| Key | Kind | Definition | Consuming readers | Verdict | Test |
|---|---|---|---|---|---|
| `if`, `unless` | Meta | lex §3.6 | `types::cond::filter_manifest`; `check::satisfiability` | conforms | lexical fuzz |
| `type` | Fact | none | `res::value_rules::check_predicate_field`, `constant_value`, `check_stamp_classes`; `res::contract_vs_code::compare`; `rt::check_consistency` (`consistency-runtime`) | no definition | none |
| `pub`, `sub` | Meta | rel `topic_pub`, `topic_sub` | every wiring rule | conforms | oracle |
| `qos` | Fact (Design) | none | see 3.12 (topic QoS, overridden per endpoint by `QosDecl::effective`) | see 3.12 | oracle |
| `rate` | Consequence | 4.1, T4 | `check::rates::topic_rates` through `types::consequence::effective_topic_rate`; `res::ml::derive_and_check_topic_rates` (`derivable-rate`, `rate-mismatch`); read as an input by `res::supervision::observation` (K17) and `res::sched_loader::declared_rate_facts` (K17); `res::ml::check_fault_reaction` and `res::safety_function::check_reaction_waits_on_traffic` read `derived_rate_hz.or(rate_hz)` (the K10 precedence, written by hand) | **disagrees** in two resolver readers (K17); conforms elsewhere (K7, K10) | `conformance/k10-*` |
| `drop` | Requirement | 4.3 `drop`, dyn, T5 | `check::drop_sanity`, `check::drop_tightness` (a part); `res::ml::check_scope_path_drop_tightness`; `rt::check_drop` (`drop-rate-runtime`, `drop-consecutive-runtime`, `drop-unmonitored`) | run time conforms (K1, K2); static `drop-tightness` **disagrees** with T5 (K18) | `f4_drop_window_bound`, `f4_drop_consecutive_bound`; `conformance/k1-*`, `k2-*`; `conformance/k5-drop-parts-sum-past-the-whole` |
| `external` | Meta | rel `topic_ext` | `check::dangling_entity`; `res::ml::collect_externals`; `res::safety_function::check_commands` (`arbiter-bypass`); `rt::view::from_model` (off-host sinks, graph deviation) | conforms | oracle |

### 3.6 `services.<name>` and 3.7 `actions.<name>`

| Key | Kind | Definition | Consuming readers | Verdict | Test |
|---|---|---|---|---|---|
| `services.if`, `unless` | Meta | lex §3.6 | `types::cond::filter_manifest` | conforms | lexical fuzz |
| `services.type` | Fact | rel `service_untyped` | `check::service_type` | conforms | oracle |
| `services.server` | Meta | rel `service_server` | `check::service_wiring`, `check::service_type`, `check::dangling_entity`; `res::ml::resolve_services` | conforms | oracle |
| `services.client` | Meta | rel `service_client` | as `server` | conforms | oracle |
| `services.external` | Meta | rel `service_server_external` | `check::service_wiring::has_a_server`, `check::dangling_entity` | conforms | oracle |
| `actions.if`, `unless` | Meta | lex §3.6 | `types::cond::filter_manifest` | conforms | lexical fuzz |
| `actions.type` | Fact | none | `res::ml::resolve_actions` (merge only) | transport only; no definition | none |
| `actions.server` | Meta | rel `action_server` | `check::dangling_entity`; `res::ml::resolve_actions` | conforms | oracle |
| `actions.client` | Meta | rel `action_client` | as `server` | conforms | oracle |
| `actions.external` | Meta | rel `action_server_external` | `check::dangling_entity` | conforms | oracle |
| `actions.call` | Fact (Design) | none | `res::ml::resolve_actions`, `call_cross` | no definition | none |

### 3.8 `args.<name>`

| Key | Kind | Definition | Consuming readers | Verdict | Test |
|---|---|---|---|---|---|
| `type` | Meta | lex §3.6 | `types::parse::check_qos_args`; `check::satisfiability` | no definition (meta) | none |
| `choices` | Meta | lex §3.6 | `types::ArgDecl::valid_values`; `check::satisfiability`; `types::parse::check_qos_args` (a QoS `$(var)`) | no definition (meta) | none |

### 3.9 `paths.<name>` (node path) and `event_chains.<name>`

| Key | Kind | Definition | Consuming readers | Verdict | Test |
|---|---|---|---|---|---|
| `if`, `unless` | Meta | lex §3.6 | `types::cond::filter_manifest`; `check::satisfiability` | conforms | lexical fuzz |
| `output` | Fact | rel `path_output` | `check::wiring`, `check::once_durability`, `check::drop_tightness`, `check::rates::paths_producing`; `derive::view::path_facts`; `res::ml::advance`, `check_fault_reaction`, `resolve_scope_paths`, `check_endpoint_unwired`; `rt::view::from_model` (rate tolerance, hazard sinks, level outputs); `nr::contract_monitors::monitor_rows` | conforms | oracle |
| `max_latency` (node path) | Requirement | `L(P)` in composition-proofs (notation), T1 to T3 | `check::scope_budget`, `check::jitter_range`; `derive::view::max_latency_ms`, `traversal_latency_ms`; `sched::chain_aware_mapper::chain_feasibility`, `path_budget_ms`; `res::ml::walk_terms`, `check_fault_reaction`, `check_path_budget_overflow`, `check_response_against_blocking`; `res::manifest_graph::traversal_latency_ms`; `res::supervision::overrun_rows`, `lowered_route`; `res::period_range::work_of`; `nr::contract_monitors::monitor_rows` → `nr::monitor::check_latency` (take→publish, `max-latency-runtime`), `nr::ftti_budget::own_route_ms`, `nr::rtos_realizer::node_facts` | conforms (definition only in proofs notation; K26); not monitored by play_launch | none |
| `max_latency` (event chain) | Requirement | 4.3, dyn, T1 to T3 | `res::ml::check_scope_path_critical_path` (`chain-latency`, `chain-sampling-feasibility`); `rt::check_max_latency` (`max-latency-runtime`) | static conforms (K8); run time **disagrees** with rule 3: silent on a chain whose output does not carry the input's stamp (K23) | existing scope-path tests (dyn) |
| `drop` (event chain) | Requirement | 4.3 `drop`, T5 | `check::drop_sanity`, `check::drop_tightness::judge_route` (the whole); `res::ml::check_scope_path_drop_tightness` | static **disagrees** with T5 (K18); **unmonitored at run time, not in K13** (K21) | `conformance/k5-drop-parts-sum-past-the-whole` |
| `trigger` | Fact (Design) | rel `path_input`, `path_once`, `path_untriggered`; T2, T4 | `check::explicit_trigger`, `check::once_durability`, `check::wiring`, `check::state_consistency`, `check::queue_drain_rate`; `types::consequence::path_rate`; `derive::view::timer_rate_hz`; `res::ml` route walk; `res::manifest_graph::sampling_cost_ms` | conforms | oracle |
| `sync` | Fact (Design) | T3, T4 | `check::sync_feasibility`, `check::rates::path` (min with sync, sum without); `res::ml::check_sync_feasibility_on_derived_rates`, `check_sync_window_budget` (`sync-budget`); `res::manifest_graph::path` (fork-join max) | conforms | `conformance/k10-*` (sync-feasibility) |
| `max_jitter` | Requirement | 4.3, dyn | `check::jitter_range`; `derive::lib::mapper_node`; `res::ml::check_scope_path_critical_path` (`jitter-feasibility`); `res::sched_loader::report_jitter_placement`; `rt::check_max_latency` (`max-jitter-runtime`) | conforms | `f4_max_jitter_on_an_event_chain` |
| `min_latency` | Fact (2.1: Fact, target) | none | `check::jitter_range` only; the lowered `PathContract.min_latency_ms` is read by nothing | **disagrees** with 2.3 rule 6: a measured target fact written in the contract, and `play_launch measure` tells the user to put it there (K19) | none |
| `safe_state` | Fact | 4.3 `safe_state.settle` | see 3.19 | see 3.19 | see 3.19 |
| `miss` | Requirement | 4.3 `miss`, dyn | `sched::chain::requires_detection`; `derive::view::path_facts`, `derive::lib::mapper_node`; `res::sched_derive::convert_miss`; `res::sched_loader::derive_reservations`; `rt::emit_dds_deadline_missed` (`deadline-runtime`, single misses, from the QoS deadline); `nr::violation_agreement::node_actions` (the deadline policy only) | **window unmonitored, open** (K13) | none |

### 3.10 `trigger`, `trigger.timer`, `trigger.timer.rate` (map form)

| Key | Kind | Definition | Consuming readers | Verdict | Test |
|---|---|---|---|---|---|
| `trigger.timer` | Fact (Design) | T2, T4 | as `trigger` | conforms | oracle |
| `trigger.input` | Fact | rel `path_input` | as `trigger` | conforms | oracle |
| `timer.rate` | Fact (2.1: Design) | T2, T4 | `types::consequence::path_rate`, `sampling_cost_ms`; `check::queue_drain_rate`; `derive::view::timer_rate_hz`; `sched::chain::period_ms`; `res::ml::advance`, `owner_notice`, `owner_tick_walk`; `res::period_range::timers`; `res::supervision::resume_gap` | conforms (K4, K10) | `conformance/k10-*` |
| `timer.period` | Fact (Design) | T2 | read as `rate` (one of the two) | conforms | none |
| `timer.jitter` | Fact (2.1: Fact, target); *deprecated* | T2, dyn (`tol`) | folded over by the target's `measured.timers` (`res::ml::fold_measured`); `types::consequence::sampling_cost_ms`; `res::ml::owner_notice`, `owner_tick_walk`, `check_fault_reaction`; `rt::view::from_model` (`pub_rate_tolerance_ms`); `nr::ftti_budget::release` | conforms in the contract path (K12); the model still carries the resolve target's value to every realizer (K20) | `f4_min_rate_*`; `conformance/k12-*` |
| `rate.value` | Fact | T2 | as `timer.rate` | conforms | none |
| `rate.source` | Meta | none | `types::bound::budget_sources` → `res::period_range::set_period` (`period-range` for `allocated`), `res::budget_book::check_budget_rule` | no definition | none |

### 3.11 `sync`, `drop` (map form), `miss` (map form), `concurrency`

| Key | Kind | Definition | Consuming readers | Verdict | Test |
|---|---|---|---|---|---|
| `sync.policy` | Fact (Design) | T3 | `check::sync_feasibility`; `res::ml::check_sync_feasibility_on_derived_rates` | conforms | `conformance/k10-*` |
| `sync.max_interval` | Fact (Design) | none | `check::sync_feasibility`; `res::ml::check_sync_window_budget`; model copy `SyncContract.max_interval_ms` read by nothing (census baseline) | no definition (K26) | `conformance/k10-*` |
| `sync.timeout` | Fact (Design) | none | `check::sync_feasibility`; `res::ml::check_sync_window_budget` | no definition (K26) | none |
| `drop.max` | Requirement | 4.3 `drop`, T5 | as `topics.drop` | see 3.5 | as 3.5 |
| `drop.in` | Requirement | 4.3 `drop` | as `topics.drop` | **disagrees**: 4.3 defines a time window (`in: 1 s`, converted by the rate); the parser reads `in` as a count only (`types::parse::weakly_hard_count`, parse.rs:4598) (K22) | as 3.5 |
| `drop.max_consecutive` | Requirement | 4.3 `drop`, T5 (ii) | `check::drop_sanity`; `rt::drop` via `view::from_model` (`drop-consecutive-runtime`) | conforms (K2) | `f4_drop_consecutive_bound`; `conformance/k2-*` |
| `miss.max`, `miss.in`, `miss.max_consecutive` | Requirement | 4.3 `miss` | `res::sched_derive::convert_miss`; `derive::view::path_facts` (carried to the mapper) | **window unmonitored, open** (K13) | none |
| `concurrency.exclusive` | Fact (Design) | none | as `nodes.concurrency` | no definition | none |

### 3.12 `qos`

All QoS keys are Design by 2.1 and have no definition in 4.3: their meaning
is the ROS 2 / DDS policy's, which a realizer applies (play_launch phase 74
writes `qos_overrides.*` parameters, `res::model_builder::lower_env`).

| Key | Kind | Consuming readers | Verdict | Test |
|---|---|---|---|---|
| `reliability` | Fact (Design) | `check::qos_match::check_qos_profile` (`types::qos::compatible`); `res::ml::qos_matches`; `rt::check_qos_match` (`qos-match-runtime`); `nr::qos_agreement::check_model` | conforms (DDS matrix) | none |
| `durability` | Fact (Design) | `check::once_durability`, `check::qos_match`; `res::ml::qos_matches`; `rt::check_qos_match`; `nr::qos_agreement` | conforms | oracle (once-durability) |
| `depth` | Fact (Design) | `check::qos_match`; `res::ml::qos_matches`; `nr::entity_inventory::reject_zero_depths` | no definition | none |
| `history` | Fact (Design) | `check::qos_match`; `res::ml::qos_matches` | no definition | none |
| `lifespan` | Fact (Design) | `res::ml::check_lifespan_against_age` (`lifespan-age`) | no definition | none |
| `liveliness` | Fact (Design) | `check::qos_match` (through `QosDecl::get`); `res::ml::qos_matches`; applied as a QoS override | no definition | none |
| `deadline` | Fact (Design) | `res::ml::detector_interval_ms`, `hazard_unguarded`; `res::silence_margins::watched`; `res::supervision::overrun_rows`; `nr::contract_monitors::contract_deadline_ms` → `nr::monitor::silence_window` | no definition (K26) | none |
| `lease_duration` | Fact (Design) | `check::qos_match::check_compat_pair`; `res::ml::check_cross_scope_qos_match`, `detector_interval_ms`; `rt::view::from_model` (hazard silence threshold) | no definition (K26) | none |

### 3.13 `params.<name>`

| Key | Kind | Definition | Consuming readers | Verdict | Test |
|---|---|---|---|---|---|
| `type` | Fact | none | `res::param_check::check_declared_params`; `nr::declared_params` | no definition | none |
| `default` | Fact | lex §4 (`$(param)`) | `res::contract_values::param` (value when the launch tree sets none) | no definition | none |

### 3.14 `hazards.<name>` and `hazards.<name>.requirement`

| Key | Kind | Definition | Consuming readers | Verdict | Test |
|---|---|---|---|---|---|
| `integrity` | Requirement | none | `res::ml::derive_criticality_from_hazards` (through `types::profile`) | no definition | none |
| `description` | Meta | none | documentation | no definition (needs none) | none |
| `monitors` | Meta | 4.3 (`fault(h)`, `detect(h)`) | `res::ml::resolve_hazards`, `resolve_ladder`; `res::value_rules::removed_by`; `rt::view::from_model` (guards); `nr::contract_monitors::hazard_rows`, `nr::ftti_budget::hazard_budgets`, `nr::monitor::hazard_fault` | conforms | `hazard_silence_is_detected_and_the_provenance_free_sink_publish_is_the_reaction` |
| `on` | Fact | none (the fault classes have no trace definition) | `res::ml::check_fault_reaction`; `res::value_rules::check_predicates`, `removed_by`; `rt::view::from_model` (`hazard_classes`); `nr::ftti_budget::hazard_budgets` (detector per class) | no definition (K26) | `publishers_and_stamps_are_judged_where_the_contract_asks` |
| `ftti` | Requirement | 4.3, dyn, T7 | `res::ml::check_fault_reaction` (`fault-reaction-time`); `res::recovery::check_recovery`; `rt::reaction_of` (`hazard-reaction`); `nr::ftti_budget::hazard_budgets`, `nr::monitor::check_hazard` | static conforms; run time **disagrees** with rule 3: without a stated detector the silence threshold is ten median gaps (K28); nr derives detection differently (K16) | `hazard_silence_is_detected_...` |
| `leaves` | Meta | none | `res::ml::resolve_ladder`; `res::value_rules::check_enters_removed` | no definition | none |
| `reaction` | Meta | none | `res::ml::resolve_ladder`, `check_fault_reaction`; `rt::view::reaction_paths`; `nr::ftti_budget::reaction_path` | no definition | levels tests |
| `when` | Fact | lex §3.7 | `res::value_rules::check_predicates`; `rt::observe_field`; nano-ros does not judge value hazards | no definition of a value fault over σ (K26) | levels tests |
| `fdti` | Fact (plant) | 4.3 (`fdti`, as a bound) | `res::ml::check_fault_reaction` (charged before derived detection); `nr::ftti_budget::level_budgets` | conforms | none |
| `deadline_by` | Requirement | none | `res::extensions::resolves_deadline`, `run_checks` | no definition | none |
| `requirement` | Meta | none | `res::hazard_sentence::tag`, `sentence`; `nr::contract_monitors::requirement_text` | no definition (needs none) | none |
| `requirement.id` | Meta | none | as `requirement` | needs none | none |
| `requirement.source` | Meta | none | as `requirement` | needs none | none |

### 3.15 `modes.<name>`, `dwell`, `transitions[]`, `guard`, `requires[]`

| Key | Kind | Definition | Consuming readers | Verdict | Test |
|---|---|---|---|---|---|
| `description` | Meta | none | documentation | needs none | none |
| `requires` | Fact | none | `res::ml::check_modes` (`mode-requires-unguarded`), `resolve_ladder`; `res::value_rules::check_windows_and_exits`; `rt::recheck_modes` (`mode-availability`) | no definition (K26) | `a_lost_function_loses_its_modes_and_names_the_rung` |
| `requires[].lost` | Fact | none | lowered to `requires_lost`; `res::ml::check_fault_reaction`; `res::value_rules::check_windows_and_exits`; `rt::recheck_modes` | no definition | `a_level_after_a_loss_is_selected_by_it_...` |
| `fallback` | Requirement | none | `res::ml::resolve_ladder`; `res::safety_function::reaction_outputs`; `rt::recheck_modes`; `nr::ftti_budget::reaction_path`, `steps` | no definition (K26) | levels tests |
| `reaction` | Meta | none | `res::ml::resolve_ladder`, `fallback_route`; `rt::view::reaction_paths` | no definition | levels tests |
| `overrides` | Requirement | none | `res::ml::check_each_mode`, `apply_mode_overrides`; `nr::mode_variants::apply_mode` | no definition | none |
| `dwell` | Requirement (4.3: Design) | 4.3 `modes.dwell`, dyn | `res::ml::check_fault_reaction` (charged dwell); `res::value_rules::check_windows_and_exits` (`dwell-param`, `dwell-at-mrc`, `dwell-expiry`); `rt::tick_levels` (`dwell-runtime`); `nr::ftti_budget::level_budgets` | static conforms; run time **disagrees** (K29) | `timing::tests::dwell_has_a_floor_and_a_ceiling` (the `Dwell` type only) |
| `dwell.min` | Requirement | 4.3 | static only by decision (dyn) | conforms (decided) | none |
| `dwell.max` | Requirement | 4.3 | `rt::view::from_model` reads `max_ms.unwrap_or(duration_ms)` | **disagrees**: an absent `max` is read as `min` (K29) | as `dwell` |
| `dwell.param` | Fact | none | `res::value_rules::check_windows_and_exits` (`dwell-param`) | no definition | none |
| `dwell.source` | Meta | none | `res::budget_book` | needs none | none |
| `transitions` | Requirement (4.3: Design) | 4.3 `transitions[].guard.holds`, dyn | parsed into `exit`/`advance`; `res::value_rules::check_windows_and_exits` (`transition-target`, `transition-unwired`); `rt::recheck_modes` follows only an exit whose target is in a fallback sequence | **disagrees** with dyn: no monitor judges the formula (K30) | `a_level_after_a_loss_is_selected_by_it_and_its_exit_reenters_above` |
| `transitions[].to` | Meta | 4.3 | as `transitions` | as `transitions` | as above |
| `transitions[].guard` | Fact (Design) | 4.3 | as `transitions` | as `transitions` | as above |
| `guard.holds` | Fact (4.3: Design) | 4.3 | as `transitions` | as `transitions` | as above |
| `commands` | Requirement | lex §3.7 | `res::safety_function::check_commands` (`arbiter-bypass`, `commands-unreached`); `res::value_rules::check_predicates`; `rt::judge_publisher`, `observe_field` (`safe-state-violated`), `tick_levels` (`final-element-silent`) | no definition over σ (K26) | `a_level_holds_its_commands_from_its_bound` |
| `within` | Requirement | none | `res::ml::check_fault_reaction` (`level-within`); `derive::levels::judgements`; `rt::levels_within_of` (`level-within`); `nr::ftti_budget::level_budgets` | no definition (K26) | `a_level_is_judged_against_its_own_within` |

### 3.16 `fault_reaction` (a subscriber's)

| Key | Kind | Definition | Consuming readers | Verdict | Test |
|---|---|---|---|---|---|
| `on` | Fact | none | `res::ml::check_fault_reaction` | no definition | none |
| `reaction` | Meta | none | `res::ml::from_topic` (reaction walk), `check_fault_reaction`; `nr::ftti_budget::own_route_ms` | no definition | none |
| `within` | Requirement | 4.3, dyn | `res::ml::check_fault_reaction` (`reaction-within`); `nr::ftti_budget::own_route_ms`. **Not read by `rt`**: `hazard-reaction` judges `react + settle ≤ ftti` (`rt::reaction_of`, mod.rs:2280-2326) | static conforms; **unmonitored**, though dyn names `hazard-reaction` as its monitor (K31) | none |

### 3.17 `capabilities.<name>` and `when` predicates

| Key | Kind | Definition | Consuming readers | Verdict | Test |
|---|---|---|---|---|---|
| `all_of` | Meta | none | `res::value_rules::removed_by`, `group_count`; `res::ml::check_modes`; `rt::recheck_modes` | no definition | levels tests |
| `of` | Meta | none | `res::ml::resolve_hazards`; `rt::view::from_model` (value functions) | no definition | levels tests |
| `when` | Fact | lex §3.7 | `res::value_rules::check_predicates`, `removed_by`; `rt::observe_field` | no definition over σ (K26) | levels tests |
| `m` | Fact | none | `res::value_rules::group_count`; `rt::recheck_modes` | no definition | none |
| `field` | Fact | lex §3.7 | `res::value_rules::check_predicate_field` (`when-field-unknown`); `rt::observe_field` | syntax only | lexical fuzz |
| `equals`, `not_equals`, `lt`, `le`, `gt`, `ge` | Fact | lex §3.7 | `res::value_rules::predicate_kind_mismatch`; `rt::levels::eval` | syntax only; the comparison is defined only in code | lexical fuzz |

### 3.18 `arrival_curve` (a subscriber's)

| Key | Kind | Definition | Consuming readers | Verdict | Test |
|---|---|---|---|---|---|
| `rate` | Requirement | 4.3, dyn | parse check against the endpoint's `min_rate`; `rt::arrival_bound` → `rt::timing::ArrivalMonitor::arrive` (`arrival-curve-runtime`); `nr::entity_inventory::check_rx_arrival`, `nr::router_rule::topic_rates` | **disagrees** in rt: judged by the most permissive curve among the topic's subscribers (K15; recorded in dyn, not in the register) | `timing::tests` |
| `burst` | Requirement | 4.3 | as `rate` | as `rate` | `timing::tests` |
| `min_interarrival` | Requirement | 4.3 | `rt::view::from_model`; `nr::callback_record::input_release` | as `rate` | `f4_min_interarrival_at_the_subscriber` |

### 3.19 `safe_state`, `safe_state.settle`

| Key | Kind | Definition | Consuming readers | Verdict | Test |
|---|---|---|---|---|---|
| `emits` | Fact | 4.3 (`react(h)`) | `res::ml::advance`, `check_fault_reaction`; `rt::view::from_model`, `level_deadlines`; `nr::contract_monitors::reaction_safe_state`, `hazard_sinks` | conforms | hazard tests |
| `settle` | Fact (plant) | 4.3 `safe_state.settle`, dyn | `res::ml::walk_terms`, `check_fault_reaction`; `res::extensions::derived_settle`; `res::value_rules::settle_for`; `res::supervision`; `rt::view::from_model` (`settle_ms`), `rt::reaction_of`, `levels_within_of`; `nr::ftti_budget::settle_ms`, `nr::monitor::check_hazard` | conforms | levels tests |
| `settle.duration` | Fact (plant) | 4.3 | as `settle` | conforms | levels tests |
| `settle.response` | Fact (plant) | none | `types::SafeState::response_ms`; `res::ml::walk_terms`; `res::supervision::overrun_rows`, `early_fit` | no definition | none |
| `settle.source` | Meta | none | `res::budget_book` | needs none | none |
| `settle.supervise` | Requirement | none | `res::supervision::check` (`supervised-fit`, `supervised-early`); not realized by play_launch's runtime | no definition (K26); unmonitored | none |

### 3.20 Budget map form (`{ duration, param, source, supervise }`)

| Key | Kind | Definition | Consuming readers | Verdict | Test |
|---|---|---|---|---|---|
| `duration` | Requirement | that of the bound it is on | every reader of the bound | as the bound | as the bound |
| `param` | Fact | lex §4 | `res::value_rules::check_param_bindings` (`max-age-param`), `check_windows_and_exits` (`dwell-param`) | no definition | none |
| `source` | Meta | none (2.1 kinds) | `res::budget_book::check_budget_rule`, `is_measured`; `res::period_range::work_of`, `set_period`; `res::extensions::derive_hazard_bounds`; `res::supervision::check` | no definition; `source: { measured }` *deprecated* (K25) | `conformance/k12-measured-facts-in-a-contract` |
| `supervise` | Requirement | none | `res::supervision::check`, `overrun_rows`, `resolve_reaction`, `executor_long_callback`; `nr::contract_monitors::route_supervision_of` (the route row's deadline and reaction) | no definition (K26); unmonitored in play_launch | none |

### 3.21 `source.measured`, `source.measured.terms.<t>`, `source.derived` (all deprecated or records)

| Key | Kind | Definition | Consuming readers | Verdict | Test |
|---|---|---|---|---|---|
| `measured.max`, `.n`, `.period`, `.margin`, `.run`, `.terms` | Fact / Requirement (`margin`) / Meta (`run`); *deprecated* | none (4.3 `measured.links` replaces it for links) | `check::links::measured_max_ms` (fallback, one release); `res::budget_book::rule_arithmetic`, `check_budget_rule` (`budget-rule`); `res::period_range::tick_budgets`; `res::supervision::longest_callback` | deprecated by the parser, `Live` in the table (K25) | `conformance/k12-measured-facts-in-a-contract` |
| `terms.<t>.max`, `.n`, `.period` | Fact; *deprecated* | none | as above | as above | as above |
| `derived.by`, `.version`, `.sha256`, `.inputs`, `.trace` | Fact (a record) | none | `res::extensions::derivation`, `render_*` (printing, lock); the model's `*_derived` records are read by nothing, by decision (census baseline) | needs none (a record) | none |

### 3.22 `supervise`, `supervise.observes`, `.early`, `.resume`

| Key | Kind | Definition | Consuming readers | Verdict | Test |
|---|---|---|---|---|---|
| `supervise.reaction` | Fact | none | `res::supervision::resolve_reaction`; `nr::contract_monitors::model_reaction_ids` | no definition | none |
| `supervise.enters` | Fact | none | `res::supervision::resolve_reaction` | no definition | none |
| `supervise.observes` | Fact | none | `res::supervision::observation` | no definition; see K17 for how its period is read | none |
| `observes.input`, `observes.reached` | Fact | lex §3.7 | `res::supervision::observation` | no definition | none |
| `early.within`, `early.decrease` | Requirement | lex §6.5 | `res::supervision::early_fit` (`supervised-early`); the lowered `EarlyCheckContract` is read by no realizer (census baseline) | no definition | none |
| `resume.after` | Fact | none | `res::supervision::resume_gap` | no definition | none |

### 3.23 Service-call keys: `on_timeout`, `retry`, `{ reaction }`

| Key | Kind | Definition | Consuming readers | Verdict | Test |
|---|---|---|---|---|---|
| `on_timeout.enters`, `.reaction`, `.retry`, `.then` | Meta / Fact | none | `res::ml::judge_calls`; `res::value_rules::call_spellings` | no definition | none |
| `retry.attempts`, `retry.backoff` | Fact | none | `res::ml::judge_calls` (via `RetryDecl::attempts`, `backoff_ms`) | no definition | none |
| `on_rejected` / `then` map: `enters`, `reaction` | Meta | none | `res::ml::judge_calls` | no definition | none |

nano-ros reads none of the call keys (`on_timeout`, `timeout_ms`, `idempotent`
have no reader there).

### 3.24 `links.<name>`

| Key | Kind | Definition | Consuming readers | Verdict | Test |
|---|---|---|---|---|---|
| `max_transport` | Requirement | 4.3 `links.<n>.max_transport`, T1 | `types::transport::apply_links`; `check::links::judge_links_on_target` (`link-unsourced`, `link-measured-exceeds`); `derive::graph::build_path_graph`; `res::ml::walk_terms`, `call_cross`, `from_topic`; `res::manifest_graph::build_global_graph`, `build_path_graph`; `res::link_samples::check_against` (`transport-exceeded`, by decision not live) | conforms (K11), except that the field doc still prescribes `source: { measured }` (K25) and `link-unsourced` cannot be silenced by a configuration bound (K32) | `conformance/k11-*` |
| `clock` | Fact (2.1: Fact, target) | none | `play_launch commands/measure.rs` (advice text only); the model's `LinkContract.synced` is read by nothing | **disagrees** with 2.1 and rule 6: a target fact in the contract; no rule reads it (K19) | none |

### 3.25 `topics.<t>.external` map form, `on_silence`

| Key | Kind | Definition | Consuming readers | Verdict | Test |
|---|---|---|---|---|---|
| `external.side` | Meta | rel `topic_ext` | as `topics.external` | conforms | oracle |
| `external.on_silence` | Fact | none | `rt::view::from_model` (presence only, `silence_handled`, view.rs:845-849) | presence only | none |
| `on_silence.after` | Fact | none | none: the value is lowered to `TopicContract.on_silence_after_ms` and tested only for `is_some()` | **unread** (K27) | none |

### 3.26 `independence[]`, `deviations[]`

| Key | Kind | Definition | Consuming readers | Verdict | Test |
|---|---|---|---|---|---|
| `independence.of` | Meta | none | `res::independence::pairs`, `check_independence` | no definition | none |
| `independence.coupling_factors` | Requirement | none | `res::independence::check_independence`, `check_cpus` | no definition | none |
| `deviations[].rule`, `.at`, `.reason` | Meta | none | `res::acknowledge::matches`, `apply` | needs none | none |

### 3.27 Rows in unreachable contexts

`modes.<m>.exit`, `.advance` and `.min_dwell` are `Removed` rows, so their
child contexts can never be entered, yet five child rows are `Live`:
`Exit.holds`, `Exit.to`, `Advance.holds`, `DwellRange.min`, `DwellRange.max`
(`field_table.rs` 1685-1720). The parser never calls
`reject_unknown_keys(…, Context::Exit | Advance | DwellRange)`. Finding K24.

## 4. Platform-file keys

`sched/src/platform.rs` `PlatformFile`; `measured:` is
`types/src/measured.rs`, `realization:` is `types/src/realization.rs`.

| Key | Kind (2.1) | Definition | Consuming readers | Verdict | Test |
|---|---|---|---|---|---|
| `measured.links.<n>.max` | Fact, target | 4.3 | `check::links::judge_links_on_target`; `res::budget_book::check_budget_rule` | conforms (K11) | `conformance/k11-*` |
| `measured.links.<n>.n`, `.run` | Fact / Meta | 4.3 | printed only | needs none | none |
| `measured.timers.<node>/<path>.jitter` | Fact, target | dyn (`tol`), T2 | `res::ml::fold_measured` (and `types::measured::Measured::fold_timers`); then every reader of `timer.jitter` | conforms (K12) | `conformance/k12-target-jitter-over-contract`, `k9-*` |
| `measured.paths.<node>/<path>.max` | Fact, target | none | none: read only by `Measured::is_empty`; `play_launch measure` does not write it | **unread** (K33) | none |
| `measured.ages.<node>/<sub>.max` | Fact, target | none | none, as `paths` | **unread** (K33) | none |
| `realization.nodes.<n>.fault_reaction.<e>.mechanism` | Design, realization | none | `types::realization::apply_realization` (folded by `res::ml::fold_realization`); then `rt::view::from_model` (`via_diagnostics`), `res::ml::detector_interval_ms` | no definition | none |
| `realization.nodes.<n>.supervise.<b>.{mechanism, early, resume}` | Design, realization | none | folded as above; `res::supervision`; `nr::contract_monitors::route_supervision_of` (mechanism) | no definition | none |
| `realization.nodes.<n>.deadline_policy.<p>`, `realization.event_chains.<c>.deadline_policy` | Design, realization | none | folded into `miss`'s action; `res::sched_loader::derive_reservations`; `nr::violation_agreement::node_actions`, `contract_deadline_policies` | no definition | none |
| `realization.nodes.<n>.reservations.{sub,srv}.<e>.{budget, period}` | Design, realization | none | folded into `budget_ms`/`budget_period_ms`; `res::sched_loader::derive_reservations`; `nr::rtos_realizer::realize_rtos`, `nr::callback_record` | no definition | none |
| `realization.event_chains.<c>.supervise` | Design, realization | none | folded; `res::supervision` | no definition | none |
| `supervision.tick`, `supervision.switch` | Fact, target | none | `res::sched_loader::platform_supervision` → `res::supervision::platform`, `detection` | no definition | none |
| `target`, `priority_assignment`, `reservations`, `resources.{rt_priority_band, isolated_cpus, rr_timeslice}`, `overrides.<n>.{priority, core, sched_class, cpus, nice, uclamp_min, uclamp_max, budget}` | Design, realization / Fact, target (`resources`) | none (the scheduling schema, rlm `docs/scheduling.md`) | `sched::platform::validate_posix*`, `sched::mapper`, `sched::chain_aware_mapper::realize_posix`; `res::sched_loader::derive_sched_plan`, `derive_reservations`, `posix_budgets`; play_launch `execution/sched_plan.rs`, `sched.rs::apply_task` | outside 4.3; not audited further | none |

## 5. Findings

Each is proposed as a register entry in the format of contract-semantics.md
section 5.3. Numbering continues from K13.

| # | Key or quantity | As found in the code | Conform to |
|---|---|---|---|
| K14 | `pub.min_rate` at run time, nano-ros | `nr::monitor::check_rate` (monitor.rs:1256-1335) counts publishes over a window of `RATE_CHECK_INTERVAL_US` = 5 s (monitor.rs:426) and fires when fewer than `floor(min_rate · window)` arrived: the mean-rate check K9 removed from play_launch. A 400 ms stall after on-time publishes at 20 Hz passes a 10 Hz bound | 4.3 `min_rate` (a gap of 1/f + tol, unverified without tol); the `k9-*` trace cases run through nano-ros's monitor |
| K15 | Run-time attribution to one endpoint (`pub.min_rate`, `sub.max_age`, `arrival_curve`), play_launch | `rt::rate_gap_bound` (mod.rs:876-901) takes the WEAKEST declared `min_rate` among a topic's publishers and judges every publisher handle on the topic with it (mod.rs:537-545), including publishers that declare no rate or `aperiodic: true`: a stalled 100 Hz publisher beside a 1 Hz one is judged against 1 Hz, and an undeclared publisher's silence is a violation. `rt::check_max_age` ignores the taking subscription (`let _ = sub_handle`, mod.rs:971) and compares one take's age with every declared subscriber's `max_age`. `arrival-curve-runtime` uses the most permissive curve among the topic's subscribers (dyn records this, the register does not) | 4.3: each definition quantifies over one endpoint's events (`pub_p`, `recv(N, E, …)`) |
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

### Register entries the audit confirms

- **K1, K2**: `rt::check_drop` judges the window bound and the consecutive run per subscription, by stamp (`drop.rs`); nano-ros reads no `drop` (section 7 decision 3 holds).
- **K4**: one `types::consequence::sampling_cost_ms`, called by `derive::view` and `res::manifest_graph::sampling_cost_ms`.
- **K5**: one clause set, `judge_route`, called by both; but see K18 for what that clause set computes.
- **K7**: `derivable-rate`/`rate-mismatch`, `derivable-min-rate`/`min-rate-mismatch`, `derivable-criticality`/`criticality-mismatch` present.
- **K9**: fixed in play_launch (`rate_gap_bound`, `tick_rate_gaps`, `rate-unverified`); **not** in nano-ros (K14).
- **K10**: `effective_topic_rate` in rlm and the resolver's merged rules; two resolver readers remain (K17).
- **K11**: `judge_links_on_target`, with the gap K32.
- **K12**: the contract's `jitter` and `source: { measured }` warn and `migrate` reports them; the model still carries the resolve target's jitter (K20), and two more target facts remain in the contract (K19).
- **K13**: `sub.min_rate` and `miss`'s window are still unmonitored, as stated; K21, K30 and K31 add keys the entry does not list.

## 6. What the audit could not determine

- Whether nano-ros's runtime monitors realize `arrival_curve`, `max_jitter`
  or an event chain's `max_latency` anywhere outside the files searched
  (`nr::contract_monitors`, `nr::monitor`, `nr::ftti_budget`): no reader of
  the model fields was found, so they are treated as unrealized there.
- Whether `nr::entity_inventory::buffer_diagnostics` consumes `buffer` or only
  reports it.
- The scheduling platform keys (section 4, last row) were listed with their
  readers but not judged: no definition covers them, and they sit outside
  4.3's scope.
- Whether the dwell false positive of K29 occurs in practice depends on a
  run in which a dwelling level hands over while its mode stays lost; no
  existing test drives the engine through that sequence.
