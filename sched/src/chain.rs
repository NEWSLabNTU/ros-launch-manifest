//! Chain-aware types (Phase 44.3, design
//! `docs/superpowers/specs/2026-07-17-chain-aware-mapper-design.md`):
//! per-path trigger facts and resolved chains, consumed by
//! [`crate::chain_aware_mapper::ChainAwareMapper`].
//!
//! These mirror `ros-launch-manifest-types::EffectiveTrigger`/`ChainDecl`
//! (W1 report) minimally rather than depending on the `types` crate — the
//! sched crate has no dependency on `ros-launch-manifest-types` today (see
//! `sched/Cargo.toml`) and is kept FQN-string-based/dependency-light,
//! consistent with [`crate::resolve::SchedNode`] and
//! [`crate::mapper::MapperNode`]. Callers (a resolver, wave 4) translate
//! from the real `types` crate's `PathDecl::effective_trigger()` /
//! `ChainDecl` into these when building [`crate::mapper::MapperInput`].
//!
//! **Phase 45.3 scoping note** (`docs/design/system-model-sched-ssot.md`
//! "Type sharing"): retiring this mirror in favor of a `sched` → `types`
//! dependency is a separate cleanup, deliberately NOT done here. What this
//! phase adds is `Serialize`/`Deserialize` on the resolved types below
//! (`ResolvedChain`, `ChainElement`, `MapperPath`, `ChainAwareDetail`,
//! `ChainSemantics`, `EffectiveTrigger`) so the `model` crate can embed them
//! verbatim as the shared scheduling-structure schema
//! — one resolved-side schema, no third hand-mirror. `MapWarning` /
//! `MapDiagnostics` are a `--explain`-time diagnostic, not embedded in the
//! model, and are intentionally left non-serializable.

use serde::{Deserialize, Serialize};

use crate::mapper::Criticality;

/// Mirrors `ros_launch_manifest_types::EffectiveTrigger` (W1 report): the
/// resolved trigger fact for one declared path, after the legacy-`input:`
/// derivation rule has already been applied by the caller.
///
/// Serde shape: **adjacently tagged**, lowercase (`kind`/`value`) — e.g.
/// `kind: timer\nvalue: { rate_hz: 10.0 }`, `kind: input\nvalue: [a, b]`,
/// `kind: once` (no `value:`). Deliberately NOT externally tagged (the
/// default, and what `types::Trigger` uses for its JSON-consumed form):
/// `serde_yaml_ng` renders externally-tagged non-unit variants as a YAML
/// *tag* (`!timer`) rather than a nested map, which round-trips but reads
/// surprisingly in a hand-inspected `system_model.yaml`. Adjacent tagging
/// gives a plain, uniform mapping shape across unit/newtype/struct variants
/// and is what this type actually gets embedded through (YAML, not JSON).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "lowercase")]
pub enum EffectiveTrigger {
    /// Clock-sampled: fires on a wall-clock timer at `rate_hz`.
    Timer { rate_hz: f64 },
    /// Event-driven: fires when (all/any of, per `sync:`) these endpoints
    /// receive data. The endpoint names themselves aren't interpreted by
    /// this crate.
    Input(Vec<String>),
    /// Fires exactly once (e.g. a map loader).
    Once,
    /// Fires at caller-unpredictable times (e.g. a service/action server):
    /// an aperiodic task. `spontaneous` before model schema 4, read under
    /// that name too.
    #[serde(alias = "spontaneous")] // terms: allow (schema 3 on read)
    Aperiodic,
    /// Fires on a QoS event of these subscribers (since v0.3.68, register
    /// K54): `kind: event`, `value: { kind: deadline_missed, endpoints: [a]
    /// }`. Never released by a take; at most once per detection time (the
    /// deadline, or the lease duration).
    Event {
        kind: ros_launch_manifest_types::QosEvent,
        endpoints: Vec<String>,
    },
    /// Fires on an E2E verdict (a refused or reported frame) of these
    /// protected topics (since v0.3.70, nano-ros #7776): `kind: e2e_verdict`,
    /// `value: { topics: all | [/t], depth: N }`. Never released by a take;
    /// ranked by its `max_latency` as an input path, like `event`.
    #[serde(rename = "e2e_verdict")]
    E2eVerdict(ros_launch_manifest_types::E2eVerdictTrigger),
    /// No trigger fact could be derived (no explicit `trigger:`, no legacy
    /// `input:`).
    Unclassified,
}

impl EffectiveTrigger {
    /// The timer period in milliseconds, or `None` for anything but
    /// `Timer` with a positive `rate_hz`.
    pub fn period_ms(&self) -> Option<f64> {
        match self {
            EffectiveTrigger::Timer { rate_hz } if *rate_hz > 0.0 => Some(1000.0 / rate_hz),
            _ => None,
        }
    }
}

/// One of a node's declared causal paths, as seen by the mapper (design
/// steps 1 and 6). Also the per-(node, path) requirement-facts unit — the
/// "mapper input" both a Linux runtime and an RTOS realizer's own mapper
/// read. (The 45.2 model-embedding of this was reverted 2026-07-20;
/// consumers call this algorithm crate directly. See scheduling.md
/// §"Cross-repo design agreement".)
///
/// Carries two of the four per-path requirement facts the cross-repo
/// agreement names (this crate's `docs/scheduling.md` §"Cross-repo design
/// agreement"): the effective **trigger** and the **deadline**
/// (`max_latency_ms`). The third, **criticality**, lives one level up on
/// [`crate::mapper::MapperNode`] (it is a
/// per-node, not per-path, fact). The fourth, **budget** (the six-dim RTOS
/// mapper's WCET/execution-time dimension — distinct from the deadline), is
/// [`Self::exec_ms`]: usually `None` today (contracts declare deadlines, not
/// WCETs), but the shared schema must carry a slot for the fact the
/// consumer's mapper wants. Unit matches [`ChainElement::Boundary::exec_ms`]
/// (milliseconds, no invented WCET).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapperPath {
    pub name: String,
    pub effective_trigger: EffectiveTrigger,
    /// Declared end-to-end latency budget for this path (`max_latency_ms`
    /// in the contract vocabulary) — the **deadline** fact, when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_latency_ms: Option<f64>,
    /// Declared execution-time **budget** (WCET) for this path, in
    /// milliseconds — the six-dim RTOS mapper's `budget` dimension, distinct
    /// from the deadline. `None` when not declared (no WCET is ever
    /// invented). Same unit/convention as
    /// [`ChainElement::Boundary::exec_ms`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exec_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outputs: Vec<String>,
    /// Declared tolerable variation in this path's latency (phase 67
    /// `max_jitter`). A *spread*, not a second deadline: a path carrying one
    /// has a stability requirement that best-effort placement cannot honour,
    /// which is the only thing the mapper does with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_jitter_ms: Option<f64>,
    /// Declared deadline-miss handling (phase 67 `miss:`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub miss: Option<MapperMiss>,
}

/// Deadline-miss handling, mirrored from the contract vocabulary.
///
/// A mirror rather than a re-export because the mapper types are
/// `Serialize + Deserialize` (they cross the plan boundary as data) while the
/// contract types are Serialize-only — contracts are read by a hand-rolled
/// parser that carries source spans serde cannot provide.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MapperMiss {
    /// Weakly-hard (m,K): at most `n` missed deadlines per `w` releases.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerate_n: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerate_w: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consecutive: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<MapperMissAction>,
}

impl MapperMiss {
    /// True when this declaration requires the system to KNOW a deadline was
    /// missed — which is every form of it. Tolerating `n` per `w` means
    /// counting them; acting on one means noticing it. On a reservation that
    /// is `SCHED_FLAG_DL_OVERRUN`.
    pub fn requires_detection(&self) -> bool {
        self.tolerate_n.is_some() || self.consecutive.is_some() || self.action.is_some()
    }
}

/// What happens to a job that misses its deadline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MapperMissAction {
    #[default]
    Continue,
    SkipNext,
    Abort,
}

impl MapperMissAction {
    /// Whether Linux can actually deliver this action, as opposed to merely
    /// recording that it was asked for.
    ///
    /// `Continue` is what CBS already does when a reservation is exhausted.
    /// The other two describe an obligation on the NODE — `rclcpp` offers no
    /// hook to drop a release or interrupt a callback mid-execution — so a
    /// realizer must report them rather than silently substituting `Continue`.
    pub fn is_enforceable_on_linux(self) -> bool {
        matches!(self, MapperMissAction::Continue)
    }
}

/// A node's declared exclusion relation between its own paths (phase 67),
/// mirrored here so the `model` crate can embed it — the same reason
/// [`MapperMiss`] lives in this crate.
///
/// # Absent is not empty
///
/// This distinction is the whole content of the type and is easy to flatten by
/// accident. An ABSENT declaration means every path serialises: that is the
/// safe answer, and it is what both realizations already do (`rclcpp`'s
/// implicit group is `MutuallyExclusive`, and embedded executors commonly
/// default the same way). `exclusive: []` is the OPPOSITE claim — every path may
/// run concurrently. Modelling this as a bare `Vec` would make the two
/// identical; it is carried as a presence/absence in the map that holds it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConcurrencyContract {
    /// Sets of path names that must not run concurrently with one another.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclusive: Vec<Vec<String>>,
}

/// A chain's declared latency semantics.
///
/// **Nothing branches on this** — not the mapper, not the checker, not any
/// arithmetic anywhere. It used to mirror `types::ChainSemantics`, which was
/// removed with `chains:` in phase 68 W4 precisely because it was write-only.
/// It survives here only because it is a field of the derived `ResolvedChain`
/// that crosses into `system_model.yaml` and on to its realizers; every route
/// this crate now sees is derived, and a derived route is `Reaction`.
///
/// Serde shape: lowercase string (`reaction` | `age`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChainSemantics {
    Reaction,
    Age,
}

/// One `(node, path)` link inside a chain [`ChainElement::Segment`], in
/// source-to-sink topological order. A named struct (rather than a bare
/// `(String, String)` tuple) so the cross-repo `system_model.yaml` is
/// self-documenting — the fields serialize as `node:`/`path:` mappings, not
/// an unlabeled two-element sequence.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegmentNode {
    pub node: String,
    pub path: String,
}

/// One element of a resolved chain's clock-segmented decomposition (design
/// "Model: clock-segmented chains"). Already resolved by the caller
/// (wave 4): `via` scopes flattened, and each segment's
/// `nodes_in_topo_order` already computed in source-to-sink order (design
/// issue #3 — fan-in longest-path-to-sink/deadline/name tie-breaks require
/// the launch DAG, which only the caller has; this crate consumes the
/// already-linearized result).
///
/// Serde shape: **adjacently tagged**, snake_case (`kind`/`value`) — same
/// rationale as [`EffectiveTrigger`] (avoids `serde_yaml_ng`'s YAML-tag
/// rendering of externally-tagged struct variants): `kind: segment\nvalue:
/// { nodes_in_topo_order: [...] }` / `kind: boundary\nvalue: { node: ...,
/// path: ..., period_ms: ... }`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum ChainElement {
    /// A maximal run of `trigger: input` path links, in source-to-sink
    /// topological order. Each entry is a [`SegmentNode`].
    Segment {
        nodes_in_topo_order: Vec<SegmentNode>,
    },
    /// A `trigger: timer` hop crossed by the chain. `period_ms` is
    /// `1000 / rate_hz`; `exec_ms` is an optional declared execution-time
    /// fact (no WCETs are invented — `None` when not declared).
    Boundary {
        node: String,
        path: String,
        period_ms: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        exec_ms: Option<f64>,
        /// What the element is to the chain beyond its place in the order
        /// (since v0.3.50). `None`: an ordinary boundary the chain crosses.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        role: Option<ElementRole>,
    },
}

/// The role of a chain element (since v0.3.50, ros-launch-manifest#18).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ElementRole {
    /// The path that publishes the chain's input: the chain's stimulus. The
    /// chain starts at its publication, so neither its period nor its
    /// execution counts toward the chain's latency or feasibility, and an
    /// absent WCET on it is not missing evidence. It stays in the chain,
    /// so the ranking and the precedence a realizer takes from the chain's
    /// head keep it; it still interferes with everything else as any path
    /// does, and keeps its own deadline.
    Stimulus,
}

/// A declared chain (`chains:`), fully resolved against the launch DAG
/// (design steps 1–2 input). The resolved chain shape both a Linux runtime
/// and an RTOS realizer's mapper consume — via this algorithm
/// crate directly, not embedded in the model (the 45.2 embedding was
/// reverted 2026-07-20).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResolvedChain {
    pub name: String,
    /// Chain criticality, used for chain ordering (design step 3:
    /// "criticality desc"). The W1 vocabulary has no chain-level
    /// `criticality` field, so the caller derives this as the **max**
    /// over the chain's member nodes' `criticality` (documented choice —
    /// a pure aggregation of already-available per-node facts, not
    /// mapper logic).
    pub criticality: Criticality,
    /// The chain's declared end-to-end latency budget.
    pub max_latency_ms: f64,
    pub semantics: ChainSemantics,
    pub elements: Vec<ChainElement>,
}

/// One rank decision's per-(node, path) detail, for `--explain` support
/// (design step 8). Returned by
/// [`crate::mapper::SchedMapper::map_with_diagnostics`]. These are the
/// LINUX REALIZATION — PiCAS fixed-priority ranks a Linux runtime
/// applies; an RTOS realizer ignores them entirely and derives
/// its own kernel-feature bindings from the resolved structure instead
/// (`provenance` may still surface for cross-platform diagnostics).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChainAwareDetail {
    pub node: String,
    /// `None` only if a future caller ever needs a node-level (not
    /// path-level) rank decision; the `chain_aware` mapper always
    /// populates this today.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The path's final priority (POSIX RT priority, same convention as
    /// [`crate::resolve::ResolvedTask::priority`]).
    pub priority: i64,
    /// One-line human-readable provenance, e.g.
    /// `derived(chain_aware: sensing_to_actuation S2 drain 2/2 -> prio 44)`.
    pub provenance: String,
}

/// A diagnostic surfaced while deriving a plan (design step 8: chain
/// feasibility, co-location warnings, etc). Additive — not every mapper
/// produces any.
#[derive(Clone, Debug, PartialEq)]
pub enum MapWarning {
    /// A chain's `sampling_cost` (design "Model: clock-segmented chains")
    /// consumes its entire declared budget or more — scheduling cannot fix
    /// this (period/architecture change required). The chain is excluded
    /// from priority shaping; its members keep their local-fact priorities.
    /// The chain was judged FEASIBLE, but one or more of its timer boundaries
    /// carries no WCET (`exec_ms`), so the sampling cost was computed with
    /// those hops counted as ZERO execution time.
    ///
    /// This is not a scheduling problem — it is an evidence problem. Absent is
    /// not zero: the verdict is optimistic by an unknown amount, and reporting
    /// it as a plain `feasible` would claim headroom nobody measured. The
    /// standing analysis is that the feasibility check assumes `B_i = 0` and
    /// `C_i = 0` wherever a WCET is missing; this warning makes
    /// the assumption visible at the point it is made rather than leaving it in
    /// a doc comment.
    ChainFeasibleWithoutWcet {
        chain: String,
        /// `node/path` of each boundary counted as zero.
        boundaries_without_wcet: Vec<String>,
    },
    ChainInfeasible {
        chain: String,
        sampling_cost_ms: f64,
        budget_ms: f64,
    },
    /// Two or more nodes ended at the same real-time priority. Band
    /// compression collapses adjacent ranks, and an exact tie of the ranking
    /// fact is kept as one rank, so this is a state the mapper itself
    /// produces.
    ///
    /// A fact, not a defect: these nodes share a level and run first-come
    /// under `SCHED_FIFO`. A started job runs to completion against its
    /// equals, which is what the response-time proof models (one level, one
    /// slot per node), provided no tied node's job suspends or calls
    /// `sched_yield` mid-job (`proofs/docs/premises.md`). Whether the group's
    /// combined work can make one of them miss is the response-time
    /// analysis's answer, not this report's, so a consumer should show it as
    /// information. `SCHED_RR` is never derived, because its slice expiry
    /// preempts a job in favour of an equal, which the proof does not model.
    ///
    /// The name predates `v0.3.66`, when a tie could still be "mitigated" by
    /// deriving `SCHED_RR`. It is kept for compatibility and is to become
    /// `PriorityTie` at the next schema bump.
    ///
    /// `rr_timeslice_us` (the host's slice; absent means the platform file did
    /// not state it, not "assume the default") and `shortest_period_us` are
    /// information for the reader and decide nothing.
    UnmitigatedPriorityTie {
        priority: i64,
        nodes: Vec<String>,
        rr_timeslice_us: Option<u64>,
        shortest_period_us: Option<u64>,
    },
    /// The platform's `rt_priority_band` is narrower than the number of
    /// distinct priority classes that remain after every *legal* collapse
    /// (within segments, then within the same chain) has been applied —
    /// design step 7 / issue #5 forbids collapsing across the
    /// chain/non-chain divide or across criticality buckets, so the mapper
    /// keeps the least-bad assignment (clamping the lowest classes into
    /// `band.min`, which introduces cross-chain/bucket *ties*, never
    /// inversions) and reports it here instead of silently pretending the
    /// band fit.
    BandTooNarrow {
        /// Distinct priority classes remaining after legal collapse.
        distinct_classes: usize,
        /// The band's inclusive width (`max - min + 1`).
        band_width: usize,
        /// Human-readable labels of the classes that were clamped into
        /// `band.min` (Phase 44.4 review, cosmetic-6): `chain '<name>'`
        /// for chain-owned classes, `non-chain bucket` for the
        /// criticality-bucketed remainder. Deduped, ranked order preserved.
        clamped: Vec<String>,
    },
}

/// The richer output of [`crate::mapper::SchedMapper::map_with_diagnostics`]:
/// per-(node, path) rank provenance plus any warnings, alongside the
/// [`crate::mapper::SchedPlan`] itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapDiagnostics {
    pub details: Vec<ChainAwareDetail>,
    pub warnings: Vec<MapWarning>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip<T>(value: &T) -> T
    where
        T: Serialize + serde::de::DeserializeOwned,
    {
        let yaml = serde_yaml_ng::to_string(value).expect("serialize");
        serde_yaml_ng::from_str(&yaml).expect("deserialize")
    }

    #[test]
    fn effective_trigger_roundtrips_every_variant() {
        for v in [
            EffectiveTrigger::Timer { rate_hz: 10.0 },
            EffectiveTrigger::Input(vec!["a".into(), "b".into()]),
            EffectiveTrigger::Once,
            EffectiveTrigger::Aperiodic,
            EffectiveTrigger::Event {
                kind: ros_launch_manifest_types::QosEvent::DeadlineMissed,
                endpoints: vec!["cmd".into()],
            },
            EffectiveTrigger::E2eVerdict(ros_launch_manifest_types::E2eVerdictTrigger {
                topics: ros_launch_manifest_types::VerdictTopics::Listed(vec!["/cmd".into()]),
                depth: 4,
            }),
            EffectiveTrigger::E2eVerdict(ros_launch_manifest_types::E2eVerdictTrigger {
                topics: ros_launch_manifest_types::VerdictTopics::All,
                depth: 1,
            }),
            EffectiveTrigger::Unclassified,
        ] {
            assert_eq!(roundtrip(&v), v);
        }
    }

    #[test]
    fn effective_trigger_yaml_shape() {
        // adjacently tagged: kind/value, no `!tag` YAML tag syntax.
        let timer = EffectiveTrigger::Timer { rate_hz: 10.0 };
        assert_eq!(
            serde_yaml_ng::to_string(&timer).unwrap().trim(),
            "kind: timer\nvalue:\n  rate_hz: 10.0"
        );
        let input = EffectiveTrigger::Input(vec!["a".into()]);
        assert_eq!(
            serde_yaml_ng::to_string(&input).unwrap().trim(),
            "kind: input\nvalue:\n- a"
        );
        // unit variants: just the tag, no `value:` key at all.
        let once = EffectiveTrigger::Once;
        assert_eq!(
            serde_yaml_ng::to_string(&once).unwrap().trim(),
            "kind: once"
        );
        let unclassified = EffectiveTrigger::Unclassified;
        assert_eq!(
            serde_yaml_ng::to_string(&unclassified).unwrap().trim(),
            "kind: unclassified"
        );
    }

    #[test]
    fn chain_semantics_roundtrips_lowercase() {
        assert_eq!(
            serde_yaml_ng::to_string(&ChainSemantics::Reaction)
                .unwrap()
                .trim(),
            "reaction"
        );
        assert_eq!(
            serde_yaml_ng::to_string(&ChainSemantics::Age)
                .unwrap()
                .trim(),
            "age"
        );
        assert_eq!(
            roundtrip(&ChainSemantics::Reaction),
            ChainSemantics::Reaction
        );
        assert_eq!(roundtrip(&ChainSemantics::Age), ChainSemantics::Age);
    }

    #[test]
    fn mapper_path_roundtrips() {
        // with both deadline (max_latency_ms) and budget (exec_ms) present
        let p = MapperPath {
            name: "main".into(),
            effective_trigger: EffectiveTrigger::Timer { rate_hz: 20.0 },
            max_latency_ms: Some(30.0),
            exec_ms: Some(4.5),
            inputs: vec!["/sensing/pointcloud".into()],
            outputs: vec!["/perception/objects".into()],
            max_jitter_ms: Some(2.0),
            miss: None,
        };
        let yaml = serde_yaml_ng::to_string(&p).unwrap();
        assert!(yaml.contains("max_latency_ms: 30.0"), "{yaml}");
        assert!(yaml.contains("exec_ms: 4.5"), "{yaml}");
        assert_eq!(roundtrip(&p), p);

        // exec_ms omitted when None (the common case: contracts declare a
        // deadline, rarely a WCET) — the slot exists but isn't emitted.
        let no_budget = MapperPath {
            exec_ms: None,
            ..p.clone()
        };
        assert!(
            !serde_yaml_ng::to_string(&no_budget)
                .unwrap()
                .contains("exec_ms"),
        );
        assert_eq!(roundtrip(&no_budget), no_budget);
    }

    #[test]
    fn chain_element_roundtrips_segment_and_boundary() {
        let segment = ChainElement::Segment {
            nodes_in_topo_order: vec![
                SegmentNode {
                    node: "detector".into(),
                    path: "main".into(),
                },
                SegmentNode {
                    node: "tracker".into(),
                    path: "main".into(),
                },
            ],
        };
        assert_eq!(roundtrip(&segment), segment);

        let boundary = ChainElement::Boundary {
            node: "planner".into(),
            path: "main".into(),
            period_ms: 50.0,
            exec_ms: Some(5.0),
            role: None,
        };
        assert_eq!(roundtrip(&boundary), boundary);

        // adjacently tagged, snake_case; segment entries are named
        // node:/path: mappings, not unlabeled tuples.
        let seg_yaml = serde_yaml_ng::to_string(&segment).unwrap();
        assert!(seg_yaml.starts_with("kind: segment"), "{seg_yaml}");
        assert!(seg_yaml.contains("node: detector"), "{seg_yaml}");
        assert!(seg_yaml.contains("path: main"), "{seg_yaml}");
        assert!(
            serde_yaml_ng::to_string(&boundary)
                .unwrap()
                .starts_with("kind: boundary")
        );
    }

    #[test]
    fn resolved_chain_roundtrips() {
        let chain = ResolvedChain {
            name: "sensing_to_actuation".into(),
            criticality: Criticality::High,
            max_latency_ms: 100.0,
            semantics: ChainSemantics::Reaction,
            elements: vec![
                ChainElement::Segment {
                    nodes_in_topo_order: vec![SegmentNode {
                        node: "detector".into(),
                        path: "main".into(),
                    }],
                },
                ChainElement::Boundary {
                    node: "planner".into(),
                    path: "main".into(),
                    period_ms: 20.0,
                    exec_ms: None,
                    role: None,
                },
            ],
        };
        assert_eq!(roundtrip(&chain), chain);
    }

    #[test]
    fn chain_aware_detail_roundtrips() {
        let d = ChainAwareDetail {
            node: "/perception/tracker".into(),
            path: Some("main".into()),
            priority: 44,
            provenance: "derived(chain_aware: sensing_to_actuation S2 drain 2/2 -> prio 44)".into(),
        };
        assert_eq!(roundtrip(&d), d);

        // path: None is omitted, not written as `path: null`
        let node_level = ChainAwareDetail {
            node: "/perception/tracker".into(),
            path: None,
            priority: 10,
            provenance: "derived(default)".into(),
        };
        assert!(
            !serde_yaml_ng::to_string(&node_level)
                .unwrap()
                .contains("path")
        );
        assert_eq!(roundtrip(&node_level), node_level);
    }
}
