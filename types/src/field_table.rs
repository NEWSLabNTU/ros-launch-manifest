//! The contract grammar, enumerated.
//!
//! Until phase 69 the grammar of a contract file existed in three places —
//! the structs in [`crate::types`], the hand-written reader in
//! [`crate::parse`], and the Format Reference section of
//! `docs/launch-manifest.md` — and nothing checked the three against each
//! other. Measured on 2026-09-04: 22 of 66 struct fields were absent from the
//! Format Reference and **six appeared nowhere in that 1752-line document at
//! all** (`lease_duration`, `min_latency`, `concurrency`, `exclusive`,
//! `max_count`, `tolerate`).
//!
//! The consequence was not merely stale prose. The parser accepted any key it
//! did not recognise, so `max_latencyy: 5ms` silently deleted a budget and
//! `rate_hzz: 100` silently deleted the declaration that the
//! `derivable-rate` rule reads — which means the one diagnostic pointing at
//! the mistake was silenced *by* the mistake.
//!
//! This table is now the single source. [`crate::parse`] rejects a key that
//! is not in it, and the Format Reference is generated from it.
//!
//! # What this table deliberately does NOT carry
//!
//! No `kind` (fact / requirement / consequence) and no `consumer` column.
//! Both are wanted — they are what make
//! `docs/design/contract-primitives.md`'s rule mechanical — but neither can
//! be filled honestly without the consumer census, which reads every rule and
//! every mapper in a *different* repository. Adding the columns now and
//! leaving them blank would create exactly the write-only fields this
//! campaign exists to remove.

/// A container in the contract grammar whose keys are fixed by the schema.
///
/// Contexts whose keys are chosen by the *author* — `nodes:`, `topics:`,
/// `services:`, `actions:`, `includes:`, `paths:`, `args:`,
/// `external_topics:`, the endpoint maps under `pub:`/`sub:`/`srv:`/
/// `cli:`, and the parameter names under `params:` — are deliberately absent. An allowlist must never apply to them,
/// and their absence here is the mechanism: there is no way to ask this table
/// for the legal keys of a map whose keys are node names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Context {
    /// Top level of a manifest, and every inline `includes:` scope.
    Manifest,
    /// A value under `nodes:`.
    Node,
    /// A value under `pub:`, `sub:` or `cli:`.
    Endpoint,
    /// A value under `srv:`.
    SrvEndpoint,
    /// A value under `topics:`.
    Topic,
    /// A value under `services:`.
    Service,
    /// A value under `actions:`.
    Action,
    /// A value under `includes:` that names another manifest file: the form
    /// removed in v0.1.59 (phase 90 G7), kept so its key reaches the removal
    /// message. An include is a nested [`Context::Manifest`].
    IncludeExternal,
    /// A value under `args:`.
    Arg,
    /// A value under `paths:`, at either manifest or node level.
    Path,
    /// The map under `trigger:`.
    Trigger,
    /// The map under `trigger: { timer: ... }`.
    TriggerTimer,
    /// The map under `trigger: { event: ... }` (since v0.3.68, register K54).
    TriggerEvent,
    /// The map under `trigger: { event: { e2e_verdict: ... } }` (since
    /// v0.3.70, nano-ros #7776).
    TriggerE2eVerdict,
    /// A `reads:` entry written as a map (since v0.3.68, register K56).
    ReadsEntry,
    /// The map under `sync:`.
    Sync,
    /// `links.<name>.loss` (since v0.3.48): `{ max, in }`.
    Loss,
    /// `sub.<endpoint>.availability` (since v0.3.48): `{ min, over }`.
    Availability,
    /// `sub.<endpoint>.outages` (since v0.3.55): `{ max, in }`.
    Outages,
    /// `topics.<name>.e2e` (since v0.3.63): `{ data_id }`.
    E2e,
    /// A scope's `exports:` (since v0.3.68, register K55).
    Exports,
    /// `exports.services` / `exports.actions` (since v0.3.68).
    ExportSides,
    /// The map under `qos:`.
    Qos,
    /// The map form of `miss:`.
    Miss,
    /// The map under `concurrency:`.
    Concurrency,
    /// A value under a node's `params:` map. The map's own keys are
    /// parameter names, chosen by the author; this is the `{ type: ... }`
    /// under each.
    Param,
    /// `modes.<name>` (phase 75).
    Mode,
    /// `hazards.<name>` (phase 71).
    Hazard,
    /// One `hazards.<name>.monitors[i]` mapping: the inline `{ all_of: [...] }`
    /// group, removed in v0.1.59 (phase 90 G7); kept for its removal message.
    HazardMonitor,
    /// `on_violation` on a subscriber.
    OnViolation,
    /// `safe_state` on a path.
    SafeState,
    /// `arrival_curve` on a subscriber (v0.1.64; `ingress` before v0.3.7).
    ArrivalCurve,
    /// The map form of `capabilities.<name>` (v0.1.46): `{ all_of: [...] }` or
    /// `{ of: [...], when: {...} }`.
    Function,
    /// A `when:` predicate, on a hazard or a capability (v0.1.46).
    Predicate,
    /// `modes.<name>.exit` (v0.1.46).
    Exit,
    /// `modes.<name>.advance` (v0.3.18).
    Advance,
    /// The range form of a dwell's `duration`, `{ min, max }` (v0.3.18).
    DwellRange,
    /// `modes.<name>.dwell` (play_launch phase 107 D, v0.3.33): `{ min,
    /// max, param, source }`.
    Dwell,
    /// One `modes.<name>.transitions[i]` (v0.3.33): `{ to, guard }`.
    Transition,
    /// A transition's `guard` (v0.3.33): `{ holds }`.
    Guard,
    /// One mapping item of `modes.<name>.requires` (v0.3.33): `{ lost }`.
    RequiresItem,
    /// The map form of `safe_state.settle` (phase 90 G6): `{ duration |
    /// decel, jerk ; response ; source }`, a written duration or a braking
    /// profile (v0.1.46).
    Settle,
    /// The map form of a budget (phase 10): `{ duration, source }`, and on
    /// `max_outage` and a mode's `window` also `param` (phase 90 G2: the
    /// window's map form is a budget's, no context of its own).
    Budget,
    /// The map under `source: { measured: ... }` (phase 10).
    Measured,
    /// One entry of `source: { measured: { terms: ... } }` (phase 10).
    MeasuredTerm,
    /// The map under `source: { derived: ... }` (phase 91 E1).
    Derived,
    /// `supervise:` in a budget's map form (phase 93).
    Supervise,
    /// `early:` under a settle's `supervise:` (v0.3.1).
    SuperviseEarly,
    /// `resume:` under a `supervise:` (v0.3.2).
    SuperviseResume,
    /// `observes:` under a settle's `supervise:`, its map form (v0.3.25).
    SuperviseObserves,
    /// `links.<name>` (play_launch phase 97).
    Link,
    /// The map form of a timer's `rate_hz` (phase 93).
    TimerRate,
    /// One entry of `acknowledged:` at a contract's root (play_launch
    /// phase 85 D8).
    Acknowledged,
    /// `cli.<endpoint>.on_timeout` (v0.2.5).
    OnTimeout,
    /// `cli.<endpoint>.on_timeout.retry` (v0.2.5).
    Retry,
    /// A client's `{ reaction }` map: `on_rejected` and `on_timeout.then`
    /// (v0.2.5).
    CallReaction,
    /// The map form of `topics.<name>.external` (v0.3.13): `{ side,
    /// on_silence }`.
    External,
    /// `topics.<name>.external.on_silence` (v0.3.13).
    OnSilence,
    /// `hazards.<name>.requirement` (v0.3.13).
    Requirement,
    /// One entry of `independence:` at a manifest's top (v0.3.13).
    Independence,
    // ── the platform file's host facts (host-facts.md) ──
    /// `requires.<target>`.
    HostRequires,
    /// `requires.<target>.capabilities`.
    HostCapabilities,
    /// `requires.<target>.linux`.
    HostLinux,
    /// `requires.<target>.linux.rt_throttle` (map form).
    RtThrottle,
    /// `measured.<target>`.
    HostMeasured,
    /// One term of `measured.<target>`, with its provenance.
    HostTerm,
    /// A term's `conditions`.
    HostConditions,
    /// One row of `measured.<target>.interrupts`.
    HostInterrupt,
    /// `measured.<target>.middleware_threads` / `parameter_services`.
    HostWork,
    /// `measured.<target>.overheads`.
    HostOverheads,
    /// `measured.<target>.reservation_partition`.
    HostPartition,
    /// `measured.<target>.supply.<level>`.
    HostSupply,
}

impl Context {
    /// The name used in generated documentation and in error messages.
    pub fn label(self) -> &'static str {
        match self {
            Context::Manifest => "manifest",
            Context::Node => "nodes.<name>",
            Context::Endpoint => "pub/sub/cli.<endpoint>",
            Context::SrvEndpoint => "srv.<endpoint>",
            Context::Topic => "topics.<name>",
            Context::Service => "services.<name>",
            Context::Action => "actions.<name>",
            Context::IncludeExternal => "includes.<name>",
            Context::Arg => "args.<name>",
            Context::Path => "paths.<name> / event_chains.<name>",
            Context::Trigger => "trigger",
            Context::TriggerTimer => "trigger.timer",
            Context::TriggerEvent => "trigger.event",
            Context::TriggerE2eVerdict => "trigger.event.e2e_verdict",
            Context::ReadsEntry => "paths.<name>.reads[]",
            Context::Sync => "sync",
            Context::Loss => "links.<name>.loss",
            Context::Availability => "sub.<endpoint>.availability",
            Context::Outages => "sub.<endpoint>.outages",
            Context::E2e => "topics.<name>.e2e",
            Context::Exports => "exports",
            Context::ExportSides => "exports.services / exports.actions",
            Context::Qos => "qos",
            Context::Miss => "miss",
            Context::Concurrency => "concurrency",
            Context::Param => "params.<name>",
            Context::Mode => "modes.<name>",
            Context::Hazard => "hazards.<name>",
            Context::HazardMonitor => "hazards.<name>.monitors[]",
            Context::OnViolation => "fault_reaction",
            Context::SafeState => "safe_state",
            Context::ArrivalCurve => "arrival_curve",
            Context::Function => "capabilities.<name>",
            Context::Predicate => "when",
            Context::Exit => "modes.<name>.exit",
            Context::Advance => "modes.<name>.advance",
            Context::DwellRange => "modes.<name>.min_dwell.duration (range form)",
            Context::Dwell => "modes.<name>.dwell",
            Context::Transition => "modes.<name>.transitions[]",
            Context::Guard => "modes.<name>.transitions[].guard",
            Context::RequiresItem => "modes.<name>.requires[] (map item)",
            Context::Settle => "safe_state.settle",
            Context::Budget => "<bound> (map form)",
            Context::Measured => "source.measured",
            Context::MeasuredTerm => "source.measured.terms.<name>",
            Context::Derived => "source.derived",
            Context::Supervise => "<bound>.supervise",
            Context::SuperviseEarly => "safe_state.settle.supervise.early",
            Context::SuperviseResume => "<bound>.supervise.resume",
            Context::SuperviseObserves => "safe_state.settle.supervise.observes",
            Context::Link => "links.<name>",
            Context::TimerRate => "trigger.timer.rate (map form)",
            Context::Acknowledged => "deviations[]",
            Context::OnTimeout => "cli.<endpoint>.on_timeout",
            Context::Retry => "cli.<endpoint>.on_timeout.retry",
            Context::CallReaction => "on_rejected / on_timeout.then",
            Context::External => "topics.<name>.external (map form)",
            Context::OnSilence => "topics.<name>.external.on_silence",
            Context::Requirement => "hazards.<name>.requirement",
            Context::Independence => "independence[]",
            Context::HostRequires => "requires.<target>",
            Context::HostCapabilities => "requires.<target>.capabilities",
            Context::HostLinux => "requires.<target>.linux",
            Context::RtThrottle => "requires.<target>.linux.rt_throttle",
            Context::HostMeasured => "measured.<target>",
            Context::HostTerm => "measured.<target>.<term>",
            Context::HostConditions => "measured.<target>.<term>.conditions",
            Context::HostInterrupt => "measured.<target>.interrupts[]",
            Context::HostWork => "measured.<target>.middleware_threads / parameter_services",
            Context::HostOverheads => "measured.<target>.overheads",
            Context::HostPartition => "measured.<target>.reservation_partition",
            Context::HostSupply => "measured.<target>.supply.<level>",
        }
    }

    /// A context of the platform file, not of a contract: read by serde in
    /// [`crate::host_facts`], never by [`crate::parse`], and rendered in its
    /// own part of the Format Reference.
    pub const fn is_platform(self) -> bool {
        matches!(
            self,
            Context::HostRequires
                | Context::HostCapabilities
                | Context::HostLinux
                | Context::RtThrottle
                | Context::HostMeasured
                | Context::HostTerm
                | Context::HostConditions
                | Context::HostInterrupt
                | Context::HostWork
                | Context::HostOverheads
                | Context::HostPartition
                | Context::HostSupply
        )
    }
}

/// Why a key is in the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// The current spelling.
    Live,
    /// An older spelling that still parses. The `canonical` field of
    /// [`Field`] names what replaced it.
    DeprecatedAlias,
    /// A key that still parses for one release, but whose fact now has its
    /// one place elsewhere (phase 90 G3): not a rename in the same context,
    /// so `canonical` names the replacement as a contract writes it. The
    /// checker warns (`deprecated-spelling`) and `migrate` rewrites it.
    Deprecated,
    /// Removed from the language, and kept here ONLY so that the
    /// unknown-key check defers to the dedicated error, which explains the
    /// replacement. Without these rows a retired key would get a bare "not a
    /// known key" instead of the migration message.
    Removed,
}

/// One legal key, in one context.
#[derive(Debug, Clone, Copy)]
pub struct Field {
    pub key: &'static str,
    pub context: Context,
    pub status: Status,
    /// What sort of statement a live key makes — the `contract-primitives.md`
    /// rule made mechanical. See [`Kind`].
    pub kind: Kind,
    /// For [`Status::DeprecatedAlias`], the key that replaced it; for
    /// [`Status::Deprecated`], the replacement as written. Empty otherwise.
    pub canonical: &'static str,
    /// One line, used to generate the Format Reference.
    pub doc: &'static str,
    /// Which layer of the grammar the key belongs to (play_launch phase 107
    /// E): the core every contract may use, or the functional-safety layer
    /// a contract without a hazard analysis never needs. See [`Layer`].
    pub layer: Layer,
}

/// The layer of the grammar a key belongs to (play_launch phase 107 E).
///
/// The functional-safety vocabulary (hazards, capabilities, modes,
/// independence, a subscriber's fault reaction, a path's safe state and its
/// supervision) is shared across ISO 26262, IEC 61508 and ISO 3691-4, so it
/// is not one application's and cannot be an extension: an extension may
/// not add rules, and this vocabulary is mostly rules. It is one use case's,
/// though, and this column says so: the format reference prints it, so a
/// reader without a hazard analysis can skip the safety rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    /// Entities, wiring, path facts, bounds, QoS, links, provenance, values:
    /// what any contract may state.
    Core,
    /// The functional-safety layer.
    Safety,
}

impl Layer {
    /// The name the format reference prints.
    pub fn label(self) -> &'static str {
        match self {
            Layer::Core => "core",
            Layer::Safety => "safety",
        }
    }
}

impl Context {
    /// The layer of every key in this context, for a context that is wholly
    /// one layer; a mixed context ([`Context::Manifest`],
    /// [`Context::Endpoint`], [`Context::Path`], [`Context::Budget`]) is
    /// core, and its safety keys are marked row by row ([`safety`]).
    pub const fn layer(self) -> Layer {
        match self {
            Context::Mode
            | Context::Hazard
            | Context::HazardMonitor
            | Context::OnViolation
            | Context::SafeState
            | Context::Function
            | Context::Predicate
            | Context::Exit
            | Context::Advance
            | Context::DwellRange
            | Context::Dwell
            | Context::Transition
            | Context::Guard
            | Context::RequiresItem
            | Context::Settle
            | Context::Supervise
            | Context::SuperviseEarly
            | Context::SuperviseResume
            | Context::SuperviseObserves
            | Context::External
            | Context::OnSilence
            | Context::Requirement
            | Context::Independence => Layer::Safety,
            _ => Layer::Core,
        }
    }
}

/// What a key STATES. The rule of `contract-primitives.md`: a contract
/// states what the code does and what it must achieve, and anything
/// computable from those two is derived, never written. This column is that
/// rule as data, so a test can hold it.
///
/// Phase 70 W2 made five of these judgments implicitly (delete or implement,
/// per unread field) and wrote none of them down. Phase 69 deliberately left
/// the column out until the census could fill the `consumer` half; this is
/// the `kind` half.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Structure and plumbing: names, wiring, conditions, includes. Neither a
    /// fact about the code nor a requirement on it.
    Meta,
    /// What the code DOES: a trigger, an output, a QoS profile, a floor it
    /// was measured at. Verifiable against the running system.
    Fact,
    /// What the system MUST ACHIEVE: a budget, a spread, a miss policy, a
    /// drop bound. Checked, never derived.
    Requirement,
    /// A design on a publisher, a requirement on a subscriber — the one key
    /// whose kind depends on which side of the endpoint map it sits under.
    ByEndpoint,
    /// A choice the user made to reach the goals, the same on every target
    /// (contract-semantics.md 2.1, "Design, system"): a timer's period, QoS,
    /// `sync`, `concurrency`, a mode's dwell and transitions (register K25).
    Design,
    /// Computable from the facts. A live key of this kind is a second copy of
    /// something the graph already knows, and `scripts/derivation_census.py`
    /// measures how often the copy agrees. There should be very few of these,
    /// and a test pins the list.
    Consequence,
}

const fn live(key: &'static str, context: Context, kind: Kind, doc: &'static str) -> Field {
    Field {
        key,
        context,
        status: Status::Live,
        kind,
        canonical: "",
        doc,
        layer: context.layer(),
    }
}

#[allow(dead_code)] // the next rename's
const fn alias(key: &'static str, context: Context, canonical: &'static str) -> Field {
    Field {
        key,
        context,
        status: Status::DeprecatedAlias,
        kind: Kind::Meta,
        canonical,
        doc: "Deprecated spelling.",
        layer: context.layer(),
    }
}

const fn deprecated(
    key: &'static str,
    context: Context,
    replacement: &'static str,
    doc: &'static str,
) -> Field {
    Field {
        key,
        context,
        status: Status::Deprecated,
        kind: Kind::Meta,
        canonical: replacement,
        doc,
        layer: context.layer(),
    }
}

const fn removed(key: &'static str, context: Context, doc: &'static str) -> Field {
    Field {
        key,
        context,
        status: Status::Removed,
        kind: Kind::Meta,
        canonical: "",
        doc,
        layer: context.layer(),
    }
}

/// A key of the safety layer in a context that is otherwise core
/// ([`Context::layer`]): `hazards`, `capabilities`, `modes` and
/// `independence` at a manifest level, a subscriber's `on_violation`, a
/// path's `safe_state`, and a budget's `supervise`.
const fn safety(f: Field) -> Field {
    Field {
        layer: Layer::Safety,
        ..f
    }
}

/// Every key the contract grammar accepts, in every context that has fixed
/// keys.
pub const FIELDS: &[Field] = &[
    // ── manifest ──
    deprecated(
        "version",
        Context::Manifest,
        "`rlm:`",
        "Manifest format version, read by nothing; `rlm:` names the grammar. \
         Deprecated in v0.3.42 (register K27): `migrate` deletes it.",
    ),
    live(
        "use",
        Context::Manifest,
        Kind::Meta,
        "The extensions this contract uses, a map of name -> version requirement (`use: { vehicle.braking: \"^1\" }`; `^`, `~`, `=` or `>=`). With it, `hazards.<name>` and `safe_state.settle` may carry the keys those extensions declare; without it an unknown key is an error.",
    ),
    live(
        "rlm",
        Context::Manifest,
        Kind::Meta,
        "The grammar release this file needs, `v<major>.<minor>.<patch>` (or `>=` that). Checked before any other key: a checker whose grammar is older refuses the file naming both releases, instead of refusing the first key it does not know as if it were a typo. A checker before v0.1.49 refuses the key itself as unknown. Optional; beside `version`, which is the file format and stays 1.",
    ),
    live(
        "args",
        Context::Manifest,
        Kind::Meta,
        "Arguments this manifest requires, supplied by the launch scope.",
    ),
    removed(
        "exclude_patterns",
        Context::Manifest,
        "Removed in phase 70 — it was parsed and read by nothing, so it excluded nothing. Mark an expected-absent side with `external:`.",
    ),
    live(
        "nodes",
        Context::Manifest,
        Kind::Meta,
        "Node declarations, keyed by bare node name.",
    ),
    live(
        "topics",
        Context::Manifest,
        Kind::Meta,
        "Topic declarations, keyed by topic name.",
    ),
    live(
        "services",
        Context::Manifest,
        Kind::Meta,
        "Service declarations, keyed by service name.",
    ),
    live(
        "actions",
        Context::Manifest,
        Kind::Meta,
        "Action declarations, keyed by action name.",
    ),
    live(
        "includes",
        Context::Manifest,
        Kind::Meta,
        "Child scopes, each an inline manifest (the file-reference form was removed in v0.1.59).",
    ),
    removed(
        "paths",
        Context::Manifest,
        "Renamed `event_chains:` in v0.3.20 and refused since v0.3.27 (phase 104 S3): a manifest level's end-to-end requirement is an event chain (AUTOSAR TIMEX's `TimingDescriptionEventChain`); a node's internal `paths:` keep the word. `play_launch migrate <contract> --write` rewrites it.",
    ),
    live(
        "event_chains",
        Context::Manifest,
        Kind::Meta,
        "Event chains: end-to-end requirements naming two topics and a bound (AUTOSAR TIMEX's `TimingDescriptionEventChain`: a latency from stimulus to response). The route between the ends is derived from the nodes' paths, never written. Since v0.3.59 the input (`trigger: { input: [...] }`) may name a service instead of a topic: the stimulus is a request's arrival at the service's server, and the route continues from the server paths the request triggers (a path whose `trigger.input` names the `srv:` endpoint), else from the server node's timer paths, which take a latched request at their next tick; the client's request leg is before the stimulus and is not charged. `paths:` before v0.3.20, the word a node's internal paths keep.",
    ),
    safety(live(
        "hazards",
        Context::Manifest,
        Kind::Meta,
        "Hazards: what is watched, how long the system has, and which path reaches the safe state.",
    )),
    removed(
        "functions",
        Context::Manifest,
        "Renamed `capabilities:` in v0.3.19 and refused since v0.3.27 (phase 104 S3): it is a monitored capability, not IEC 61508's safety function. `play_launch migrate <contract> --write` rewrites it.",
    ),
    safety(live(
        "capabilities",
        Context::Manifest,
        Kind::Meta,
        "Named capabilities: what a set of topics together provides, available while its topics are and lost when a fault removes them (capability monitoring in the automated-driving literature; `functions:` before v0.3.19). A mode `requires` capabilities; a hazard may monitor one by name.",
    )),
    safety(live(
        "modes",
        Context::Manifest,
        Kind::Meta,
        "Operational modes: what each requires, and the fallback sequence (the ordered degradation levels) to fall to when it is lost.",
    )),
    safety(live(
        "independence",
        Context::Manifest,
        Kind::Requirement,
        "Independence requirements, a list of `{ of, not_sharing }`: the nodes or capabilities in `of` share none of the deployment facts in `not_sharing`, pairwise (`independence-violated`). Freedom from interference between nodes of different integrity in one process is derived, with no key (`interference-shared-process`).",
    )),
    removed(
        "severity_levels",
        Context::Manifest,
        "Renamed `integrity_levels:` in v0.3.3 (phase 98): an ASIL, SIL or DAL is an integrity level, and ISO 26262's severity is the S0-S3 class it is derived from. `play_launch migrate <contract> --write` rewrites it.",
    ),
    removed(
        "integrity_levels",
        Context::Manifest,
        "Deprecated in v0.3.24 and refused since v0.3.27 (phase 104 S3): a scale is a profile, named by `use:`: `use: { iso26262: \"^1\" }` for `[QM, ASIL_A..ASIL_D]`, `iec61508` for `[none, SIL_1..SIL_4]`, or a local `<name>.profile.yaml` for another scale. `play_launch migrate <contract> --write` writes the `use:` entry when the list is a reference profile's scale.",
    ),
    removed(
        "external_topics",
        Context::Manifest,
        "Removed in v0.3.15 (deprecated since v0.1.59, phase 90 G3): the second place for the fact `topics.<name>.external` states. Move each entry under `topics:` as `<name>: { external: <side>, type, qos }`; `play_launch migrate <contract> --write` does it.",
    ),
    removed(
        "chains",
        Context::Manifest,
        "Removed in phase 68 — state the requirement as an event chain and let the route be derived.",
    ),
    live(
        "if",
        Context::Manifest,
        Kind::Meta,
        "Only on an INLINE `includes:` entry, whose value is a nested manifest: include this child only when the condition holds. Refused at the root of a standalone manifest.",
    ),
    live(
        "unless",
        Context::Manifest,
        Kind::Meta,
        "Only on an INLINE `includes:` entry: include this child unless the condition holds. Refused at the root of a standalone manifest.",
    ),
    removed(
        "policy",
        Context::Manifest,
        "Deprecated in v0.3.24 and refused since v0.3.27 (phase 104 S3): a rule's severity is project policy for the tool, not a fact of the system. Pass `check --deny <rule>` instead (`--deny measured-unsupervised` for `unsupervised_measured: error`).",
    ),
    live(
        "links",
        Context::Manifest,
        Kind::Fact,
        "Named links (play_launch phase 97): `<name>: { max_transport, clock }`, one transport stated once. A subscriber names the link its hop crosses (`sub.<ep>.link`). Visible to this manifest and its inline includes.",
    ),
    removed(
        "supervision",
        Context::Manifest,
        "Moved to the per-target platform file in v0.3.22 and refused here since v0.3.27 (phase 104 S3): the tick and switch time are facts of the processor and its scheduler, so state them in `<stem>.system.<target>.yaml` as `supervision: { tick, switch }`.",
    ),
    removed(
        "acknowledged",
        Context::Manifest,
        "Refused since v0.3.36 (renamed in v0.3.32, play_launch phase 107 N3): write `deviations:`, MISRA Compliance:2020's deviation record. `play_launch migrate <contract> --write` rewrites it.",
    ),
    live(
        "deviations",
        Context::Manifest,
        Kind::Meta,
        "Deviations (MISRA Compliance:2020: a deviation record keeps a finding the author has read and justifies; renamed in v0.3.32): a list of `{ rule, at, reason }`, at the contract's root only. The consumer reports a warning or info whose rule id and path match an entry as a deviation, with the reason, and counts it apart from the warnings; an entry matching an error is itself an error (errors cannot be deviated from), and one matching nothing is a warning, so a deviation cannot outlive its finding. An entry whose `at` lies under an item an `if:`/`unless:` drops in this launch configuration (`event_chains.<c>`, `nodes.<n>`, ...) is not judged there (since v0.3.53): the finding cannot occur where the item is not declared.",
    ),
    live(
        "exports",
        Context::Manifest,
        Kind::Requirement,
        "Closes this scope (since v0.3.68, register K55): a topic, service or action declared inside it may be used from outside only as listed, `{ out, in, services: { server, client }, actions: { server, client } }`. A contract file's root or an inline include is a scope. Absent, the scope is open and its children's exports pass through it. Names are relative to the scope's namespace, as a topic key is. A closed parent re-exports a child's export only by listing it too. Direction is part of the interface: exporting for reading does not let the outside publish. Not conditional: an `if:`/`unless:` never changes what a scope exports. Breaches are `export-violated`; an `external:` side not exported is `external-not-exported`.",
    ),
    live(
        "let",
        Context::Manifest,
        Kind::Meta,
        "Names for values, stated once and read as `$(let <name>)`: a mapping of name to value, in order, at the contract's root. An entry may read earlier entries (and `$(param)`, `$(var)`); a forward reference or a cycle is an error. Separate from launch configurations: `$(var)` never reads it. Evaluated lazily (since v0.3.53): an entry the launch tree cannot answer (`param-node-unknown`, `param-unset`, ...) is an error only where a value that is declared in this launch configuration reads it, directly or through another entry; an entry read only under items an `if:`/`unless:` drops is not evaluated.",
    ),
    // ── nodes.<name> ──
    live(
        "if",
        Context::Node,
        Kind::Meta,
        "Include this node only when the condition holds.",
    ),
    live(
        "unless",
        Context::Node,
        Kind::Meta,
        "Include this node unless the condition holds.",
    ),
    live(
        "lifecycle",
        Context::Node,
        Kind::Fact,
        "True for a ROS 2 managed node; runtime monitors skip checks until it is Active.",
    ),
    live(
        "pub",
        Context::Node,
        Kind::Meta,
        "Publisher endpoints, keyed by endpoint name. A key is a LOCAL name: the node's FQN is prefixed to it, so a `/` in a key is refused; connect the topic with a launch remap or a `topics:` entry.",
    ),
    live(
        "sub",
        Context::Node,
        Kind::Meta,
        "Subscriber endpoints, keyed by endpoint name. A key is a LOCAL name: the node's FQN is prefixed to it, so a `/` in a key is refused; connect the topic with a launch remap or a `topics:` entry.",
    ),
    live(
        "srv",
        Context::Node,
        Kind::Meta,
        "Service server endpoints, keyed by LOCAL endpoint name. Not neutral when omitted: a consumer sizes the image's pools from this list (an embedded realizer derives its service counts from it), so a server the code creates and the contract leaves out is found at boot, not here.",
    ),
    live(
        "cli",
        Context::Node,
        Kind::Meta,
        "Service client endpoints, keyed by LOCAL endpoint name. Not neutral when omitted, for the same reason as `srv:`: pools are sized from the list. A reaction route crosses a client -> server edge as a message (the resolver's reaction walk); a server with no path its request triggers latches the request for its own timer, and the walk charges that timer's period as a sampling hop.",
    ),
    live(
        "paths",
        Context::Node,
        Kind::Meta,
        "This node's internal paths, keyed by path name.",
    ),
    live(
        "criticality",
        Context::Node,
        Kind::Consequence,
        "Scheduling criticality: high | medium | low. A CONSEQUENCE of the hazards a node monitors, reacts for, commands for (on a degradation level's path to a topic it `commands`, or that topic's arbiter), or feeds (phase 72): the MAX over the hazards that reach it, never a sum, so a node reached by two ASIL_B hazards is ASIL_B; the severity-to-criticality map is under \"Severity to criticality\" below. Written on a node a hazard reaches it is an error (`derivable-criticality`, `criticality-mismatch`: delete it). Written on a node no hazard reaches it stands, and is the scheduler mapper's input there.",
    ),
    live(
        "concurrency",
        Context::Node,
        Kind::Fact,
        "Which of this node's paths may NOT run concurrently. Absent means all of them serialize: every path of the node waits for any other that is running (a single-threaded executor), and the checker charges that wait (`path-exclusion`). Declare `exclusive` groups to say which may in fact overlap.",
    ),
    live(
        "params",
        Context::Node,
        Kind::Fact,
        "Parameters this node declares, keyed by name, each `{ type: <ROS 2 type> }`. Names and types only: a string or array capacity is a board fact, not a contract one. `params: {}` means the node declares no parameters; a missing `params:` means not stated. The two stay distinct in the model: `{}` becomes an empty `contracts.node_params` entry, a missing key none.",
    ),
    // ── pub/sub/cli.<endpoint> ──
    live(
        "if",
        Context::Endpoint,
        Kind::Meta,
        "Declare this endpoint only when the condition holds (since v0.3.59): the code creates it only under some launch arguments (a subscription made only when a feature is on). Evaluated like a node's `if:`; an endpoint it drops is not declared in that launch configuration: the topic, service or action entries that name it lose the reference (an entry left with no endpoint and no `external:` side is dropped too), nothing under it is read and no deviation under it is judged. Since v0.3.60 the node's own paths lose it too: it leaves their `reads` and `output`, and their `trigger.input`; a path whose every trigger input is dropped can never run and is not declared either (recorded as dropped, like the endpoint). A name that no endpoint declares, under any condition, is still reported unknown.",
    ),
    live(
        "unless",
        Context::Endpoint,
        Kind::Meta,
        "Declare this endpoint unless the condition holds (since v0.3.59); see `if`.",
    ),
    removed(
        "min_rate_hz",
        Context::Endpoint,
        "Renamed `min_rate:` in v0.3.21 and refused since v0.3.27 (phase 104 S3): a rate is a value with its unit (`min_rate: 100Hz`). `play_launch migrate <contract> --write` rewrites it.",
    ),
    live(
        "min_rate",
        Context::Endpoint,
        Kind::ByEndpoint,
        "Lower bound on this endpoint's rate. A REQUIREMENT, not a mechanism: nothing fires when a period passes. A fault is detected only by a mechanism that does -- a QoS `lease_duration` or `deadline`, or a `max_outage` someone evaluates (a `fault_reaction` whose platform mechanism is `diagnostics` or `application`) -- so `min_rate` never counts as a hazard's detector. A publisher that promises no rate states `aperiodic: true` instead of leaving this out. A frequency with its unit (`100Hz`, `1.5kHz`, `$(param rate) Hz`); a bare number is refused, so a rate cannot be read as a period. `min_rate_hz` (a number of Hz) before v0.3.21.",
    ),
    removed(
        "max_rate_hz",
        Context::Endpoint,
        "Renamed `max_rate:` in v0.3.21 and refused since v0.3.27 (phase 104 S3): a rate is a value with its unit (`max_rate: 100Hz`). `play_launch migrate <contract> --write` rewrites it.",
    ),
    live(
        "max_rate",
        Context::Endpoint,
        Kind::ByEndpoint,
        "Upper bound on this endpoint's long-run rate, judged against the topic's rate, derived where a timer produces it (`rate-hierarchy`; a publisher's only when it is the topic's one publisher). A frequency with its unit (`100Hz`, `1.5kHz`, `$(param rate) Hz`); a bare number is refused, so a rate cannot be read as a period. `max_rate_hz` (a number of Hz) before v0.3.21.",
    ),
    removed(
        "max_age",
        Context::Endpoint,
        "Refused since v0.3.48 (nano-ros #6880): a data age bound mixed the hop's latency with the silence between samples. Write the two requirements it stood for: `max_latency` (one hop, publish to take; a later sample counts as lost) and `max_outage` (the longest interval with no on-time sample); the age at the consumer is then at most their sum. `play_launch migrate <contract> --write` rewrites it: with a link of transport L, `max_latency: L` and `max_outage: max_age - L`; with none, `max_outage: max_age` and a warning that the latency is unbudgeted.",
    ),
    removed(
        "max_age_ms",
        Context::Endpoint,
        "Removed in phase 70, and `max_age` itself since v0.3.48 — write `max_latency` and `max_outage` (see `max_age`).",
    ),
    live(
        "max_latency",
        Context::Endpoint,
        Kind::Requirement,
        "Subscriber (since v0.3.48): the longest delay of a delivered sample over this one hop, from the publish to the take. A sample later than this counts as lost, so it opens or extends an outage. The transport of the link the subscriber names (`links.<l>.max_transport`) must be at most this (`link-exceeds-latency`). Where the link's clocks are not synchronised, only arrivals can be timed: at run time every take counts as on time, and the bound is judged statically only. Refused under `pub:`/`cli:`.",
    ),
    live(
        "max_outage",
        Context::Endpoint,
        Kind::Requirement,
        "Subscriber (since v0.3.48, replacing `max_age`): the longest interval, on the receiver's own monotonic clock, with no on-time take (one within `max_latency`). The clock starts when the subscription is CREATED, so a missing first sample counts; the target's platform file may state `discovery: { allowance: <duration> }`, added to that first interval only. It accrues only while the current mode's contract has a path publishing the topic, so a dead or hung publisher still accrues it. A silence bound: a breach is always a finding, and a fault reaction happens only where `fault_reaction` is stated. Refused when every publisher of the topic is `aperiodic`, `once`, or external with no rate (`outage-aperiodic`). The map form takes `param`, a parameter of this node in seconds (`max-outage-param`). Refused under `pub:`/`cli:`.",
    ),
    live(
        "max_publish_age",
        Context::Endpoint,
        Kind::Requirement,
        "Subscriber (since v0.3.55): how old a sample may already be when it is published, from the instant its data describes (where its `header.stamp` starts) to its publication. It names no source, so a consumer whose input topic differs between deployments (an EKF's IMU) still states it; it is judged once a launch tree binds the subscriber, by walking upstream to where the sample's stamp starts: an origin's `source_latency`, plus each forwarding hop's `max_latency` and the forwarding path's `max_latency` (`publish-age-unbounded` names what is missing, `publish-age-exceeds` a composed bound past it). With `max_latency` and `max_outage` it splits the data age at the take into three disjoint spans, so the age itself is derived and stays no key. Refused under `pub:`/`cli:`.",
    ),
    live(
        "e2e",
        Context::Endpoint,
        Kind::Requirement,
        "Subscriber (since v0.3.63): `required`, the subscriber takes only E2E protected samples. Its topic must then declare `e2e: { data_id }` (`e2e-required-undeclared`). The Data ID is the topic's, so it is not repeated here. Refused under `pub:`/`cli:`.",
    ),
    live(
        "source_latency",
        Context::Endpoint,
        Kind::Fact,
        "Publisher (since v0.3.55): the most time from the instant the published data describes to its publication (a driver's capture to publish). A literal, the map `{ duration, source }`, or a value read from the launch tree (`$(var|param|let)`, expressions); a reference with no value is unknown, never 0; a launch configuration no launch file sets is `var-unset` (it describes the node's own code, which the launch tree starts; unlike `external.source_latency`, since v0.3.57). Where an age starts, so it belongs on a publisher whose path stamps its own output (a timer, once or aperiodic path); on one whose paths all copy an input's stamp it is refused (`source-latency-forwarder`). Without it, a timer or once origin's publish age is its path's `max_latency`, and an aperiodic origin's is unbounded. Refused under `sub:`/`cli:`.",
    ),
    live(
        "availability",
        Context::Endpoint,
        Kind::Requirement,
        "Subscriber (since v0.3.48): `{ min, over }`, the share of each window of length `over` (sliding, from the subscription's creation) during which `max_outage` holds: the down-time a window holds -- the time each gap spends past `max_outage` -- is at most `(1 - min) * over`. Requires `max_outage` on the same endpoint. Monitored at run time; proven at build time only against a stated link model, so a consumer reports it as monitored, not proven (`availability-unproven`). Refused under `pub:`/`cli:`.",
    ),
    live(
        "outages",
        Context::Endpoint,
        Kind::Requirement,
        "Subscriber (since v0.3.55, rlm #38): `{ max, in }`, at most `max` outage episodes start in any window of length `in` (sliding, on the receiver's monotonic clock). An outage episode is a gap between on-time takes longer than the topic's nominal gap: the fastest producing timer's period plus its release jitter (a target fact) plus its publishing path's response spread (since v0.3.68), plus the subscriber's `max_latency`, the longest gap a healthy topic shows; with a jitter, a spread or the `max_latency` unknown the bound is not judged (`outages-unverified`); the first gap runs from the subscription's creation and gets the discovery allowance, as `max_outage`'s does. `max_outage` bounds each episode's length, this key how often episodes begin: with both, silence and availability compose along a chain, which per-hop `max_outage` alone cannot (two hops can take turns being silent). Refused on a topic no publisher is expected to send on (`outage-aperiodic`). Monitored at run time; proven at build time only against a stated link model, so a consumer reports it as monitored, not proven (`outages-unproven`). Refused under `pub:`/`cli:`.",
    ),
    removed(
        "state",
        Context::Endpoint,
        "Refused since v0.3.36 (renamed in v0.3.32, play_launch phase 107 N6): write `sampled: true`, the communication semantics of cause-effect chain analysis (the input is read when the path runs, not a trigger). `play_launch migrate <contract> --write` rewrites it.",
    ),
    live(
        "count",
        Context::Endpoint,
        Kind::Fact,
        "How many times the node's code creates this endpoint, the same (kind, type, name) each time (since v0.3.48): two helpers in one node may each create it, and they are one entry. A FACT, checked by a consumer against the code's own census at build time (an over-count and an under-count are both refused) and observable at run time where the consumer hooks endpoint creation. An integer of at least 1; absent means 1.",
    ),
    live(
        "created",
        Context::Endpoint,
        Kind::Fact,
        "When the code creates this endpoint (since v0.3.48): `init`, before the node's first spin, so exactly `count` exist when it starts; or `deferred`, after it, at most `count`. A FACT, checked like `count`. Absent means `init`.",
    ),
    live(
        "sampled",
        Context::Endpoint,
        Kind::Fact,
        "Subscriber: sampled rather than triggering (cause-effect chain analysis: register, last-is-best communication; `state:` before v0.3.32). The node caches the message and a timer path reads it, so a reaction arriving here waits for that timer: the walk charges one period (the timer's `jitter` too, when stated) as a sampling hop, shown as `(+Nms sampling)` in a route.",
    ),
    live(
        "required",
        Context::Endpoint,
        Kind::Fact,
        "Subscriber: this endpoint must be connected.",
    ),
    live(
        "qos",
        Context::Endpoint,
        Kind::Fact,
        "QoS overrides for this endpoint.",
    ),
    removed(
        "max_transport",
        Context::Endpoint,
        "Refused on an endpoint since v0.3.27 (a subscriber's since v0.3.17, a client's deprecated in v0.3.24; phase 104 S3): a transport is the hop of one endpoint, stated once with its source on a link the endpoint names (`link: <l>`, `links.<l>.max_transport`). The link's value is the endpoint's: charged in path and chain latencies, in a hazard's reaction route on the guard edge, and on a call's request leg. `play_launch migrate <contract> --write` writes the link.",
    ),
    live(
        "link",
        Context::Endpoint,
        Kind::Fact,
        "The link this endpoint's hop crosses, a name under `links:`: a subscriber's (play_launch phase 97), the edge that ends at it, or since v0.3.24 a client's, its request leg (charged on a reaction route's success branch through the call; the response leg is not modelled). The link's `max_transport` is the endpoint's, charged wherever a written one is; writing both is refused. A `max_transport` written on the subscriber instead is refused since v0.3.17.",
    ),
    removed(
        "max_transport_ms",
        Context::Endpoint,
        "Removed in phase 70 — write `max_transport: <n>ms` (or ns/us/s). The unit in a NAME is what lets a value be 1000x wrong and still parse.",
    ),
    safety(removed(
        "on_violation",
        Context::Endpoint,
        "Refused since v0.3.36 (renamed in v0.3.32, play_launch phase 107 N5): write `fault_reaction:` (ISO 26262's fault reaction). `play_launch migrate <contract> --write` rewrites it.",
    )),
    safety(live(
        "fault_reaction",
        Context::Endpoint,
        Kind::Requirement,
        "The fault reaction this subscriber owes when its assumption is violated (ISO 26262-1: fault reaction, within the fault reaction time interval; `on_violation:` before v0.3.32).",
    )),
    removed(
        "ingress",
        Context::Endpoint,
        "Renamed `arrival_curve:` in v0.3.7 (phase 98): a token bucket bounding what arrives is network calculus's arrival curve. `play_launch migrate <contract> --write` rewrites it.",
    ),
    live(
        "arrival_curve",
        Context::Endpoint,
        Kind::Requirement,
        "Subscriber: what this endpoint is made to ABSORB, an arrival curve (network calculus, Cruz; Le Boudec and Thiran): the token bucket `{ rate, burst }` (rate ρ, burst σ), the sporadic bound `{ min_interarrival }`, or both. Not a QoS policy, and not the rate it needs (`min_rate`): a consumer bounds the device's read path and the router's pacing by it. `rate` and `burst` come together, so an unstated burst never reads as unbounded. Refused under `pub:`/`cli:`.",
    ),
    removed(
        "min_interarrival",
        Context::Endpoint,
        "Refused since v0.3.36 (deprecated in v0.3.32, play_launch phase 107 B): a least time between arrivals is one form of the input's arrival curve, `arrival_curve: { min_interarrival: <duration> }`. `play_launch migrate <contract> --write` rewrites it.",
    ),
    removed(
        "budget",
        Context::Endpoint,
        "Refused since v0.3.36 (deprecated in v0.3.31, play_launch phase 107 A1): a server of budget Q per period P is a reservation, how a realizer runs the callback, so the target's platform file states it: `realization: { nodes: { <node>: { reservations: { sub.<endpoint>: { budget, period } } } } }` (since v0.3.35). `play_launch migrate` prints the platform-file entry to write.",
    ),
    removed(
        "budget_period",
        Context::Endpoint,
        "Refused since v0.3.36 (deprecated in v0.3.31 with `budget`, play_launch phase 107 A1): `period` beside `budget` in the input's platform-file `reservations` entry. `play_launch migrate` prints the platform-file entry to write.",
    ),
    removed(
        "arrival_ceiling",
        Context::Endpoint,
        "How the node holds an input to its `arrival_curve` is how a target runs it, so the target's platform file states it, not the contract (since v0.3.72): `realization: { nodes: { <node>: { arrival_ceiling: { sub.<endpoint>: monitor | { enforce: defer | drop } } } } }`. `monitor`: the node counts arrivals per window against the curve and reports and reacts; its releases are not proved by this, it is a monitored rate. `{ enforce: defer }`: a message beyond the curve waits, and is counted, so the callback's releases keep the curve, with the enforcing mechanism as the premise; a deferred message waits at most q/ρ behind a token bucket of rate ρ, or q·m behind a `min_interarrival` m, where q is the deferral queue's depth (the subscription's QoS depth), and the wait adds to the input's latency. An arrival that finds the queue full is dropped and counted: that is loss, against `max_outage`. So `defer` is lossless only where the input's own arrival curve is known to fit. `{ enforce: drop }`: beyond the curve, the arrival is dropped and counted (loss, against `max_outage`). An entry for an endpoint with no `arrival_curve`, or an enforced one for a subscriber of a `lossless: true` topic, is unusable.",
    ),
    live(
        "call",
        Context::Endpoint,
        Kind::Fact,
        "Client: how the code waits for the response. `blocking`: the callback that sends the request waits for it, so under a preemptive executor the server must run at a more urgent level (a less urgent one is a priority inversion, its own level a deadlock). `async`: the request is sent and a later callback takes the response. Absent means not stated: a consumer checks a stated call and reports an unstated one. Refused under `pub:`/`sub:`.",
    ),
    live(
        "timeout",
        Context::Endpoint,
        Kind::Fact,
        "Client: how long the code waits for the response before it gives up (a duration, `$(param …)`-capable): `spin_until_future_complete` with a timeout, a pending-request prune, a tick-counting poll. A fact about the code, not a requirement. Absent means the client may wait forever (rclcpp's default), so a reaction route through the call is unbounded unless the degradation level is supervised (`call-unbounded`). Refused under `pub:`/`sub:`.",
    ),
    live(
        "on_timeout",
        Context::Endpoint,
        Kind::Fact,
        "Client: what the code does when `timeout` passes, `{ enters: <mode> }`, `{ reaction: <event chain> }` or `{ retry: { attempts, backoff }, then: { enters | reaction } }`. A route through the call is charged the worse of the success branch and `timeout x attempts + backoff x (attempts - 1)` + this reaction's route. Refused under `pub:`/`sub:`.",
    ),
    live(
        "on_rejected",
        Context::Endpoint,
        Kind::Fact,
        "Client: what the code does when the server answers and refuses (`success: false`), `{ enters: <mode> }` or `{ reaction: <event chain> }`. Needed when the route continues at the client after a blocking call (`call-rejected-unhandled`). Refused under `pub:`/`sub:`.",
    ),
    live(
        "buffer",
        Context::Endpoint,
        Kind::Fact,
        "Buffering discriminator for a state subscriber: latest | queue.",
    ),
    removed(
        "on_demand",
        Context::Endpoint,
        "Renamed `aperiodic:` in v0.3.7 (phase 98): an activation with no period and no minimum separation is an aperiodic task. `play_launch migrate <contract> --write` rewrites it.",
    ),
    live(
        "aperiodic",
        Context::Endpoint,
        Kind::Fact,
        "Publisher: aperiodic -- publishes only when asked (a service call, an operator) and promises no rate. Unlike an omitted `min_rate_hz`, which says nothing, this is acted on: no rate is derived for the topic, no runtime rate monitor is generated for the endpoint, and a subscriber's `min_rate_hz` or a topic `rate_hz` against it is a `rate-hierarchy` error. Refused beside `min_rate_hz`, and under `sub:`/`cli:`.",
    ),
    removed(
        "jitter",
        Context::Endpoint,
        "Removed in phase 68 — jitter is a property of a route, not one publisher. Use `max_jitter` on a path.",
    ),
    removed(
        "jitter_ms",
        Context::Endpoint,
        "Removed in phase 68 — see `jitter`.",
    ),
    // ── srv.<endpoint> ──
    live(
        "if",
        Context::SrvEndpoint,
        Kind::Meta,
        "Declare this server only when the condition holds (since v0.3.59); as a `pub`/`sub`/`cli` endpoint's `if:`.",
    ),
    live(
        "unless",
        Context::SrvEndpoint,
        Kind::Meta,
        "Declare this server unless the condition holds (since v0.3.59).",
    ),
    live(
        "max_response",
        Context::SrvEndpoint,
        Kind::Requirement,
        "Deadline for answering a request on this service.",
    ),
    live(
        "arrival_curve",
        Context::SrvEndpoint,
        Kind::Requirement,
        "The arrival curve of the requests, `{ min_interarrival }` (since v0.3.32): the least time between two requests, so the server's callback is a sporadic task (T_min). A token bucket (`rate`, `burst`) is a subscriber's only.",
    ),
    removed(
        "min_interarrival",
        Context::SrvEndpoint,
        "Refused since v0.3.36 (deprecated in v0.3.32, play_launch phase 107 B): written under `arrival_curve:`. `play_launch migrate <contract> --write` rewrites it.",
    ),
    removed(
        "budget",
        Context::SrvEndpoint,
        "Refused since v0.3.36 (deprecated in v0.3.31, play_launch phase 107 A1): a served callback's reservation is the platform file's, `realization: { nodes: { <node>: { reservations: { srv.<endpoint>: { budget, period } } } } }`. `play_launch migrate` prints the platform-file entry to write.",
    ),
    removed(
        "budget_period",
        Context::SrvEndpoint,
        "Refused since v0.3.36 (deprecated in v0.3.31 with `budget`, play_launch phase 107 A1): `period` in the input's platform-file `reservations` entry. `play_launch migrate` prints the platform-file entry to write.",
    ),
    removed(
        "arrival_ceiling",
        Context::SrvEndpoint,
        "How the node holds an input to its `arrival_curve` is how a target runs it, so the target's platform file states it, not the contract (since v0.3.72): `realization: { nodes: { <node>: { arrival_ceiling: { srv.<endpoint>: monitor | { enforce: defer | drop } } } } }`. `monitor`: the node counts arrivals per window against the curve and reports and reacts; its releases are not proved by this, it is a monitored rate. `{ enforce: defer }`: a message beyond the curve waits, and is counted, so the callback's releases keep the curve, with the enforcing mechanism as the premise; a deferred message waits at most q/ρ behind a token bucket of rate ρ, or q·m behind a `min_interarrival` m, where q is the deferral queue's depth (the server's request queue depth), and the wait adds to the input's latency. An arrival that finds the queue full is dropped and counted: that is loss, against `max_outage`. So `defer` is lossless only where the input's own arrival curve is known to fit. `{ enforce: drop }`: beyond the curve, the arrival is dropped and counted (loss, against `max_outage`). An entry for an endpoint with no `arrival_curve`, or an enforced one for a subscriber of a `lossless: true` topic, is unusable.",
    ),
    live(
        "count",
        Context::SrvEndpoint,
        Kind::Fact,
        "How many times the node's code creates this endpoint, the same (kind, type, name) each time (since v0.3.48): two helpers in one node may each create it, and they are one entry. A FACT, checked by a consumer against the code's own census at build time (an over-count and an under-count are both refused) and observable at run time where the consumer hooks endpoint creation. An integer of at least 1; absent means 1.",
    ),
    live(
        "created",
        Context::SrvEndpoint,
        Kind::Fact,
        "When the code creates this endpoint (since v0.3.48): `init`, before the node's first spin, so exactly `count` exist when it starts; or `deferred`, after it, at most `count`. A FACT, checked like `count`. Absent means `init`.",
    ),
    live(
        "idempotent",
        Context::SrvEndpoint,
        Kind::Fact,
        "A repeated request has the effect of one. Licenses a client's `on_timeout.retry` (`call-retry-not-idempotent`): a retry after a lost response runs the operation twice.",
    ),
    live(
        "stale_after",
        Context::SrvEndpoint,
        Kind::Fact,
        "The server refuses a request older than this, by the request's source timestamp. Without it a request the client timed out on may still act after the client's fallback (`call-late-effect`).",
    ),
    removed(
        "max_response_ms",
        Context::SrvEndpoint,
        "Removed in phase 70 — write `max_response: <n>ms` (or ns/us/s). The unit in a NAME is what lets a value be 1000x wrong and still parse.",
    ),
    // ── topics.<name> ──
    live(
        "if",
        Context::Topic,
        Kind::Meta,
        "Declare this topic only when the condition holds.",
    ),
    live(
        "unless",
        Context::Topic,
        Kind::Meta,
        "Declare this topic unless the condition holds.",
    ),
    live(
        "type",
        Context::Topic,
        Kind::Fact,
        "ROS message type. Required.",
    ),
    live(
        "pub",
        Context::Topic,
        Kind::Meta,
        "Publishing endpoints, as `node/endpoint`.",
    ),
    live(
        "sub",
        Context::Topic,
        Kind::Meta,
        "Subscribing endpoints, as `node/endpoint`.",
    ),
    live(
        "qos",
        Context::Topic,
        Kind::Fact,
        "Topic-level QoS, overridable per endpoint.",
    ),
    removed(
        "rate_hz",
        Context::Topic,
        "Renamed `rate:` in v0.3.21 and refused since v0.3.27 (phase 104 S3): a rate is a value with its unit (`rate: 100Hz`). `play_launch migrate <contract> --write` rewrites it.",
    ),
    live(
        "rate",
        Context::Topic,
        Kind::Consequence,
        "Publication rate. Derivable from the timers that drive it — see `derivable-rate`. A frequency with its unit (`100Hz`, `1.5kHz`, `$(param rate) Hz`); a bare number is refused, so a rate cannot be read as a period. `rate_hz` (a number of Hz) before v0.3.21.",
    ),
    removed(
        "max_transport",
        Context::Topic,
        "Removed in v0.3.15 (deprecated since v0.1.60, phase 90 G3): a transport is the hop into ONE subscriber, stated on that subscriber through a link (`nodes.<n>.sub.<ep>.link` naming a `links:` entry). `play_launch migrate <contract> --write` writes the value as one link and names it on each of the topic's subscribers declared in the same file.",
    ),
    removed(
        "max_transport_ms",
        Context::Topic,
        "Removed in phase 70 — write `max_transport: <n>ms` (or ns/us/s). The unit in a NAME is what lets a value be 1000x wrong and still parse.",
    ),
    removed(
        "drop",
        Context::Topic,
        "Refused since v0.3.48 (nano-ros #6880): a loss count depends on the publisher's rate. State loss in time on the topic's subscribers, `max_outage` (and `availability`), or `lossless: true` against a link's `loss` bound. `play_launch migrate <contract> --write` writes `max_outage: (max_consecutive + 1) / rate` on each subscriber declared in the same file when both are known, and otherwise deletes it naming the subscribers that need one.",
    ),
    live(
        "e2e",
        Context::Topic,
        Kind::Requirement,
        "`{ data_id }` (since v0.3.63, nano-ros #7325): every sample of this topic travels E2E protected, framed with this Data ID, a counter, a timestamp and a CRC. The contract states WHAT is protected, once per topic, and both sides read it; HOW a target carries it is its platform file's `realization.topics.<t>.e2e.carrier`, or `realization.e2e.carrier` for every protected topic with no entry of its own (since v0.3.70) (`companion`: a framed copy on `/si/e2e<topic>`, what a stock ROS 2 publisher under play_launch can send; `native`: the transport's own header, nano-ros RFC-0028). A protected topic whose carrier no platform file states is `e2e-carrier-unstated`.",
    ),
    live(
        "visibility",
        Context::Topic,
        Kind::Requirement,
        "`private | public` (since v0.3.68, register K55): `private`, no consumer outside the declaring scope, as if that scope were closed and left the topic out of its `exports:`; `public`, the default. There is no tree-wide level: a closed root scope says nothing outside this tree may use it. Not on a topic whose scope has `exports:` (`visibility-and-exports`). A consumer outside the scope is `export-violated`.",
    ),
    live(
        "lossless",
        Context::Topic,
        Kind::Requirement,
        "`true` (since v0.3.48): no sample of this topic may be lost. Checked against the `loss` bound of the link each subscriber names: a subscriber on no link, or on a link that states no `loss`, is `lossless-unbounded-link`, since no transport can promise delivery within a deadline over a link whose losses are unbounded. Monitored at run time: a sample settled as lost (never taken, or taken later than the subscriber's `max_latency`) is a violation.",
    ),
    live(
        "depends_on",
        Context::Topic,
        Kind::Fact,
        "A topic name (since v0.3.48): this topic's samples are usable only after the latest sample of that topic (delta frames on key frames). How the stream is put back together is the application's: ROS gives no ordering across topics. An unknown topic is `depends-on-unknown`, a cycle `depends-on-cycle`. Both rules, and `outage-aperiodic`, see ONE manifest: a topic or publisher another contract of the tree declares is outside that view, so a consumer that merges the tree re-judges them on its merged index (as it does `dangling-entity`).",
    ),
    live(
        "external",
        Context::Topic,
        Kind::Meta,
        "Mark one side of this topic as provided by an external system: `pub | sub | both`, or the map `{ side, on_silence, source_latency }`.",
    ),
    // ── services.<name> ──
    live(
        "if",
        Context::Service,
        Kind::Meta,
        "Declare this service only when the condition holds.",
    ),
    live(
        "unless",
        Context::Service,
        Kind::Meta,
        "Declare this service unless the condition holds.",
    ),
    live("type", Context::Service, Kind::Fact, "ROS service type."),
    live(
        "server",
        Context::Service,
        Kind::Meta,
        "Server endpoints, as `node/endpoint`.",
    ),
    live(
        "client",
        Context::Service,
        Kind::Meta,
        "Client endpoints, as `node/endpoint`.",
    ),
    live(
        "external",
        Context::Service,
        Kind::Meta,
        "Mark one side of this service as provided by an external system: server | client | both.",
    ),
    removed(
        "max_transport",
        Context::Service,
        "Deprecated in v0.3.24 and refused since v0.3.27 (phase 104 S3): a transport is the hop of one endpoint, stated on a link the client names (`cli.<e>.link: <l>`, `links.<l>.max_transport`). `play_launch migrate <contract> --write` rewrites it.",
    ),
    // ── actions.<name> ──
    live(
        "if",
        Context::Action,
        Kind::Meta,
        "Declare this action only when the condition holds.",
    ),
    live(
        "unless",
        Context::Action,
        Kind::Meta,
        "Declare this action unless the condition holds.",
    ),
    live("type", Context::Action, Kind::Fact, "ROS action type."),
    live(
        "server",
        Context::Action,
        Kind::Meta,
        "Server endpoints, as `node/endpoint`.",
    ),
    live(
        "client",
        Context::Action,
        Kind::Meta,
        "Client endpoints, as `node/endpoint`.",
    ),
    live(
        "external",
        Context::Action,
        Kind::Meta,
        "Mark one side of this action as provided by an external system: server | client | both.",
    ),
    live(
        "call",
        Context::Action,
        Kind::Fact,
        "How every client in `client` waits for its result: `blocking` (the callback that sends the goal waits for the result) or `async` (a later callback takes it). Absent means not stated. See `call` on a `cli:` endpoint.",
    ),
    // ── includes.<name>, the retired file-reference form ──
    removed(
        "manifest",
        Context::IncludeExternal,
        "Removed in v0.1.59 (phase 90 G7) -- nothing ever loaded the named file, so the include declared nothing. Write the child contract inline as `includes.<name>: { nodes: ..., ... }` (its `if`/`unless` at that inline manifest's root), or delete the entry; a launch include's own contract is found next to its launch file.",
    ),
    // ── args.<name> ──
    live(
        "type",
        Context::Arg,
        Kind::Meta,
        "Argument type: bool, or omitted for a free string.",
    ),
    live(
        "choices",
        Context::Arg,
        Kind::Meta,
        "Permitted values. Consulted only when `type` is absent.",
    ),
    removed(
        "default",
        Context::Arg,
        "Refused since v0.3.61 (autoware-contract #34); never part of the grammar, it was accepted in silence and applied nowhere. A contract argument has no default of its own: its value in each scope is the launch file's argument, which carries the launch file's own `default`. Delete the key; an argument the launch file may leave unset is a launch-file matter.",
    ),
    // ── paths.<name> ──
    live(
        "if",
        Context::Path,
        Kind::Meta,
        "Declare this path only when the condition holds.",
    ),
    live(
        "unless",
        Context::Path,
        Kind::Meta,
        "Declare this path unless the condition holds.",
    ),
    removed(
        "input",
        Context::Path,
        "Removed in v0.3.15 (deprecated since v0.1.59, phase 90 G3): write `trigger: { input: [...] }`, which `play_launch migrate <contract> --write` does. A path with no `trigger:` is unclassified; a timer is `trigger: { timer: ... }`.",
    ),
    live(
        "output",
        Context::Path,
        Kind::Fact,
        "Endpoints (node path) or topics (event chain) this path produces.",
    ),
    live(
        "max_latency",
        Context::Path,
        Kind::Requirement,
        "Latency bound for this path. On a NODE path: take -> publish of one callback, and the cost a reaction route charges for the hop; an embedded realizer may ALSO turn it into a derived node deadline and a runtime latency monitor in the image, so a cost that must not be a deadline (a queueing wait, a link) belongs in its own key (`max_transport`, a timer's `jitter`), not here. On a EVENT CHAIN: the NOMINAL end-to-end traversal of the subtree, checked by `chain-latency`; a hazard's fault route is derived separately by walking the reactions, and does not read it.",
    ),
    removed(
        "max_latency_ms",
        Context::Path,
        "Removed in phase 70 — write `max_latency: <n>ms` (or ns/us/s). The unit in a NAME is what lets a value be 1000x wrong and still parse.",
    ),
    removed(
        "correlation",
        Context::Path,
        "Removed in phase 70 — nothing ever read it. State fan-in policy with `sync:`.",
    ),
    removed(
        "tolerance",
        Context::Path,
        "Removed in v0.3.16 — the stamp spread a fan-in path accepts is `sync.max_interval`, one quantity under one key. With a `sync:` block, write it there; without one no synchroniser waits, so the key bounded nothing: add `sync: { policy: approximate, max_interval: <d> }` if the path does synchronise (its derived output rate becomes the MIN of its inputs, not their sum), else delete it. `migrate` folds it into an existing `sync:`.",
    ),
    removed(
        "tolerance_ms",
        Context::Path,
        "Removed in phase 70; its successor `tolerance` was removed in v0.3.16 — write `sync: { max_interval: <n>ms }`.",
    ),
    removed(
        "drop",
        Context::Path,
        "Refused on an event chain since v0.3.48 (on a node path since v0.1.60): a chain's end-to-end loss is stated in time, as `max_outage` (and `availability`) on its last subscriber, and the outages of the hops must fit within it (`outage-tightness`). `play_launch migrate <contract> --write` deletes it, naming the chain's last subscribers.",
    ),
    live(
        "trigger",
        Context::Path,
        Kind::Fact,
        "What causes this path's output: timer | input | event | once | aperiodic. A timer path is a node path whose `input` is empty and whose trigger carries the rate; a downstream node's timer that reads a message (a `sampled: true` subscriber, a latched service request) is where a reaction waits for a tick.",
    ),
    live(
        "sync",
        Context::Path,
        Kind::Fact,
        "Fan-in synchronization policy for an input trigger with two or more endpoints.",
    ),
    live(
        "reads",
        Context::Path,
        Kind::Fact,
        "Node paths: the sampled (`sampled: true`) subscriptions of the same node this path reads without being triggered by them (since v0.3.50, design issue 65). A route from a sampled input lands on the paths that read it and waits for the reader's next release: one period plus jitter for a timer path, the triggering input's worst gap for an input-triggered one (its `max_outage`, else its derived period plus jitter). A sampled subscription no path names is read by the node's timer paths that write no `reads:`; a timer path that writes one, even `reads: []`, reads only what it lists (since v0.3.63, rlm #46). It may also name a server (`srv:`) of the node whose request triggers no path: that request is latched and read the same way, a polled hop charged as a sampled read (register K51, since v0.3.67); a server whose request triggers a path routes into that path and is not read. A name that is neither is `reads-unknown`; a `buffer: queue` subscription named by two paths is `reads-queue-shared`. Refused on an event chain. An entry may be a map, `{ ep, selects }` (since v0.3.68, register K56): a selector read.",
    ),
    live(
        "max_jitter",
        Context::Path,
        Kind::Requirement,
        "Permitted variation in this path's latency.",
    ),
    live(
        "in_mode",
        Context::Path,
        Kind::Fact,
        "Node-internal modes (since v0.3.59), a mapping of mode name to value (`in_mode: { gate_mode: EXTERNAL }`). On a node path, a FACT: the path runs only while each named mode of its node has the value (a command gate's external path publishes nothing in AUTO). On an event chain, the modes its bounds are judged at: a node path whose `in_mode` gives a mode the chain names another value is not on the chain's routes, for `max_latency`, `max_jitter`, `chain-latency`, `chain-sampling-feasibility` and `jitter-feasibility`; a mode the chain does not name excludes nothing, so without the key every mode's routes are judged (the reading before it). Judge another mode's routes with a second chain that names it. A mode is named by the author and matched by name and value as written; it is not a system mode (`modes:`), and a launch condition (`if:`) is not a run-time mode. Hazard reaction routes and the scheduling derivation take every mode's paths.",
    ),
    live(
        "route",
        Context::Path,
        Kind::Requirement,
        "Event chains: which route the chain's bounds are judged on (since v0.3.54), `latest` (the default) or `earliest`. Where several routes lead from the input to the output as alternatives, `latest` bounds the time until every route has delivered (the longest route) and `earliest` the time until the first output reflecting the input (the shortest; a `sync:` path still waits for its slowest input). `max_latency`, `max_jitter`, `chain-latency`, `chain-sampling-feasibility`, `jitter-feasibility` and the derived scheduling chain all read the route it selects; a consumer reports the latest route beside an earliest one it judges (`chain-latest-route`, info). Refused on a node path.",
    ),
    deprecated(
        "min_latency",
        Context::Path,
        "`measured.paths.<node>/<path>.min` in the platform file",
        "Best-case latency. Exists so that `max_jitter` is falsifiable. Deprecated in a contract in v0.3.42 (register K19): a best case is measured on one target.",
    ),
    safety(live(
        "safe_state",
        Context::Path,
        Kind::Fact,
        "What this path produces when it is a reaction: the endpoint it commands, and the plant's settle time.",
    )),
    live(
        "miss",
        Context::Path,
        Kind::Requirement,
        "What a missed deadline costs and what to do about it.",
    ),
    removed(
        "segments",
        Context::Path,
        "Removed in phase 68 with `chains:` — a written route is a second copy of the graph.",
    ),
    // ── paths.<name>.reads[] ──
    live(
        "ep",
        Context::ReadsEntry,
        Kind::Fact,
        "The read's name, as a plain `reads:` entry would write it.",
    ),
    live(
        "selects",
        Context::ReadsEntry,
        Kind::Fact,
        "Subscribers of the same node, sampled or not (since v0.3.68, register K56): the read decides which of their stored values the output is computed from, and carries none of its own content to the output. A route never passes from this read to the path's output; it is still read for everything else (which paths read it, the read wait, takes). No hop is added from a selected subscriber into the path: its content reaches the output through the paths it triggers. A name that is no subscriber of the node, or the entry itself, is `reads-selects-unknown`.",
    ),
    // ── trigger ──
    live(
        "timer",
        Context::Trigger,
        Kind::Design,
        "Periodic self-clocked callback.",
    ),
    live(
        "input",
        Context::Trigger,
        Kind::Design,
        "Output caused by these input endpoints or topics.",
    ),
    live(
        "event",
        Context::Trigger,
        Kind::Design,
        "Output caused by a QoS event of these subscribers of the same node (since v0.3.68, register K54): `{ deadline_missed: [ep] }` or `{ liveliness_lost: [ep] }`, exactly one. Never released by a take: a job starts at the QoS event callback, and a realizer that cannot observe QoS events reports the path unverified. For data flow it is like `aperiodic` (no route arrives into it, no rate is inherited); a `fault_reaction.reaction` may name it, its hop is its `max_latency` plus only the part of the event's detection time that falls after the subscriber's fastest detector for the class, 0 when the event is that detector (since v0.3.69, rlm #135: the hazard's detection interval already holds the detection time). Each subscriber must state the matching QoS key, on itself or its topic (`event-trigger-qos-unstated`), and be a subscriber of the node (`event-trigger-unknown`).",
    ),
    // ── trigger.event ──
    live(
        "deadline_missed",
        Context::TriggerEvent,
        Kind::Design,
        "The subscribers whose requested `qos.deadline` passing with no sample releases the path, once per missed deadline period. Detection time: the deadline. Starts a fault reaction covering `late` or `omission`.",
    ),
    live(
        "liveliness_lost",
        Context::TriggerEvent,
        Kind::Design,
        "The subscribers whose matched writer losing its liveliness (`qos.lease_duration` expiring) releases the path. Detection time: the lease duration. Starts a fault reaction covering `omission`.",
    ),
    live(
        "e2e_verdict",
        Context::TriggerEvent,
        Kind::Design,
        "The E2E verdicts of protected topics release the path (since v0.3.70, nano-ros #7776): `{ topics: all | [/topic, ...], depth: N }`. A verdict is a frame a checking subscription refused or reported; the path never runs on a take, and for data flow it is like `aperiodic`. Every subscription that checks a listed topic verifies each frame itself, so two such subscriptions on one topic give two verdicts per frame: the path's arrival bound is the sum over the topics of the topic's rate times its checking subscriptions in the unit, unknown when any rate is (`consequence::e2e_verdict_arrival`). `reads:` is refused on such a path. A `fault_reaction.reaction` naming it starts no reaction yet (`reaction-unreachable`): which fault classes a verdict serves is undecided.",
    ),
    // ── trigger.event.e2e_verdict ──
    live(
        "topics",
        Context::TriggerE2eVerdict,
        Kind::Design,
        "Whose verdicts release the path: `all`, or a non-empty list of absolute topic names. Each listed topic must be declared in the contract with `e2e: { data_id }` (`e2e-verdict-unprotected`). `all` is every protected topic a subscriber receives in the node's unit (process or image), which one contract cannot see: the consumer resolves it per unit (`resolve_e2e_verdict_topics`), and `all` naming none is `e2e-verdict-empty`.",
    ),
    live(
        "depth",
        Context::TriggerE2eVerdict,
        Kind::Design,
        "The verdict queue depth, an integer >= 1. Required, with no default: how many verdicts wait for the path before the oldest is dropped is a design choice the realizer sizes a queue from.",
    ),
    // ── trigger.timer ──
    removed(
        "rate_hz",
        Context::TriggerTimer,
        "Renamed `rate:` in v0.3.21 and refused since v0.3.27 (phase 104 S3): a rate is a value with its unit (`trigger: { timer: { rate: 100Hz } }`). `play_launch migrate <contract> --write` rewrites it.",
    ),
    live(
        "rate",
        Context::TriggerTimer,
        Kind::Design,
        "Timer rate. Required unless `period` is written (one of the two, since v0.3.31), and must be greater than zero. A frequency with its unit (`10Hz`; a bare number is refused), or the map form `{ value, source }` (since v0.1.61) to say where the rate comes from: `source: allocated` lets the consumer refuse a period outside the range it derives. A reference the checker cannot evaluate (`$(param rate) Hz` with no launch tree) still makes the path timer-triggered; only the period is unknown, and a rule that needs it says the comparison was not made. `rate_hz` (a number of Hz) before v0.3.21.",
    ),
    deprecated(
        "jitter",
        Context::TriggerTimer,
        "the target's platform file, `measured.timers`",
        "Release jitter: how late a tick may be released after its nominal instant, measured (a duration, less than one period). Only that: a gap between publishes also varies with the time from release to publish, which a `min_rate` bound charges as the path's response spread (since v0.3.68), never through this key. A reaction that waits for this timer is charged `period + jitter` (the reaction walk's sampling hop and `dwell-expiry`'s notice) instead of a bare period. Absent: ticks are on time. A budget: the map form `{ duration, source }` applies. Deprecated in a contract since v0.3.37 (registers K12, K25): an observation holds for the target it was taken on, and a contract is read for every target.",
    ),
    live(
        "period",
        Context::TriggerTimer,
        Kind::Design,
        "Timer period, instead of `rate` (one of the two): a duration with its unit (`100ms`), or read from the launch tree (`period: $(param period_s) s`). The trigger is the same timer at `1 / period`.",
    ),
    removed(
        "param",
        Context::TriggerTimer,
        "Refused since v0.3.36 (deprecated in v0.3.31, play_launch phase 107 A4): the value grammar reads a parameter directly, so the rate is written once, `rate: $(param <name>) Hz`. `play_launch migrate <contract> --write` rewrites it.",
    ),
    removed(
        "period_param",
        Context::TriggerTimer,
        "Refused since v0.3.36 (deprecated in v0.3.31, play_launch phase 107 A4): write `period: $(param <name>) s`. `play_launch migrate <contract> --write` rewrites it.",
    ),
    // ── sync ──
    live(
        "policy",
        Context::Sync,
        Kind::Design,
        "Fan-in policy, required: `exact` (message_filters ExactTime, equal stamps), `approximate` (ApproximateTime) or `timeout_any` (collect until `timeout`). An `exact` join is feasible only where its inputs carry one source message's stamp; since v0.3.61 `sync-feasibility` judges it by that, not by a window.",
    ),
    live(
        "max_interval",
        Context::Sync,
        Kind::Design,
        "Widest permitted spread between matched inputs. Required with `exact` and `approximate`; under `exact` the spread is zero by definition (write `0ms`), and no window test applies (since v0.3.61).",
    ),
    removed(
        "max_interval_ms",
        Context::Sync,
        "Removed in phase 70 — write `max_interval: <n>ms` (or ns/us/s). The unit in a NAME is what lets a value be 1000x wrong and still parse.",
    ),
    live(
        "timeout",
        Context::Sync,
        Kind::Design,
        "How long to wait for the remaining inputs.",
    ),
    removed(
        "timeout_ms",
        Context::Sync,
        "Removed in phase 70 — write `timeout: <n>ms` (or ns/us/s). The unit in a NAME is what lets a value be 1000x wrong and still parse.",
    ),
    // ── links.<name>.loss (v0.3.48) ──
    live(
        "max",
        Context::Loss,
        Kind::Fact,
        "Losses across the link in any `in` consecutive messages, at most, an integer >= 0 (the weakly-hard (m, k) form). Written with `in`.",
    ),
    live(
        "in",
        Context::Loss,
        Kind::Fact,
        "The window of `max`, in consecutive messages (k), an integer >= 1 and >= `max`.",
    ),
    // ── sub.<endpoint>.availability (v0.3.48) ──
    live(
        "min",
        Context::Availability,
        Kind::Requirement,
        "The least share of each window that is available, a fraction in (0, 1] (`0.999`). Required.",
    ),
    live(
        "over",
        Context::Availability,
        Kind::Requirement,
        "The window, a duration > 0 on the receiver's monotonic clock, sliding. Required.",
    ),
    // ── sub.<endpoint>.outages (v0.3.55) ──
    live(
        "max",
        Context::Outages,
        Kind::Requirement,
        "The most outage episodes that may start in one window, an integer >= 1. Required.",
    ),
    live(
        "in",
        Context::Outages,
        Kind::Requirement,
        "The window, a duration > 0 on the receiver's monotonic clock, sliding. Required.",
    ),
    // ── exports (v0.3.68) ──
    live(
        "out",
        Context::Exports,
        Kind::Requirement,
        "Topics a consumer outside the scope may subscribe to.",
    ),
    live(
        "in",
        Context::Exports,
        Kind::Requirement,
        "Topics a producer outside the scope may publish to.",
    ),
    live(
        "services",
        Context::Exports,
        Kind::Requirement,
        "`{ server, client }`: services served to outside (a client outside may call) and services this scope calls on a server outside.",
    ),
    live(
        "actions",
        Context::Exports,
        Kind::Requirement,
        "`{ server, client }`, as `services` for actions.",
    ),
    live(
        "server",
        Context::ExportSides,
        Kind::Requirement,
        "Names served to outside the scope: a client outside may call them.",
    ),
    live(
        "client",
        Context::ExportSides,
        Kind::Requirement,
        "Names this scope calls on a server outside it.",
    ),
    // ── topics.<name>.e2e (v0.3.63) ──
    live(
        "data_id",
        Context::E2e,
        Kind::Requirement,
        "The topic's Data ID, an integer 0..=0xFFFF in decimal or hex (`0x0101`). Required. Every sample of the topic is framed with it, and a receiver refuses a frame that carries another; two topics of one contract may not share one (`e2e-data-id-duplicate`).",
    ),
    removed(
        "carrier",
        Context::E2e,
        "How a target carries the protection is its realization, not the contract's: state it in the target's platform file, `realization: { topics: { <t>: { e2e: { carrier: companion | native } } } }`. One contract then serves a Linux host, which can only frame on a companion topic, and a nano-ros image, which may use its transport's own header.",
    ),
    // ── qos ──
    live(
        "reliability",
        Context::Qos,
        Kind::Design,
        "reliable | best_effort | system_default | best_available, or `$(var <arg>)` naming an arg whose `choices:` are among them.",
    ),
    live(
        "durability",
        Context::Qos,
        Kind::Design,
        "volatile | transient_local | system_default | best_available, or `$(var <arg>)` naming an arg whose `choices:` are among them.",
    ),
    live("depth", Context::Qos, Kind::Fact, "History depth."),
    live(
        "history",
        Context::Qos,
        Kind::Design,
        "keep_last | keep_all | system_default, or `$(var <arg>)` naming an arg whose `choices:` are among them.",
    ),
    live(
        "lifespan",
        Context::Qos,
        Kind::Design,
        "How long a message stays valid after publication.",
    ),
    removed(
        "lifespan_ms",
        Context::Qos,
        "Removed in phase 70 — write `lifespan: <n>ms` (or ns/us/s). The unit in a NAME is what lets a value be 1000x wrong and still parse.",
    ),
    live(
        "liveliness",
        Context::Qos,
        Kind::Design,
        "automatic | manual_by_topic | system_default | best_available, or `$(var <arg>)` naming an arg whose `choices:` are among them.",
    ),
    live(
        "deadline",
        Context::Qos,
        Kind::Design,
        "QoS deadline between consecutive messages: offered by a publisher, requested by a subscriber, whose miss DDS reports as the fault class `late`. Checked pub against sub by `qos-match` (offered <= requested, since v0.3.43).",
    ),
    live(
        "lease_duration",
        Context::Qos,
        Kind::Design,
        "Liveliness lease: how often a publisher must assert it is alive. Checked pub against sub by `qos-match`.",
    ),
    // ── miss ──
    live(
        "max",
        Context::Miss,
        Kind::Requirement,
        "Permitted deadline misses in any `in` consecutive releases, an integer >= 0 (a weakly-hard constraint, Bernat, Burns and Llamosí 2001: at most m misses in any K). Written with `in`. The shorthand `miss: \"N / W\"` is `{ max: N, in: W }`.",
    ),
    live(
        "in",
        Context::Miss,
        Kind::Requirement,
        "The window of `max`, in consecutive releases (K), an integer >= 1 and >= `max`.",
    ),
    live(
        "max_consecutive",
        Context::Miss,
        Kind::Requirement,
        "Permitted consecutive misses (weakly-hard: at most n missed in a row; renamed in v0.3.32).",
    ),
    removed(
        "tolerate",
        Context::Miss,
        "Refused since v0.3.36 (deprecated in v0.3.32, play_launch phase 107 N1): `tolerate: \"N / W\"` is `max: N, in: W`, the weakly-hard shape `drop:` shares. `play_launch migrate <contract> --write` rewrites it.",
    ),
    removed(
        "consecutive",
        Context::Miss,
        "Refused since v0.3.36 (renamed in v0.3.32, play_launch phase 107 N1): write `max_consecutive:`. `play_launch migrate <contract> --write` rewrites it.",
    ),
    removed(
        "action",
        Context::Miss,
        "Refused since v0.3.36 (deprecated in v0.3.34, play_launch phase 107 C): what the executor does on a miss is how a realizer runs the path, the platform file's `realization: { nodes: { <node>: { deadline_policy: { <path>: continue | skip_next | abort } } } }` (an event chain's: `realization.event_chains.<chain>.deadline_policy`). `play_launch migrate` prints the platform-file entry to write.",
    ),
    // ── concurrency ──
    live(
        "exclusive",
        Context::Concurrency,
        Kind::Design,
        "Groups of path names that may not run at the same time.",
    ),
    // -- params.<name> --
    live(
        "type",
        Context::Param,
        Kind::Fact,
        "ROS 2 parameter type: bool | integer | double | string | byte_array | bool_array | integer_array | double_array | string_array. Required; an unknown type is an error.",
    ),
    live(
        "default",
        Context::Param,
        Kind::Fact,
        "The value a `$(param <name>)` reads when no launch source sets the parameter (the code's compiled-in default, stated). Without it, reading an unset parameter is `param-unset`.",
    ),
    // ── hazards.<name> ──
    live(
        "integrity",
        Context::Hazard,
        Kind::Requirement,
        "Integrity level from the HARA (`ASIL_D`, `SIL_3`, `DAL_A`, …): the level the analysis assigns, not ISO 26262's S0-S3 severity class, which is one of its inputs. Consumed, never computed.",
    ),
    removed(
        "severity",
        Context::Hazard,
        "Renamed `integrity:` in v0.3.3 (phase 98): an ASIL, SIL or DAL is an integrity level, and ISO 26262's severity is the S0-S3 class it is derived from. `play_launch migrate <contract> --write` rewrites it.",
    ),
    live(
        "description",
        Context::Hazard,
        Kind::Meta,
        "What the hazardous event is.",
    ),
    removed(
        "guards",
        Context::Hazard,
        "Renamed `monitors:` in v0.3.7 (phase 98): the topics watched for a fault are its monitored signals (in formal methods a guard is a transition's condition). `play_launch migrate <contract> --write` rewrites it.",
    ),
    live(
        "monitors",
        Context::Hazard,
        Kind::Meta,
        "The monitored signals: topics watched for the fault. A bare name is one guard (a topic, or a capability by name: a redundant set is `capabilities.<f>: { all_of: [...] }`, guarded as `f`); a list is a group lost when any member is.",
    ),
    live(
        "on",
        Context::Hazard,
        Kind::Fact,
        "Fault classes the monitors report, one or a list: omission | late | loss | reported | repetition | resequencing | insertion. `repetition` is a stamp equal to the publisher's previous one, `resequencing` an earlier one, `insertion` a publisher the contract does not name on the topic. Omitted means omission, late, loss, reported and overrun (since v0.3.15, `FaultKind::DEFAULT`): the classes before v0.3.13, so a class added since counts only where it is named and never changes what an `on:`-less hazard means. `[]` is an error.",
    ),
    live(
        "ftti",
        Context::Hazard,
        Kind::Requirement,
        "Fault-tolerant time interval: fault to hazardous event, absent reaction. Checked by `fault-reaction-time`.",
    ),
    removed(
        "enters",
        Context::Hazard,
        "Renamed `leaves:` in v0.3.19 and refused since v0.3.27 (phase 104 S3): it names the mode the fault takes away, while `supervise.enters` names the level a miss enters. `play_launch migrate <contract> --write` rewrites it.",
    ),
    live(
        "leaves",
        Context::Hazard,
        Kind::Meta,
        "The mode this hazard takes away (`enters:` before v0.3.19). The system leaves it by its `fallback:` sequence: each level in order, by its own `reaction:`, each checked in its own right (`degradation-level-time`) and the minimal risk condition (the last level) against `ftti`. The named mode's own `reaction:`, if it has one, is not what this hazard runs. (`supervise.enters` is the opposite direction: it names the level a miss enters, whose own `reaction:` runs.) Exactly one of `leaves` and `reaction`; a name that is not a mode of this scope is `leaves-unknown-mode`. The hazard must take the mode away: the capabilities its fault removes, a redundant group's `m` counted, must include at least one the mode `requires`, or the entry is `leaves-not-removed` (warning).",
    ),
    live(
        "reaction",
        Context::Hazard,
        Kind::Meta,
        "The event chain whose route reaches the safe state: a one-level reaction. Since v0.3.66 (K48) the chain may be declared in this scope or in an enclosing one, found nearest first: a reaction route that leaves the hazard's scope (an emergency stop ending at the control command) is declared at the scope that holds its route, and the hazard stays where its integrity is owned. A chain of this scope that shadows an enclosing scope's chain of the same name is reported (`reaction-chain-shadowed`, info, naming both). A name no enclosing scope declares is `reaction-unreachable`. Exactly one of `leaves` and `reaction`. A mode named here is refused since v0.3.15 (it was the pre-0.1.59 spelling of `leaves`): write `leaves: <mode>`, which `play_launch migrate` does.",
    ),
    live(
        "when",
        Context::Hazard,
        Kind::Fact,
        "The value that is the fault, `{ field: <name>, <op>: <constant> }` (the constant may be read from the launch tree, since v0.3.18), on a hazard whose guard is a detector's output. Requires `reported` among the `on:` classes (`when-requires-reported`).",
    ),
    removed(
        "detection",
        Context::Hazard,
        "Refused since v0.3.36 (renamed in v0.3.32, play_launch phase 107 N2): write `fdti:`, ISO 26262's fault detection time interval. `play_launch migrate <contract> --write` rewrites it.",
    ),
    live(
        "fdti",
        Context::Hazard,
        Kind::Fact,
        "The fault detection time interval (ISO 26262-1:2018, FDTI; `detection:` before v0.3.32), fault to detection when that is physics, not a detector's timeout (an occlusion building pressure), a duration or `{ duration, source }`. Charged before the detection the consumer derives from the detectors, so stating it never buys slack. Usually derived by an extension (`source: { derived: ... }`).",
    ),
    live(
        "deadline_by",
        Context::Hazard,
        Kind::Requirement,
        "`<extension>/<check>`: the check that is this hazard's requirement when it is not a time (a safety distance). A hazard states `ftti`, `deadline_by`, or both.",
    ),
    live(
        "requirement",
        Context::Hazard,
        Kind::Meta,
        "The hazard analysis's requirement this hazard implements, `{ id, source }`. The id is named in every diagnostic about the hazard.",
    ),
    removed(
        "reaction_total",
        Context::Hazard,
        "Read-only: the consumer computes it (detection + route + settle) and hands it to extension checks. A contract never writes it.",
    ),
    // ── modes.<name> ──
    live(
        "description",
        Context::Mode,
        Kind::Meta,
        "What this mode is.",
    ),
    live(
        "requires",
        Context::Mode,
        Kind::Fact,
        "Capabilities (or bare topics) this mode needs; it is available while every one holds. Since v0.3.33 (play_launch phase 107 D) an item may be `{ lost: <capability> }`: at least one of those must be LOST for this level to be available, beside every plain item holding: a level that exists only after a loss, such as holding the lane while the main computer is gone. A hazard whose fault removes none of them skips the level: the walk neither checks nor charges it. A name may not be both held and lost (a parse error). Never on the minimal risk condition, which must always be available (`requires-lost-at-mrc`).",
    ),
    live(
        "fallback",
        Context::Mode,
        Kind::Requirement,
        "Modes to fall to, in order, when this one is lost: the fallback sequence of degradation levels. The last is the minimal risk condition (MRC) and must require nothing losable.",
    ),
    live(
        "reaction",
        Context::Mode,
        Kind::Meta,
        "The event chain that reaches this mode's safe state.",
    ),
    live(
        "overrides",
        Context::Mode,
        Kind::Requirement,
        "Requirement values that apply IN THIS MODE, pinned over the scalar declared elsewhere.",
    ),
    live(
        "dwell",
        Context::Mode,
        Kind::Design,
        "A transitional degradation level's dwell time, the least time in a mode before the next (the switched-systems dwell time; renamed in v0.3.3 and v0.3.33): `{ min, max, param, source }`. While the level stays available the system stays AT LEAST `min` (the time the level promises whoever it waits for, a driver's takeover time), then takes the next level, unless a transition's guard holds first. `max` (optional, at least `min`) is the longest the level lasts while available, and every level below is charged it (`min` when absent). The level below starts no sooner than the deadline and within its own reaction route after it, and that route is where the deadline's notice is charged (`dwell-expiry`); its first hop crosses no link (the owner reads its own clock). When a timer path of the owner reaches the level below, the route starts there, its tick charged on the first hop, whichever node detected the fault. `param` binds the dwell to `<node>.<parameter>`, the parameter that enforces it, whose value must lie between `min` and `max` (`dwell-param`); unbound is `dwell-unbound`. Never on the minimal risk condition (`dwell-at-mrc`).",
    ),
    removed(
        "min_dwell",
        Context::Mode,
        "Refused since v0.3.36 (deprecated in v0.3.33, play_launch phase 107 D): a dwell is `dwell: { min, max, param, source }`. `play_launch migrate <contract> --write` rewrites it.",
    ),
    removed(
        "window",
        Context::Mode,
        "Renamed `min_dwell:` in v0.3.3 (phase 98): a least time in a mode before the next is the switched-systems dwell time. `play_launch migrate <contract> --write` rewrites it.",
    ),
    live(
        "transitions",
        Context::Mode,
        Kind::Design,
        "The ways out of this level other than losing it (a statechart's transitions, each with its guard: Harel 1987; v0.3.33, play_launch phase 107 D), a list of `{ to: <mode>, guard: { holds: <capability> } }`. While the level is active, the capability holding takes the system to `to`. Only on a level with a dwell (a parse error otherwise): a level without one is left at once anyway. A transition whose `to` is this level's next level in the fallback sequence leaves the dwell early, downward (a deadline shortened by the situation); it only shortens the level, so what the levels below are charged is unchanged. Any other `to` ends the fallback sequence there: a mode outside every `fallback:` list, or a level above this one in a sequence that lists both, which is re-entered with its dwell restarted (`transition-target`). Some node implementing the level must take each guard's capability's topic on a path trigger (`transition-unwired`). At most one transition of each of the two kinds per level; a level that is the next level of two different ones in two fallback sequences cannot say which its downward transition means (a parse error). Losing a capability is not a guard: what a loss does is `fallback:`.",
    ),
    removed(
        "exit",
        Context::Mode,
        "Refused since v0.3.36 (deprecated in v0.3.33, play_launch phase 107 D): `{ holds: <capability>, to: <mode> }` is a transition of `transitions:`, `{ to: <mode>, guard: { holds: <capability> } }`. `play_launch migrate <contract> --write` rewrites it.",
    ),
    live(
        "commands",
        Context::Mode,
        Kind::Requirement,
        "What this level commands: `{ <topic>: [<predicate>, ...] }`, each predicate in the `when:` shape (`{ field, <op>: <constant> }`; since v0.3.18 the value may read the launch tree, as in `when:`). While the level is active, every message on the topic satisfies every predicate (`safe-state-violated`). A topic named here is a final element: it has one publisher, its arbiter (`arbiter-bypass`); the level's reaction reaches it (`commands-unreached`); silence on it is judged by its consumer (`final-element-silent`).",
    ),
    removed(
        "requires_lost",
        Context::Mode,
        "Refused since v0.3.36 (deprecated in v0.3.33, play_launch phase 107 D): a capability that must be lost is an item of `requires:`, `{ lost: <capability> }`. `play_launch migrate <contract> --write` rewrites it.",
    ),
    removed(
        "advance",
        Context::Mode,
        "Refused since v0.3.36 (deprecated in v0.3.33, play_launch phase 107 D): `{ holds: <capability> }` is the transition of `transitions:` to the next level of the fallback sequence, `{ to: <next level>, guard: { holds: <capability> } }`. `play_launch migrate <contract> --write` rewrites it.",
    ),
    live(
        "within",
        Context::Mode,
        Kind::Requirement,
        "This level's own deadline: the longest from the fault to the level being entered, a duration or `{ duration, source }`. For every hazard whose walk reaches the level, the level's row (detection + every dwelling level waited out above it, its route and its charged dwell + the level's route + its settle) must fit it (`level-within`). Judged beside the hazard's `ftti`, not instead of it: a level without a dwell is judged against both, a dwelling level against its `within` only. A level a hazard skips is not judged for that hazard.",
    ),
    // ── hazards.<name>.monitors[] ──
    removed(
        "all_of",
        Context::HazardMonitor,
        "Removed in v0.1.59 (phase 90 G7) -- an inline redundant group is the same group `capabilities.<f>: { all_of: [...] }` states by name. Declare the capability and monitor it by name: `monitors: [<f>]`; `play_launch migrate` does it.",
    ),
    // ── on_violation ──
    live(
        "on",
        Context::OnViolation,
        Kind::Fact,
        "Fault classes that trigger the reaction: omission | late | loss | reported | repetition | resequencing | insertion.",
    ),
    live(
        "reaction",
        Context::OnViolation,
        Kind::Meta,
        "The path on this node the violation starts: one whose trigger includes the subscription (since v0.3.65, not for `omission` or `loss` where the platform file's mechanism is `application`: an input that went silent releases nothing, so name the path that evaluates the timeout); (since v0.3.44) a timer path, which evaluates the subscription on its tick, as a watchdog does, that hop costing one period plus the timer's jitter on top of its `max_latency` (since v0.3.65, where the subscription is `sampled: true`, only a timer path that reads it: one that names it in `reads:`, or, when no path names it, one that writes no `reads:`); or (since v0.3.61) an input-triggered path that `reads:` the subscription, which checks it when its own trigger releases it, that hop costing the reader's read wait (its triggering input's `max_outage`, else its period plus jitter) on top of its `max_latency` (`types::consequence::reaction_start`). A path none of these is `reaction-unreachable`.",
    ),
    live(
        "within",
        Context::OnViolation,
        Kind::Requirement,
        "This hop's share of the fault reaction time.",
    ),
    removed(
        "mechanism",
        Context::OnViolation,
        "Refused since v0.3.36 (deprecated in v0.3.34, play_launch phase 107 C): where the runtime observer reads the violation (qos | diagnostics | application) is a realizer's mechanism, the platform file's `realization: { nodes: { <node>: { fault_reaction: { <subscriber>: { mechanism } } } } }`. `play_launch migrate` prints the platform-file entry to write.",
    ),
    // ── ingress ──
    removed(
        "rate_hz",
        Context::ArrivalCurve,
        "Renamed `rate:` in v0.3.21 and refused since v0.3.27 (phase 104 S3): a rate is a value with its unit (`rate: 100Hz`). `play_launch migrate <contract> --write` rewrites it.",
    ),
    live(
        "rate",
        Context::ArrivalCurve,
        Kind::Requirement,
        "Sustained messages per second the subscriber absorbs. Finite and > 0, and not below the endpoint's own `min_rate`. A frequency with its unit (`100Hz`, `1.5kHz`, `$(param rate) Hz`); a bare number is refused, so a rate cannot be read as a period. `rate_hz` (a number of Hz) before v0.3.21.",
    ),
    live(
        "burst",
        Context::ArrivalCurve,
        Kind::Requirement,
        "Messages that may arrive back to back before pacing applies. An integer >= 1.",
    ),
    live(
        "min_interarrival",
        Context::ArrivalCurve,
        Kind::Requirement,
        "The least time between two arrivals, a positive duration (the sporadic task model's minimum interarrival time T_min; on the endpoint itself before v0.3.32). The callback is then a sporadic task. An event input with no rate bound, no `min_interarrival` and no budget is unanalysable: a consumer that supervises a deadline refuses it. Not above `1 / min_rate`.",
    ),
    // ── safe_state ──
    live(
        "emits",
        Context::SafeState,
        Kind::Fact,
        "The endpoint this reaction commands the safe state on.",
    ),
    live(
        "settle",
        Context::SafeState,
        Kind::Fact,
        "How long the plant takes to reach the safe state once commanded. `settle: <d>` is shorthand for `settle: { duration: <d> }`; the map is `{ duration ; response ; source }` plus the keys of a used extension that derives `settle.duration` (v0.2.0: the braking profile `decel`, `jerk` with the hazard's `entry_speed` is the bundled `vehicle.braking`'s; `settle-derived` prints its trace). `response` is added to either (omitted: 0). Both a duration and a derivation: the derivation is charged and the two compared (`settle-conflict`).",
    ),
    // -- capabilities.<name> (map form) --
    live(
        "all_of",
        Context::Function,
        Kind::Meta,
        "Members of a redundant group, lost only when every member is. At least two.",
    ),
    live(
        "of",
        Context::Function,
        Kind::Meta,
        "The topics a value capability reads. Requires `when:`; without one, write the bare list.",
    ),
    live(
        "when",
        Context::Function,
        Kind::Fact,
        "The predicate that LOSES the capability by value. A value capability is lost by the value or by silence.",
    ),
    live(
        "m",
        Context::Function,
        Kind::Fact,
        "A redundant group's count, IEC 61508's MooN: held while at least `m` of the `all_of` members hold. Only beside `all_of`; an integer from 1 to the member count. Omitted: 1 (held while any member holds). A hazard that loses k members removes the group only when fewer than `m` remain (`n - k < m`), which is what `enters-not-removed` counts.",
    ),
    // -- when --
    live(
        "field",
        Context::Predicate,
        Kind::Fact,
        "One scalar field of the message, a dotted path from its root. Checked against the `.msg` when the ament index resolves it (`when-field-unknown`).",
    ),
    live(
        "equals",
        Context::Predicate,
        Kind::Fact,
        "The field equals the constant: a bool, a number, a message constant name (upper snake case) or a string. Since v0.3.18 a number may be read: `$(let <name>)`, `$(param ...)` or `$(var ...)`, or an expression of them (see Values read from the launch tree), the same for every operator. It is evaluated per launch to a number in SI units (a `$(let)` of `60 km/h` is 16.67); a `$(param)` or `$(var)` may be written without a unit, as a plain number in the field's own unit. Unknown without a launch tree, and then not judged.",
    ),
    live(
        "not_equals",
        Context::Predicate,
        Kind::Fact,
        "The field differs from the constant.",
    ),
    live(
        "lt",
        Context::Predicate,
        Kind::Fact,
        "The field is below the constant, a number.",
    ),
    live(
        "le",
        Context::Predicate,
        Kind::Fact,
        "The field is at most the constant, a number.",
    ),
    live(
        "gt",
        Context::Predicate,
        Kind::Fact,
        "The field is above the constant, a number.",
    ),
    live(
        "ge",
        Context::Predicate,
        Kind::Fact,
        "The field is at least the constant, a number.",
    ),
    // -- modes.<name>.dwell --
    live(
        "min",
        Context::Dwell,
        Kind::Design,
        "The least time the level lasts while available, positive, with a unit or read from the launch tree (`$(param ...) s`): the promise to whoever it waits for. The level below starts no sooner, unless a transition's guard holds. Required.",
    ),
    live(
        "max",
        Context::Dwell,
        Kind::Design,
        "The longest the level lasts while available, at least `min`: the level below starts no later than this plus its own route, and every level below is charged it. Absent: `min`.",
    ),
    live(
        "param",
        Context::Dwell,
        Kind::Design,
        "`<node>.<parameter>`, the parameter that enforces the dwell; its value, in seconds, must lie between `min` and `max` (`dwell-param`). Absent: unbound (`dwell-unbound`).",
    ),
    live(
        "source",
        Context::Dwell,
        Kind::Meta,
        "Where the dwell's numbers come from, as a bound's `source:`. Not beside a value read from the launch tree.",
    ),
    // -- modes.<name>.transitions[] --
    live(
        "to",
        Context::Transition,
        Kind::Meta,
        "The mode the transition takes: this level's next level in the fallback sequence (leaving the dwell early), a mode outside every `fallback:` list, or a level above this one in a sequence that lists both (`transition-target`). Required.",
    ),
    live(
        "guard",
        Context::Transition,
        Kind::Design,
        "When the transition is taken: `{ holds: <capability> }`. Required.",
    ),
    // -- modes.<name>.transitions[].guard --
    live(
        "holds",
        Context::Guard,
        Kind::Design,
        "The capability whose holding takes the transition. Some node implementing the level must take its topic on a path trigger (`transition-unwired`).",
    ),
    // -- modes.<name>.requires[], map item --
    live(
        "lost",
        Context::RequiresItem,
        Kind::Fact,
        "A capability (or bare topic) of which at least one must be LOST for this level to be available.",
    ),
    // -- modes.<name>.exit --
    removed(
        "holds",
        Context::Exit,
        "Unreachable since v0.3.36, when its parent key was refused (register K24): `modes.<m>.exit` is a `transitions:` entry, `{ to, guard: { holds } }`. `play_launch migrate <contract> --write` rewrites it.",
    ),
    removed(
        "on",
        Context::Exit,
        "Removed in v0.3.15 (renamed `holds:` in v0.1.59, phase 90 G4), so that `on` names fault classes only. Write `holds: <capability>`; `play_launch migrate <contract> --write` rewrites it.",
    ),
    removed(
        "to",
        Context::Exit,
        "Unreachable since v0.3.36, when its parent key was refused (register K24): `modes.<m>.exit` is a `transitions:` entry, `{ to, guard: { holds } }`. `play_launch migrate <contract> --write` rewrites it.",
    ),
    // -- modes.<name>.advance --
    removed(
        "holds",
        Context::Advance,
        "Unreachable since v0.3.36, when its parent key was refused (register K24): `modes.<m>.advance` is a `transitions:` entry to the next level. `play_launch migrate <contract> --write` rewrites it.",
    ),
    // -- modes.<name>.min_dwell.duration, range form --
    removed(
        "min",
        Context::DwellRange,
        "Unreachable since v0.3.36, when its parent key was refused (register K24): `modes.<m>.min_dwell` is `dwell: { min, max }`. `play_launch migrate <contract> --write` rewrites it.",
    ),
    removed(
        "max",
        Context::DwellRange,
        "Unreachable since v0.3.36, when its parent key was refused (register K24): `modes.<m>.min_dwell` is `dwell: { min, max }`. `play_launch migrate <contract> --write` rewrites it.",
    ),
    // -- safe_state.settle (map form) --
    live(
        "duration",
        Context::Settle,
        Kind::Fact,
        "The written settle (a measured duration): `settle: { duration: 2s }` is `settle: 2s`. Beside an extension's keys, the fallback when a hazard does not write a key the derivation needs (`settle-entry-missing`), and compared against the derivation (`settle-conflict`). Required when no extension derives the settle. Since v0.3.46 it may be read from the launch tree (`duration: $(let odd_speed) / $(let decel)`, a Velocity over an Acceleration), as the bare `settle:` may: unknown until the consumer evaluates it, then charged as a written one.",
    ),
    live(
        "response",
        Context::Settle,
        Kind::Fact,
        "The actuation delay: from the safe state's command to the plant's first response, the final element's part of the safety function response time (IEC 62061, ISO 13849); for a vehicle, from the braking command to the deceleration it then holds (a duration). Added to the settle, a written duration or a derived one alike (an extension that reads `settle.response`, as `vehicle.braking` does, adds it in its own formula; `settle-derived` and `--explain` print both parts). Omitted: 0, so a written duration that already includes the response omits it. The map form `{ duration, source }` applies.",
    ),
    live(
        "source",
        Context::Settle,
        Kind::Meta,
        "Where the written `duration` comes from, as a bound's `source:` (phase 10). Requires `duration`: a profile's settle is derived from its parameters.",
    ),
    live(
        "supervise",
        Context::Settle,
        Kind::Requirement,
        "The runtime supervision of the WHOLE settle (since v0.1.62): from the safe state's command to standstill, the written `duration` or the derived profile plus the `response`. `{ reaction: <path> | enters: <mode>, mechanism: executor | timer, observes: <node>/<subscriber> }`: the platform arms due = command + settle + how late it sees standstill (`observes`: that input's period + its `max_transport`), and a vehicle not at standstill by then starts the reaction. The consumer's overrun case charges the level up to the settle's end, that observation, the detection and the reaction's route and settle. v0.1.61 took it on a written `duration` only.",
    ),
    // -- the map form of a bound (phase 10) --
    live(
        "duration",
        Context::Budget,
        Kind::Requirement,
        "The bound itself, with a unit. Required. `max_latency: { duration: 149ms, source: ... }` states the same bound as `max_latency: 149ms`, plus where it comes from. Accepted by `max_latency`, `max_jitter`, `max_transport`, `max_outage`, `max_response`, `within` (a subscriber's reaction, and a mode's own deadline since v0.3.18), `ftti`, a timer's `jitter`, a settle's `response`. A mode's dwell is `dwell: { min, max, param, source }`, a map of its own (v0.3.33). See Bounds below.",
    ),
    live(
        "param",
        Context::Budget,
        Kind::Fact,
        "The parameter whose resolved launch value, in seconds, must equal `duration`. On `max_outage`: a parameter of this subscriber's node (`max-outage-param`). On a mode's `dwell`: `<node>.<parameter>` (`dwell-param`), whose value must lie in the range when the dwell is one. No other bound takes one.",
    ),
    live(
        "source",
        Context::Budget,
        Kind::Meta,
        "Where the bound comes from: `requirement` (chosen: a hazard analysis, a decision, a configured value), `measured` (an observed maximum plus a margin: NOT a bound), `derived` (computed from other numbers of the contract or the image's parameters) or `analysed` (an upper bound from an analysis). `{ measured: { max, n, margin } }` states the observations, and the consumer checks that `max x (1 + margin)`, rounded up to the next ms, reproduces `duration` (`budget-rule`). `allocated` (since v0.1.61): chosen inside a range the consumer derives.",
    ),
    safety(live(
        "supervise",
        Context::Budget,
        Kind::Requirement,
        "The runtime checks the bound while the system runs and a miss starts a fallback: `{ reaction: <path> | enters: <mode>, mechanism: executor | timer }`. The consumer derives the detection delay and checks that the overrun case (the bound + the detection + the fallback's route and settle) fits the hazard's FTTI. A bound's level is derived from this and `source`: analysed -> bound; supervised; measured alone -> unsupervised. Not on a `min_dwell` (a least time).",
    )),
    // -- source: { measured: ... } --
    deprecated(
        "max",
        Context::Measured,
        "the target's platform file, under `measured:`",
        "Single-term form: the largest value observed (a duration). For a timer tick with `period`, the largest lateness beyond the period. Deprecated in a contract since v0.3.37 (registers K12, K25): an observation holds for the target it was taken on, and a contract is read for every target.",
    ),
    deprecated(
        "n",
        Context::Measured,
        "the target's platform file, under `measured:`",
        "Single-term form: how many samples the maximum is over. Deprecated in a contract since v0.3.37 (registers K12, K25): an observation holds for the target it was taken on, and a contract is read for every target.",
    ),
    deprecated(
        "period",
        Context::Measured,
        "the target's platform file, under `measured:`",
        "Single-term form: a timer tick's period, charged without margin: the term is `period + max x (1 + margin)`. Deprecated in a contract since v0.3.37 (registers K12, K25): an observation holds for the target it was taken on, and a contract is read for every target.",
    ),
    deprecated(
        "margin",
        Context::Measured,
        "the target's platform file, under `measured:`",
        "The margin over the observed maximum, a fraction (`0.2` = 20 %). Required with `max` or `terms`. Deprecated in a contract since v0.3.37 (registers K12, K25): an observation holds for the target it was taken on, and a contract is read for every target.",
    ),
    deprecated(
        "run",
        Context::Measured,
        "the target's platform file, under `measured:`",
        "Where the observations were made (since v0.3.4): a run directory, a date, a method, free text. `play_launch measure` writes the run it read. Deprecated in a contract since v0.3.37 (registers K12, K25): an observation holds for the target it was taken on, and a contract is read for every target.",
    ),
    deprecated(
        "terms",
        Context::Measured,
        "the target's platform file, under `measured:`",
        "Several terms summed, a map of name -> `{ max, n, period }`: each is rounded up to the next ms on its own, then they are added (`tick: { period: 100ms, max: 14.84ms }`, `work: { max: 25.04ms }` -> 118 + 31 = 149 ms). Refused beside `max`. Deprecated in a contract since v0.3.37 (registers K12, K25): an observation holds for the target it was taken on, and a contract is read for every target.",
    ),
    live(
        "by",
        Context::Derived,
        Kind::Fact,
        "The extension that derived the value, a dotted name (`vehicle.braking`). Required.",
    ),
    live(
        "version",
        Context::Derived,
        Kind::Fact,
        "The extension's version, `MAJOR.MINOR.PATCH`. Required.",
    ),
    live(
        "sha256",
        Context::Derived,
        Kind::Fact,
        "The sha256 of the extension's canonical ASCII form, 64 lowercase hex digits.",
    ),
    live(
        "inputs",
        Context::Derived,
        Kind::Fact,
        "The inputs the derivation read, a map of name -> value as written (`entry_speed: 8.33 m/s`).",
    ),
    live(
        "trace",
        Context::Derived,
        Kind::Fact,
        "The derivation's steps, a list of lines, printed by `--explain`.",
    ),
    deprecated(
        "max",
        Context::MeasuredTerm,
        "the target's platform file, under `measured:`",
        "The largest value observed for this term (a duration). Required. Deprecated in a contract since v0.3.37 (registers K12, K25): an observation holds for the target it was taken on, and a contract is read for every target.",
    ),
    deprecated(
        "n",
        Context::MeasuredTerm,
        "the target's platform file, under `measured:`",
        "How many samples the maximum is over. Deprecated in a contract since v0.3.37 (registers K12, K25): an observation holds for the target it was taken on, and a contract is read for every target.",
    ),
    deprecated(
        "period",
        Context::MeasuredTerm,
        "the target's platform file, under `measured:`",
        "A timer tick's period, charged without margin. Deprecated in a contract since v0.3.37 (registers K12, K25): an observation holds for the target it was taken on, and a contract is read for every target.",
    ),
    // -- <bound>.supervise (phase 93) --
    live(
        "reaction",
        Context::Supervise,
        Kind::Fact,
        "The path a miss starts: a path of the bound's own node (as `fault_reaction.reaction`), else an event chain of the manifest. Exactly one of `reaction` and `enters`.",
    ),
    live(
        "enters",
        Context::Supervise,
        Kind::Fact,
        "The mode a miss enters; its `reaction:` event chain is what runs. Exactly one of `reaction` and `enters`.",
    ),
    removed(
        "mechanism",
        Context::Supervise,
        "Refused since v0.3.36 (deprecated in v0.3.34, play_launch phase 107 C): what checks the bound (executor | timer) is a realizer's mechanism, the platform file's `realization: { nodes: { <node>: { supervise: { <bound path below the node>: { mechanism } } } } }` (an event chain's under `realization.event_chains.<chain>.supervise`). `play_launch migrate` prints the platform-file entry to write.",
    ),
    live(
        "observes",
        Context::Supervise,
        Kind::Fact,
        "A settle's supervision only: what the platform watches to see the safe state reached, `{ input, reached }`. `input` is the subscriber it is seen on; `reached` is the predicate on that input's message that holds once the safe state is reached (`{ field: twist.twist.linear.x, le: 0.01 }`), and names the field an `early` check measures. The consumer derives how late the safe state is seen: the input's period (the slowest of the topic's `rate` and the subscriber's `min_rate`) + the subscriber's transport, and adds it to the supervised deadline. A run time needs `reached` to judge the settle without knowing the domain. Since v0.3.25 the bare string form (`observes: <node>/<subscriber>`) is deprecated: it reads for one release as `{ input }`, and `migrate` writes the map. Refused on any other budget.",
    ),
    removed(
        "early",
        Context::Supervise,
        "Refused since v0.3.36 (deprecated in v0.3.34, play_launch phase 107 C): the response check `{ within, decrease }` tunes the run-time monitor, so the platform file states it beside the supervision's `mechanism`. `play_launch migrate` prints the platform-file entry to write.",
    ),
    removed(
        "resume",
        Context::Supervise,
        "Refused since v0.3.36 (deprecated in v0.3.34, play_launch phase 107 C): `{ after }` tunes the run-time monitor, so the platform file states it beside the supervision's `mechanism`. `play_launch migrate` prints the platform-file entry to write.",
    ),
    // -- links.<name> (phase 97) --
    live(
        "loss",
        Context::Link,
        Kind::Fact,
        "A FACT (since v0.3.48): `{ max, in }`, at most `max` messages lost in any `in` consecutive across the link. What a `lossless` topic is checked against (`lossless-unbounded-link`): a lossless topic's subscriber must name a link that states one.",
    ),
    live(
        "max_transport",
        Context::Link,
        Kind::Requirement,
        "The bound on one message's transport across the link, from the publish to the subscriber's take. Required. Written (`5ms`, `{ duration, source }`) or, since v0.3.53, read from the launch tree like any other duration (`$(var hop_same_host) ms`, `$(param …)`, `$(let …)`), when the link's bound is the deployment's: its provenance is recorded automatically, so it takes no `source:`, and until a consumer evaluates it the link has no number (unknown, never zero). It is the designed bound, the same on every target. A best-effort link (serial, TCP, DDS between processes or hosts) has no derivable worst case, so each target's platform file states what was measured there, under `measured.links.<n>` (`link-unsourced` otherwise, and `link-measured-exceeds` where the measurement breaks the design; registers K11, K25). `play_launch check --against <run>` holds it: a message in a run over the bound is `transport-exceeded`.",
    ),
    deprecated(
        "clock",
        Context::Link,
        "the target's `measured.<target>.clock_offset.<link>` (a bound, not a flag)",
        "`synced` or `unsynced` (the default): whether the two ends' clocks are comparable. Deprecated in v0.3.42 (register K19): whether two ends share a clock is the target's. Since v0.3.66 (rlm #108) the target states how far they can differ, `measured.<target>.clock_offset.<link>: { max, source, ... }`; `migrate` cannot invent that bound, so it reports `clock: synced` and asks for it.",
    ),
    removed(
        "monitor",
        Context::Link,
        "Removed in v0.3.15: it was parsed and read by nothing (play_launch phase 97 P5, a runtime link monitor, was not adopted). A link's bound is measured and sourced, and `check --against` holds it against runs; a fault on the link is detected by the receiver's own silence detector.",
    ),
    // -- <bound>.supervise.resume (v0.3.2) --
    live(
        "after",
        Context::SuperviseResume,
        Kind::Fact,
        "How long the handed-back output may stay silent before the reaction resumes it: `<n> periods` of the path that publishes the reaction's output in the normal case (the consumer reads its timer's period), or a duration. Positive. Required.",
    ),
    // -- safe_state.settle.supervise.early (v0.3.1) --
    live(
        "within",
        Context::SuperviseEarly,
        Kind::Requirement,
        "When the check runs, from the safe state's command (a duration, positive). Past the settle's `response` and before the settle's end; the observation is added, as on the settle's own due. Required.",
    ),
    live(
        "decrease",
        Context::SuperviseEarly,
        Kind::Requirement,
        "The least the observed field must have decreased by `within`, against the value the platform saw when it armed: a quantity with its unit, in the field's dimension (`0.25 m/s` for a speed), positive. The consumer refuses a `decrease` above what the nominal profile changes the field by `within` (an extension's `derive settle.speed_lost`, as `vehicle.braking` 1.1 states, for a speed), which would call a nominal stop a fault. Required.",
    ),
    removed(
        "drop",
        Context::SuperviseEarly,
        "Renamed `decrease:` in v0.3.25 and refused since v0.3.27 (phase 104 S3): the response check measures the observed field, which need not be a speed (`decrease: 0.15 m/s`). `play_launch migrate <contract> --write` rewrites it.",
    ),
    // -- safe_state.settle.supervise.observes (v0.3.25) --
    live(
        "input",
        Context::SuperviseObserves,
        Kind::Fact,
        "The subscriber the safe state is seen on, `<node>/<subscriber>` of this manifest. Required.",
    ),
    live(
        "reached",
        Context::SuperviseObserves,
        Kind::Fact,
        "The predicate on the input's message that holds once the safe state is reached, in the grammar of `when:` (`{ field, <op>: <constant> }`). Its `field` is also the field an `early` check measures. Optional for the static checks; a run time judges the settle by it.",
    ),
    // -- acknowledged (play_launch phase 85 D8) --
    live(
        "rule",
        Context::Acknowledged,
        Kind::Meta,
        "The rule id of the finding, as the diagnostic prints it (`reaction-unguarded`). Required, non-empty.",
    ),
    live(
        "at",
        Context::Acknowledged,
        Kind::Meta,
        "The dotted path the diagnostic reports (`hazards.<h>.reaction`; `check --format json` prints it as `path`). Required, non-empty. Two entries naming the same rule and path are refused.",
    ),
    live(
        "reason",
        Context::Acknowledged,
        Kind::Meta,
        "Why the finding is kept, printed beside it. Required, non-empty.",
    ),
    // -- cli.<endpoint>.on_timeout (v0.2.5) --
    live(
        "enters",
        Context::OnTimeout,
        Kind::Meta,
        "The mode the call falls to when the wait passes. Without `retry:`. Exactly one of `enters` and `reaction`.",
    ),
    live(
        "reaction",
        Context::OnTimeout,
        Kind::Meta,
        "The event chain that runs when the wait passes. Without `retry:`. A mode named here is the pre-v0.3.19 spelling of `enters:` (`deprecated-spelling`; `play_launch migrate` rewrites it).",
    ),
    live(
        "retry",
        Context::OnTimeout,
        Kind::Fact,
        "The code asks again: `{ attempts, backoff }`. Sound only when every server declares `idempotent: true` (`call-retry-not-idempotent`), and bounded only with `attempts` and `then:` (`call-retry-unbounded`).",
    ),
    live(
        "then",
        Context::OnTimeout,
        Kind::Meta,
        "What the code does after the last attempt, `{ enters: <mode> }` or `{ reaction: <event chain> }`. Only beside `retry:`.",
    ),
    live(
        "attempts",
        Context::Retry,
        Kind::Fact,
        "The tries in all, the first included (>= 1). Absent: the code retries without a bound.",
    ),
    live(
        "backoff",
        Context::Retry,
        Kind::Fact,
        "The wait between two tries (a duration, `$(param …)`-capable).",
    ),
    live(
        "enters",
        Context::CallReaction,
        Kind::Meta,
        "The mode the call falls to. Exactly one of `enters` and `reaction` is required.",
    ),
    live(
        "reaction",
        Context::CallReaction,
        Kind::Meta,
        "The event chain that runs. A mode named here is the pre-v0.3.19 spelling of `enters:` (`deprecated-spelling`; `play_launch migrate` rewrites it).",
    ),
    // -- topics.<name>.external, map form (v0.3.13) --
    live(
        "side",
        Context::External,
        Kind::Meta,
        "Which side is external: pub | sub | both. Required.",
    ),
    live(
        "on_silence",
        Context::External,
        Kind::Fact,
        "What the external consumer does when the topic goes quiet: `{ after: <d> }`, it reaches its safe state by itself after `after` of silence. Only with an external `sub` side. Without it, silence on a commanded topic is `final-element-silent`.",
    ),
    live(
        "source_latency",
        Context::External,
        Kind::Fact,
        "The external producer's source latency (since v0.3.55): the most time from the instant a sample describes to its publication, inside a driver the launch tree does not contain. Where the age of this topic's samples starts. Only with an external `pub` side. Without it, a subscriber's `max_publish_age` on this topic is unbounded (`publish-age-unbounded`). Since v0.3.56 the same bound as a publisher's `source_latency`: a literal, the map `{ duration, source }`, or a value read from the launch tree (`$(var|param|let)` and expressions over them, provenance recorded); a reference with no value in a scope is unknown there, never 0. Since v0.3.57 a launch configuration no launch file sets makes it unknown too, not `var-unset`: a deployment without that producer (no camera driver) has no number to give, so a subscriber's `max_publish_age` on the topic is `publish-age-unbounded`, naming the configuration, until the deployment sets it.",
    ),
    live(
        "after",
        Context::OnSilence,
        Kind::Fact,
        "Silence after which the external consumer is in its safe state. A positive duration. Required.",
    ),
    // -- hazards.<name>.requirement (v0.3.13) --
    live(
        "id",
        Context::Requirement,
        Kind::Meta,
        "The requirement's id in the hazard analysis (`R1`, `SG-04`). Required, non-empty.",
    ),
    live(
        "source",
        Context::Requirement,
        Kind::Meta,
        "Where the requirement is written (`HARA rev 3, section 4.2`), or the evidence for it.",
    ),
    // -- independence[] (v0.3.13) --
    live(
        "of",
        Context::Independence,
        Kind::Meta,
        "The nodes or capabilities that must be independent, pairwise. At least two.",
    ),
    removed(
        "not_sharing",
        Context::Independence,
        "Refused since v0.3.36 (renamed in v0.3.32, play_launch phase 107 N4): write `coupling_factors:`, ISO 26262-9's term for what dependent failure analysis checks. `play_launch migrate <contract> --write` rewrites it.",
    ),
    live(
        "coupling_factors",
        Context::Independence,
        Kind::Requirement,
        "The coupling factors no two of them may share (ISO 26262-9, dependent failure analysis: a shared resource through which one failure reaches both; renamed in v0.3.32): process | container | cpus. At least one. A host is not one: one resolved model runs on one host.",
    ),
    // -- trigger.timer.rate_hz, map form (phase 93) --
    live(
        "value",
        Context::TimerRate,
        Kind::Fact,
        "The rate, Hz. Required; greater than zero.",
    ),
    live(
        "source",
        Context::TimerRate,
        Kind::Meta,
        "Where the rate comes from, as a bound's `source:`. `allocated`: chosen inside the range the consumer derives, which refuses a period outside it.",
    ),
    // ── platform file: requires.<target> (host-facts.md section 2) ──
    live(
        "cores",
        Context::HostRequires,
        Kind::Requirement,
        "R.cores: the cores the image may use, a count of at least 1, or `host` (all the probe finds).",
    ),
    live(
        "rt_cores",
        Context::HostRequires,
        Kind::Requirement,
        "R.rt_cores: the cores the real-time work runs on, kept for it (Linux: isolated, or a cpuset partition). A list of core ids, so the probe checks the exact cores; `cores` is the count.",
    ),
    live(
        "priority_levels",
        Context::HostRequires,
        Kind::Requirement,
        "R.priority_levels: distinct priorities the scheduler offers the plan, at least 1.",
    ),
    live(
        "tick_us",
        Context::HostRequires,
        Kind::Requirement,
        "R.tick_us: the scheduler tick, which widens every timer's release jitter. A duration (`1ms`), or a bare integer read in microseconds, the unit the key names; `none` states a tickless target. Absent: unstated.",
    ),
    live(
        "preemptive",
        Context::HostRequires,
        Kind::Requirement,
        "R.preemptive: a more urgent task preempts at once, up to the blocking terms of `measured.<target>`.",
    ),
    live(
        "capabilities",
        Context::HostRequires,
        Kind::Meta,
        "What the platform does, which decides the analysis that applies: `{ budgets, sporadic_server, arrival_waits_pass }`.",
    ),
    live(
        "linux",
        Context::HostRequires,
        Kind::Meta,
        "Premises only a Linux target has (`requires.host.linux`).",
    ),
    live(
        "budgets",
        Context::HostCapabilities,
        Kind::Requirement,
        "R.cap.budgets: a task's CPU time can be capped (Linux: `SCHED_DEADLINE`; nano-ros: executor budgets).",
    ),
    live(
        "sporadic_server",
        Context::HostCapabilities,
        Kind::Requirement,
        "R.cap.sporadic_server: budgets replenish as a sporadic server.",
    ),
    live(
        "arrival_waits_pass",
        Context::HostCapabilities,
        Kind::Requirement,
        "R.cap.arrival_waits_pass: an arrival waits for the executor's next pass, rather than being taken at once.",
    ),
    live(
        "kernel",
        Context::HostLinux,
        Kind::Requirement,
        "R.linux.kernel: one comparison and a version of up to three numbers, quoted: `\">= 6.12\"`, `\"5.15.148\"` (equal).",
    ),
    live(
        "preempt_rt",
        Context::HostLinux,
        Kind::Requirement,
        "R.linux.preempt_rt: `/sys/kernel/realtime` reads 1.",
    ),
    live(
        "governor",
        Context::HostLinux,
        Kind::Requirement,
        "R.linux.governor: the cpufreq governor on `rt_cores`: `performance`, `powersave`, `schedutil`, `ondemand`, `conservative` or `userspace`.",
    ),
    live(
        "memlock",
        Context::HostLinux,
        Kind::Requirement,
        "R.linux.memlock: the hard RLIMIT_MEMLOCK real-time nodes start under, `unlimited` or a number of bytes.",
    ),
    live(
        "swap",
        Context::HostLinux,
        Kind::Requirement,
        "R.linux.swap: `off` or `on`.",
    ),
    live(
        "interrupts_off_rt_cores",
        Context::HostLinux,
        Kind::Requirement,
        "R.linux.interrupts_off_rt_cores: no device interrupt may run on `rt_cores`.",
    ),
    live(
        "rt_throttle",
        Context::HostLinux,
        Kind::Requirement,
        "R.linux.rt_throttle: `off`, or `{ runtime, period }`: `sched_rt_runtime_us` / `sched_rt_period_us` before 6.12, the fair server's settings after.",
    ),
    live(
        "runtime",
        Context::RtThrottle,
        Kind::Requirement,
        "A duration, at most `period`.",
    ),
    live(
        "period",
        Context::RtThrottle,
        Kind::Requirement,
        "A positive duration.",
    ),
    // ── platform file: measured.<target> (host-facts.md section 3) ──
    live(
        "kernel_release_latency",
        Context::HostMeasured,
        Kind::Fact,
        "M.kernel_release_latency, a cost: charged as release jitter, delaying the job and widening the interference window of every task above it. `rtla timerlat` measures it.",
    ),
    live(
        "kernel_blocking",
        Context::HostMeasured,
        Kind::Fact,
        "M.kernel_blocking, a cost: blocking once per job, the longest non-preemptible section that keeps a released job from running. Not what timerlat measures.",
    ),
    live(
        "interrupts_off_max",
        Context::HostMeasured,
        Kind::Fact,
        "M.interrupts_off_max, a cost: blocking once per job, the longest time interrupts are masked.",
    ),
    live(
        "middleware_locks",
        Context::HostMeasured,
        Kind::Fact,
        "M.middleware_locks, a cost: blocking once per job only under a protocol that bounds it (a backend fact); without one the term is unverified.",
    ),
    live(
        "interrupts",
        Context::HostMeasured,
        Kind::Fact,
        "M.interrupts: rows `{ name, handler, min_interarrival }`, each a sporadic task above every level, cited by its `name` (unique within the target).",
    ),
    live(
        "middleware_threads",
        Context::HostMeasured,
        Kind::Fact,
        "M.middleware_threads: interfering work, sporadic `{ cost, min_interarrival, jitter, above }` or rate-limited `{ cost, window, above }`.",
    ),
    live(
        "parameter_services",
        Context::HostMeasured,
        Kind::Fact,
        "M.parameter_services: interfering work, as `middleware_threads`.",
    ),
    live(
        "overheads",
        Context::HostMeasured,
        Kind::Fact,
        "Overheads charged per mechanism (`M.ovh.*`), each a cost or `{ included_in, run }`.",
    ),
    live(
        "reservation_partition",
        Context::HostMeasured,
        Kind::Fact,
        "M.reservation_partition: `{ cores }`, the cores of the root domain `SCHED_DEADLINE` threads share (Linux).",
    ),
    live(
        "clock_offset",
        Context::HostMeasured,
        Kind::Fact,
        "M.clock_offset (since v0.3.66, rlm #108): `<link>` -> a cost, the most this target's clock and the clock at the far end of the link can differ (ε), measured (`chronyc tracking`, `ptp4l`) or stated. With it, a take across the link is timed against its publish in three bands: surely on time (`take - publish <= max_latency - ε`), surely late (`> max_latency + ε`), undecided between them, which leaves a verdict that depends on it unverified; and an external producer's `source_latency` is judged at the take (`source-latency-external`). Unstated: the clocks are not known to agree, only arrivals are timed. It replaces the contract's deprecated `links.<l>.clock`.",
    ),
    live(
        "supply",
        Context::HostMeasured,
        Kind::Fact,
        "M.supply: `<level>` -> `{ budget, period }`, a server the level runs under. Recorded; a level with one gets no answer until the analysis has general supply.",
    ),
    live(
        "max",
        Context::HostTerm,
        Kind::Fact,
        "The largest value. Required on a cost (the safe bound); informational on a spacing. A cost with only `min` is refused.",
    ),
    live(
        "min",
        Context::HostTerm,
        Kind::Fact,
        "The smallest value. Required on a spacing (`min_interarrival`, `window`, `period`: the safe bound is the smallest gap); optional on a cost, for a rule that reads a floor. A spacing with only `max` is refused.",
    ),
    live(
        "source",
        Context::HostTerm,
        Kind::Meta,
        "Required: `measured` (observed; states `n` and `run`) or `stated` (a datasheet, a vendor, an analysed bound; its reference in `run`).",
    ),
    live(
        "n",
        Context::HostTerm,
        Kind::Meta,
        "Samples behind a measured term. Required with `source: measured`, absent with `configured`.",
    ),
    live(
        "run",
        Context::HostTerm,
        Kind::Meta,
        "The run a measured term came from, or a stated term's reference. Required unless `configured`.",
    ),
    live(
        "conditions",
        Context::HostTerm,
        Kind::Meta,
        "Where it was measured: `{ runner, commit, build, load, kernel, cpu, clock_hz }`. Premises: a probe that contradicts one leaves the term unverified for that run.",
    ),
    live(
        "configured",
        Context::HostTerm,
        Kind::Meta,
        "What guarantees the bound when it is configured rather than observed (rlm K32); such a term has no `n`.",
    ),
    live(
        "included_in",
        Context::HostTerm,
        Kind::Meta,
        "Overheads only: `{ included_in: <term>, run }`, the term (`kernel_release_latency`, an overhead, or its id) whose measuring method provably includes this one, with `run` saying why. It must name a stated term of the same target, with no cycle; inclusion is never assumed.",
    ),
    live(
        "runner",
        Context::HostConditions,
        Kind::Meta,
        "The machine or CI runner.",
    ),
    live(
        "commit",
        Context::HostConditions,
        Kind::Meta,
        "The commit measured.",
    ),
    live(
        "build",
        Context::HostConditions,
        Kind::Meta,
        "The build profile.",
    ),
    live(
        "load",
        Context::HostConditions,
        Kind::Meta,
        "The load it ran under (`stress-ng --cpu 8`).",
    ),
    live(
        "kernel",
        Context::HostConditions,
        Kind::Meta,
        "The kernel release (`6.12.8-rt`).",
    ),
    live("cpu", Context::HostConditions, Kind::Meta, "The CPU model."),
    live(
        "clock_hz",
        Context::HostConditions,
        Kind::Meta,
        "The CPU clock, an integer in Hz.",
    ),
    live(
        "name",
        Context::HostInterrupt,
        Kind::Meta,
        "Opaque per target (an IRQ name on Linux, a vector or a free name on a board), unique within the target and stable: a certificate cites the row by it.",
    ),
    live(
        "handler",
        Context::HostInterrupt,
        Kind::Fact,
        "M.interrupts.handler, a cost: the handler's execution time.",
    ),
    live(
        "min_interarrival",
        Context::HostInterrupt,
        Kind::Fact,
        "M.interrupts.min_interarrival, a spacing.",
    ),
    live(
        "ceiling",
        Context::HostInterrupt,
        Kind::Fact,
        "How the image holds this interrupt source to its stated rate (since v0.3.72), the same three forms as a node's `realization.nodes.<node>.arrival_ceiling`. `monitor`: the image counts the interrupt's arrivals at run time against the row's stated rate. `{ enforce: defer }`: throttling; the line is held until the rate allows. `{ enforce: drop }`: coalescing or dropping beyond the rate, counted. Absent: the stated rate is not checked.",
    ),
    live(
        "cost",
        Context::HostWork,
        Kind::Fact,
        "M.middleware_threads.cost / M.parameter_services.cost, a cost: CPU time per arrival, or in any window.",
    ),
    live(
        "min_interarrival",
        Context::HostWork,
        Kind::Fact,
        "M.middleware_threads.min_interarrival / M.parameter_services.min_interarrival, a spacing: the sporadic form.",
    ),
    live(
        "jitter",
        Context::HostWork,
        Kind::Fact,
        "M.middleware_threads.jitter / M.parameter_services.jitter, a cost: the sporadic form's release jitter. Absent is missing, not 0.",
    ),
    live(
        "window",
        Context::HostWork,
        Kind::Fact,
        "M.middleware_threads.window / M.parameter_services.window, a spacing: the rate-limited form, at most `cost` in any window of this length. It fits the task `(cost, window, jitter = window - cost)`, a consequence of the definition. Not with `min_interarrival` or `jitter`.",
    ),
    live(
        "above",
        Context::HostWork,
        Kind::Fact,
        "The level the work runs at: `all`, a level, or `own` (play_launch: the level of the thread it delays).",
    ),
    live(
        "release",
        Context::HostOverheads,
        Kind::Fact,
        "M.ovh.release: per release.",
    ),
    live(
        "scheduling",
        Context::HostOverheads,
        Kind::Fact,
        "M.ovh.scheduling: per scheduling decision.",
    ),
    live(
        "context_switch",
        Context::HostOverheads,
        Kind::Fact,
        "M.ovh.context_switch: per switch.",
    ),
    live(
        "tick_handler",
        Context::HostOverheads,
        Kind::Fact,
        "M.ovh.tick_handler: per tick.",
    ),
    live(
        "interrupt",
        Context::HostOverheads,
        Kind::Fact,
        "M.ovh.interrupt: per interrupt, its entry and exit.",
    ),
    live(
        "ipi",
        Context::HostOverheads,
        Kind::Fact,
        "M.ovh.ipi: per cross-core wake-up.",
    ),
    live(
        "crpd",
        Context::HostOverheads,
        Kind::Fact,
        "M.ovh.crpd: per preemption (cache-related).",
    ),
    live(
        "monitor_check",
        Context::HostOverheads,
        Kind::Fact,
        "M.ovh.monitor_check: per run-time check.",
    ),
    live(
        "pass_chores",
        Context::HostOverheads,
        Kind::Fact,
        "M.ovh.pass_chores: per executor pass. Deprecated since v0.3.70 and kept only so old platform files parse: the chores between two callbacks depend on what the executor holds, so one number per host has no correct reading. Include them in each measured callback cost (the bound then runs to the end of the chores), or state them per task as the response check's tail cost.",
    ),
    live(
        "idle_poll",
        Context::HostOverheads,
        Kind::Fact,
        "M.ovh.idle_poll: per idle poll.",
    ),
    live(
        "cores",
        Context::HostPartition,
        Kind::Fact,
        "The partition's core count, at least 1. A plain resource fact, no provenance.",
    ),
    live(
        "budget",
        Context::HostSupply,
        Kind::Fact,
        "M.supply.budget, a cost.",
    ),
    live(
        "period",
        Context::HostSupply,
        Kind::Fact,
        "M.supply.period, a spacing; at least `budget`.",
    ),
];

/// Render the whole grammar as the Format Reference.
///
/// This is the document. `docs/format-reference.md` is this string written to
/// disk, and a test fails when the two disagree — which is what makes the
/// drift measured in phase 69 (22 of 66 fields missing from the hand-written
/// reference, six of them absent from the entire document) unrepeatable.
pub fn render_markdown() -> String {
    let mut out = String::new();
    out.push_str("# Contract File — Format Reference\n\n");
    out.push_str(
        "**Generated from `types/src/field_table.rs`. Do not edit by hand** — \
         run `UPDATE_FORMAT_REFERENCE=1 cargo test -p ros-launch-manifest-types` \
         after changing the table.\n\n\
         Every key below is accepted in the context that heads its section, and \
         **a key that is not listed is a parse error**. Contexts whose keys are \
         chosen by the author — `nodes:`, `topics:`, `services:`, `actions:`, \
         `includes:`, `paths:`, `args:`, `external_topics:`, the endpoint \
         maps under `pub:`/`sub:`/`srv:`/`cli:`, and the parameter names under \
         a node's `params:` — have no section here, because \
         no allowlist applies to them.\n\n\
         This is the **core** grammar. A contract that `use:`s an extension may \
         also write the keys that extension declares, in `hazards.<name>` and \
         `safe_state.settle`: those are listed per extension in \
         [extension-reference.md](extension-reference.md) (the bundled \
         `vehicle.braking` and the reference extensions), and \
         [extension-guide.md](extension-guide.md) says how to write one.\n\n\
         The **kind** column is the rule of `contract-primitives.md` as data: a \
         *fact* is what the code does, a *requirement* is what it must achieve, \
         *meta* is structure, and a **consequence** is computable from the facts — \
         a second copy the graph already knows, kept only where the graph has no \
         answer (an external source). `scripts/derivation_census.py` counts how \
         often each consequence agrees.\n\n\
         The **layer** column (play_launch phase 107) separates the core grammar \
         every contract may use from the **safety** layer: hazards, capabilities, \
         modes, independence, a subscriber's `on_violation`, a path's \
         `safe_state` and the supervision of a bound. A contract without a hazard \
         analysis needs no safety row. The layer is not an extension: its keys \
         carry rules, and an extension may not add rules.\n\n",
    );

    let mut contexts: Vec<Context> = FIELDS
        .iter()
        .map(|f| f.context)
        .filter(|c| !c.is_platform())
        .collect();
    contexts.dedup();
    render_contexts(&mut out, &contexts);
    out.push_str(&render_bounds());
    out.push_str(&render_values());
    out.push_str(&crate::integrity::render_markdown());
    out.push_str(&render_host_facts());
    out
}

/// The platform file's host facts (host-facts.md): its own part of the
/// reference, since a contract never states them.
fn render_host_facts() -> String {
    let mut out = String::from(
        "# Platform file — host facts\n\n\
         `requires.<target>` and `measured.<target>` in a target's platform file \
         (`<stem>.system.<target>.yaml`; `docs/design/host-facts.md`). The target is \
         a key the author chooses: `host` on play_launch's Linux target, the board's \
         name on nano-ros. `links`, `timers`, `paths` and `ages` cannot name a target, \
         in either section, and rlm never adds another direct child of `measured:` \
         or `requires:`, so a board's name never collides with a future key.\n\n\
         `requires.<target>` states **premises**: checked against the realizer's probe \
         and cited, never charged; one the probe contradicts refuses. \
         `measured.<target>` states the **terms** an analysis charges. Each row's id \
         (`R.*`, `M.*`) is what a certificate cites, permanent once tagged \
         (`host_facts::HOST_FACTS`, which also gives each term its role). A key that \
         is not listed is a parse error, at every level.\n\n\
         Every term carries its provenance: `{ max, min?, source, n?, run, \
         conditions?, configured? }`. A **cost** states `max`, a **spacing** states \
         `min`; the opposite alone is refused. Unstated never means 0: a verdict that \
         needs an absent term has no bound and names its id.\n\n",
    );
    let mut contexts: Vec<Context> = FIELDS
        .iter()
        .map(|f| f.context)
        .filter(|c| c.is_platform())
        .collect();
    contexts.dedup();
    render_contexts(&mut out, &contexts);
    out
}

fn render_contexts(out: &mut String, contexts: &[Context]) {
    for &context in contexts {
        out.push_str(&format!("## `{}`\n\n", context.label()));
        out.push_str("| key | kind | layer | status | meaning |\n|---|---|---|---|---|\n");
        for f in allowed(context) {
            let status = match f.status {
                Status::Live => "".to_string(),
                Status::DeprecatedAlias | Status::Deprecated => {
                    format!("deprecated — use `{}`", f.canonical)
                }
                Status::Removed => "**removed**".to_string(),
            };
            let kind = match (f.status, f.kind) {
                (Status::Removed | Status::DeprecatedAlias | Status::Deprecated, _) => "",
                (_, Kind::Meta) => "meta",
                (_, Kind::Fact) => "fact",
                (_, Kind::Design) => "design",
                (_, Kind::Requirement) => "requirement",
                (_, Kind::ByEndpoint) => "design (pub) / requirement (sub)",
                (_, Kind::Consequence) => "**consequence**",
            };
            let status = match since(context, f.key) {
                Some(v) if status.is_empty() => format!("since v{v}"),
                _ => status,
            };
            out.push_str(&format!(
                "| `{}` | {} | {} | {} | {} |\n",
                f.key,
                kind,
                f.layer.label(),
                status,
                f.doc
            ));
        }
        out.push('\n');
    }
}

/// The "Values read from the launch tree" section (play_launch phase 94).
fn render_values() -> String {
    "## Values read from the launch tree\n\n\
     A quantity may READ a number instead of restating it: a duration, a rate, \
     a count, the `duration:` or `value:` of a braces form, a QoS duration, and \
     an extension key typed `param`. The value is an expression:\n\n\
     ```text\n\
     value  := term (('+' | '-') term)*\n\
     term   := factor (('*' | '/') factor)*\n\
     factor := number unit? | ref unit? | '$(let' name ')' | '(' value ')'\n\
     \x20         | ('max' | 'min') '(' value (',' value)+ ')'\n\
     ref    := '$(param' [node] name ')' | '$(var' name ['@' node] ')'\n\
     ```\n\n\
     | reference | reads |\n|---|---|\n\
     | `$(param [<node>] <name>)` | the node's effective parameter value; one argument: the node the key sits under; a bare node: a node key of this contract; `/<fqn>`: any node of the launch tree |\n\
     | `$(var <name> [@<node>])` | a launch configuration, at the end of the contract's launch file (or where `<node>` was declared) |\n\
     | `$(let <name>)` | an entry of the root `let:` |\n\n\
     A `$(param)` or `$(var)` takes a **unit, always** (`$(param watchdog_ms) ms`): \
     a parameter carries none, and reading it in SI would make a 100 ms lease a \
     100 s one. On a count it takes none. A reference without a unit reads a \
     dimensionless number (a count, a ratio), accepted where the rest of the \
     expression gives the value the key's dimension (`$(param steps) / \
     ($(param rate) Hz)` is a Time; since v0.3.44); a lone one at a key with a \
     dimension is refused. A `$(let)` carries its entry's unit. \
     `max(a, b, …)` and `min(a, b, …)` (since v0.3.58) take two values or \
     more of one dimension and carry it (no unit follows the call): the bound \
     of a subscriber reached by two routes is `max(<route 1>, <route 2>)`. \
     An unknown argument makes the call unknown, and an argument's error is the \
     call's. A value is an expression only when it contains `$(`, so a call \
     of literals alone belongs in `let:`; in a YAML flow mapping \
     (`{ … }`) quote a call, whose `,` would end the entry. \
     Units are rlx's ([extension-reference.md](extension-reference.md)); a \
     value of the wrong dimension for its key is `param-dimension`. \
     `source:` beside a reference is a parse error (`source-on-reference`): \
     the reference is the value's source. A value with no reference is the \
     literal it always was.\n\n\
     The consumer that holds the launch tree evaluates every reference per \
     scope instance and hands each rule a plain number; a contract read alone \
     leaves the value unknown (the key absent), never zero.\n\n\
     **A predicate's value** (since v0.3.18): the constant of `equals`, \
     `not_equals`, `lt`, `le`, `gt` or `ge`, in a `when:` (on a hazard or a \
     capability) or in a mode's `commands`, may be such a value, for example \
     `{ field: longitudinal.velocity, le: $(let v_odd) }`. The grammar does not \
     know the field's dimension, so any is accepted and the value is the number \
     in SI units: a `$(let)` of `60 km/h` compares as 16.67. There, and only \
     there, a `$(param)` or `$(var)` may be written without a unit: it is then a \
     plain number in the field's own unit. Unknown without a launch tree, the \
     predicate stays in the contract and is not judged; it is never read as \
     held. A value relative to the field's own past (the value it had when the \
     level was entered) is not in the grammar.\n\n"
        .to_string()
}

/// The "Bounds" section of the Format Reference (phase 90 G2): every bound
/// key, the context it is written in, and the bound it parses to.
fn render_bounds() -> String {
    use crate::bound::{BOUND_KEYS, Form};
    let mut out = String::new();
    out.push_str("## Bounds\n\n");
    out.push_str(
        "Every key below is a spelling of one bound: a value with a unit, what it \
         limits (its **kind**), from which side, where the number comes from \
         (`source`, in the map form) and, for two of them, the parameter of the \
         image that must carry it (`param`). The keys keep their names; each \
         parses to the bound its row gives. **map form** says what the key \
         accepts besides its bare value: `{ duration, source }` (the bound map \
         form above), or that plus `param`.\n\n",
    );
    out.push_str("| key | where | kind | limit | unit | map form |\n|---|---|---|---|---|---|\n");
    for b in BOUND_KEYS {
        let form = match b.form {
            Form::Bare => "".to_string(),
            Form::Map => "`{ duration, source }`".to_string(),
            Form::MapParam => format!("`{{ duration, source, param }}`; `param`: {}", b.param),
            Form::Settle => "`{ duration ; response ; source }` plus a used extension's keys (`settle: <d>` is `{ duration: <d> }`)".to_string(),
            Form::Dwell => format!("`{{ min, max, param, source }}` only (no bare form); `param`: {}", b.param),
        };
        let deprecated = lookup(b.context, b.key).is_some_and(|f| f.status == Status::Deprecated);
        let form = if deprecated {
            format!("{form} **deprecated** (phase 90 G3)")
        } else {
            form
        };
        out.push_str(&format!(
            "| `{}` | `{}` | {} | {} | {} | {} |\n",
            b.key,
            b.context.label(),
            b.kind,
            b.limit.as_str(),
            b.unit,
            form
        ));
    }
    out.push('\n');
    out
}

/// The release each `deprecated` or `alias` row was deprecated in (play_launch
/// phase 104 S1). Every such row needs an entry, and a test fails once one
/// stays deprecated past its schedule (`rule_names::overdue`): the five
/// aliases v0.3.15 removed had been "removed in the next grammar release"
/// since v0.1.59 and v0.1.60.
pub const DEPRECATED_IN: &[(Context, &str, &str)] = &[
    (Context::Manifest, "version", "0.3.42"),
    (Context::Path, "min_latency", "0.3.42"),
    (Context::Link, "clock", "0.3.42"),
    (Context::Measured, "max", "0.3.37"),
    (Context::Measured, "n", "0.3.37"),
    (Context::Measured, "period", "0.3.37"),
    (Context::Measured, "margin", "0.3.37"),
    (Context::Measured, "run", "0.3.37"),
    (Context::Measured, "terms", "0.3.37"),
    (Context::MeasuredTerm, "max", "0.3.37"),
    (Context::MeasuredTerm, "n", "0.3.37"),
    (Context::MeasuredTerm, "period", "0.3.37"),
    (Context::TriggerTimer, "jitter", "0.3.37"),
];

/// Deprecations no row can carry, because the key stays live in another use
/// (play_launch phase 104 S1: value- and rule-level deprecations are where
/// the retirement debt hid). `(what, release)`; the same test holds them to
/// the schedule. A subscriber's `max_transport` is deprecated while a
/// client's is not, and both are the `Endpoint` row.
pub const DEPRECATED_USES: &[(&str, &str)] = &[];

/// Keys added since v0.1.49, with the release that added each: what the
/// format reference prints beside them. A column on
/// [`Field`] would touch every row; earlier keys are not dated (their
/// releases are in `CHANGELOG.md`).
pub const SINCE: &[(Context, &str, &str)] = &[
    (Context::Manifest, "rlm", "0.1.49"),
    (Context::Endpoint, "on_demand", "0.1.49"),
    (Context::Endpoint, "ingress", "0.1.64"),
    (Context::ArrivalCurve, "rate_hz", "0.1.64"),
    (Context::ArrivalCurve, "burst", "0.1.64"),
    (Context::Endpoint, "min_interarrival", "0.1.68"),
    (Context::Endpoint, "budget", "0.1.68"),
    (Context::Endpoint, "budget_period", "0.1.68"),
    (Context::SrvEndpoint, "min_interarrival", "0.1.68"),
    (Context::SrvEndpoint, "budget", "0.1.68"),
    (Context::SrvEndpoint, "budget_period", "0.1.68"),
    (Context::TriggerTimer, "jitter", "0.1.49"),
    (Context::TriggerTimer, "param", "0.1.58"),
    (Context::TriggerTimer, "period_param", "0.1.58"),
    (Context::TriggerTimer, "period", "0.3.31"),
    (Context::Settle, "response", "0.1.58"),
    (Context::Budget, "duration", "0.1.58"),
    (Context::Budget, "param", "0.1.58"),
    (Context::Budget, "source", "0.1.58"),
    (Context::Measured, "max", "0.1.58"),
    (Context::Measured, "n", "0.1.58"),
    (Context::Measured, "run", "0.3.4"),
    (Context::Measured, "period", "0.1.58"),
    (Context::Measured, "margin", "0.1.58"),
    (Context::Measured, "terms", "0.1.58"),
    (Context::MeasuredTerm, "max", "0.1.58"),
    (Context::MeasuredTerm, "n", "0.1.58"),
    (Context::MeasuredTerm, "period", "0.1.58"),
    (Context::Hazard, "enters", "0.1.59"),
    (Context::Exit, "holds", "0.1.59"),
    (Context::Settle, "source", "0.1.60"),
    (Context::Manifest, "policy", "0.1.61"),
    (Context::Manifest, "supervision", "0.1.61"),
    (Context::Settle, "supervise", "0.1.61"),
    (Context::Budget, "supervise", "0.1.61"),
    (Context::Supervise, "reaction", "0.1.61"),
    (Context::Supervise, "enters", "0.1.61"),
    (Context::Supervise, "mechanism", "0.1.61"),
    (Context::Supervise, "observes", "0.1.62"),
    (Context::Supervise, "early", "0.3.1"),
    (Context::SuperviseEarly, "within", "0.3.1"),
    (Context::SuperviseEarly, "drop", "0.3.1"),
    (Context::Supervise, "resume", "0.3.2"),
    (Context::SuperviseResume, "after", "0.3.2"),
    (Context::SuperviseEarly, "decrease", "0.3.25"),
    (Context::SuperviseObserves, "input", "0.3.25"),
    (Context::SuperviseObserves, "reached", "0.3.25"),
    (Context::Hazard, "integrity", "0.3.3"),
    (Context::Hazard, "monitors", "0.3.7"),
    (Context::Endpoint, "arrival_curve", "0.3.7"),
    (Context::Endpoint, "aperiodic", "0.3.7"),
    (Context::Manifest, "links", "0.3.4"),
    (Context::Endpoint, "link", "0.3.4"),
    (Context::Link, "max_transport", "0.3.4"),
    (Context::Link, "clock", "0.3.4"),
    (Context::Link, "monitor", "0.3.4"),
    (Context::Mode, "min_dwell", "0.3.3"),
    (Context::TimerRate, "value", "0.1.61"),
    (Context::TimerRate, "source", "0.1.61"),
    (Context::Endpoint, "call", "0.1.69"),
    (Context::Action, "call", "0.1.69"),
    (Context::Manifest, "acknowledged", "0.2.3"),
    (Context::Manifest, "exports", "0.3.68"),
    (Context::Exports, "out", "0.3.68"),
    (Context::Exports, "in", "0.3.68"),
    (Context::Exports, "services", "0.3.68"),
    (Context::Exports, "actions", "0.3.68"),
    (Context::ExportSides, "server", "0.3.68"),
    (Context::ExportSides, "client", "0.3.68"),
    (Context::Topic, "visibility", "0.3.68"),
    (Context::Acknowledged, "rule", "0.2.3"),
    (Context::Acknowledged, "at", "0.2.3"),
    (Context::Acknowledged, "reason", "0.2.3"),
    (Context::Manifest, "let", "0.2.4"),
    (Context::Param, "default", "0.2.4"),
    (Context::Endpoint, "timeout", "0.2.5"),
    (Context::Endpoint, "on_timeout", "0.2.5"),
    (Context::Endpoint, "on_rejected", "0.2.5"),
    (Context::SrvEndpoint, "idempotent", "0.2.5"),
    (Context::SrvEndpoint, "stale_after", "0.2.5"),
    (Context::OnTimeout, "reaction", "0.2.5"),
    (Context::OnTimeout, "retry", "0.2.5"),
    (Context::OnTimeout, "then", "0.2.5"),
    (Context::Retry, "attempts", "0.2.5"),
    (Context::Retry, "backoff", "0.2.5"),
    (Context::CallReaction, "reaction", "0.2.5"),
    (Context::Manifest, "capabilities", "0.3.19"),
    (Context::Hazard, "leaves", "0.3.19"),
    (Context::OnTimeout, "enters", "0.3.19"),
    (Context::CallReaction, "enters", "0.3.19"),
    (Context::Manifest, "event_chains", "0.3.20"),
    (Context::Endpoint, "min_rate", "0.3.21"),
    (Context::Endpoint, "max_rate", "0.3.21"),
    (Context::Topic, "rate", "0.3.21"),
    (Context::TriggerTimer, "rate", "0.3.21"),
    (Context::Trigger, "event", "0.3.68"),
    (Context::TriggerEvent, "deadline_missed", "0.3.68"),
    (Context::TriggerEvent, "liveliness_lost", "0.3.68"),
    (Context::TriggerEvent, "e2e_verdict", "0.3.70"),
    (Context::TriggerE2eVerdict, "topics", "0.3.70"),
    (Context::TriggerE2eVerdict, "depth", "0.3.70"),
    (Context::HostInterrupt, "ceiling", "0.3.72"),
    (Context::ReadsEntry, "ep", "0.3.68"),
    (Context::ReadsEntry, "selects", "0.3.68"),
    (Context::ArrivalCurve, "rate", "0.3.21"),
    (Context::Manifest, "independence", "0.3.13"),
    (Context::Hazard, "requirement", "0.3.13"),
    (Context::Mode, "commands", "0.3.13"),
    (Context::Function, "m", "0.3.13"),
    (Context::External, "side", "0.3.13"),
    (Context::External, "on_silence", "0.3.13"),
    (Context::OnSilence, "after", "0.3.13"),
    (Context::Requirement, "id", "0.3.13"),
    (Context::Requirement, "source", "0.3.13"),
    (Context::Independence, "of", "0.3.13"),
    (Context::Independence, "not_sharing", "0.3.13"),
    (Context::Mode, "requires_lost", "0.3.18"),
    (Context::Mode, "advance", "0.3.18"),
    (Context::Mode, "within", "0.3.18"),
    (Context::Advance, "holds", "0.3.18"),
    (Context::DwellRange, "min", "0.3.18"),
    (Context::DwellRange, "max", "0.3.18"),
    (Context::Manifest, "deviations", "0.3.32"),
    (Context::Endpoint, "sampled", "0.3.32"),
    (Context::Path, "reads", "0.3.50"),
    (Context::Path, "route", "0.3.54"),
    (Context::Path, "in_mode", "0.3.59"),
    (Context::Endpoint, "if", "0.3.59"),
    (Context::Endpoint, "unless", "0.3.59"),
    (Context::SrvEndpoint, "if", "0.3.59"),
    (Context::SrvEndpoint, "unless", "0.3.59"),
    (Context::Endpoint, "fault_reaction", "0.3.32"),
    (Context::SrvEndpoint, "arrival_curve", "0.3.32"),
    (Context::ArrivalCurve, "min_interarrival", "0.3.32"),
    (Context::Endpoint, "max_latency", "0.3.48"),
    (Context::Endpoint, "max_outage", "0.3.48"),
    (Context::Endpoint, "availability", "0.3.48"),
    (Context::Availability, "min", "0.3.48"),
    (Context::Availability, "over", "0.3.48"),
    (Context::Topic, "lossless", "0.3.48"),
    (Context::Topic, "depends_on", "0.3.48"),
    (Context::Link, "loss", "0.3.48"),
    (Context::Endpoint, "count", "0.3.48"),
    (Context::Endpoint, "created", "0.3.48"),
    (Context::SrvEndpoint, "count", "0.3.48"),
    (Context::SrvEndpoint, "created", "0.3.48"),
    (Context::Loss, "max", "0.3.48"),
    (Context::Loss, "in", "0.3.48"),
    (Context::Endpoint, "max_publish_age", "0.3.55"),
    (Context::Endpoint, "source_latency", "0.3.55"),
    (Context::External, "source_latency", "0.3.55"),
    (Context::Endpoint, "outages", "0.3.55"),
    (Context::Topic, "e2e", "0.3.63"),
    (Context::E2e, "data_id", "0.3.63"),
    (Context::Endpoint, "e2e", "0.3.63"),
    (Context::Outages, "max", "0.3.55"),
    (Context::Outages, "in", "0.3.55"),
    (Context::Miss, "max", "0.3.32"),
    (Context::Miss, "in", "0.3.32"),
    (Context::Miss, "max_consecutive", "0.3.32"),
    (Context::Hazard, "fdti", "0.3.32"),
    (Context::Independence, "coupling_factors", "0.3.32"),
    (Context::Mode, "dwell", "0.3.33"),
    (Context::Mode, "transitions", "0.3.33"),
    (Context::Dwell, "min", "0.3.33"),
    (Context::Dwell, "max", "0.3.33"),
    (Context::Dwell, "param", "0.3.33"),
    (Context::Dwell, "source", "0.3.33"),
    (Context::Transition, "to", "0.3.33"),
    (Context::Transition, "guard", "0.3.33"),
    (Context::Guard, "holds", "0.3.33"),
    (Context::RequiresItem, "lost", "0.3.33"),
];

/// The release that added `key` in `context`, when it is dated in [`SINCE`].
pub fn since(context: Context, key: &str) -> Option<&'static str> {
    SINCE
        .iter()
        .find(|(c, k, _)| *c == context && *k == key)
        .map(|(_, _, v)| *v)
}

/// The keys legal in `context`, for the unknown-key check and for error
/// messages. Includes deprecated and removed spellings: a removed key must
/// reach its own dedicated error rather than a generic one.
pub fn allowed(context: Context) -> impl Iterator<Item = &'static Field> {
    FIELDS.iter().filter(move |f| f.context == context)
}

/// The table row for `key` in `context`, if any.
pub fn lookup(context: Context, key: &str) -> Option<&'static Field> {
    allowed(context).find(|f| f.key == key)
}

/// The keys a diagnostic should offer as legal in `context`. Removed
/// spellings are excluded: naming them here would advertise a key that is
/// rejected on sight.
pub fn suggestions(context: Context) -> Vec<&'static str> {
    let mut keys: Vec<&'static str> = allowed(context)
        .filter(|f| f.status != Status::Removed)
        .map(|f| f.key)
        .collect();
    keys.sort_unstable();
    keys
}

/// The accepted key in `context` closest to `key`, for a "did you mean"
/// suggestion: the first of [`nearest_all`]. `None` when nothing is close
/// enough to be worth printing -- an unrelated key produces no suggestion
/// rather than a misleading one.
pub fn nearest(context: Context, key: &str) -> Option<&'static str> {
    nearest_all(context, key).into_iter().next()
}

/// Unit suffixes a key may carry; a typo that drops or swaps one is matched
/// on the stem.
const UNIT_SUFFIXES: [&str; 6] = ["_hz", "_ms", "_us", "_ns", "_s", "_mps"];

fn unit_stem(k: &str) -> &str {
    UNIT_SUFFIXES
        .iter()
        .find_map(|u| k.strip_suffix(u))
        .unwrap_or(k)
}

/// Every accepted key in `context` that `key` most likely meant, best
/// first; ties are all listed (phase 85 I10).
///
/// Structural matches win over edit distance, because a dropped unit
/// suffix is the commonest slip and the costliest to Levenshtein: `max_rate`
/// is 3 edits from `max_rate_hz` and 2 from `max_age`, so distance alone
/// suggested the wrong key. A structural match is a key that `key` is a
/// word prefix of (`max_rate` -> `max_rate_hz`; `key` at least 4
/// characters, the rest starting at `_`), or one with the same stem once a
/// unit suffix is dropped (`max_rate_ms` -> `max_rate_hz`). Otherwise the
/// keys at the least edit distance within a budget of a third of the key's
/// length (at least 1).
pub fn nearest_all(context: Context, key: &str) -> Vec<&'static str> {
    // A suggestion names the current key, never a deprecated spelling.
    let candidates: Vec<&'static str> = allowed(context)
        .filter(|f| f.status != Status::Removed && f.status != Status::DeprecatedAlias)
        .map(|f| f.key)
        .collect();
    let mut structural: Vec<&'static str> = candidates
        .iter()
        .copied()
        .filter(|c| {
            let word_prefix = key.len() >= 4
                && c.len() > key.len()
                && c.starts_with(key)
                && c[key.len()..].starts_with('_');
            let (ks, cs) = (unit_stem(key), unit_stem(c));
            let same_stem = *c != key && ks == cs && (ks != key || cs != *c);
            word_prefix || same_stem
        })
        .collect();
    if !structural.is_empty() {
        structural.sort_unstable();
        structural.dedup();
        return structural;
    }
    let budget = (key.chars().count() / 3).max(1);
    let scored: Vec<(usize, &'static str)> = candidates
        .iter()
        .map(|c| (edit_distance(c, key), *c))
        .filter(|(d, _)| *d <= budget)
        .collect();
    let Some(best) = scored.iter().map(|(d, _)| *d).min() else {
        return Vec::new();
    };
    let mut keys: Vec<&'static str> = scored
        .into_iter()
        .filter(|(d, _)| *d == best)
        .map(|(_, k)| k)
        .collect();
    keys.sort_unstable();
    keys
}

/// Levenshtein distance, two rows.
fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        cur[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

#[cfg(test)]
mod tests {
    /// play_launch phase 104 S1: every deprecated row says when, and none
    /// is past its schedule.
    #[test]
    fn no_deprecated_row_is_overdue() {
        for f in FIELDS
            .iter()
            .filter(|f| matches!(f.status, Status::Deprecated | Status::DeprecatedAlias))
        {
            let since = DEPRECATED_IN
                .iter()
                .find(|(c, k, _)| *c == f.context && *k == f.key)
                .map(|(_, _, v)| *v)
                .unwrap_or_else(|| {
                    panic!(
                        "{}.{} is deprecated and DEPRECATED_IN does not say since when",
                        f.context.label(),
                        f.key
                    )
                });
            assert!(
                !crate::rule_names::overdue(
                    since,
                    crate::rule_names::Stage::Accepted,
                    crate::GRAMMAR_VERSION
                ),
                "{}.{} has been deprecated since v{since}: refuse it (a `removed` row)",
                f.context.label(),
                f.key
            );
        }
        for (what, since) in DEPRECATED_USES {
            assert!(
                !crate::rule_names::overdue(
                    since,
                    crate::rule_names::Stage::Accepted,
                    crate::GRAMMAR_VERSION
                ),
                "{what} has been deprecated since v{since}: refuse it"
            );
        }
    }

    use super::*;

    /// The consequences are the retirement backlog, and the list must not grow
    /// by accident: a new live key of this kind is a second copy of something
    /// the graph knows, and the census has to be told about it.
    #[test]
    fn the_live_consequences_are_a_topics_rate_and_a_nodes_criticality() {
        let consequences: Vec<(Context, &str)> = FIELDS
            .iter()
            .filter(|f| f.status == Status::Live && f.kind == Kind::Consequence)
            .map(|f| (f.context, f.key))
            .collect();
        assert_eq!(
            consequences,
            vec![(Context::Node, "criticality"), (Context::Topic, "rate")]
        );
    }

    /// play_launch phase 107 E: every row has a layer, a wholly-safety
    /// context's rows are all safety, and the safety rows of a mixed
    /// context are exactly the ones listed: a new safety key in a core
    /// context must be marked, and this list told.
    #[test]
    fn every_row_has_its_layer() {
        for f in FIELDS {
            if f.context.layer() == Layer::Safety {
                assert_eq!(
                    f.layer,
                    Layer::Safety,
                    "{}.{} is in a safety context",
                    f.context.label(),
                    f.key
                );
            }
        }
        let mixed: Vec<(Context, &str)> = FIELDS
            .iter()
            .filter(|f| f.layer == Layer::Safety && f.context.layer() == Layer::Core)
            .map(|f| (f.context, f.key))
            .collect();
        assert_eq!(
            mixed,
            vec![
                (Context::Manifest, "hazards"),
                (Context::Manifest, "capabilities"),
                (Context::Manifest, "modes"),
                (Context::Manifest, "independence"),
                (Context::Endpoint, "on_violation"),
                (Context::Endpoint, "fault_reaction"),
                (Context::Path, "safe_state"),
                (Context::Budget, "supervise"),
            ]
        );
        let safety = FIELDS
            .iter()
            .filter(|f| f.status == Status::Live && f.layer == Layer::Safety)
            .count();
        let core = FIELDS
            .iter()
            .filter(|f| f.status == Status::Live && f.layer == Layer::Core)
            .count();
        assert!(safety > 50 && core > safety, "core {core}, safety {safety}");
    }

    /// A key may appear once per context and no more. A duplicate row is how
    /// two spellings of the same field silently diverge.
    #[test]
    fn no_key_is_declared_twice_in_one_context() {
        let mut seen = std::collections::BTreeSet::new();
        for f in FIELDS {
            assert!(
                seen.insert((f.context, f.key)),
                "`{}` is declared twice in {}",
                f.key,
                f.context.label()
            );
        }
    }

    /// A deprecated alias that names a canonical key which does not exist in
    /// its own context is a dangling migration message.
    #[test]
    fn every_alias_names_a_live_key_in_the_same_context() {
        for f in FIELDS
            .iter()
            .filter(|f| f.status == Status::DeprecatedAlias)
        {
            assert!(
                !f.canonical.is_empty(),
                "alias `{}` names no canonical key",
                f.key
            );
            assert!(
                allowed(f.context).any(|c| c.key == f.canonical && c.status == Status::Live),
                "alias `{}` in {} names `{}`, which is not a live key there",
                f.key,
                f.context.label(),
                f.canonical
            );
        }
    }

    /// The suggestion must fire on the typos that motivated this table, and
    /// must NOT fire on a key that merely happens to be short.
    #[test]
    fn a_one_character_typo_gets_a_suggestion() {
        assert_eq!(nearest(Context::Path, "max_latencyy"), Some("max_latency"));
        assert_eq!(nearest(Context::Topic, "ratee"), Some("rate"));
        assert_eq!(nearest(Context::Path, "bogus_field"), None);
    }

    /// A dropped or swapped unit suffix is
    /// matched on the stem, ahead of a closer edit distance.
    #[test]
    fn a_missing_unit_suffix_suggests_the_suffixed_key() {
        // Since v0.3.21 a rate key carries no unit; a unit suffix on it
        // suggests the bare key, and never the deprecated `_hz` spelling.
        assert_eq!(
            nearest_all(Context::Endpoint, "max_rate_ms"),
            vec!["max_rate"]
        );
        assert_eq!(
            nearest_all(Context::Endpoint, "max_outage_s"),
            vec!["max_outage"]
        );
        // Too short to be a word prefix: falls back to edit distance.
        assert!(!nearest_all(Context::Endpoint, "max").contains(&"max_rate"));
    }

    /// Ties are all listed, sorted.
    #[test]
    fn equally_near_keys_are_all_listed() {
        let all = nearest_all(Context::Endpoint, "mmm_rate");
        assert_eq!(all, vec!["max_rate", "min_rate"]);
    }

    /// [`render_markdown`] emits one section per context by walking FIELDS in
    /// order, so a context whose rows are not contiguous would get two
    /// sections — a document that silently contradicts itself.
    #[test]
    fn rows_are_grouped_by_context() {
        let mut seen: Vec<Context> = Vec::new();
        let mut last: Option<Context> = None;
        for f in FIELDS {
            if last != Some(f.context) {
                assert!(
                    !seen.contains(&f.context),
                    "{} rows are split across the table",
                    f.context.label()
                );
                seen.push(f.context);
                last = Some(f.context);
            }
        }
    }

    /// The checked-in Format Reference is this table, rendered. A mismatch
    /// means the document and the grammar have diverged — the exact failure
    /// phase 69 was opened to end.
    #[test]
    fn the_format_reference_matches_the_table() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/format-reference.md");
        let rendered = render_markdown();
        if std::env::var("UPDATE_FORMAT_REFERENCE").is_ok() {
            std::fs::write(&path, &rendered).expect("write the reference");
            return;
        }
        let on_disk = std::fs::read_to_string(&path).unwrap_or_default();
        assert_eq!(
            on_disk, rendered,
            "docs/format-reference.md is stale — regenerate with \
             `UPDATE_FORMAT_REFERENCE=1 cargo test -p ros-launch-manifest-types`"
        );
    }

    /// Every field carries a documentation line, because the Format
    /// Reference is generated from this table and a blank row would silently
    /// become a blank documentation entry.
    #[test]
    fn every_field_is_documented() {
        for f in FIELDS {
            assert!(
                !f.doc.is_empty(),
                "`{}` in {} has no doc line",
                f.key,
                f.context.label()
            );
        }
    }
}
