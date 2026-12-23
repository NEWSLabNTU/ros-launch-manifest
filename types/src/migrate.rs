//! Contract migration: rewrite deprecated spellings to the current ones
//! (phase 90 G8).
//!
//! Every spelling the grammar retires gets a row in [`REWRITES`]: what it
//! finds, and the edit that replaces it. A rewrite reads the parsed document
//! to decide WHAT changes and edits the source TEXT to make the change, so
//! comments, key order, quoting and indentation survive: the output differs
//! from the input only in the tokens a rewrite names. Nothing is
//! re-serialized.
//!
//! Each rewrite is a pure function of one file. A rewrite that needs to tell
//! two meanings apart does the lookup the checker does, within the same file
//! (a hazard's `reaction:` is a mode when the file declares a mode of that
//! name, which is how the checker resolves it: modes are looked up in the
//! hazard's own scope, and a scope is one contract file).
//!
//! The consumer's `migrate` verb walks files and prints or writes the result;
//! this module owns the rewrites, because the grammar is what they encode.

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

use yaml_rust2::{
    Yaml, YamlLoader,
    parser::{Event, MarkedEventReceiver, Parser},
    scanner::Marker,
};

/// One rewrite rule: a deprecated spelling and its replacement.
pub struct Rewrite {
    /// Stable id, printed beside every edit it makes.
    pub id: &'static str,
    /// The phase-90 unit that retired the spelling (`G4`, ...).
    pub unit: &'static str,
    /// The grammar release that introduced the replacement.
    pub since: &'static str,
    /// The old spelling, as a contract writes it.
    pub from: &'static str,
    /// The new spelling.
    pub to: &'static str,
    /// When the rewrite applies, for `--list`.
    pub when: &'static str,
    find: fn(&Doc) -> Vec<Edit>,
}

/// Every rewrite, applied in this order. G3, G6 and G7 add rows here.
pub const REWRITES: &[Rewrite] = &[
    Rewrite {
        id: "hazard-reaction-enters",
        unit: "G4",
        since: "0.1.59",
        from: "hazards.<h>.reaction: <mode>",
        to: "hazards.<h>.leaves: <mode> (`enters:` from v0.1.59 to v0.3.18)",
        when: "the name is a mode declared in the same file (the checker's lookup: a mode first); an event chain stays `reaction:`",
        find: hazard_reaction_enters,
    },
    Rewrite {
        id: "exit-on-holds",
        unit: "G4",
        since: "0.1.59",
        from: "modes.<m>.exit.on: <function>",
        to: "modes.<m>.exit.holds: <function>",
        when: "always (`on` names fault classes only)",
        find: exit_on_holds,
    },
    Rewrite {
        id: "path-input-trigger",
        unit: "G3",
        since: "0.1.59",
        from: "paths.<p>.input: [...]",
        to: "paths.<p>.trigger: { input: [...] }",
        when: "no `trigger:` is written; beside a `trigger:` the legacy list is deleted (the trigger is what is read)",
        find: path_input_trigger,
    },
    Rewrite {
        id: "external-topics-to-topics",
        unit: "G3",
        since: "0.1.59",
        from: "external_topics.<t>: { side|external, type, qos }",
        to: "topics.<t>: { external, type, qos }",
        when: "always; an entry whose topic is also under `topics:` gains `external:` (and `type:` when the topic has none) there",
        find: external_topics_to_topics,
    },
    Rewrite {
        id: "max-transport-link",
        unit: "104 S1",
        since: "0.3.16",
        from: "topics.<t>.max_transport: <d>; nodes.<n>.sub.<ep>.max_transport: <d>",
        to: "links.<name>: { max_transport: <d> } and `link: <name>` on the subscriber (one link per topic, named after it, for each listed subscriber that states none; one per subscriber, `<node>_<ep>`, for a subscriber's own)",
        when: "a topic's: every listed subscriber is declared in the same file (one with its own transport or link keeps it), else left for a hand edit. A subscriber's: no `link:` beside it. The value is copied as written, so a link the value gives no `source:` is `link-unsourced` until one is added",
        find: max_transport_links,
    },
    Rewrite {
        id: "tolerance-sync",
        unit: "104 S1",
        since: "0.3.16",
        from: "nodes.<n>.paths.<p>.tolerance: <d>",
        to: "nodes.<n>.paths.<p>.sync.max_interval: <d>",
        when: "the path has a `sync:` block whose `max_interval` is absent or written the same; without `sync:` it is left for a hand edit, since adding one turns the path's derived output rate from the SUM of its inputs into their MIN",
        find: tolerance_sync,
    },
    Rewrite {
        id: "node-path-drop-topic",
        unit: "G3",
        since: "0.1.60",
        from: "nodes.<n>.paths.<p>.drop: <spec>",
        to: "topics.<t>.drop: <spec>, <t> the topic whose `pub:` lists the path's one output (since v0.3.48 `topic-drop-max-outage` rewrites it there on the next pass)",
        when: "the path has exactly one output and one topic of the same file publishes it, with no drop of its own or the same one; several outputs are left for a hand edit (which topic loses the messages is the author's call)",
        find: node_path_drop_topic,
    },
    Rewrite {
        id: "guard-all-of-function",
        unit: "G7",
        since: "0.1.59",
        from: "hazards.<h>.guards: [{ all_of: [...] }]",
        to: "capabilities.<h>_all_of: { all_of: [...] }, guards: [<h>_all_of]",
        when: "always (the inline group is removed; the same group named in `functions:`)",
        find: guard_all_of_function,
    },
    Rewrite {
        id: "entry-speed-unit",
        unit: "E8",
        since: "0.2.0",
        from: "hazards.<h>.entry_speed: <number>",
        to: "hazards.<h>.entry_speed: <number> m/s",
        when: "the value is a plain number (the core key's metres per second); `vehicle.braking` reads a velocity with its unit",
        find: entry_speed_unit,
    },
    Rewrite {
        id: "use-implicit",
        unit: "E8",
        since: "0.2.0",
        from: "`vehicle.braking`'s keys (`entry_speed`, `settle: { decel, jerk }`) without `use:`; a hazard `severity:` with no profile and no `severity_levels:`",
        to: "use: { vehicle.braking: \"^1\" } / use: { iso26262: \"^1\" }, the entries that apply, added to the level's `use:` (created when absent)",
        when: "the checker would load the extension or the scale implicitly; `iso26262` is not added beside a used name that may be a profile (an undotted name that is not a reference profile is skipped for a hand edit)",
        find: use_implicit,
    },
    Rewrite {
        id: "ext-param-read",
        unit: "94",
        since: "0.2.4",
        from: "settle: { decel: <parameter> }, an extension key typed `param` holding a bare parameter name",
        to: "settle: { decel: $(param <parameter>) m/s^2 }, the read form with the unit the key reads the parameter in",
        when: "the key is a `param` key of a bundled extension (`vehicle.braking`'s `decel` and `jerk`) and its value is a bare parameter name; a key of an extension the file does not carry is left (its type is the extension's)",
        find: ext_param_read,
    },
    Rewrite {
        id: "severity-integrity",
        unit: "98 N1",
        since: "0.3.3",
        from: "hazards.<h>.severity: <level>, severity_levels: [...]",
        to: "hazards.<h>.integrity: <level>, integrity_levels: [...]",
        when: "always (the key holds an integrity level -- an ASIL, SIL or DAL -- not ISO 26262's S0-S3 severity class)",
        find: severity_integrity,
    },
    Rewrite {
        id: "window-min-dwell",
        unit: "98 S4",
        since: "0.3.3",
        from: "modes.<m>.window: <d>",
        to: "modes.<m>.min_dwell: <d>",
        when: "always (a least time in a mode before the next is the switched-systems dwell time)",
        find: window_min_dwell,
    },
    Rewrite {
        id: "guards-monitors",
        unit: "98 N6 M2",
        since: "0.3.7",
        from: "hazards.<h>.guards: [...]",
        to: "hazards.<h>.monitors: [...]",
        when: "always (the topics watched for a fault are its monitored signals; in formal methods a guard is a transition's condition)",
        find: guards_monitors,
    },
    Rewrite {
        id: "ingress-arrival-curve",
        unit: "98 N6 M4",
        since: "0.3.7",
        from: "nodes.<n>.sub.<e>.ingress: { rate_hz, burst }",
        to: "nodes.<n>.sub.<e>.arrival_curve: { rate_hz, burst }",
        when: "always (a token bucket bounding what arrives is network calculus's arrival curve)",
        find: ingress_arrival_curve,
    },
    Rewrite {
        id: "aperiodic",
        unit: "98 N6 M5",
        since: "0.3.7",
        from: "nodes.<n>.pub.<e>.on_demand: true; a path's `trigger: spontaneous`",
        to: "nodes.<n>.pub.<e>.aperiodic: true; `trigger: aperiodic`",
        when: "always (an activation with no period and no minimum separation is aperiodic in the periodic / sporadic / aperiodic task model)",
        find: aperiodic,
    },
    Rewrite {
        id: "functions-capabilities",
        unit: "104 S3",
        since: "0.3.19",
        from: "functions.<f>: {...}",
        to: "capabilities.<f>: {...}",
        when: "always (what a mode requires and a fault removes is a capability; IEC 61508's safety function is detect-and-react)",
        find: functions_capabilities,
    },
    Rewrite {
        id: "hazard-enters-leaves",
        unit: "104 S3",
        since: "0.3.19",
        from: "hazards.<h>.enters: <mode>",
        to: "hazards.<h>.leaves: <mode>",
        when: "always (the hazard takes the mode away and the system leaves it by its fallback sequence; `supervise.enters` names the level entered)",
        find: hazard_enters_leaves,
    },
    Rewrite {
        id: "call-reaction-enters",
        unit: "104 S3",
        since: "0.3.19",
        from: "cli.<e>.on_timeout.reaction / on_timeout.then.reaction / on_rejected.reaction: <mode>",
        to: "the same with `enters: <mode>`",
        when: "the name is a mode declared at the same manifest level (the checker's lookup); an event chain stays `reaction:`",
        find: call_reaction_enters,
    },
    Rewrite {
        id: "paths-event-chains",
        unit: "104 S3",
        since: "0.3.20",
        from: "paths.<c>: {...} at a manifest level; modes.<m>.overrides.paths",
        to: "event_chains.<c>: {...}; modes.<m>.overrides.event_chains",
        when: "always (an end-to-end requirement is AUTOSAR TIMEX's event chain; a node's internal `paths:` keep the word)",
        find: paths_event_chains,
    },
    Rewrite {
        id: "rate-units",
        unit: "104 S3",
        since: "0.3.21",
        from: "min_rate_hz: 10, max_rate_hz: 20, rate_hz: 100 (a topic's, a timer's, an arrival curve's; a timer's `{ value: 10, source }`; a mode override's)",
        to: "min_rate: 10Hz, max_rate: 20Hz, rate: 100Hz",
        when: "always; a number gains `Hz`, a `$(param ...) Hz` reference keeps its text, and a value in another form is left for a hand edit",
        find: rate_units,
    },
    Rewrite {
        id: "integrity-levels-use",
        unit: "104 S3",
        since: "0.3.24",
        from: "integrity_levels: [QM, ASIL_A, ASIL_B, ASIL_C, ASIL_D]",
        to: "use: { iso26262: \"^1\" } (the reference profile whose scale it is)",
        when: "the list is exactly a reference profile's scale; another scale is left for a hand edit (write it as a profile file beside the contract and `use:` it)",
        find: integrity_levels_use,
    },
    Rewrite {
        id: "observes-map",
        unit: "104 S3",
        since: "0.3.25",
        from: "safe_state.settle.supervise.observes: <node>/<subscriber>",
        to: "observes: { input: <node>/<subscriber> } (add `reached: { field, <op>: <constant> }` by hand: the file does not say which field shows the safe state)",
        when: "always, in plain or quoted scalar form",
        find: observes_map,
    },
    Rewrite {
        id: "early-decrease",
        unit: "104 S3",
        since: "0.3.25",
        from: "safe_state.settle.supervise.early.drop",
        to: "early.decrease",
        when: "always",
        find: early_decrease,
    },
    Rewrite {
        id: "timer-param-read",
        unit: "107 A4",
        since: "0.3.31",
        from: "trigger: { timer: { rate: 10Hz, param: <p> } }; trigger: { timer: { rate: 2Hz, period_param: <p> } }",
        to: "trigger: { timer: { rate: $(param <p>) Hz } }; trigger: { timer: { period: $(param <p>) s } }",
        when: "the rate is written as a plain frequency (or already reads the same parameter); the map form `{ value, source }` is left for a hand edit. The written number is dropped: the rate is the launch tree's value from then on, so a node the launch tree does not start, or a parameter no launch source sets, is `param-node-unknown`/`param-unset` where the old form reported `timer-param` or nothing",
        find: timer_param_read,
    },
    Rewrite {
        id: "contract-reservation",
        unit: "107 A1",
        since: "0.3.31",
        from: "nodes.<n>.sub.<e>.budget / budget_period; nodes.<n>.srv.<e>.budget / budget_period",
        to: "the target's platform file: `realization: { nodes: { <n>: { reservations: { <sub|srv>.<e>: { budget, period } } } } }` (by hand; since v0.3.35, before that `overrides.<node>.budget`, which reserves the whole node)",
        when: "never written: reported once per input with the entry to paste, since the contract does not say which target's platform file the reservation belongs in",
        find: contract_reservation,
    },
    Rewrite {
        id: "min-interarrival-arrival-curve",
        unit: "107 B",
        since: "0.3.32",
        from: "sub.<e>.min_interarrival: <d>; srv.<e>.min_interarrival: <d>",
        to: "arrival_curve: { min_interarrival: <d> } (added to an existing `arrival_curve:` map)",
        when: "the value is written on the key's line; an `arrival_curve:` that already states `min_interarrival`, or is not a mapping, is left for a hand edit",
        find: min_interarrival_arrival_curve,
    },
    Rewrite {
        id: "weakly-hard-shape",
        unit: "107 N1",
        since: "0.3.32",
        from: "miss: { tolerate: \"N / W\", consecutive: n }",
        to: "miss: { max: N, in: W, max_consecutive: n }",
        when: "always (a `drop:` is deleted by `topic-drop-max-outage` and `chain-drop-removed` since v0.3.48)",
        find: weakly_hard_shape,
    },
    Rewrite {
        id: "detection-fdti",
        unit: "107 N2",
        since: "0.3.32",
        from: "hazards.<h>.detection",
        to: "hazards.<h>.fdti",
        when: "always",
        find: detection_fdti,
    },
    Rewrite {
        id: "acknowledged-deviations",
        unit: "107 N3",
        since: "0.3.32",
        from: "acknowledged:",
        to: "deviations: (the `ack-*` rule ids in it become `deviation-*`, by `rule-id-renamed`)",
        when: "always, at the root",
        find: acknowledged_deviations,
    },
    Rewrite {
        id: "not-sharing-coupling-factors",
        unit: "107 N4",
        since: "0.3.32",
        from: "independence: [{ of, not_sharing }]",
        to: "independence: [{ of, coupling_factors }]",
        when: "always",
        find: not_sharing_coupling_factors,
    },
    Rewrite {
        id: "on-violation-fault-reaction",
        unit: "107 N5",
        since: "0.3.32",
        from: "sub.<e>.on_violation:",
        to: "sub.<e>.fault_reaction:",
        when: "always",
        find: on_violation_fault_reaction,
    },
    Rewrite {
        id: "state-sampled",
        unit: "107 N6",
        since: "0.3.32",
        from: "sub.<e>.state: true",
        to: "sub.<e>.sampled: true",
        when: "always",
        find: state_sampled,
    },
    Rewrite {
        id: "min-dwell-dwell",
        unit: "107 D",
        since: "0.3.33",
        from: "modes.<m>.min_dwell: <d> | { duration: <d>, param, source } | { duration: { min, max }, param, source }",
        to: "modes.<m>.dwell: { min: <d> } | { min: <d>, param, source } | { min, max, param, source }",
        when: "every value is written on its key's line; a `dwell:` already written beside it is left for a hand edit",
        find: min_dwell_dwell,
    },
    Rewrite {
        id: "exit-advance-transitions",
        unit: "107 D",
        since: "0.3.33",
        from: "modes.<m>.exit: { holds: <c>, to: <mode> }; modes.<m>.advance: { holds: <c> }",
        to: "modes.<m>.transitions: [{ to: <mode>, guard: { holds: <c> } }, { to: <next level>, guard: { holds: <c> } }]",
        when: "an advance's next level is one name in this file's `fallback:` lists, and an exit's `to` is not that next level (a transition to it would read as leaving the dwell early); otherwise, or beside a written `transitions:`, left for a hand edit",
        find: exit_advance_transitions,
    },
    Rewrite {
        id: "requires-lost-requires",
        unit: "107 D",
        since: "0.3.33",
        from: "modes.<m>.requires_lost: [<c>, ...]",
        to: "modes.<m>.requires: [..., { lost: <c> }, ...]",
        when: "`requires:` is absent, a name, or a flow list; a block list is left for a hand edit",
        find: requires_lost_requires,
    },
    Rewrite {
        id: "contract-realization",
        unit: "107 C",
        since: "0.3.34",
        from: "sub.<e>.fault_reaction.mechanism; <bound>.supervise.mechanism / early / resume; paths.<p>.miss.action",
        to: "the target's platform file: `realization: { nodes: { <node>: { fault_reaction, supervise, deadline_policy } }, event_chains: { <chain>: { supervise, deadline_policy } } }`",
        when: "deleted from the contract (refused there since v0.3.36); the entry is returned for each target's platform file, which `migrate --platform <file>` writes and otherwise is printed, since the contract does not say which targets there are",
        find: contract_realization,
    },
    Rewrite {
        id: "manifest-version",
        unit: "F6 K27",
        since: "0.3.42",
        from: "version: <n> (a contract's root)",
        to: "nothing: `rlm:` names the grammar a contract is written for",
        when: "deleted; the key is read by nothing",
        find: manifest_version,
    },
    Rewrite {
        id: "contract-measured",
        unit: "K12",
        since: "0.3.37",
        from: "<bound>: { duration, source: { measured: { max, n, margin, run } } }; nodes.<n>.paths.<p>.trigger.timer.jitter",
        to: "the target's platform file: `measured: { links | paths | ages | timers: { ... } }` (by hand); the bound keeps its number as the designed value",
        when: "never written: reported with the platform-file entry, since the contract does not say which target the run was on",
        find: contract_measured,
    },
    Rewrite {
        id: "link-clock-offset",
        unit: "K19 #108",
        since: "0.3.67",
        from: "links.<l>.clock: synced",
        to: "the target's platform file: `measured: { <target>: { clock_offset: { <l>: { max, source, n, run } } } }`",
        when: "never written: the contract states no bound on the clocks' offset, which only a measurement or a stated reference can give; `clock: unsynced` is the default and reads as nothing",
        find: link_clock_offset,
    },
    Rewrite {
        id: "max-age-outage",
        unit: "6880",
        since: "0.3.48",
        from: "nodes.<n>.sub.<e>.max_age: <a> (bare, or `{ duration, param, source }`)",
        to: "max_latency: <L> and max_outage: <a - L>, L the `max_transport` of the link the subscriber names; with no link, max_outage: <a> alone",
        when: "the value (or the map's `duration`) is a literal duration, or a `$(param ...)` read: a read cannot be split, so the key is renamed and `max_outage` keeps it whole (with a link, `max_latency: L` is still written and a warning says the outage is looser by L). `param` and `source` stay on `max_outage`. A warning when no link is named (the hop's latency is now unbudgeted) or when L >= the age (the outage keeps the whole age); a `max_latency` already written is kept",
        find: max_age_outage,
    },
    Rewrite {
        id: "topic-drop-max-outage",
        unit: "6880",
        since: "0.3.48",
        from: "topics.<t>.drop: { max_consecutive: K, ... } beside topics.<t>.rate: R",
        to: "max_outage: (K + 1) / R on each of the topic's subscribers declared in the same file; the `drop:` deleted",
        when: "K and R are both known; otherwise, and for a subscriber declared elsewhere or already stating `max_outage`/`max_age`, deleted with a warning naming the subscribers that need a `max_outage`. A topic still carrying `max_transport` waits for the next pass",
        find: topic_drop_max_outage,
    },
    Rewrite {
        id: "chain-drop-removed",
        unit: "6880",
        since: "0.3.48",
        from: "event_chains.<c>.drop",
        to: "nothing: the chain's last subscribers state `max_outage` (and `availability`)",
        when: "deleted, with a warning naming the subscribers of the chain's outputs declared in the same file (or the output topics when none is)",
        find: chain_drop_removed,
    },
    Rewrite {
        id: "rule-id-renamed",
        unit: "98",
        since: "0.3.3",
        from: "acknowledged: [{ rule: <old id>, at: <path with an old key>, ... }]",
        to: "acknowledged: [{ rule: <new id>, at: <path with the new key>, ... }]",
        when: "the id is the old side of a rename in `rule_names::RENAMED_RULES`, or the path names a key of `rule_names::RENAMED_KEYS` where the grammar puts it (the rule emits under the new names only)",
        find: rule_id_renamed,
    },
];

/// One textual edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    /// The [`Rewrite::id`] that made it.
    pub rewrite: &'static str,
    /// The dotted contract path of the key it rewrites.
    pub path: String,
    /// Byte range in the source.
    pub range: Range<usize>,
    /// The text that replaces `range`.
    pub replacement: String,
    /// 1-based line of `range.start`.
    pub line: usize,
}

/// The result of migrating one file.
#[derive(Debug, Clone)]
pub struct Migration {
    /// The migrated text; equal to the input when `edits` is empty.
    pub output: String,
    pub edits: Vec<Edit>,
    /// Places a rewrite applies but cannot edit safely (a key spelled in a
    /// way the textual edit does not handle). Rewrite these by hand.
    pub skipped: Vec<String>,
    /// What the edits moved out of the contract and into each target's
    /// platform file: write them with [`merge_platform_entries`], or print
    /// them ([`PlatformEntry::as_flow`]).
    pub platform: Vec<PlatformEntry>,
}

impl Migration {
    pub fn changed(&self) -> bool {
        !self.edits.is_empty()
    }
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct MigrateError(pub String);

/// The document a rewrite reads: the parsed YAML, and where each key token
/// sits in the source.
pub struct Doc<'a> {
    pub src: &'a str,
    pub yaml: Yaml,
    keys: HashMap<Vec<String>, Range<usize>>,
    /// Keys whose mapping is a flow mapping (`{ ... }`).
    flow: HashSet<Vec<String>>,
    /// Byte offset where each value node starts, by its path (a sequence
    /// item's last segment is its index).
    nodes: HashMap<Vec<String>, usize>,
    skipped: std::cell::RefCell<Vec<String>>,
    /// Entries moved out of the contract for the target's platform file.
    platform: std::cell::RefCell<Vec<PlatformEntry>>,
}

impl Doc<'_> {
    /// An edit renaming the key at `path` to `new_key`, or `None` (recorded
    /// as skipped) when the key's token could not be located.
    fn rename_key(&self, rewrite: &'static str, path: &[&str], new_key: &str) -> Option<Edit> {
        let key: Vec<String> = path.iter().map(|s| s.to_string()).collect();
        let dotted = path.join(".");
        let Some(range) = self.keys.get(&key).cloned() else {
            self.skipped
                .borrow_mut()
                .push(format!("{rewrite}: `{dotted}` (key token not found)"));
            return None;
        };
        let token = &self.src[range.clone()];
        let replacement = match token.chars().next() {
            Some(q @ ('"' | '\'')) => format!("{q}{new_key}{q}"),
            _ => new_key.to_string(),
        };
        let line = self.src[..range.start].matches('\n').count() + 1;
        Some(Edit {
            rewrite,
            path: dotted,
            range,
            replacement,
            line,
        })
    }
}

impl Doc<'_> {
    fn skip(&self, rewrite: &str, path: &str, why: &str) {
        self.skipped
            .borrow_mut()
            .push(format!("{rewrite}: `{path}` ({why})"));
    }

    fn key(&self, path: &[String]) -> Option<Range<usize>> {
        self.keys.get(path).cloned()
    }

    fn line_of(&self, pos: usize) -> usize {
        self.src[..pos].matches('\n').count() + 1
    }

    fn line_start(&self, pos: usize) -> usize {
        self.src[..pos].rfind('\n').map_or(0, |i| i + 1)
    }

    fn line_end(&self, pos: usize) -> usize {
        self.src[pos..]
            .find('\n')
            .map_or(self.src.len(), |i| pos + i)
    }

    /// The key at `range` is the first token on its line (a block mapping
    /// key not behind a `- `).
    fn starts_line(&self, range: &Range<usize>) -> bool {
        self.src[self.line_start(range.start)..range.start]
            .chars()
            .all(|c| c == ' ')
    }

    /// Where the value of the key at `range` starts: past the `:` and any
    /// blanks. At a line end (or a comment) when the value is a block.
    fn value_start(&self, range: &Range<usize>) -> usize {
        let b = self.src.as_bytes();
        let mut i = range.end;
        while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
            i += 1;
        }
        if i < b.len() && b[i] == b':' {
            i += 1;
        }
        while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
            i += 1;
        }
        i
    }

    /// The end of a value written on its key's line (a scalar, a quoted
    /// scalar, or a flow collection, which may span lines). Equal to
    /// `start` when the value is a block on the following lines.
    fn inline_value_end(&self, start: usize, in_flow: bool) -> usize {
        let b = self.src.as_bytes();
        if start >= b.len() || b[start] == b'\n' || b[start] == b'#' {
            return start;
        }
        match b[start] {
            b'[' | b'{' => {
                let mut depth = 0usize;
                let mut i = start;
                while i < b.len() {
                    match b[i] {
                        b'[' | b'{' => depth += 1,
                        b']' | b'}' => {
                            depth -= 1;
                            if depth == 0 {
                                return i + 1;
                            }
                        }
                        b'"' | b'\'' => i = quoted_end(b, i) - 1,
                        b'#' if i > 0 && (b[i - 1] == b' ' || b[i - 1] == b'\n') => {
                            i = self.line_end(i) - 1;
                        }
                        _ => {}
                    }
                    i += 1;
                }
                b.len()
            }
            b'"' | b'\'' => quoted_end(b, start),
            _ => {
                let mut i = start;
                while i < b.len() && b[i] != b'\n' {
                    if b[i] == b'#' && b[i - 1] == b' ' {
                        break;
                    }
                    if in_flow && matches!(b[i], b',' | b']' | b'}') {
                        break;
                    }
                    i += 1;
                }
                while i > start && (b[i - 1] == b' ' || b[i - 1] == b'\t') {
                    i -= 1;
                }
                i
            }
        }
    }

    /// The end of the block value of the key at `range`: just past the
    /// newline of the last line indented deeper than the key (or a `- ` item
    /// at the key's own indent). Trailing blank and comment lines are not
    /// part of it.
    fn block_end(&self, range: &Range<usize>) -> usize {
        let col = range.start - self.line_start(range.start);
        let mut end = (self.line_end(range.start) + 1).min(self.src.len());
        let mut at = end;
        while at < self.src.len() {
            let le = self.line_end(at);
            let line = &self.src[at..le];
            let body = line.trim_start_matches(' ');
            let ind = line.len() - body.len();
            let next = (le + 1).min(self.src.len());
            if body.is_empty() || body.starts_with('#') {
                at = next;
                continue;
            }
            if ind > col || (ind == col && (body == "-" || body.starts_with("- "))) {
                end = next;
                at = next;
                continue;
            }
            break;
        }
        end
    }

    /// The indent of the first content line inside the block of the key at
    /// `range`, when it is a block mapping on the following lines.
    fn child_indent(&self, range: &Range<usize>) -> Option<usize> {
        let end = self.block_end(range);
        let mut at = (self.line_end(range.start) + 1).min(self.src.len());
        while at < end {
            let le = self.line_end(at);
            let line = &self.src[at..le];
            let body = line.trim_start_matches(' ');
            if !body.is_empty() && !body.starts_with('#') {
                return Some(line.len() - body.len());
            }
            at = (le + 1).min(self.src.len());
        }
        None
    }

    /// The range that deletes the entry whose key is at `range` from its
    /// mapping: its whole lines in a block mapping, `key: value, ` in a flow
    /// mapping. `None` when neither shape applies.
    fn entry_range(&self, path: &[String]) -> Option<Range<usize>> {
        let r = self.key(path)?;
        if self.flow.contains(path) {
            let b = self.src.as_bytes();
            let ve = self.inline_value_end(self.value_start(&r), true);
            let mut i = ve;
            while i < b.len() && matches!(b[i], b' ' | b'\t' | b'\n') {
                i += 1;
            }
            if i < b.len() && b[i] == b',' {
                i += 1;
                while i < b.len() && matches!(b[i], b' ' | b'\t') {
                    i += 1;
                }
                return Some(r.start..i);
            }
            // The last entry: take the comma before it instead.
            let mut j = r.start;
            while j > 0 && matches!(b[j - 1], b' ' | b'\t' | b'\n') {
                j -= 1;
            }
            if j > 0 && b[j - 1] == b',' {
                return Some(j - 1..ve);
            }
            return Some(r.start..ve);
        }
        if !self.starts_line(&r) {
            return None;
        }
        Some(self.line_start(r.start)..self.block_end(&r))
    }

    fn edit(&self, rewrite: &'static str, path: &str, range: Range<usize>, text: String) -> Edit {
        Edit {
            rewrite,
            path: path.to_string(),
            line: self.line_of(range.start),
            range,
            replacement: text,
        }
    }
}

/// The end (exclusive) of a quoted scalar starting at `start`.
fn quoted_end(b: &[u8], start: usize) -> usize {
    let q = b[start];
    let mut i = start + 1;
    while i < b.len() {
        if q == b'"' && b[i] == b'\\' {
            i += 2;
            continue;
        }
        if b[i] == q {
            if q == b'\'' && i + 1 < b.len() && b[i + 1] == b'\'' {
                i += 2;
                continue;
            }
            return i + 1;
        }
        i += 1;
    }
    b.len()
}

/// A string as a flow-context scalar: plain when that reads back as the
/// same string, double-quoted otherwise.
fn flow_scalar(s: &str) -> String {
    let plain = !s.is_empty()
        && !s.starts_with([
            '-', '?', ':', '&', '*', '!', '|', '>', '\'', '"', '%', '@', '`', ' ',
        ])
        && !s.ends_with(' ')
        && !s.contains([',', '[', ']', '{', '}', '#', '\n'])
        && !s.contains(": ")
        && !matches!(
            s,
            "true" | "false" | "null" | "~" | "yes" | "no" | "on" | "off" | "True" | "False"
        )
        && s.parse::<f64>().is_err();
    if plain {
        s.to_string()
    } else {
        format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
    }
}

fn flow_list(items: &[String]) -> String {
    format!(
        "[{}]",
        items
            .iter()
            .map(|s| flow_scalar(s))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

/// The strings of a scalar or a list of scalars.
fn yaml_strings(v: &Yaml) -> Option<Vec<String>> {
    match v {
        Yaml::Array(a) => a.iter().map(key_str).collect(),
        other => key_str(other).map(|s| vec![s]),
    }
}

/// Every manifest level in the document: the root, and each inline include
/// (recursively), with its key path.
fn manifest_levels(doc: &Doc) -> Vec<(Vec<String>, Yaml)> {
    fn walk(path: Vec<String>, y: &Yaml, out: &mut Vec<(Vec<String>, Yaml)>) {
        out.push((path.clone(), y.clone()));
        if let Some(inc) = y["includes"].as_hash() {
            for (k, v) in inc {
                if let Some(name) = key_str(k)
                    && v.as_hash().is_some()
                    && v["manifest"].is_badvalue()
                {
                    let mut p = path.clone();
                    p.extend(["includes".to_string(), name]);
                    walk(p, v, out);
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(Vec::new(), &doc.yaml, &mut out);
    out
}

fn with(path: &[String], tail: &[&str]) -> Vec<String> {
    let mut p = path.to_vec();
    p.extend(tail.iter().map(|s| s.to_string()));
    p
}

fn key_str(k: &Yaml) -> Option<String> {
    match k {
        Yaml::String(s) => Some(s.clone()),
        Yaml::Integer(i) => Some(i.to_string()),
        Yaml::Real(r) => Some(r.clone()),
        Yaml::Boolean(b) => Some(b.to_string()),
        _ => None,
    }
}

/// G4: a hazard's `reaction:` that names a mode of the same file becomes
/// `enters:`.
fn hazard_reaction_enters(doc: &Doc) -> Vec<Edit> {
    let Some(hazards) = doc.yaml["hazards"].as_hash() else {
        return Vec::new();
    };
    let modes: Vec<String> = doc.yaml["modes"]
        .as_hash()
        .map(|h| h.keys().filter_map(key_str).collect())
        .unwrap_or_default();
    let mut out = Vec::new();
    for (k, v) in hazards {
        let Some(name) = key_str(k) else { continue };
        if !v["enters"].is_badvalue() || !v["leaves"].is_badvalue() {
            continue; // both written: a parse error the checker reports
        }
        let Some(r) = v["reaction"].as_str() else {
            continue;
        };
        if modes.iter().any(|m| m == r)
            && let Some(e) = doc.rename_key(
                "hazard-reaction-enters",
                &["hazards", &name, "reaction"],
                "leaves",
            )
        {
            out.push(e);
        }
    }
    out
}

/// Phase 98 N1: `hazards.<h>.severity` becomes `integrity` and
/// `severity_levels` becomes `integrity_levels`, at every manifest level
/// (the root and each inline include). A level that writes both spellings
/// is refused by the parser and left for a hand edit.
fn severity_integrity(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "severity-integrity";
    let mut out = Vec::new();
    let mut rename = |path: Vec<String>, new_key: &str| {
        let refs: Vec<&str> = path.iter().map(String::as_str).collect();
        out.extend(doc.rename_key(ID, &refs, new_key));
    };
    for (level, y) in manifest_levels(doc) {
        if !y["severity_levels"].is_badvalue() {
            let path = with(&level, &["severity_levels"]);
            if y["integrity_levels"].is_badvalue() {
                rename(path, "integrity_levels");
            } else {
                doc.skip(
                    ID,
                    &path.join("."),
                    "both spellings written: delete one by hand",
                );
            }
        }
        let Some(hazards) = y["hazards"].as_hash() else {
            continue;
        };
        for (k, h) in hazards {
            let Some(name) = key_str(k) else { continue };
            if h["severity"].is_badvalue() {
                continue;
            }
            let path = with(&level, &["hazards", &name, "severity"]);
            if h["integrity"].is_badvalue() {
                rename(path, "integrity");
            } else {
                doc.skip(
                    ID,
                    &path.join("."),
                    "both spellings written: delete one by hand",
                );
            }
        }
    }
    out
}

/// Phase 98: an `acknowledged:` entry naming a renamed rule by its old id
/// names the new one (`rule_names::RENAMED_RULES`). Root level only: an
/// acknowledgement is a root key.
fn rule_id_renamed(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "rule-id-renamed";
    let list_key = if doc.yaml["deviations"].is_badvalue() {
        "acknowledged"
    } else {
        "deviations"
    };
    let Some(list) = doc.yaml[list_key].as_vec() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (i, entry) in list.iter().enumerate() {
        let item = vec![list_key.to_string(), i.to_string()];
        let renames = [
            entry["rule"].as_str().and_then(|r| {
                crate::rule_names::renamed(r)
                    .map(|_| ("rule", r, crate::rule_names::current(r).into_owned()))
            }),
            entry["at"].as_str().and_then(|a| {
                let now = crate::rule_names::current_path(a);
                (now != a).then_some(("at", a, now))
            }),
        ];
        for (key, old, new) in renames.into_iter().flatten() {
            let path = with(&item, &[key]);
            let dotted = path.join(".");
            let Some(&start) = doc.nodes.get(&path) else {
                doc.skip(ID, &dotted, "value token not found");
                continue;
            };
            // The item is a flow mapping when its value opens with `{`.
            let in_flow = doc.flow.contains(&item)
                || doc
                    .nodes
                    .get(&item)
                    .is_some_and(|&p| doc.src[p..].starts_with('{'));
            let end = doc.inline_value_end(start, in_flow);
            let token = &doc.src[start..end];
            if token.trim_matches(|c| c == '"' || c == '\'') != old {
                doc.skip(
                    ID,
                    &dotted,
                    "value spelled in a form the edit does not handle",
                );
                continue;
            }
            let text = match token.chars().next() {
                Some(q @ ('"' | '\'')) => format!("{q}{new}{q}"),
                _ => new,
            };
            out.push(doc.edit(ID, &dotted, start..end, text));
        }
    }
    out
}

/// Rename the key `old` to `new` in each mapping of `maps`, leaving one
/// that writes both for a hand edit (the parser refuses it).
fn rename_in(
    doc: &Doc,
    id: &'static str,
    maps: Vec<(Vec<String>, Yaml)>,
    old: &str,
    new: &str,
) -> Vec<Edit> {
    let mut out = Vec::new();
    for (mpath, m) in maps {
        if m[old].is_badvalue() {
            continue;
        }
        let path = with(&mpath, &[old]);
        if !m[new].is_badvalue() {
            doc.skip(
                id,
                &path.join("."),
                "both spellings written: delete one by hand",
            );
            continue;
        }
        let refs: Vec<&str> = path.iter().map(String::as_str).collect();
        out.extend(doc.rename_key(id, &refs, new));
    }
    out
}

/// Every `nodes.<n>.<side>.<e>` mapping, at every manifest level.
fn endpoint_maps(doc: &Doc, side: &str) -> Vec<(Vec<String>, Yaml)> {
    let mut out = Vec::new();
    for (level, y) in manifest_levels(doc) {
        let Some(nodes) = y["nodes"].as_hash() else {
            continue;
        };
        for (k, n) in nodes {
            let Some(node) = key_str(k) else { continue };
            let Some(eps) = n[side].as_hash() else {
                continue;
            };
            for (ek, e) in eps {
                if let Some(ep) = key_str(ek) {
                    out.push((with(&level, &["nodes", &node, side, &ep]), e.clone()));
                }
            }
        }
    }
    out
}

/// S3 (v0.3.21): every old rate key, at any depth outside
/// `acknowledged:`, is renamed and its number gains `Hz`.
fn rate_units(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "rate-units";
    fn walk(doc: &Doc, path: &mut Vec<String>, y: &Yaml, out: &mut Vec<Edit>) {
        match y {
            Yaml::Hash(h) => {
                for (k, v) in h {
                    let Some(key) = key_str(k) else { continue };
                    if path.is_empty() && (key == "acknowledged" || key == "deviations") {
                        continue;
                    }
                    path.push(key.clone());
                    let new = match key.as_str() {
                        "min_rate_hz" => Some("min_rate"),
                        "max_rate_hz" => Some("max_rate"),
                        "rate_hz" => Some("rate"),
                        _ => None,
                    };
                    match new {
                        Some(new) if !h.contains_key(&Yaml::String(new.to_string())) => {
                            rate_value(doc, path, v, out);
                            let refs: Vec<&str> = path.iter().map(String::as_str).collect();
                            out.extend(doc.rename_key(ID, &refs, new));
                        }
                        Some(_) => doc.skip(
                            ID,
                            &path.join("."),
                            "both spellings written: delete one by hand",
                        ),
                        None => walk(doc, path, v, out),
                    }
                    path.pop();
                }
            }
            Yaml::Array(items) => {
                for (i, item) in items.iter().enumerate() {
                    path.push(i.to_string());
                    walk(doc, path, item, out);
                    path.pop();
                }
            }
            _ => {}
        }
    }
    /// The number at `path` (or at its `value:`, the timer's map form)
    /// gains `Hz`.
    fn rate_value(doc: &Doc, path: &[String], v: &Yaml, out: &mut Vec<Edit>) {
        let (vpath, v) = match v {
            Yaml::Hash(_) => (with(path, &["value"]), &v["value"]),
            _ => (path.to_vec(), v),
        };
        let number = match v {
            Yaml::Real(r) => r.clone(),
            Yaml::Integer(i) => i.to_string(),
            Yaml::String(t) if crate::values::is_reference(t) => return,
            Yaml::BadValue | Yaml::Null => return,
            _ => {
                doc.skip(
                    ID,
                    &vpath.join("."),
                    "the value is not a number: rewrite by hand",
                );
                return;
            }
        };
        let dotted = vpath.join(".");
        let Some(r) = doc.key(&vpath) else {
            doc.skip(ID, &dotted, "key token not found");
            return;
        };
        let vs = doc.value_start(&r);
        let in_flow = doc.flow.contains(&vpath[..vpath.len() - 1])
            || doc.src[..r.start].trim_end().ends_with(['{', ',']);
        let ve = doc.inline_value_end(vs, in_flow);
        if doc.src[vs..ve].trim() != number {
            doc.skip(ID, &dotted, "the value is not written as a plain number");
            return;
        }
        let end = vs + doc.src[vs..ve].trim_end().len();
        out.push(doc.edit(ID, &dotted, vs..end, format!("{number}Hz")));
    }
    let mut out = Vec::new();
    walk(doc, &mut Vec::new(), &doc.yaml, &mut out);
    out
}

/// The key a manifest level writes its event chains under: `event_chains`,
/// or `paths` before v0.3.20.
fn chains_key(level: &Yaml) -> &'static str {
    if level["event_chains"].is_badvalue() && !level["paths"].is_badvalue() {
        "paths"
    } else {
        "event_chains"
    }
}

/// S3 (v0.3.20): a manifest level's `paths:` becomes `event_chains:`, and
/// so does `paths:` at the top of a mode's `overrides:`. A node's `paths:`
/// stays.
fn paths_event_chains(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "paths-event-chains";
    let mut maps = Vec::new();
    for (level, y) in manifest_levels(doc) {
        if let Some(modes) = y["modes"].as_hash() {
            for (k, m) in modes {
                if let Some(name) = key_str(k)
                    && m["overrides"].as_hash().is_some()
                {
                    maps.push((
                        with(&level, &["modes", &name, "overrides"]),
                        m["overrides"].clone(),
                    ));
                }
            }
        }
        maps.push((level, y));
    }
    rename_in(doc, ID, maps, "paths", "event_chains")
}

/// S3 (v0.3.19): `functions:` becomes `capabilities:` at every manifest
/// level.
fn functions_capabilities(doc: &Doc) -> Vec<Edit> {
    let maps = manifest_levels(doc);
    rename_in(
        doc,
        "functions-capabilities",
        maps,
        "functions",
        "capabilities",
    )
}

/// Every `hazards.<h>` mapping, at every manifest level.
fn hazard_maps(doc: &Doc) -> Vec<(Vec<String>, Yaml)> {
    let mut maps = Vec::new();
    for (level, y) in manifest_levels(doc) {
        if let Some(hazards) = y["hazards"].as_hash() {
            for (k, h) in hazards {
                if let Some(name) = key_str(k) {
                    maps.push((with(&level, &["hazards", &name]), h.clone()));
                }
            }
        }
    }
    maps
}

/// Every `nodes.<n>.paths.<p>.safe_state.settle.supervise` mapping, at
/// every manifest level.
fn settle_supervise_maps(doc: &Doc) -> Vec<(Vec<String>, Yaml)> {
    let mut maps = Vec::new();
    for (level, y) in manifest_levels(doc) {
        let Some(nodes) = y["nodes"].as_hash() else {
            continue;
        };
        for (nk, node) in nodes {
            let Some(n) = key_str(nk) else { continue };
            let Some(paths) = node["paths"].as_hash() else {
                continue;
            };
            for (pk, path) in paths {
                let Some(pn) = key_str(pk) else { continue };
                let sv = &path["safe_state"]["settle"]["supervise"];
                if sv.as_hash().is_some() {
                    maps.push((
                        with(
                            &level,
                            &[
                                "nodes",
                                &n,
                                "paths",
                                &pn,
                                "safe_state",
                                "settle",
                                "supervise",
                            ],
                        ),
                        sv.clone(),
                    ));
                }
            }
        }
    }
    maps
}

/// S3 (v0.3.25): a settle's `observes: <node>/<subscriber>` becomes the
/// map's `input`.
fn observes_map(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "observes-map";
    let mut out = Vec::new();
    for (path, sv) in settle_supervise_maps(doc) {
        let Some(input) = sv["observes"].as_str() else {
            continue;
        };
        let kpath = with(&path, &["observes"]);
        let dotted = kpath.join(".");
        let Some(kr) = doc.key(&kpath) else {
            doc.skip(ID, &dotted, "cannot find the key");
            continue;
        };
        let vs = doc.value_start(&kr);
        let ve = doc.inline_value_end(vs, doc.flow.contains(&kpath));
        if ve <= vs {
            doc.skip(ID, &dotted, "a block-form value: rewrite it by hand");
            continue;
        }
        out.push(doc.edit(ID, &dotted, vs..ve, format!("{{ input: {input} }}")));
    }
    out
}

/// S3 (v0.3.25): a response check's `drop:` becomes `decrease:`.
fn early_decrease(doc: &Doc) -> Vec<Edit> {
    let maps = settle_supervise_maps(doc)
        .into_iter()
        .filter(|(_, sv)| sv["early"].as_hash().is_some())
        .map(|(p, sv)| (with(&p, &["early"]), sv["early"].clone()))
        .collect();
    rename_in(doc, "early-decrease", maps, "drop", "decrease")
}

/// S3 (v0.3.19): a hazard's `enters:` becomes `leaves:`.
fn hazard_enters_leaves(doc: &Doc) -> Vec<Edit> {
    rename_in(
        doc,
        "hazard-enters-leaves",
        hazard_maps(doc),
        "enters",
        "leaves",
    )
}

/// S3 (v0.3.19): a client's `reaction:` naming a mode of the same manifest
/// level becomes `enters:`, in `on_timeout`, `on_timeout.then` and
/// `on_rejected`.
fn call_reaction_enters(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "call-reaction-enters";
    let mut out = Vec::new();
    for (level, y) in manifest_levels(doc) {
        let modes: HashSet<String> = y["modes"]
            .as_hash()
            .map(|h| h.keys().filter_map(key_str).collect())
            .unwrap_or_default();
        if modes.is_empty() {
            continue;
        }
        let Some(nodes) = y["nodes"].as_hash() else {
            continue;
        };
        for (k, n) in nodes {
            let Some(node) = key_str(k) else { continue };
            let Some(eps) = n["cli"].as_hash() else {
                continue;
            };
            for (ek, e) in eps {
                let Some(ep) = key_str(ek) else { continue };
                for (tail, m) in [
                    (vec!["on_timeout"], &e["on_timeout"]),
                    (vec!["on_timeout", "then"], &e["on_timeout"]["then"]),
                    (vec!["on_rejected"], &e["on_rejected"]),
                ] {
                    let Some(r) = m["reaction"].as_str() else {
                        continue;
                    };
                    if !modes.contains(r) {
                        continue;
                    }
                    let mut path = with(&level, &["nodes", &node, "cli", &ep]);
                    path.extend(tail.iter().map(|s| s.to_string()));
                    path.push("reaction".to_string());
                    if !m["enters"].is_badvalue() {
                        doc.skip(
                            ID,
                            &path.join("."),
                            "both spellings written: delete one by hand",
                        );
                        continue;
                    }
                    let refs: Vec<&str> = path.iter().map(String::as_str).collect();
                    out.extend(doc.rename_key(ID, &refs, "enters"));
                }
            }
        }
    }
    out
}

/// Phase 98 N6 M2: `hazards.<h>.guards` becomes `monitors`.
fn guards_monitors(doc: &Doc) -> Vec<Edit> {
    let mut maps = Vec::new();
    for (level, y) in manifest_levels(doc) {
        if let Some(hazards) = y["hazards"].as_hash() {
            for (k, h) in hazards {
                if let Some(name) = key_str(k) {
                    maps.push((with(&level, &["hazards", &name]), h.clone()));
                }
            }
        }
    }
    rename_in(doc, "guards-monitors", maps, "guards", "monitors")
}

/// Phase 98 N6 M4: a subscriber's `ingress` becomes `arrival_curve`.
fn ingress_arrival_curve(doc: &Doc) -> Vec<Edit> {
    rename_in(
        doc,
        "ingress-arrival-curve",
        endpoint_maps(doc, "sub"),
        "ingress",
        "arrival_curve",
    )
}

/// Phase 98 N6 M5: a publisher's `on_demand` becomes `aperiodic`, and a
/// path's `trigger: spontaneous` becomes `trigger: aperiodic`.
fn aperiodic(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "aperiodic";
    let mut out = rename_in(doc, ID, endpoint_maps(doc, "pub"), "on_demand", "aperiodic");
    for (level, y) in manifest_levels(doc) {
        let ck = chains_key(&y);
        let mut maps: Vec<(Vec<String>, Yaml)> = vec![(with(&level, &[ck]), y[ck].clone())];
        if let Some(nodes) = y["nodes"].as_hash() {
            for (k, v) in nodes {
                if let Some(n) = key_str(k) {
                    maps.push((with(&level, &["nodes", &n, "paths"]), v["paths"].clone()));
                }
            }
        }
        for (mpath, paths) in maps {
            let Some(paths) = paths.as_hash() else {
                continue;
            };
            for (k, p) in paths {
                let Some(name) = key_str(k) else { continue };
                if p["trigger"].as_str() != Some("spontaneous") {
                    continue;
                }
                let item = with(&mpath, &[&name]);
                let path = with(&item, &["trigger"]);
                let dotted = path.join(".");
                let Some(&start) = doc.nodes.get(&path) else {
                    doc.skip(ID, &dotted, "value token not found");
                    continue;
                };
                let in_flow = doc.flow.contains(&item)
                    || doc
                        .nodes
                        .get(&item)
                        .is_some_and(|&p| doc.src[p..].starts_with('{'));
                let end = doc.inline_value_end(start, in_flow);
                let token = &doc.src[start..end];
                if token.trim_matches(|c| c == '"' || c == '\'') != "spontaneous" {
                    doc.skip(
                        ID,
                        &dotted,
                        "value spelled in a form the edit does not handle",
                    );
                    continue;
                }
                let text = match token.chars().next() {
                    Some(q @ ('"' | '\'')) => format!("{q}aperiodic{q}"),
                    _ => "aperiodic".to_string(),
                };
                out.push(doc.edit(ID, &dotted, start..end, text));
            }
        }
    }
    out
}

/// Phase 98 S4: `modes.<m>.window` becomes `min_dwell`, at every manifest
/// level. A mode that writes both is refused by the parser and left.
fn window_min_dwell(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "window-min-dwell";
    let mut out = Vec::new();
    for (level, y) in manifest_levels(doc) {
        let Some(modes) = y["modes"].as_hash() else {
            continue;
        };
        for (k, m) in modes {
            let Some(name) = key_str(k) else { continue };
            if m["window"].is_badvalue() {
                continue;
            }
            let path = with(&level, &["modes", &name, "window"]);
            if !m["min_dwell"].is_badvalue() {
                doc.skip(
                    ID,
                    &path.join("."),
                    "both spellings written: delete one by hand",
                );
                continue;
            }
            let refs: Vec<&str> = path.iter().map(String::as_str).collect();
            out.extend(doc.rename_key(ID, &refs, "min_dwell"));
        }
    }
    out
}

/// G4: `modes.<m>.exit.on` becomes `exit.holds`.
fn exit_on_holds(doc: &Doc) -> Vec<Edit> {
    let Some(modes) = doc.yaml["modes"].as_hash() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (k, v) in modes {
        let Some(name) = key_str(k) else { continue };
        let exit = &v["exit"];
        if exit.as_hash().is_none() || exit["on"].is_badvalue() || !exit["holds"].is_badvalue() {
            continue;
        }
        if let Some(e) = doc.rename_key("exit-on-holds", &["modes", &name, "exit", "on"], "holds") {
            out.push(e);
        }
    }
    out
}

/// G3: a path's legacy `input:` list becomes `trigger: { input: [...] }`.
/// Beside a written `trigger:` the list is deleted: the parser already
/// requires it to agree with a `trigger: { input }`, and beside any other
/// trigger it is read by nothing.
fn path_input_trigger(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "path-input-trigger";
    let mut out = Vec::new();
    for (level, y) in manifest_levels(doc) {
        let ck = chains_key(&y);
        let mut maps: Vec<(Vec<String>, Yaml)> = vec![(with(&level, &[ck]), y[ck].clone())];
        if let Some(nodes) = y["nodes"].as_hash() {
            for (k, v) in nodes {
                if let Some(n) = key_str(k) {
                    maps.push((with(&level, &["nodes", &n, "paths"]), v["paths"].clone()));
                }
            }
        }
        for (mpath, paths) in maps {
            let Some(paths) = paths.as_hash() else {
                continue;
            };
            for (k, p) in paths {
                let Some(name) = key_str(k) else { continue };
                if p["input"].is_badvalue() {
                    continue;
                }
                let kpath = with(&mpath, &[&name, "input"]);
                let dotted = kpath.join(".");
                let Some(r) = doc.key(&kpath) else {
                    doc.skip(ID, &dotted, "key token not found");
                    continue;
                };
                if !p["trigger"].is_badvalue() {
                    match doc.entry_range(&kpath) {
                        Some(del) => out.push(doc.edit(ID, &dotted, del, String::new())),
                        None => doc.skip(
                            ID,
                            &dotted,
                            "cannot delete the legacy list beside `trigger:`",
                        ),
                    }
                    continue;
                }
                let Some(items) = yaml_strings(&p["input"]).filter(|i| !i.is_empty()) else {
                    doc.skip(
                        ID,
                        &dotted,
                        "an empty or non-scalar list: delete it by hand",
                    );
                    continue;
                };
                let in_flow = doc.flow.contains(&kpath);
                let vs = doc.value_start(&r);
                let ve = doc.inline_value_end(vs, in_flow);
                if ve > vs {
                    let text = &doc.src[vs..ve];
                    let list = if text.starts_with('[') {
                        text.to_string()
                    } else {
                        format!("[{text}]")
                    };
                    out.push(doc.edit(
                        ID,
                        &dotted,
                        r.start..ve,
                        format!("trigger: {{ input: {list} }}"),
                    ));
                } else if !in_flow && doc.starts_line(&r) {
                    // A block list: the items become a flow list on the key's line.
                    let mut end = doc.block_end(&r);
                    if end > 0 && doc.src.as_bytes()[end - 1] == b'\n' {
                        end -= 1;
                    }
                    out.push(doc.edit(
                        ID,
                        &dotted,
                        r.start..end,
                        format!("trigger: {{ input: {} }}", flow_list(&items)),
                    ));
                } else {
                    doc.skip(
                        ID,
                        &dotted,
                        "a value shape the textual edit does not handle",
                    );
                }
            }
        }
    }
    out
}

/// G3: the `external_topics:` section moves under `topics:`. Without a
/// `topics:` section the section key is renamed and each entry's `side:`
/// becomes `external:`. Otherwise each entry is appended to the `topics:`
/// block (re-indented), or, when that topic is already there, `external:`
/// (and a `type:` the topic lacks) is added to it; the section is then
/// deleted. Anything else is left for a hand edit, the whole section at
/// once, so a half-moved section is never written.
fn external_topics_to_topics(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "external-topics-to-topics";
    let mut out = Vec::new();
    for (level, y) in manifest_levels(doc) {
        let Some(ext) = y["external_topics"].as_hash() else {
            continue;
        };
        let spath = with(&level, &["external_topics"]);
        let sdot = spath.join(".");
        let Some(sr) = doc.key(&spath) else {
            doc.skip(ID, &sdot, "key token not found");
            continue;
        };
        if ext.is_empty() {
            match doc.entry_range(&spath) {
                Some(del) => out.push(doc.edit(ID, &sdot, del, String::new())),
                None => doc.skip(ID, &sdot, "cannot delete the empty section"),
            }
            continue;
        }
        let names: Vec<String> = ext.keys().filter_map(key_str).collect();
        // `side:` -> `external:` inside each entry, as edits on the source.
        let side_edits = || -> Option<Vec<(Range<usize>, &'static str)>> {
            let mut v = Vec::new();
            for n in &names {
                let sp = with(&spath, &[n, "side"]);
                let e = &y["external_topics"][n.as_str()];
                if !e["side"].is_badvalue() {
                    if !e["external"].is_badvalue() {
                        return None; // both spellings: renaming would duplicate a key
                    }
                    let r = doc.key(&sp)?;
                    let tok = &doc.src[r.clone()];
                    v.push((
                        r,
                        if tok.starts_with('"') {
                            "\"external\""
                        } else if tok.starts_with('\'') {
                            "'external'"
                        } else {
                            "external"
                        },
                    ));
                }
            }
            Some(v)
        };
        let Some(sides) = side_edits() else {
            doc.skip(
                ID,
                &sdot,
                "an entry writing both `side:` and `external:`, or a `side:` key token not found",
            );
            continue;
        };
        let topics = &y["topics"];
        // A topic must have a type; an external entry need not. An entry
        // with none moves only into a topic that has one.
        let untyped: Vec<&String> = names
            .iter()
            .filter(|n| {
                key_str(&y["external_topics"][n.as_str()]["type"]).is_none()
                    && topics.as_hash().is_none_or(|th| {
                        !th.keys().filter_map(key_str).any(|t| {
                            t == **n
                                || (level.is_empty()
                                    && t.trim_start_matches('/') == n.trim_start_matches('/'))
                        })
                    })
            })
            .collect();
        if !untyped.is_empty() {
            doc.skip(
                ID,
                &sdot,
                &format!(
                    "{} states no `type:`, which a topic needs: add it, then migrate",
                    untyped
                        .iter()
                        .map(|n| format!("`{n}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            );
            continue;
        }
        if topics.is_badvalue() {
            // No `topics:` here: the section becomes it.
            let tok = &doc.src[sr.clone()];
            let rep = if tok.starts_with('"') {
                "\"topics\""
            } else if tok.starts_with('\'') {
                "'topics'"
            } else {
                "topics"
            };
            out.push(doc.edit(ID, &sdot, sr.clone(), rep.to_string()));
            for (r, t) in sides {
                out.push(doc.edit(ID, &sdot, r, t.to_string()));
            }
            continue;
        }
        let tpath = with(&level, &["topics"]);
        let (Some(tr), Some(th)) = (doc.key(&tpath), topics.as_hash()) else {
            doc.skip(ID, &sdot, "`topics:` is not a mapping");
            continue;
        };
        if doc.flow.contains(&spath)
            || doc.flow.contains(&tpath)
            || !doc.starts_line(&sr)
            || !doc.starts_line(&tr)
        {
            doc.skip(ID, &sdot, "a flow-style section: move it by hand");
            continue;
        }
        let Some(tind) = doc.child_indent(&tr) else {
            doc.skip(ID, &sdot, "`topics:` has no block entries");
            continue;
        };
        // `x` and `/x` name one topic at the root namespace.
        let same = |a: &str, b: &str| {
            a == b || (level.is_empty() && a.trim_start_matches('/') == b.trim_start_matches('/'))
        };
        let mut edits = Vec::new();
        let mut appended = String::new();
        let mut ok = true;
        for n in &names {
            let e = &y["external_topics"][n.as_str()];
            let side = if e["side"].is_badvalue() {
                &e["external"]
            } else {
                &e["side"]
            };
            let Some(side) = key_str(side) else {
                ok = false;
                break;
            };
            let existing = th.keys().filter_map(key_str).find(|t| same(t, n));
            if let Some(t) = existing {
                let tv = &topics[t.as_str()];
                let tk = with(&tpath, &[&t]);
                let Some(tkr) = doc.key(&tk) else {
                    ok = false;
                    break;
                };
                if !tv["external"].is_badvalue()
                    && key_str(&tv["external"]).as_deref() != Some(side.as_str())
                {
                    ok = false; // two sides: by hand
                    break;
                }
                if !e["qos"].is_badvalue() {
                    ok = false; // merging a QoS block: by hand
                    break;
                }
                let mut add = Vec::new();
                if tv["external"].is_badvalue() {
                    add.push(format!("external: {side}"));
                }
                if let Some(ty) = key_str(&e["type"]) {
                    match key_str(&tv["type"]) {
                        Some(tt) if tt == ty => {}
                        Some(_) => {
                            ok = false; // the checker's `consistency` error: by hand
                            break;
                        }
                        None => add.push(format!("type: {}", flow_scalar(&ty))),
                    }
                }
                if add.is_empty() {
                    continue;
                }
                if doc.flow.contains(&with(&tk, &["type"])) || tv.as_hash().is_none() {
                    // `t: { ... }` or `t: {}` on one line: insert after the brace.
                    let vs = doc.value_start(&tkr);
                    if doc.src.as_bytes().get(vs) != Some(&b'{') {
                        ok = false;
                        break;
                    }
                    let empty = tv.as_hash().is_some_and(|h| h.is_empty());
                    let text = if empty {
                        format!(" {} ", add.join(", "))
                    } else {
                        format!(" {},", add.join(", "))
                    };
                    edits.push(doc.edit(ID, &sdot, vs + 1..vs + 1, text));
                } else {
                    let Some(ci) = doc.child_indent(&tkr) else {
                        ok = false;
                        break;
                    };
                    let at = (doc.line_end(tkr.start) + 1).min(doc.src.len());
                    let pad = " ".repeat(ci);
                    let text: String = add.iter().map(|a| format!("{pad}{a}\n")).collect();
                    edits.push(doc.edit(ID, &sdot, at..at, text));
                }
            } else {
                // Move the entry's lines under `topics:`.
                let ep = with(&spath, &[n]);
                let (Some(er), Some(range)) = (doc.key(&ep), doc.entry_range(&ep)) else {
                    ok = false;
                    break;
                };
                let eind = er.start - doc.line_start(er.start);
                let mut text = String::new();
                let mut at = range.start;
                for (r, t) in sides.iter().filter(|(r, _)| range.contains(&r.start)) {
                    text.push_str(&doc.src[at..r.start]);
                    text.push_str(t);
                    at = r.end;
                }
                text.push_str(&doc.src[at..range.end]);
                for line in text.split_inclusive('\n') {
                    let body = line.trim_start_matches(' ');
                    let ind = line.len() - body.len();
                    if body.trim().is_empty() {
                        appended.push_str(line.trim_start_matches(' '));
                    } else if ind >= eind {
                        appended.push_str(&" ".repeat(tind + ind - eind));
                        appended.push_str(body);
                    } else {
                        appended.push_str(line);
                    }
                }
                if !appended.ends_with('\n') {
                    appended.push('\n');
                }
            }
        }
        if !ok {
            doc.skip(ID, &sdot, "an entry that cannot be moved mechanically (two sides, two types, a QoS to merge, or a flow-style entry): move it by hand");
            continue;
        }
        let Some(del) = doc.entry_range(&spath) else {
            doc.skip(ID, &sdot, "cannot delete the section");
            continue;
        };
        if !appended.is_empty() {
            let at = doc.block_end(&tr);
            let mut text = appended;
            if at > 0 && doc.src.as_bytes()[at - 1] != b'\n' {
                text.insert(0, '\n');
            }
            edits.push(doc.edit(ID, &sdot, at..at, text));
        }
        // A blank line that separated the section from what follows goes too.
        let mut del = del;
        let b = doc.src.as_bytes();
        if del.end < b.len() && b[del.end] == b'\n' && (del.start == 0 || b[del.start - 1] == b'\n')
        {
            let before_blank = del.start >= 2 && b[del.start - 2] == b'\n';
            if before_blank {
                del.end += 1;
            }
        }
        edits.push(doc.edit(ID, &sdot, del, String::new()));
        out.extend(edits);
    }
    out
}

impl Doc<'_> {
    /// The value text of the key at `path` when it is written on the key's
    /// line (a scalar or a flow collection).
    fn inline_value(&self, path: &[String]) -> Option<String> {
        let r = self.key(path)?;
        let vs = self.value_start(&r);
        let ve = self.inline_value_end(vs, self.flow.contains(path));
        (ve > vs).then(|| self.src[vs..ve].to_string())
    }

    /// An insertion that adds `entry` (`key: value`) to the mapping whose
    /// key is at `path`: before the closing brace of a flow mapping, or as
    /// a new last line of a block mapping. `None` when the value has
    /// neither shape (a null value, a block mapping with no entries).
    fn add_entry(&self, path: &[String], entry: &str) -> Option<(usize, String)> {
        let r = self.key(path)?;
        let vs = self.value_start(&r);
        let b = self.src.as_bytes();
        if b.get(vs) == Some(&b'{') {
            let ve = self.inline_value_end(vs, true);
            let mut j = ve - 1; // the closing brace
            while j > vs + 1 && matches!(b[j - 1], b' ' | b'\t' | b'\n') {
                j -= 1;
            }
            return Some(if j == vs + 1 {
                (vs + 1, format!(" {entry} "))
            } else {
                (j, format!(", {entry}"))
            });
        }
        if vs < b.len() && b[vs] != b'\n' && b[vs] != b'#' {
            return None; // a scalar
        }
        if !self.starts_line(&r) {
            return None;
        }
        let ci = self.child_indent(&r)?;
        let at = self.block_end(&r);
        let mut text = format!("{}{entry}\n", " ".repeat(ci));
        if at > 0 && b[at - 1] != b'\n' {
            text.insert(0, '\n');
        }
        Some((at, text))
    }
}

/// A YAML value in flow style: what a moved block value is written as.
fn flow_value(v: &Yaml) -> Option<String> {
    match v {
        Yaml::Hash(h) => {
            let mut parts = Vec::new();
            for (k, v) in h {
                parts.push(format!("{}: {}", flow_scalar(&key_str(k)?), flow_value(v)?));
            }
            Some(format!("{{ {} }}", parts.join(", ")))
        }
        Yaml::Array(a) => Some(format!(
            "[{}]",
            a.iter()
                .map(flow_value)
                .collect::<Option<Vec<_>>>()?
                .join(", ")
        )),
        Yaml::String(s) => Some(flow_scalar(s)),
        other => key_str(other),
    }
}

/// play_launch phase 104 S1: a path's `tolerance:` is the same quantity as
/// `sync.max_interval`, so it folds into an existing `sync:`. Only there:
/// writing a `sync:` where none was changes the derived rate (the SUM of
/// the inputs becomes their MIN), which no rewrite may do silently.
fn tolerance_sync(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "tolerance-sync";
    let mut out = Vec::new();
    for (level, y) in manifest_levels(doc) {
        let Some(nodes) = y["nodes"].as_hash() else {
            continue;
        };
        for (nk, node) in nodes {
            let Some(nname) = key_str(nk) else { continue };
            let Some(paths) = node["paths"].as_hash() else {
                continue;
            };
            for (pk, p) in paths {
                let Some(pname) = key_str(pk) else { continue };
                if p["tolerance"].is_badvalue() {
                    continue;
                }
                let ppath = with(&level, &["nodes", &nname, "paths", &pname]);
                let kpath = with(&ppath, &["tolerance"]);
                let dotted = kpath.join(".");
                let Some(value) = doc.inline_value(&kpath) else {
                    doc.skip(ID, &dotted, "a block-form value: move it by hand");
                    continue;
                };
                if p["sync"].is_badvalue() {
                    doc.skip(
                        ID,
                        &dotted,
                        &format!(
                            "the path has no `sync:`, so no synchroniser waits and the key \
                             bounded nothing. If it does synchronise, add `sync: {{ policy: \
                             approximate, max_interval: {value} }}` (its derived output rate \
                             becomes the MIN of its inputs, not their SUM); otherwise delete it"
                        ),
                    );
                    continue;
                }
                let spath = with(&ppath, &["sync"]);
                let mut mine = Vec::new();
                if p["sync"]["max_interval"].is_badvalue() {
                    match doc.add_entry(&spath, &format!("max_interval: {value}")) {
                        Some((at, text)) => mine.push(doc.edit(ID, &dotted, at..at, text)),
                        None => {
                            doc.skip(ID, &dotted, "`sync:` takes no entry here: move it by hand");
                            continue;
                        }
                    }
                } else {
                    let mi = doc.inline_value(&with(&spath, &["max_interval"]));
                    if mi.as_deref().map(str::trim) != Some(value.trim()) {
                        doc.skip(
                            ID,
                            &dotted,
                            &format!(
                                "`sync.max_interval` is {} and `tolerance` is {value}: one \
                                 quantity, two numbers. Keep the one that is right and delete \
                                 `tolerance`",
                                mi.unwrap_or_else(|| "written in block form".to_string())
                            ),
                        );
                        continue;
                    }
                }
                let Some(del) = doc.entry_range(&kpath) else {
                    doc.skip(ID, &dotted, "cannot delete the key");
                    continue;
                };
                mine.push(doc.edit(ID, &dotted, del, String::new()));
                out.extend(mine);
            }
        }
    }
    out
}

/// play_launch phase 107 A4 (v0.3.31): a timer's `param: <p>` beside a
/// written rate becomes `rate: $(param <p>) Hz`, and `period_param: <p>`
/// becomes `period: $(param <p>) s` in place of the rate.
fn timer_param_read(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "timer-param-read";
    let mut out = Vec::new();
    for (level, y) in manifest_levels(doc) {
        let Some(nodes) = y["nodes"].as_hash() else {
            continue;
        };
        for (nk, node) in nodes {
            let Some(nname) = key_str(nk) else { continue };
            let Some(paths) = node["paths"].as_hash() else {
                continue;
            };
            for (pk, p) in paths {
                let Some(pname) = key_str(pk) else { continue };
                let timer = &p["trigger"]["timer"];
                let (old_key, new_key, unit) = if !timer["param"].is_badvalue() {
                    ("param", "rate", "Hz")
                } else if !timer["period_param"].is_badvalue() {
                    ("period_param", "period", "s")
                } else {
                    continue;
                };
                let tpath = with(
                    &level,
                    &["nodes", &nname, "paths", &pname, "trigger", "timer"],
                );
                let kpath = with(&tpath, &[old_key]);
                let dotted = kpath.join(".");
                let Some(param) = key_str(&timer[old_key]) else {
                    doc.skip(
                        ID,
                        &dotted,
                        "the parameter is not a plain name: rewrite by hand",
                    );
                    continue;
                };
                let read = format!("$(param {param}) {unit}");
                let rpath = with(&tpath, &["rate"]);
                let mut mine = Vec::new();
                match &timer["rate"] {
                    Yaml::String(t) if crate::values::is_reference(t) => {
                        if new_key != "rate" || t.trim() != read {
                            doc.skip(
                                ID,
                                &dotted,
                                "the rate already reads the launch tree, and not this parameter: \
                                 keep one and delete the other by hand",
                            );
                            continue;
                        }
                    }
                    Yaml::String(_) => {
                        let Some(r) = doc.key(&rpath) else {
                            doc.skip(ID, &dotted, "key token not found");
                            continue;
                        };
                        let vs = doc.value_start(&r);
                        let in_flow = doc.flow.contains(&rpath)
                            || doc.src[..r.start].trim_end().ends_with(['{', ',']);
                        let ve = doc.inline_value_end(vs, in_flow);
                        let end = vs + doc.src[vs..ve].trim_end().len();
                        if end <= vs {
                            doc.skip(
                                ID,
                                &dotted,
                                "the rate is not written inline: rewrite by hand",
                            );
                            continue;
                        }
                        if new_key != "rate" {
                            let refs: Vec<&str> = rpath.iter().map(String::as_str).collect();
                            let Some(e) = doc.rename_key(ID, &refs, new_key) else {
                                continue;
                            };
                            mine.push(e);
                        }
                        mine.push(doc.edit(ID, &dotted, vs..end, read.clone()));
                    }
                    _ => {
                        doc.skip(
                            ID,
                            &dotted,
                            "the rate is not a plain frequency (the `{ value, source }` form, or \
                             absent): rewrite by hand",
                        );
                        continue;
                    }
                }
                let Some(del) = doc.entry_range(&kpath) else {
                    doc.skip(ID, &dotted, "cannot delete the key");
                    continue;
                };
                mine.push(doc.edit(ID, &dotted, del, String::new()));
                out.extend(mine);
            }
        }
    }
    out
}

/// The containers whose keys are names an author chose, not schema keys: a
/// key directly under one of them is never a `drop:` or a `miss:`.
const NAMED_CONTAINERS: &[&str] = &[
    "nodes",
    "topics",
    "services",
    "actions",
    "event_chains",
    "paths",
    "modes",
    "hazards",
    "capabilities",
    "sub",
    "pub",
    "srv",
    "cli",
    "links",
    "includes",
    "args",
    "let",
    "terms",
];

/// Every mapping written under the schema key `name`, at any depth outside
/// the root's deviation list, with the key's path.
fn maps_named(doc: &Doc, name: &str) -> Vec<(Vec<String>, Yaml)> {
    fn walk(path: &mut Vec<String>, y: &Yaml, name: &str, out: &mut Vec<(Vec<String>, Yaml)>) {
        match y {
            Yaml::Hash(h) => {
                let named = path
                    .last()
                    .is_some_and(|p| NAMED_CONTAINERS.contains(&p.as_str()));
                for (k, v) in h {
                    let Some(key) = key_str(k) else { continue };
                    if path.is_empty() && (key == "acknowledged" || key == "deviations") {
                        continue;
                    }
                    path.push(key.clone());
                    if !named && key == name && v.as_hash().is_some() {
                        out.push((path.clone(), v.clone()));
                    }
                    walk(path, v, name, out);
                    path.pop();
                }
            }
            Yaml::Array(items) => {
                for (i, item) in items.iter().enumerate() {
                    path.push(i.to_string());
                    walk(path, item, name, out);
                    path.pop();
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(&mut Vec::new(), &doc.yaml, name, &mut out);
    out
}

/// play_launch phase 107 B (v0.3.32): an input's `min_interarrival` moves
/// under its `arrival_curve:`, which it creates when there is none.
fn min_interarrival_arrival_curve(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "min-interarrival-arrival-curve";
    let mut out = Vec::new();
    for side in ["sub", "srv"] {
        for (path, ep) in endpoint_maps(doc, side) {
            if ep["min_interarrival"].is_badvalue() {
                continue;
            }
            let kpath = with(&path, &["min_interarrival"]);
            let dotted = kpath.join(".");
            let Some(value) = doc.inline_value(&kpath) else {
                doc.skip(
                    ID,
                    &dotted,
                    "the value is not written inline: move it by hand",
                );
                continue;
            };
            let value = value.trim().to_string();
            let curve = &ep["arrival_curve"];
            if curve.is_badvalue() {
                let refs: Vec<&str> = kpath.iter().map(String::as_str).collect();
                let Some(k) = doc.rename_key(ID, &refs, "arrival_curve") else {
                    continue;
                };
                let Some(r) = doc.key(&kpath) else { continue };
                let vs = doc.value_start(&r);
                let in_flow = doc.flow.contains(&kpath);
                let ve = doc.inline_value_end(vs, in_flow);
                out.push(k);
                out.push(doc.edit(
                    ID,
                    &dotted,
                    vs..ve,
                    format!("{{ min_interarrival: {value} }}"),
                ));
                continue;
            }
            if curve.as_hash().is_none() || !curve["min_interarrival"].is_badvalue() {
                doc.skip(
                    ID,
                    &dotted,
                    "`arrival_curve:` already states `min_interarrival` or is not a mapping: \
                     reconcile by hand",
                );
                continue;
            }
            let cpath = with(&path, &["arrival_curve"]);
            let Some((at, text)) = doc.add_entry(&cpath, &format!("min_interarrival: {value}"))
            else {
                doc.skip(ID, &dotted, "`arrival_curve:` is not a mapping to add to");
                continue;
            };
            let Some(del) = doc.entry_range(&kpath) else {
                doc.skip(ID, &dotted, "cannot delete the key");
                continue;
            };
            out.push(doc.edit(ID, &dotted, at..at, text));
            out.push(doc.edit(ID, &dotted, del, String::new()));
        }
    }
    out
}

/// play_launch phase 107 N1 (v0.3.32): `max_count:`/`tolerate:` `"N / W"`
/// becomes `max: N, in: W`, and a miss's `consecutive:` becomes
/// `max_consecutive:`.
fn weakly_hard_shape(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "weakly-hard-shape";
    let mut out = Vec::new();
    // A `drop:` is refused since v0.3.48 and deleted whole by
    // `topic-drop-max-outage` / `chain-drop-removed`.
    for (block, old) in [("miss", "tolerate")] {
        let maps = maps_named(doc, block);
        for (mpath, m) in &maps {
            if m[old].is_badvalue() {
                continue;
            }
            // A node path's `drop:` is refused, and `node-path-drop-topic`
            // moves it whole; the next pass rewrites it where it lands.
            let n = mpath.len();
            if n >= 5 && mpath[n - 3] == "paths" && mpath[n - 5] == "nodes" && block == "drop" {
                continue;
            }
            let kpath = with(mpath, &[old]);
            let dotted = kpath.join(".");
            if !m["max"].is_badvalue() || !m["in"].is_badvalue() {
                doc.skip(ID, &dotted, "both spellings written: delete one by hand");
                continue;
            }
            let Some(count) = key_str(&m[old]).and_then(|t| t.parse::<crate::DropCount>().ok())
            else {
                doc.skip(ID, &dotted, "the value is not `N / W`: rewrite by hand");
                continue;
            };
            let Some(r) = doc.key(&kpath) else {
                doc.skip(ID, &dotted, "key token not found");
                continue;
            };
            let in_flow = doc.flow.contains(&kpath);
            let vs = doc.value_start(&r);
            let ve = doc.inline_value_end(vs, in_flow);
            if ve <= vs {
                doc.skip(
                    ID,
                    &dotted,
                    "the value is not written inline: rewrite by hand",
                );
                continue;
            }
            let text = if in_flow {
                format!("max: {}, in: {}", count.n, count.w)
            } else if doc.starts_line(&r) {
                let col = r.start - doc.line_start(r.start);
                format!("max: {}\n{}in: {}", count.n, " ".repeat(col), count.w)
            } else {
                doc.skip(
                    ID,
                    &dotted,
                    "the key is not on a line of its own: rewrite by hand",
                );
                continue;
            };
            out.push(doc.edit(ID, &dotted, r.start..ve, text));
        }
        if block == "miss" {
            out.extend(rename_in(doc, ID, maps, "consecutive", "max_consecutive"));
        }
    }
    out
}

/// play_launch phase 107 N2 (v0.3.32): a hazard's `detection:` is `fdti:`.
fn detection_fdti(doc: &Doc) -> Vec<Edit> {
    rename_in(doc, "detection-fdti", hazard_maps(doc), "detection", "fdti")
}

/// play_launch phase 107 N3 (v0.3.32): `acknowledged:` is `deviations:`.
fn acknowledged_deviations(doc: &Doc) -> Vec<Edit> {
    rename_in(
        doc,
        "acknowledged-deviations",
        vec![(Vec::new(), doc.yaml.clone())],
        "acknowledged",
        "deviations",
    )
}

/// play_launch phase 107 N4 (v0.3.32): an independence requirement's
/// `not_sharing:` is `coupling_factors:`.
fn not_sharing_coupling_factors(doc: &Doc) -> Vec<Edit> {
    let mut maps = Vec::new();
    for (level, y) in manifest_levels(doc) {
        if let Some(items) = y["independence"].as_vec() {
            for (i, item) in items.iter().enumerate() {
                maps.push((
                    with(&level, &["independence", &i.to_string()]),
                    item.clone(),
                ));
            }
        }
    }
    rename_in(
        doc,
        "not-sharing-coupling-factors",
        maps,
        "not_sharing",
        "coupling_factors",
    )
}

/// Every endpoint mapping of every side.
fn all_endpoint_maps(doc: &Doc) -> Vec<(Vec<String>, Yaml)> {
    ["sub", "pub", "cli", "srv"]
        .into_iter()
        .flat_map(|side| endpoint_maps(doc, side))
        .collect()
}

/// Every `modes.<m>` mapping at every manifest level, and the next level
/// of each level in that level's `fallback:` lists.
fn mode_maps(doc: &Doc) -> Vec<(Vec<String>, String, Yaml, Vec<String>)> {
    let mut out = Vec::new();
    for (level, y) in manifest_levels(doc) {
        let Some(modes) = y["modes"].as_hash() else {
            continue;
        };
        let mut next: HashMap<String, Vec<String>> = HashMap::new();
        for (_, m) in modes {
            if let Some(fb) = yaml_strings(&m["fallback"]) {
                for w in fb.windows(2) {
                    let n = next.entry(w[0].clone()).or_default();
                    if !n.contains(&w[1]) {
                        n.push(w[1].clone());
                    }
                }
            }
        }
        for (k, m) in modes {
            if let Some(name) = key_str(k) {
                let n = next.get(&name).cloned().unwrap_or_default();
                out.push((with(&level, &["modes", &name]), name, m.clone(), n));
            }
        }
    }
    out
}

/// The entry at `kpath` rewritten as `new_key: value`: the key and an
/// inline value, or the key's whole lines when its value is a block.
fn replace_entry(
    doc: &Doc,
    id: &'static str,
    kpath: &[String],
    new_key: &str,
    value: &str,
) -> Option<Edit> {
    let dotted = kpath.join(".");
    let Some(r) = doc.key(kpath) else {
        doc.skip(id, &dotted, "key token not found");
        return None;
    };
    let vs = doc.value_start(&r);
    let ve = doc.inline_value_end(vs, doc.flow.contains(kpath));
    if ve > vs {
        return Some(doc.edit(id, &dotted, r.start..ve, format!("{new_key}: {value}")));
    }
    if !doc.starts_line(&r) {
        doc.skip(
            id,
            &dotted,
            "the key is not on a line of its own: rewrite by hand",
        );
        return None;
    }
    let ind = r.start - doc.line_start(r.start);
    Some(doc.edit(
        id,
        &dotted,
        doc.line_start(r.start)..doc.block_end(&r),
        format!("{}{new_key}: {value}\n", " ".repeat(ind)),
    ))
}

/// play_launch phase 107 D (v0.3.33): `min_dwell:` is `dwell: { min, max,
/// param, source }`. Every value keeps the text it was written with.
fn min_dwell_dwell(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "min-dwell-dwell";
    let mut out = Vec::new();
    for (mpath, _, m, _) in mode_maps(doc) {
        let v = &m["min_dwell"];
        if v.is_badvalue() {
            continue;
        }
        let kpath = with(&mpath, &["min_dwell"]);
        let dotted = kpath.join(".");
        if !m["dwell"].is_badvalue() {
            doc.skip(ID, &dotted, "`dwell:` is written too: delete one by hand");
            continue;
        }
        let text = |tail: &[&str]| doc.inline_value(&with(&kpath, tail));
        let value = if v.as_hash().is_some() {
            let mut parts = Vec::new();
            let d = &v["duration"];
            if d.as_hash().is_some() {
                let (Some(min), Some(max)) =
                    (text(&["duration", "min"]), text(&["duration", "max"]))
                else {
                    doc.skip(
                        ID,
                        &dotted,
                        "the range is not written inline: rewrite by hand",
                    );
                    continue;
                };
                parts.push(format!("min: {}", min.trim()));
                parts.push(format!("max: {}", max.trim()));
            } else if let Some(dur) = text(&["duration"]) {
                parts.push(format!("min: {}", dur.trim()));
            } else {
                doc.skip(
                    ID,
                    &dotted,
                    "the duration is not written inline: rewrite by hand",
                );
                continue;
            }
            let mut inline = true;
            for k in ["param", "source"] {
                if v[k].is_badvalue() {
                    continue;
                }
                match text(&[k]) {
                    Some(t) => parts.push(format!("{k}: {}", t.trim())),
                    None => inline = false,
                }
            }
            if !inline {
                doc.skip(
                    ID,
                    &dotted,
                    "a value is not written inline: rewrite by hand",
                );
                continue;
            }
            format!("{{ {} }}", parts.join(", "))
        } else {
            let Some(t) = doc.inline_value(&kpath) else {
                doc.skip(
                    ID,
                    &dotted,
                    "the value is not written inline: rewrite by hand",
                );
                continue;
            };
            format!("{{ min: {} }}", t.trim())
        };
        out.extend(replace_entry(doc, ID, &kpath, "dwell", &value));
    }
    out
}

/// play_launch phase 107 D (v0.3.33): `exit:` and `advance:` are the
/// transitions of `transitions:`, each `{ to, guard: { holds } }`. An
/// advance's `to` is the level's next level in the file's fallback lists.
fn exit_advance_transitions(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "exit-advance-transitions";
    let mut out = Vec::new();
    for (mpath, _, m, next) in mode_maps(doc) {
        let (has_exit, has_adv) = (!m["exit"].is_badvalue(), !m["advance"].is_badvalue());
        if !has_exit && !has_adv {
            continue;
        }
        let first = if has_exit { "exit" } else { "advance" };
        let dotted = with(&mpath, &[first]).join(".");
        if has_exit && !m["exit"]["on"].is_badvalue() {
            continue; // `exit-on-holds` first; the next pass takes it
        }
        if !m["transitions"].is_badvalue() {
            doc.skip(ID, &dotted, "`transitions:` is written too: merge by hand");
            continue;
        }
        let text = |tail: &[&str]| doc.inline_value(&with(&mpath, tail));
        let mut items = Vec::new();
        if has_exit {
            let (Some(holds), Some(to)) = (text(&["exit", "holds"]), text(&["exit", "to"])) else {
                doc.skip(
                    ID,
                    &dotted,
                    "the exit is not written inline: rewrite by hand",
                );
                continue;
            };
            if key_str(&m["exit"]["to"]).is_some_and(|t| next.contains(&t)) {
                doc.skip(
                    ID,
                    &dotted,
                    "the exit names the level's next level, which a transition reads as \
                     leaving the dwell early: rewrite by hand",
                );
                continue;
            }
            items.push(format!(
                "{{ to: {}, guard: {{ holds: {} }} }}",
                to.trim(),
                holds.trim()
            ));
        }
        if has_adv {
            let adv = with(&mpath, &["advance"]).join(".");
            let Some(holds) = text(&["advance", "holds"]) else {
                doc.skip(
                    ID,
                    &adv,
                    "the advance is not written inline: rewrite by hand",
                );
                continue;
            };
            let [to] = next.as_slice() else {
                doc.skip(
                    ID,
                    &adv,
                    "the level's next level is not one name in this file's `fallback:` lists: \
                     write the transition's `to:` by hand",
                );
                continue;
            };
            items.push(format!(
                "{{ to: {}, guard: {{ holds: {} }} }}",
                flow_scalar(to),
                holds.trim()
            ));
        }
        let Some(e) = replace_entry(
            doc,
            ID,
            &with(&mpath, &[first]),
            "transitions",
            &format!("[{}]", items.join(", ")),
        ) else {
            continue;
        };
        out.push(e);
        if has_exit && has_adv {
            let apath = with(&mpath, &["advance"]);
            let Some(del) = doc.entry_range(&apath) else {
                doc.skip(ID, &apath.join("."), "cannot delete the key");
                out.pop();
                continue;
            };
            out.push(doc.edit(ID, &apath.join("."), del, String::new()));
        }
    }
    out
}

/// play_launch phase 107 D (v0.3.33): `requires_lost: [c]` is an item
/// `{ lost: c }` of `requires:`.
fn requires_lost_requires(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "requires-lost-requires";
    let mut out = Vec::new();
    for (mpath, _, m, _) in mode_maps(doc) {
        let rl = &m["requires_lost"];
        if rl.is_badvalue() {
            continue;
        }
        let lpath = with(&mpath, &["requires_lost"]);
        let dotted = lpath.join(".");
        let Some(names) = yaml_strings(rl) else {
            doc.skip(
                ID,
                &dotted,
                "not a name or a list of names: rewrite by hand",
            );
            continue;
        };
        let lost = names
            .iter()
            .map(|n| format!("{{ lost: {} }}", flow_scalar(n)))
            .collect::<Vec<_>>()
            .join(", ");
        if m["requires"].is_badvalue() {
            out.extend(replace_entry(
                doc,
                ID,
                &lpath,
                "requires",
                &format!("[{lost}]"),
            ));
            continue;
        }
        let rpath = with(&mpath, &["requires"]);
        let Some(r) = doc.key(&rpath) else {
            doc.skip(ID, &dotted, "key token not found");
            continue;
        };
        let vs = doc.value_start(&r);
        let ve = doc.inline_value_end(vs, doc.flow.contains(&rpath));
        if ve <= vs {
            doc.skip(
                ID,
                &dotted,
                "`requires:` is a block list: move the names by hand",
            );
            continue;
        }
        let b = doc.src.as_bytes();
        let add = if b[vs] == b'[' {
            let mut j = ve - 1; // the closing bracket
            while j > vs + 1 && matches!(b[j - 1], b' ' | b'\t' | b'\n') {
                j -= 1;
            }
            if j == vs + 1 {
                doc.edit(ID, &dotted, vs + 1..ve - 1, lost.clone())
            } else {
                doc.edit(ID, &dotted, j..j, format!(", {lost}"))
            }
        } else {
            let t = doc.src[vs..ve].to_string();
            doc.edit(ID, &dotted, vs..ve, format!("[{t}, {lost}]"))
        };
        let Some(del) = doc.entry_range(&lpath) else {
            doc.skip(ID, &dotted, "cannot delete the key");
            continue;
        };
        out.push(add);
        out.push(doc.edit(ID, &dotted, del, String::new()));
    }
    out
}

/// play_launch phase 107 N5 (v0.3.32): `on_violation:` is
/// `fault_reaction:`.
fn on_violation_fault_reaction(doc: &Doc) -> Vec<Edit> {
    rename_in(
        doc,
        "on-violation-fault-reaction",
        all_endpoint_maps(doc),
        "on_violation",
        "fault_reaction",
    )
}

/// play_launch phase 107 N6 (v0.3.32): an input's `state:` is `sampled:`.
fn state_sampled(doc: &Doc) -> Vec<Edit> {
    rename_in(
        doc,
        "state-sampled",
        all_endpoint_maps(doc),
        "state",
        "sampled",
    )
}

/// play_launch phase 107 A1 (v0.3.31): a subscriber's or a server's
/// `budget`/`budget_period` is a reservation, which belongs in the target's
/// platform file (since v0.3.35 under `realization.nodes.<n>.reservations`).
/// Reported once per input with the entry to write, never written.
fn contract_reservation(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "contract-reservation";
    fn scalar(y: &Yaml) -> String {
        match y {
            Yaml::String(s) | Yaml::Real(s) => s.clone(),
            Yaml::Integer(i) => i.to_string(),
            _ => "<as written>".to_string(),
        }
    }
    for side in ["sub", "srv"] {
        for (path, ep) in endpoint_maps(doc, side) {
            let (budget, period) = (&ep["budget"], &ep["budget_period"]);
            if budget.is_badvalue() && period.is_badvalue() {
                continue;
            }
            let n = path.len();
            let (node, name) = (&path[n - 3], &path[n - 1]);
            let entry = format!(
                "realization: {{ nodes: {{ {node}: {{ reservations: {{ {side}.{name}: {{ budget: {}, period: {} }} }} }} }} }}",
                scalar(budget),
                scalar(period)
            );
            doc.skip(
                ID,
                &path.join("."),
                &format!(
                    "a reservation for one input is the target's platform file's: write \
                     `{entry}` in each target's platform file by hand, then delete \
                     `budget`/`budget_period` here"
                ),
            );
        }
    }
    Vec::new()
}

/// play_launch phase 107 C: a detection mechanism, a supervision's
/// mechanism, `early` and `resume`, and a miss's `action` are how a target
/// realizes the contract, which belongs in that target's platform file.
///
/// The contract refuses them since v0.3.36, so each is deleted here, and the
/// entry it becomes is returned in [`Migration::platform`] for the caller to
/// write into each target's platform file ([`merge_platform_entries`]), or
/// to print: the contract does not say which targets there are. A target
/// whose platform file states none of them is reported by the checker as
/// `realization-unstated`, so a deletion nobody carries over is not silent.
/// Register K27 (v0.3.42): a contract's root `version` is read by nothing
/// (`rlm:` superseded it), so it is deleted.
fn manifest_version(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "manifest-version";
    let path = vec!["version".to_string()];
    if doc.yaml["version"].is_badvalue() {
        return Vec::new();
    }
    match doc.entry_range(&path) {
        Some(range) => vec![doc.edit(ID, "version", range, String::new())],
        None => {
            doc.skip(ID, "version", "cannot locate the key: delete it by hand");
            Vec::new()
        }
    }
}

fn contract_realization(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "contract-realization";
    /// Where the key at `path` (relative to one manifest level) goes in a
    /// platform file, or `None` when it is not a realization.
    fn target(path: &[String]) -> Option<Vec<String>> {
        let p: Vec<&str> = path.iter().map(String::as_str).collect();
        let n = p.len();
        let last = *p.last()?;
        let v = |xs: &[&str]| -> Vec<String> {
            std::iter::once("realization")
                .chain(xs.iter().copied())
                .map(str::to_string)
                .collect()
        };
        // `.. nodes.<n>.sub.<e>.fault_reaction.mechanism`
        if n >= 6
            && last == "mechanism"
            && matches!(p[n - 2], "fault_reaction" | "on_violation")
            && p[n - 6] == "nodes"
            && p[n - 4] == "sub"
        {
            return Some(v(&[
                "nodes",
                p[n - 5],
                "fault_reaction",
                p[n - 3],
                "mechanism",
            ]));
        }
        // `.. miss.action` under a path
        if last == "action" && n >= 2 && p[n - 2] == "miss" {
            if n >= 6 && p[n - 6] == "nodes" && p[n - 4] == "paths" {
                return Some(v(&["nodes", p[n - 5], "deadline_policy", p[n - 3]]));
            }
            if n == 4 && matches!(p[0], "event_chains" | "paths") {
                return Some(v(&["event_chains", p[1], "deadline_policy"]));
            }
            return None;
        }
        // `.. <bound>.supervise.{mechanism,early,resume}`
        if matches!(last, "mechanism" | "early" | "resume") && n >= 2 && p[n - 2] == "supervise" {
            let bound = &p[..n - 2];
            let key = bound.get(2..).map(|b| b.join("."))?;
            if bound.len() >= 4 && bound[0] == "nodes" && bound[2] == "paths" {
                return Some(v(&["nodes", bound[1], "supervise", &key, last]));
            }
            if bound.len() >= 3 && matches!(bound[0], "event_chains" | "paths") {
                return Some(v(&["event_chains", bound[1], "supervise", &key, last]));
            }
        }
        None
    }
    fn walk(
        level: &[String],
        path: &mut Vec<String>,
        y: &Yaml,
        found: &mut Vec<(Vec<String>, Vec<String>, Yaml)>,
    ) {
        let Some(h) = y.as_hash() else { return };
        for (k, v) in h {
            let Some(key) = key_str(k) else { continue };
            if path.is_empty() && matches!(key.as_str(), "acknowledged" | "deviations" | "includes")
            {
                continue;
            }
            path.push(key);
            if let Some(at) = target(path) {
                let mut full = level.to_vec();
                full.extend(path.iter().cloned());
                found.push((full, at, v.clone()));
            } else {
                walk(level, path, v, found);
            }
            path.pop();
        }
    }
    let mut found = Vec::new();
    for (level, y) in manifest_levels(doc) {
        walk(&level, &mut Vec::new(), &y, &mut found);
    }
    if found.is_empty() {
        return Vec::new();
    }
    // Group the deletions by the mapping that holds them: a flow mapping is
    // rewritten whole (two deletions in one would overlap), and a mapping
    // left empty is deleted with its key.
    let mut by_parent: Vec<(Vec<String>, Vec<String>)> = Vec::new();
    for (full, _, _) in &found {
        let parent = full[..full.len() - 1].to_vec();
        let child = full[full.len() - 1].clone();
        match by_parent.iter_mut().find(|(p, _)| *p == parent) {
            Some((_, cs)) => cs.push(child),
            None => by_parent.push((parent, vec![child])),
        }
    }
    let mut edits = Vec::new();
    let mut ok: HashSet<Vec<String>> = HashSet::new();
    for (parent, gone) in &by_parent {
        let node = yaml_at(&doc.yaml, parent);
        let Some(h) = node.and_then(Yaml::as_hash) else {
            continue;
        };
        let keep: Vec<String> = h
            .keys()
            .filter_map(key_str)
            .filter(|k| !gone.contains(k))
            .collect();
        let dotted = |c: &str| {
            let mut p = parent.clone();
            p.push(c.to_string());
            p.join(".")
        };
        let mut done = |edit: Option<Edit>| match edit {
            Some(e) => {
                edits.push(e);
                for c in gone {
                    let mut p = parent.clone();
                    p.push(c.clone());
                    ok.insert(p);
                }
            }
            None => {
                for c in gone {
                    doc.skip(
                        ID,
                        &dotted(c),
                        "its mapping's layout is not one migrate edits",
                    );
                }
            }
        };
        if keep.is_empty() {
            // The mapping holds nothing else: delete it with its key.
            done(
                doc.entry_range(parent)
                    .map(|r| doc.edit(ID, &parent.join("."), r, String::new())),
            );
            continue;
        }
        let first_child = {
            let mut p = parent.clone();
            p.push(gone[0].clone());
            p
        };
        if doc.flow.contains(&first_child) {
            // Rewrite the flow mapping from the source text of what stays.
            let Some(pr) = doc.key(parent) else {
                done(None);
                continue;
            };
            let vs = doc.value_start(&pr);
            let ve = doc.inline_value_end(vs, doc.flow.contains(parent));
            let mut parts = Vec::new();
            for k in &keep {
                let mut p = parent.clone();
                p.push(k.clone());
                let Some(kr) = doc.key(&p) else {
                    parts.clear();
                    break;
                };
                let end = doc.inline_value_end(doc.value_start(&kr), true);
                parts.push(doc.src[kr.start..end].to_string());
            }
            if parts.len() != keep.len() {
                done(None);
                continue;
            }
            done(Some(doc.edit(
                ID,
                &parent.join("."),
                vs..ve,
                format!("{{ {} }}", parts.join(", ")),
            )));
        } else {
            // A block mapping: each entry's own lines.
            let mut these = Vec::new();
            for c in gone {
                let mut p = parent.clone();
                p.push(c.clone());
                match doc.entry_range(&p) {
                    Some(r) => these.push(doc.edit(ID, &p.join("."), r, String::new())),
                    None => {
                        these.clear();
                        break;
                    }
                }
            }
            if these.len() == gone.len() {
                for c in gone {
                    let mut p = parent.clone();
                    p.push(c.clone());
                    ok.insert(p);
                }
                edits.extend(these);
            } else {
                done(None);
            }
        }
    }
    for (full, at, value) in found {
        if ok.contains(&full) {
            doc.platform.borrow_mut().push(PlatformEntry {
                rewrite: ID,
                contract_path: full.join("."),
                at,
                value,
            });
        }
    }
    edits
}

/// The node at `path` under `y` (mapping keys only).
fn yaml_at<'y>(y: &'y Yaml, path: &[String]) -> Option<&'y Yaml> {
    let mut cur = y;
    for seg in path {
        let h = cur.as_hash()?;
        cur = h
            .iter()
            .find(|(k, _)| key_str(k).as_deref() == Some(seg))
            .map(|(_, v)| v)?;
    }
    Some(cur)
}

/// One entry a rewrite moved out of a contract and into the target's
/// platform file (`contract-realization`).
#[derive(Debug, Clone, PartialEq)]
pub struct PlatformEntry {
    pub rewrite: &'static str,
    /// Where it was in the contract.
    pub contract_path: String,
    /// Where it goes in a platform file, from the root
    /// (`realization.nodes.<n>.fault_reaction.<e>.mechanism`).
    pub at: Vec<String>,
    /// Its value as the contract wrote it.
    pub value: Yaml,
}

impl PlatformEntry {
    /// The entry as one line of YAML a user can paste:
    /// `realization: { nodes: { h: { ... } } }`.
    pub fn as_flow(&self) -> String {
        let mut out = flow_yaml(&self.value);
        for seg in self.at.iter().rev() {
            out = format!("{{ {}: {out} }}", flow_scalar(seg));
        }
        out.trim_start_matches("{ ")
            .strip_suffix(" }")
            .unwrap_or(&out)
            .to_string()
    }
}

/// A YAML value as flow text.
fn flow_yaml(y: &Yaml) -> String {
    match y {
        Yaml::String(s) => flow_scalar(s),
        Yaml::Real(s) => s.clone(),
        Yaml::Integer(i) => i.to_string(),
        Yaml::Boolean(b) => b.to_string(),
        Yaml::Null => "null".to_string(),
        Yaml::Array(a) => format!(
            "[{}]",
            a.iter().map(flow_yaml).collect::<Vec<_>>().join(", ")
        ),
        Yaml::Hash(h) => format!(
            "{{ {} }}",
            h.iter()
                .map(|(k, v)| format!("{}: {}", flow_yaml(k), flow_yaml(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        _ => "null".to_string(),
    }
}

/// Write `entries` into a platform file's text: each goes under its
/// `realization:` path. An entry already there with the same value is left
/// as it is; one there with a different value is a conflict, and then
/// nothing is written (`Err` names each). The `realization:` section is
/// rendered again in block style, so a comment inside it is not kept, and
/// the rest of the file is untouched. Returns the new text and whether it
/// changed.
pub fn merge_platform_entries(
    platform_src: &str,
    entries: &[PlatformEntry],
) -> Result<(String, bool), MigrateError> {
    let docs = YamlLoader::load_from_str(platform_src)
        .map_err(|e| MigrateError(format!("the platform file is not YAML: {e}")))?;
    let root = docs.into_iter().next().unwrap_or(Yaml::Null);
    if !matches!(root, Yaml::Hash(_) | Yaml::Null) {
        return Err(MigrateError("the platform file is not a mapping".into()));
    }
    let mut section = root["realization"].clone();
    if section.is_badvalue() || section.is_null() {
        section = Yaml::Hash(Default::default());
    }
    let before = section.clone();
    let mut conflicts = Vec::new();
    for e in entries {
        let Some(("realization", rest)) = e.at.split_first().map(|(h, t)| (h.as_str(), t)) else {
            continue;
        };
        let mut cur = &mut section;
        for (i, seg) in rest.iter().enumerate() {
            let Yaml::Hash(h) = cur else {
                conflicts.push(format!(
                    "{}: not a mapping in the platform file",
                    e.at.join(".")
                ));
                break;
            };
            let k = Yaml::String(seg.clone());
            if i + 1 == rest.len() {
                match h.get(&k) {
                    Some(old) if flow_yaml(old) != flow_yaml(&e.value) => conflicts.push(format!(
                        "{} is {} in the platform file and {} in the contract",
                        e.at.join("."),
                        flow_yaml(old),
                        flow_yaml(&e.value)
                    )),
                    Some(_) => {}
                    None => {
                        h.insert(k, e.value.clone());
                    }
                }
                break;
            }
            cur = h.entry(k).or_insert_with(|| Yaml::Hash(Default::default()));
        }
    }
    if !conflicts.is_empty() {
        return Err(MigrateError(format!(
            "nothing written: {}",
            conflicts.join("; ")
        )));
    }
    if section == before {
        return Ok((platform_src.to_string(), false));
    }
    let mut block = String::from("realization:\n");
    block_yaml(&section, 1, &mut block);
    let idx = key_index(platform_src);
    let doc = Doc {
        src: platform_src,
        yaml: root,
        keys: idx.keys,
        flow: idx.flow,
        nodes: idx.nodes,
        skipped: Default::default(),
        platform: Default::default(),
    };
    let path = vec!["realization".to_string()];
    let out = match doc.key(&path) {
        Some(r) if doc.starts_line(&r) => {
            let start = doc.line_start(r.start);
            let end = doc.block_end(&r);
            format!("{}{block}{}", &platform_src[..start], &platform_src[end..])
        }
        Some(_) => {
            return Err(MigrateError(
                "the platform file's `realization:` is not a top-level block key".into(),
            ));
        }
        None => {
            let mut s = platform_src.to_string();
            if !s.is_empty() && !s.ends_with('\n') {
                s.push('\n');
            }
            s.push_str(&block);
            s
        }
    };
    Ok((out, true))
}

/// A mapping as block YAML at `depth` (two spaces each), leaves in flow.
fn block_yaml(y: &Yaml, depth: usize, out: &mut String) {
    let Yaml::Hash(h) = y else { return };
    let pad = "  ".repeat(depth);
    for (k, v) in h {
        match v {
            Yaml::Hash(inner) if !inner.is_empty() => {
                out.push_str(&format!("{pad}{}:\n", flow_yaml(k)));
                block_yaml(v, depth + 1, out);
            }
            _ => out.push_str(&format!("{pad}{}: {}\n", flow_yaml(k), flow_yaml(v))),
        }
    }
}

/// Register K11/K12 (v0.3.37): an observation is a fact of the target the
/// run was on, and a contract is read for every target. A bound's
/// `source: { measured: ... }` and a timer's `jitter` are reported with the
/// platform-file `measured:` entry to write; the bound keeps its number as
/// the designed value. Never written: the contract does not name the target.
/// rlm #108: whether a link's ends agree on the time is a bound the target
/// states (`measured.<target>.clock_offset.<link>`), not a flag in the
/// contract. `migrate` cannot invent the bound, so `clock: synced` is
/// reported with the entry to write and left as it is (deprecated since
/// v0.3.42).
fn link_clock_offset(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "link-clock-offset";
    let Some(links) = doc.yaml["links"].as_hash() else {
        return Vec::new();
    };
    for (k, v) in links {
        let Some(link) = key_str(k) else { continue };
        if v["clock"].as_str() == Some("synced") {
            doc.skip(
                ID,
                &format!("links.{link}.clock"),
                &format!(
                    "a flag cannot say how far the clocks differ: state `measured: {{ <target>: \
                     {{ clock_offset: {{ {link}: {{ max: <bound>, source: measured, n: <samples>, \
                     run: <how> }} }} }} }}` in each target's platform file"
                ),
            );
        }
    }
    Vec::new()
}

fn contract_measured(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "contract-measured";
    fn scalar(y: &Yaml) -> String {
        match y {
            Yaml::String(s) | Yaml::Real(s) => s.clone(),
            Yaml::Integer(i) => i.to_string(),
            _ => "<as written>".to_string(),
        }
    }
    fn observed(m: &Yaml) -> String {
        let mut parts = vec![format!("max: {}", scalar(&m["max"]))];
        if !m["n"].is_badvalue() {
            parts.push(format!("n: {}", scalar(&m["n"])));
        }
        if !m["run"].is_badvalue() {
            parts.push(format!("run: {}", scalar(&m["run"])));
        }
        format!("{{ {} }}", parts.join(", "))
    }
    fn entry(p: &[&str], v: &Yaml) -> Option<String> {
        let n = p.len();
        let last = *p.last()?;
        if last == "jitter" && n == 7 && p[0] == "nodes" && p[2] == "paths" && p[4] == "trigger" {
            return Some(format!(
                "measured: {{ timers: {{ {}/{}: {{ jitter: {} }} }} }}",
                p[1],
                p[3],
                scalar(v)
            ));
        }
        if last != "source" || v["measured"].is_badvalue() {
            return None;
        }
        let m = &v["measured"];
        let obs = if m["terms"].is_badvalue() {
            observed(m)
        } else {
            "<one entry per term>".to_string()
        };
        let at = &p[..n - 1];
        Some(match at {
            ["links", l, "max_transport"] => format!("measured: {{ links: {{ {l}: {obs} }} }}"),
            ["nodes", node, "paths", path, "max_latency"] => {
                format!("measured: {{ paths: {{ {node}/{path}: {obs} }} }}")
            }
            // A sample's age at the take is its hop latency (v0.3.48).
            ["nodes", node, "sub", ep, "max_age" | "max_latency"] => {
                format!("measured: {{ ages: {{ {node}/{ep}: {obs} }} }}")
            }
            _ => format!(
                "a record of the runs beside the platform file (no `measured:` key holds `{}`)",
                at.join(".")
            ),
        })
    }
    fn walk(doc: &Doc, level: &[String], path: &mut Vec<String>, y: &Yaml) {
        let Some(h) = y.as_hash() else { return };
        for (k, v) in h {
            let Some(key) = key_str(k) else { continue };
            if path.is_empty() && matches!(key.as_str(), "acknowledged" | "deviations" | "includes")
            {
                continue;
            }
            path.push(key);
            let p: Vec<&str> = path.iter().map(String::as_str).collect();
            if let Some(e) = entry(&p, v) {
                let mut full = level.to_vec();
                full.extend(path.iter().cloned());
                doc.skip(
                    ID,
                    &full.join("."),
                    &format!(
                        "an observation is a fact of the target the run was on: write `{e}` \
                         in that target's platform file by hand, then delete it here (a \
                         bound keeps its number as the designed value)"
                    ),
                );
            }
            walk(doc, level, path, v);
            path.pop();
        }
    }
    for (level, y) in manifest_levels(doc) {
        walk(doc, &level, &mut Vec::new(), &y);
    }
    Vec::new()
}

/// A link name derived from `base`, not yet taken in `taken`.
fn fresh_link_name(base: &str, taken: &mut HashSet<String>) -> String {
    let base: String = base
        .trim_start_matches('/')
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let mut name = base.clone();
    let mut i = 2;
    while taken.contains(&name) {
        name = format!("{base}_{i}");
        i += 1;
    }
    taken.insert(name.clone());
    name
}

/// G3 and play_launch phase 104 S1: a transport is stated through a link.
///
/// A topic's `max_transport:` (refused since v0.3.15) becomes one link,
/// named after the topic, that each subscriber the topic lists names when
/// it states no transport of its own: exactly what the topic-level value
/// meant. Every listed subscriber must be declared in the same file, or the
/// topic is left for a hand edit. A subscriber's own `max_transport:`
/// (deprecated since v0.3.16) becomes a link of its own, `<node>_<ep>`, and
/// the key becomes `link:`; so does a client's (deprecated since v0.3.24),
/// whose link is its request leg's. A service's value is reported, not
/// rewritten. Both go in one rewrite because both add to the
/// level's one `links:` mapping, and two insertions at one place overlap.
fn max_transport_links(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "max-transport-link";
    let mut out = Vec::new();
    for (level, y) in manifest_levels(doc) {
        let mut taken: HashSet<String> = y["links"]
            .as_hash()
            .map(|h| h.keys().filter_map(key_str).collect())
            .unwrap_or_default();
        // (link name, value text, the dotted path it came from)
        let mut links: Vec<(String, String, String)> = Vec::new();
        let mut edits = Vec::new();

        // A topic's value: one link, named on each listed subscriber.
        if let Some(topics) = y["topics"].as_hash() {
            for (k, t) in topics {
                let Some(tname) = key_str(k) else { continue };
                if t["max_transport"].is_badvalue() {
                    continue;
                }
                let kpath = with(&level, &["topics", &tname, "max_transport"]);
                let dotted = kpath.join(".");
                let Some(value) = doc.inline_value(&kpath) else {
                    doc.skip(ID, &dotted, "a block-form value: move it by hand");
                    continue;
                };
                let subs = yaml_strings(&t["sub"]).unwrap_or_default();
                if subs.is_empty() {
                    doc.skip(
                        ID,
                        &dotted,
                        &format!(
                            "`{tname}` lists no subscriber in this file: the value applies to \
                             subscribers declared in another contract of the launch (or to \
                             none). Write `links.<name>: {{ max_transport: {value} }}`, name it \
                             with `link: <name>` on each of them, then delete this key"
                        ),
                    );
                    continue;
                }
                let mut name: Option<String> = None;
                let mut mine = Vec::new();
                let mut why: Option<String> = None;
                for sref in &subs {
                    let Some((node, ep)) = sref.rsplit_once('/') else {
                        why = Some(format!("`{sref}` is not `<node>/<endpoint>`"));
                        break;
                    };
                    let props = &y["nodes"][node]["sub"][ep];
                    if y["nodes"][node]["sub"].as_hash().is_none() || props.is_badvalue() {
                        why = Some(format!(
                            "subscriber `{sref}` is not declared under `nodes.{node}.sub` in \
                             this file (another contract, or a list-form `sub:`)"
                        ));
                        break;
                    }
                    if !props["max_transport"].is_badvalue() || !props["link"].is_badvalue() {
                        continue; // its own value wins, as it did
                    }
                    let lname = name
                        .get_or_insert_with(|| fresh_link_name(&tname, &mut taken))
                        .clone();
                    let epath = with(&level, &["nodes", node, "sub", ep]);
                    match doc.add_entry(&epath, &format!("link: {lname}")) {
                        Some((at, text)) => mine.push(doc.edit(ID, &dotted, at..at, text)),
                        None => {
                            why = Some(format!(
                                "subscriber `{sref}` has no mapping to add the key to (a null \
                                 value): write it as `{ep}: {{ link: <name> }}`"
                            ));
                            break;
                        }
                    }
                }
                if let Some(why) = why {
                    if let Some(n) = name {
                        taken.remove(&n);
                    }
                    doc.skip(ID, &dotted, &why);
                    continue;
                }
                let Some(del) = doc.entry_range(&kpath) else {
                    doc.skip(ID, &dotted, "cannot delete the topic's key");
                    continue;
                };
                mine.push(doc.edit(ID, &dotted, del, String::new()));
                if let Some(n) = name {
                    links.push((n, value, dotted));
                }
                edits.extend(mine);
            }
        }

        // A service's value (deprecated since v0.3.24): its clients may be
        // declared anywhere in the launch, so it is left for a hand edit.
        if let Some(services) = y["services"].as_hash() {
            for (k, sv) in services {
                let Some(sname) = key_str(k) else { continue };
                if sv["max_transport"].is_badvalue() {
                    continue;
                }
                let dotted = with(&level, &["services", &sname, "max_transport"]).join(".");
                doc.skip(
                    ID,
                    &dotted,
                    "a service's transport is its clients': write `links.<name>: { \
                     max_transport: <d> }`, name it with `link: <name>` on each client of the \
                     service, then delete this key",
                );
            }
        }

        // A subscriber's or (since v0.3.24) a client's own value: a link of
        // its own.
        if let Some(nodes) = y["nodes"].as_hash() {
            for (nk, node) in nodes {
                let Some(nname) = key_str(nk) else { continue };
                for side in ["sub", "cli"] {
                    let Some(subs) = node[side].as_hash() else {
                        continue;
                    };
                    for (ek, props) in subs {
                        let Some(ep) = key_str(ek) else { continue };
                        if props["max_transport"].is_badvalue() || !props["link"].is_badvalue() {
                            continue; // none, or both (refused by the parser)
                        }
                        let kpath = with(&level, &["nodes", &nname, side, &ep, "max_transport"]);
                        let dotted = kpath.join(".");
                        let (Some(kr), Some(value)) = (doc.key(&kpath), doc.inline_value(&kpath))
                        else {
                            doc.skip(
                                ID,
                                &dotted,
                                "a block-form value: move it into a link by hand",
                            );
                            continue;
                        };
                        let vs = doc.value_start(&kr);
                        let ve = doc.inline_value_end(vs, doc.flow.contains(&kpath));
                        let lname = fresh_link_name(&format!("{nname}_{ep}"), &mut taken);
                        edits.push(doc.edit(ID, &dotted, kr, "link".to_string()));
                        edits.push(doc.edit(ID, &dotted, vs..ve, lname.clone()));
                        links.push((lname, value, dotted));
                    }
                }
            }
        }

        if links.is_empty() {
            out.extend(edits);
            continue;
        }
        let entries: Vec<String> = links
            .iter()
            .map(|(n, v, _)| format!("{n}: {{ max_transport: {v} }}"))
            .collect();
        let at_dotted = links[0].2.clone();
        let lpath = with(&level, &["links"]);
        let insertion = if y["links"].as_hash().is_some() {
            let mut first: Option<usize> = None;
            let mut text = String::new();
            for e in &entries {
                match doc.add_entry(&lpath, e) {
                    Some((at, t))
                        if first.is_none_or(|f| f == at)
                            && !(t.starts_with(' ') && t.ends_with(' ')) =>
                    {
                        first = Some(at);
                        text.push_str(&t);
                    }
                    _ => {
                        first = None;
                        break;
                    }
                }
            }
            first.map(|at| (at, text))
        } else if level.is_empty() {
            let b = doc.src.as_bytes();
            let mut text = String::new();
            if !b.is_empty() && b[b.len() - 1] != b'\n' {
                text.push('\n');
            }
            text.push_str("\nlinks:\n");
            for e in &entries {
                text.push_str(&format!("  {e}\n"));
            }
            Some((b.len(), text))
        } else {
            doc.add_entry(&level, &format!("links: {{ {} }}", entries.join(", ")))
        };
        let Some((at, text)) = insertion else {
            for (_, _, d) in &links {
                doc.skip(
                    ID,
                    d,
                    "the level's `links:` cannot take an entry (an empty flow mapping, or no \
                     block entries): write the link by hand",
                );
            }
            continue;
        };
        edits.push(doc.edit(ID, &at_dotted, at..at, text));
        out.extend(edits);
    }
    out
}

/// G3: a node path's `drop:` (read by nothing) moves to the topic its one
/// output publishes, where the rate rule, the loss detector and the
/// runtime drop monitor read it.
fn node_path_drop_topic(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "node-path-drop-topic";
    let mut out = Vec::new();
    for (level, y) in manifest_levels(doc) {
        let Some(nodes) = y["nodes"].as_hash() else {
            continue;
        };
        for (nk, nv) in nodes {
            let Some(node) = key_str(nk) else { continue };
            let Some(paths) = nv["paths"].as_hash() else {
                continue;
            };
            for (pk, p) in paths {
                let Some(pname) = key_str(pk) else { continue };
                if p["drop"].is_badvalue() {
                    continue;
                }
                let kpath = with(&level, &["nodes", &node, "paths", &pname, "drop"]);
                let dotted = kpath.join(".");
                let outputs = yaml_strings(&p["output"]).unwrap_or_default();
                if outputs.len() != 1 {
                    doc.skip(
                        ID,
                        &dotted,
                        &if outputs.is_empty() {
                            "the path has no output: delete it, or state the loss on the topic \
                             that drops by hand"
                                .to_string()
                        } else {
                            format!(
                                "the path has {} outputs ({}): state the loss on the topic of \
                                 the output that drops (`topics.<t>.drop`) by hand",
                                outputs.len(),
                                outputs.join(", ")
                            )
                        },
                    );
                    continue;
                }
                let ep_ref = format!("{node}/{}", outputs[0]);
                let carriers: Vec<String> = y["topics"]
                    .as_hash()
                    .map(|th| {
                        th.iter()
                            .filter(|(_, tv)| {
                                yaml_strings(&tv["pub"]).is_some_and(|ps| ps.contains(&ep_ref))
                            })
                            .filter_map(|(tk, _)| key_str(tk))
                            .collect()
                    })
                    .unwrap_or_default();
                let [topic] = carriers.as_slice() else {
                    doc.skip(
                        ID,
                        &dotted,
                        &format!(
                            "{} topic(s) of this file list `{ep_ref}` under `pub:`: state the \
                             loss on the topic it publishes by hand",
                            carriers.len()
                        ),
                    );
                    continue;
                };
                let tv = &y["topics"][topic.as_str()];
                let Some(del) = doc.entry_range(&kpath) else {
                    doc.skip(ID, &dotted, "cannot delete the path's key");
                    continue;
                };
                if !tv["drop"].is_badvalue() {
                    if tv["drop"] == p["drop"] {
                        out.push(doc.edit(ID, &dotted, del, String::new()));
                    } else {
                        doc.skip(
                            ID,
                            &dotted,
                            &format!(
                                "topic `{topic}` states a different `drop:`: reconcile by hand"
                            ),
                        );
                    }
                    continue;
                }
                let Some(value) = doc.inline_value(&kpath).or_else(|| flow_value(&p["drop"]))
                else {
                    doc.skip(ID, &dotted, "a value the textual edit cannot carry");
                    continue;
                };
                let tpath = with(&level, &["topics", topic]);
                let Some((at, text)) = doc.add_entry(&tpath, &format!("drop: {value}")) else {
                    doc.skip(
                        ID,
                        &dotted,
                        &format!("topic `{topic}` is not a mapping to add to"),
                    );
                    continue;
                };
                out.push(doc.edit(ID, &dotted, at..at, text));
                out.push(doc.edit(ID, &dotted, del, String::new()));
            }
        }
    }
    out
}

/// A duration a contract writes: a bare literal, or the `duration` of the
/// map form.
fn written_duration(v: &Yaml) -> Option<crate::duration::Duration> {
    match v {
        Yaml::Hash(_) => written_duration(&v["duration"]),
        other => key_str(other)?.parse().ok(),
    }
}

/// A duration value read from the launch tree, `$(param <name>) <unit>`
/// (bare, or as a map's `duration`): its text, else `None`.
fn param_read(v: &Yaml) -> Option<String> {
    match v {
        Yaml::Hash(_) => param_read(&v["duration"]),
        other => {
            let s = key_str(other)?;
            let t = s.trim();
            (t.starts_with("$(param ") && t.contains(')')).then(|| t.to_string())
        }
    }
}

/// nano-ros #6880 (v0.3.48): a subscriber's `max_age` mixed the hop's
/// latency with the silence between samples. With a link of transport L it
/// becomes `max_latency: L` and `max_outage: max_age - L`; with none,
/// `max_outage: max_age` and a warning.
fn max_age_outage(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "max-age-outage";
    let mut out = Vec::new();
    for (level, y) in manifest_levels(doc) {
        let Some(nodes) = y["nodes"].as_hash() else {
            continue;
        };
        for (nk, node) in nodes {
            let Some(nname) = key_str(nk) else { continue };
            let Some(subs) = node["sub"].as_hash() else {
                continue;
            };
            for (ek, props) in subs {
                let Some(ep) = key_str(ek) else { continue };
                if props["max_age"].is_badvalue() {
                    continue;
                }
                let epath = with(&level, &["nodes", &nname, "sub", &ep]);
                let kpath = with(&epath, &["max_age"]);
                let dotted = kpath.join(".");
                if !props["max_outage"].is_badvalue() {
                    doc.skip(
                        ID,
                        &dotted,
                        "`max_outage` is written beside it: delete one by hand",
                    );
                    continue;
                }
                // A literal duration splits by the link's transport; a value
                // read from the launch tree (`$(param x) s`) cannot be
                // subtracted from, so `max_outage` keeps it whole.
                let age = written_duration(&props["max_age"]);
                if age.is_none() && param_read(&props["max_age"]).is_none() {
                    doc.skip(
                        ID,
                        &dotted,
                        "the value is neither a literal duration nor a `$(param ...)` \
                         read: write `max_latency` and `max_outage` by hand",
                    );
                    continue;
                }
                // The value token to replace: the bare value, or the map's
                // `duration`.
                let vpath = if props["max_age"].as_hash().is_some() {
                    with(&kpath, &["duration"])
                } else {
                    kpath.clone()
                };
                let Some(vr) = doc.key(&vpath) else {
                    doc.skip(ID, &dotted, "key token not found");
                    continue;
                };
                let vs = doc.value_start(&vr);
                let ve = doc.inline_value_end(vs, doc.flow.contains(&vpath));
                if ve <= vs {
                    doc.skip(
                        ID,
                        &dotted,
                        "the value is not written inline: rewrite by hand",
                    );
                    continue;
                }
                let link = props["link"].as_str();
                let transport =
                    link.and_then(|l| written_duration(&y["links"][l]["max_transport"]));
                let Some(age) = age else {
                    // `$(param x) s`: the key is renamed and the value kept.
                    let read = param_read(&props["max_age"]).unwrap_or_default();
                    let latency = match (link, transport) {
                        (Some(l), Some(t)) => {
                            doc.skip(
                                ID,
                                &dotted,
                                &format!(
                                    "the age is read from the launch tree ({read}): \
                                     `max_outage` keeps it whole, looser than the age by the \
                                     link `{l}`'s transport {t}, and `max_latency: {t}` is \
                                     written; tighten `max_outage` by hand if it matters"
                                ),
                            );
                            Some(t)
                        }
                        (Some(l), None) => {
                            doc.skip(
                                ID,
                                &dotted,
                                &format!(
                                    "the link `{l}` is not declared in this file with a \
                                     literal `max_transport`: `max_outage: {read}` is written \
                                     and the hop's latency is now unbudgeted -- add \
                                     `max_latency` by hand"
                                ),
                            );
                            None
                        }
                        (None, _) => {
                            doc.skip(
                                ID,
                                &dotted,
                                &format!(
                                    "the subscriber names no link: `max_outage: {read}` is \
                                     written and the hop's latency is now unbudgeted -- add \
                                     `max_latency` (and a link) by hand"
                                ),
                            );
                            None
                        }
                    };
                    let mut mine = Vec::new();
                    if let (Some(l), true) = (latency, props["max_latency"].is_badvalue()) {
                        match doc.add_entry(&epath, &format!("max_latency: {l}")) {
                            Some((at, text)) => mine.push(doc.edit(ID, &dotted, at..at, text)),
                            None => {
                                doc.skip(
                                    ID,
                                    &dotted,
                                    "the subscriber takes no entry: rewrite by hand",
                                );
                                continue;
                            }
                        }
                    }
                    let refs: Vec<&str> = kpath.iter().map(String::as_str).collect();
                    let Some(rename) = doc.rename_key(ID, &refs, "max_outage") else {
                        continue;
                    };
                    mine.push(rename);
                    out.extend(mine);
                    continue;
                };
                let (latency, outage) = match (link, transport) {
                    (Some(_), Some(l)) if l.as_nanos() < age.as_nanos() => (
                        Some(l),
                        crate::duration::Duration::from_nanos(age.as_nanos() - l.as_nanos()),
                    ),
                    (Some(l), Some(t)) => {
                        doc.skip(
                            ID,
                            &dotted,
                            &format!(
                                "the link `{l}`'s transport {t} is not below the age {age}: \
                                 `max_outage` keeps the whole age and `max_latency: {t}` is \
                                 written; check both by hand"
                            ),
                        );
                        (Some(t), age)
                    }
                    (Some(l), None) => {
                        doc.skip(
                            ID,
                            &dotted,
                            &format!(
                                "the link `{l}` is not declared in this file with a literal \
                                 `max_transport`: `max_outage: {age}` is written and the hop's \
                                 latency is now unbudgeted -- add `max_latency` by hand"
                            ),
                        );
                        (None, age)
                    }
                    (None, _) => {
                        doc.skip(
                            ID,
                            &dotted,
                            &format!(
                                "the subscriber names no link: `max_outage: {age}` is written \
                                 and the hop's latency is now unbudgeted -- add `max_latency` \
                                 (and a link) by hand"
                            ),
                        );
                        (None, age)
                    }
                };
                let mut mine = Vec::new();
                if let (Some(l), true) = (latency, props["max_latency"].is_badvalue()) {
                    match doc.add_entry(&epath, &format!("max_latency: {l}")) {
                        Some((at, text)) => mine.push(doc.edit(ID, &dotted, at..at, text)),
                        None => {
                            doc.skip(
                                ID,
                                &dotted,
                                "the subscriber takes no entry: rewrite by hand",
                            );
                            continue;
                        }
                    }
                }
                let refs: Vec<&str> = kpath.iter().map(String::as_str).collect();
                let Some(rename) = doc.rename_key(ID, &refs, "max_outage") else {
                    continue;
                };
                mine.push(rename);
                mine.push(doc.edit(ID, &dotted, vs..ve, outage.to_string()));
                out.extend(mine);
            }
        }
    }
    out
}

/// The subscribers a topic lists, split into those declared as a mapping
/// under `nodes.<n>.sub.<e>` of the same level (with that path) and the
/// rest.
/// A subscriber declared in the file: its `node/endpoint`, its key path,
/// its mapping.
type DeclaredSub = (String, Vec<String>, Yaml);

fn topic_subscribers(level: &[String], y: &Yaml, t: &Yaml) -> (Vec<DeclaredSub>, Vec<String>) {
    let mut here = Vec::new();
    let mut elsewhere = Vec::new();
    for sref in yaml_strings(&t["sub"]).unwrap_or_default() {
        match sref.rsplit_once('/') {
            Some((n, e)) if y["nodes"][n]["sub"][e].as_hash().is_some() => here.push((
                sref.clone(),
                with(level, &["nodes", n, "sub", e]),
                y["nodes"][n]["sub"][e].clone(),
            )),
            _ => elsewhere.push(sref),
        }
    }
    (here, elsewhere)
}

/// nano-ros #6880 (v0.3.48): a topic's `drop:` is refused. With its
/// `max_consecutive` K and the topic's `rate` R, the outage K consecutive
/// losses produce is (K + 1) / R, written on each subscriber.
fn topic_drop_max_outage(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "topic-drop-max-outage";
    let mut out = Vec::new();
    for (level, y) in manifest_levels(doc) {
        let Some(topics) = y["topics"].as_hash() else {
            continue;
        };
        for (tk, t) in topics {
            let Some(tname) = key_str(tk) else { continue };
            if t["drop"].is_badvalue() {
                continue;
            }
            let kpath = with(&level, &["topics", &tname, "drop"]);
            let dotted = kpath.join(".");
            if !t["max_transport"].is_badvalue() {
                doc.skip(
                    ID,
                    &dotted,
                    "moved on the next pass, once `max-transport-link` is applied",
                );
                continue;
            }
            let Some(del) = doc.entry_range(&kpath) else {
                doc.skip(ID, &dotted, "cannot locate the key: delete it by hand");
                continue;
            };
            let k = t["drop"]["max_consecutive"].as_i64();
            let rate = ["rate", "rate_hz"].iter().find_map(|r| match &t[*r] {
                Yaml::Integer(i) => Some(*i as f64),
                Yaml::Real(_) => t[*r].as_f64(),
                Yaml::String(text) => crate::parse::parse_rate_literal(text, r).ok(),
                _ => None,
            });
            let (here, elsewhere) = topic_subscribers(&level, &y, t);
            let mut need: Vec<String> = elsewhere;
            let mut mine = Vec::new();
            match (k, rate) {
                (Some(k), Some(r)) if k >= 0 && r > 0.0 => {
                    let outage = crate::duration::Duration::from_nanos(
                        ((k as f64 + 1.0) / r * 1e9).round() as i64,
                    );
                    for (sref, epath, props) in here {
                        if !props["max_outage"].is_badvalue() || !props["max_age"].is_badvalue() {
                            continue; // its own bound stands
                        }
                        match doc.add_entry(&epath, &format!("max_outage: {outage}")) {
                            Some((at, text)) => mine.push(doc.edit(ID, &dotted, at..at, text)),
                            None => need.push(sref),
                        }
                    }
                }
                _ => need.extend(
                    here.into_iter()
                        .filter(|(_, _, p)| {
                            p["max_outage"].is_badvalue() && p["max_age"].is_badvalue()
                        })
                        .map(|(s, _, _)| s),
                ),
            }
            if !need.is_empty() {
                doc.skip(
                    ID,
                    &dotted,
                    &format!(
                        "deleted; state the loss in time on {}: `max_outage` (the longest \
                         silence each tolerates), and `availability` if wanted",
                        need.iter()
                            .map(|s| format!("`{s}`"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                );
            }
            mine.push(doc.edit(ID, &dotted, del, String::new()));
            out.extend(mine);
        }
    }
    out
}

/// nano-ros #6880 (v0.3.48): an event chain's `drop:` is refused; its loss
/// is the `max_outage` of its last subscribers.
fn chain_drop_removed(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "chain-drop-removed";
    let mut out = Vec::new();
    for (level, y) in manifest_levels(doc) {
        let key = chains_key(&y);
        let Some(chains) = y[key].as_hash() else {
            continue;
        };
        for (ck, c) in chains {
            let Some(cname) = key_str(ck) else { continue };
            if c["drop"].is_badvalue() {
                continue;
            }
            let kpath = with(&level, &[key, &cname, "drop"]);
            let dotted = kpath.join(".");
            let Some(del) = doc.entry_range(&kpath) else {
                doc.skip(ID, &dotted, "cannot locate the key: delete it by hand");
                continue;
            };
            let outputs = yaml_strings(&c["output"]).unwrap_or_default();
            let mut subs: Vec<String> = Vec::new();
            for o in &outputs {
                let t = &y["topics"][o.as_str()];
                subs.extend(yaml_strings(&t["sub"]).unwrap_or_default());
            }
            let named = if subs.is_empty() {
                format!(
                    "the subscribers of {}",
                    outputs
                        .iter()
                        .map(|o| format!("`{o}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            } else {
                subs.iter()
                    .map(|s| format!("`{s}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            doc.skip(
                ID,
                &dotted,
                &format!(
                    "deleted; the chain's end-to-end loss is stated in time on its last \
                     subscribers, {named}: `max_outage` (and `availability`), which \
                     `outage-tightness` composes with the hops' outages"
                ),
            );
            out.push(doc.edit(ID, &dotted, del, String::new()));
        }
    }
    out
}

/// G7: an inline `{ all_of: [...] }` guard becomes a function of the scope,
/// guarded by name. The function is named `<hazard>_all_of` (`_2`, `_3`, ...
/// for a second group, or when the name is taken), appended to the
/// `functions:` block, or to a new `functions:` section after `hazards:`.
fn guard_all_of_function(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "guard-all-of-function";
    let mut out = Vec::new();
    for (level, y) in manifest_levels(doc) {
        let Some(hazards) = y["hazards"].as_hash() else {
            continue;
        };
        // `capabilities:` since v0.3.19; `functions:` read for one release.
        let fkey = if y["capabilities"].is_badvalue() && !y["functions"].is_badvalue() {
            "functions"
        } else {
            "capabilities"
        };
        let mut taken: HashSet<String> = y[fkey]
            .as_hash()
            .map(|h| h.keys().filter_map(key_str).collect())
            .unwrap_or_default();
        if let Some(t) = y["topics"].as_hash() {
            taken.extend(t.keys().filter_map(key_str));
        }
        let mut new_fns: Vec<(String, Vec<String>)> = Vec::new();
        let mut edits = Vec::new();
        for (k, h) in hazards {
            let Some(hname) = key_str(k) else { continue };
            // `monitors:` since phase 98 N6; `guards:` read for one release.
            let key = if h["monitors"].is_badvalue() {
                "guards"
            } else {
                "monitors"
            };
            let Some(guards) = h[key].as_vec() else {
                continue;
            };
            for (i, g) in guards.iter().enumerate() {
                if g.as_hash().is_none() || g["all_of"].is_badvalue() {
                    continue;
                }
                let gpath = with(&level, &["hazards", &hname, key, &i.to_string()]);
                let dotted = format!(
                    "{}.guards[{i}]",
                    with(&level, &["hazards", &hname]).join(".")
                );
                let Some(members) = yaml_strings(&g["all_of"]) else {
                    doc.skip(ID, &dotted, "members are not names");
                    continue;
                };
                let Some(&start) = doc.nodes.get(&gpath) else {
                    doc.skip(ID, &dotted, "item not found");
                    continue;
                };
                let b = doc.src.as_bytes();
                let (start, end) = if b.get(start) == Some(&b'{') {
                    (start, doc.inline_value_end(start, true))
                } else {
                    // `- all_of: [...]` as a block-mapping item of one key.
                    let akey = with(&gpath, &["all_of"]);
                    let Some(ar) = doc.key(&akey) else {
                        doc.skip(ID, &dotted, "item not found");
                        continue;
                    };
                    let vs = doc.value_start(&ar);
                    let ve = doc.inline_value_end(vs, false);
                    if ve == vs || g.as_hash().is_some_and(|h| h.len() != 1) {
                        doc.skip(ID, &dotted, "a multi-line group: rewrite by hand");
                        continue;
                    }
                    (ar.start, ve)
                };
                let mut name = format!("{hname}_all_of");
                let mut n = 2;
                while taken.contains(&name) {
                    name = format!("{hname}_all_of_{n}");
                    n += 1;
                }
                taken.insert(name.clone());
                edits.push(doc.edit(ID, &dotted, start..end, name.clone()));
                new_fns.push((name, members));
            }
        }
        if new_fns.is_empty() {
            continue;
        }
        let fpath = with(&level, &[fkey]);
        let hpath = with(&level, &["hazards"]);
        let lines = |ind: usize| -> String {
            new_fns
                .iter()
                .map(|(n, m)| format!("{}{n}: {{ all_of: {} }}\n", " ".repeat(ind), flow_list(m)))
                .collect()
        };
        let insert = if let Some(fr) = doc.key(&fpath) {
            match (
                doc.child_indent(&fr),
                doc.flow.contains(&fpath) || !doc.starts_line(&fr),
            ) {
                (Some(ci), false) => Some((doc.block_end(&fr), lines(ci))),
                _ => None,
            }
        } else if let Some(hr) = doc.key(&hpath).filter(|r| doc.starts_line(r)) {
            let col = hr.start - doc.line_start(hr.start);
            let ci = doc.child_indent(&hr).unwrap_or(col + 2);
            Some((
                doc.block_end(&hr),
                format!("{}capabilities:\n{}", " ".repeat(col), lines(ci)),
            ))
        } else {
            None
        };
        let Some((at, mut text)) = insert else {
            doc.skip(
                ID,
                &fpath.join("."),
                "no block `capabilities:` or `hazards:` to place the capability in",
            );
            continue;
        };
        if at > 0 && doc.src.as_bytes()[at - 1] != b'\n' {
            text.insert(0, '\n');
        }
        edits.push(doc.edit(ID, &fpath.join("."), at..at, text));
        out.extend(edits);
    }
    out
}

/// E8: a plain-number `entry_speed` (the core key's m/s, v0.1.46-v0.1.71)
/// gains its unit, as `vehicle.braking` reads a velocity.
fn entry_speed_unit(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "entry-speed-unit";
    let mut out = Vec::new();
    for (level, y) in manifest_levels(doc) {
        let Some(hazards) = y["hazards"].as_hash() else {
            continue;
        };
        for (k, h) in hazards {
            let Some(name) = key_str(k) else { continue };
            let number = match &h["entry_speed"] {
                Yaml::Real(r) => r.clone(),
                Yaml::Integer(i) => i.to_string(),
                _ => continue,
            };
            let kpath = with(&level, &["hazards", &name, "entry_speed"]);
            let dotted = kpath.join(".");
            let Some(r) = doc.key(&kpath) else {
                doc.skip(ID, &dotted, "key token not found");
                continue;
            };
            let vs = doc.value_start(&r);
            let ve = doc.inline_value_end(vs, doc.flow.contains(&kpath));
            if doc.src[vs..ve].trim() != number {
                doc.skip(ID, &dotted, "the value is not written as a plain number");
                continue;
            }
            out.push(doc.edit(ID, &dotted, vs..ve, format!("{number} m/s")));
        }
    }
    out
}

/// E8: the `use:` entries a level needs so that nothing is loaded
/// implicitly: `vehicle.braking` when it writes the extension's keys, and
/// `iso26262` when a hazard states a severity on the implicit scale.
fn use_implicit(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "use-implicit";
    let reference: Vec<String> = crate::profile::reference()
        .into_iter()
        .map(|p| p.name)
        .collect();
    let mut out = Vec::new();
    for (level, y) in manifest_levels(doc) {
        let used: Vec<String> = y["use"]
            .as_hash()
            .map(|h| h.keys().filter_map(key_str).collect())
            .unwrap_or_default();
        let dotted_level = if level.is_empty() {
            "use".to_string()
        } else {
            with(&level, &["use"]).join(".")
        };
        let hazards = y["hazards"].as_hash();
        let mut add: Vec<&str> = Vec::new();
        let vehicle_keys = hazards
            .is_some_and(|hs| hs.values().any(|h| !h["entry_speed"].is_badvalue()))
            || y["nodes"].as_hash().is_some_and(|ns| {
                ns.values().any(|n| {
                    n["paths"].as_hash().is_some_and(|ps| {
                        ps.values().any(|p| {
                            let st = &p["safe_state"]["settle"];
                            st.as_hash().is_some()
                                && (!st["decel"].is_badvalue() || !st["jerk"].is_badvalue())
                        })
                    })
                })
            });
        let ext = crate::extension::VEHICLE_BRAKING;
        if vehicle_keys && !used.iter().any(|u| u == ext) {
            // Another used extension may declare the key itself (`rail.ebd`
            // has an `entry_speed`), and then nothing loads implicitly:
            // which it is needs the extension, which a file does not hold.
            match used.iter().find(|u| u.contains('.')) {
                Some(other) => doc.skip(
                    ID,
                    &dotted_level,
                    &format!(
                        "uses `{other}`, which may declare `entry_speed`, `decel` or `jerk`: add \
                         `{ext}` by hand if the checker reports `deprecated-implicit-extension`"
                    ),
                ),
                None => add.push(ext),
            }
        }
        let integrity = hazards.is_some_and(|hs| {
            hs.values()
                .any(|h| !h["integrity"].is_badvalue() || !h["severity"].is_badvalue())
        });
        if integrity && y["integrity_levels"].is_badvalue() && y["severity_levels"].is_badvalue() {
            let profile = used.iter().find(|u| reference.contains(u));
            let maybe = used
                .iter()
                .find(|u| !u.contains('.') && !reference.contains(u));
            match (profile, maybe) {
                (Some(_), _) => {}
                (None, Some(m)) => doc.skip(
                    ID,
                    &dotted_level,
                    &format!("uses `{m}`, which may be a profile: add `iso26262` by hand if not"),
                ),
                (None, None) => add.push("iso26262"),
            }
        }
        if add.is_empty() {
            continue;
        }
        let dotted = dotted_level.clone();
        if let Some(edit) = add_use_entries(doc, ID, &level, &dotted, &add) {
            out.push(edit);
        }
    }
    out
}

/// S3 (T3): `integrity_levels:` is the scale of a reference profile, named
/// by `use:`. The list must equal the profile's scale exactly; the profile
/// then derives the same criticality (both bundled profiles' maps are the
/// thirds map an inline scale used).
fn integrity_levels_use(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "integrity-levels-use";
    let reference = crate::profile::reference();
    let mut out = Vec::new();
    for (level, y) in manifest_levels(doc) {
        let Some(scale) = yaml_strings(&y["integrity_levels"]) else {
            continue;
        };
        let kpath = with(&level, &["integrity_levels"]);
        let dotted = kpath.join(".");
        let Some(p) = reference.iter().find(|p| p.scale == scale) else {
            doc.skip(
                ID,
                &dotted,
                "no reference profile has this scale: write it as a profile file \
                 (`<name>.profile.yaml`, `scale:` and `criticality:`) beside the contract, \
                 `use:` it, and delete this key",
            );
            continue;
        };
        let used: Vec<String> = y["use"]
            .as_hash()
            .map(|h| h.keys().filter_map(key_str).collect())
            .unwrap_or_default();
        let Some(del) = doc.entry_range(&kpath) else {
            doc.skip(ID, &dotted, "cannot delete the key");
            continue;
        };
        if !used.contains(&p.name) {
            let Some(add) = add_use_entries(doc, ID, &level, &dotted, &[p.name.as_str()]) else {
                continue;
            };
            out.push(add);
        }
        out.push(doc.edit(ID, &dotted, del, String::new()));
    }
    out
}

/// Add `<name>: "^1"` to a level's `use:` for each of `add`, creating the
/// section after the header when the level has none. `None` (with a skip
/// recorded) when the file's shape is not one this can edit.
fn add_use_entries(
    doc: &Doc,
    id: &'static str,
    level: &[String],
    dotted: &str,
    add: &[&str],
) -> Option<Edit> {
    let upath = with(level, &["use"]);
    let entry = |n: &str| format!("{n}: \"^1\"");
    let edit = if let Some(ur) = doc.key(&upath) {
        if doc.src.as_bytes().get(doc.value_start(&ur)) == Some(&b'{') {
            // `use: { a: "^1" }`: before the closing brace.
            let vs = doc.value_start(&ur);
            let ve = doc.inline_value_end(vs, false);
            let b = doc.src.as_bytes();
            if b.get(vs) != Some(&b'{') || ve < 2 || b[ve - 1] != b'}' {
                doc.skip(id, dotted, "a `use:` that is not a map");
                return None;
            }
            let mut at = ve - 1;
            while at > vs + 1 && b[at - 1] == b' ' {
                at -= 1;
            }
            let empty = doc.src[vs + 1..at].trim().is_empty();
            let text: Vec<String> = add.iter().map(|n| entry(n)).collect();
            let text = if empty {
                format!(" {} ", text.join(", "))
            } else {
                format!(", {}", text.join(", "))
            };
            doc.edit(id, dotted, at..at, text)
        } else {
            let Some(ci) = doc.child_indent(&ur) else {
                doc.skip(id, dotted, "an empty `use:`");
                return None;
            };
            let at = doc.block_end(&ur);
            let mut text: String = add
                .iter()
                .map(|n| format!("{}{}\n", " ".repeat(ci), entry(n)))
                .collect();
            if at > 0 && doc.src.as_bytes()[at - 1] != b'\n' {
                text.insert(0, '\n');
            }
            doc.edit(id, dotted, at..at, text)
        }
    } else {
        // A new `use:` beside the level's first key: after the header
        // (`version:`, `rlm:`) at the root, else before the level's
        // first key.
        let first = doc
            .keys
            .iter()
            .filter(|(p, _)| p.len() == level.len() + 1 && p.starts_with(level))
            .map(|(p, r)| (r.clone(), p.clone()))
            .min_by_key(|(r, _)| r.start);
        let Some((fr, _)) = first else {
            doc.skip(id, dotted, "the level has no key to place `use:` beside");
            return None;
        };
        if !doc.starts_line(&fr) {
            doc.skip(id, dotted, "a flow-mapping level");
            return None;
        }
        let col = fr.start - doc.line_start(fr.start);
        let header = ["version", "rlm"]
            .iter()
            .filter_map(|k| doc.key(&with(level, &[k])))
            .filter(|r| doc.starts_line(r))
            .max_by_key(|r| r.start);
        let at = match header {
            Some(hr) => doc.block_end(&hr),
            None => doc.line_start(fr.start),
        };
        let mut text = format!("{}use:\n", " ".repeat(col));
        for n in add {
            text.push_str(&format!("{}{}\n", " ".repeat(col + 2), entry(n)));
        }
        if at > 0 && doc.src.as_bytes()[at - 1] != b'\n' {
            text.insert(0, '\n');
        }
        doc.edit(id, dotted, at..at, text)
    };
    Some(edit)
}

/// The `param` keys of the bundled extensions: (extension, context
/// (`hazard` / `settle`), key, the unit the parameter is read in).
fn bundled_param_keys() -> Vec<(String, String, String, String)> {
    let mut out = Vec::new();
    for (file, src) in crate::extension::BUNDLED {
        let Ok(checked) = rlx::check_source(src.as_bytes()) else {
            continue;
        };
        let ext = file.trim_end_matches(".rlx").to_string();
        for k in &checked.env.keys {
            let rlx::typeck::KeyTy::Param { dim, unit, .. } = &k.ty else {
                continue;
            };
            let Some((ctx, key)) = k.path.split_once('.') else {
                continue;
            };
            let unit = unit
                .as_ref()
                .map_or_else(|| rlx::units::example(*dim), |u| u.text.clone());
            out.push((ext.clone(), ctx.to_string(), key.to_string(), unit));
        }
    }
    out
}

/// Phase 94: `decel: target_acceleration` reads the parameter by bare name;
/// the read form says the unit (`decel: $(param target_acceleration)
/// m/s^2`), as every other value read from the launch tree does.
fn ext_param_read(doc: &Doc) -> Vec<Edit> {
    const ID: &str = "ext-param-read";
    let keys = bundled_param_keys();
    let is_name = |s: &str| {
        let mut c = s.chars();
        c.next()
            .is_some_and(|f| f.is_ascii_alphabetic() || f == '_')
            && c.all(|x| x.is_ascii_alphanumeric() || x == '_' || x == '.')
    };
    let mut out = Vec::new();
    // (path of the map, context word)
    let mut maps: Vec<(Vec<String>, &'static str)> = Vec::new();
    for (level, y) in manifest_levels(doc) {
        if let Some(hs) = y["hazards"].as_hash() {
            for k in hs.keys().filter_map(key_str) {
                maps.push((with(&level, &["hazards", &k]), "hazard"));
            }
        }
        let mut paths: Vec<Vec<String>> = Vec::new();
        if let Some(ns) = y["nodes"].as_hash() {
            for (nk, n) in ns {
                let Some(nk) = key_str(nk) else { continue };
                if let Some(ps) = n["paths"].as_hash() {
                    for pk in ps.keys().filter_map(key_str) {
                        paths.push(with(&level, &["nodes", &nk, "paths", &pk]));
                    }
                }
            }
        }
        let ck = chains_key(&y);
        if let Some(ps) = y[ck].as_hash() {
            for pk in ps.keys().filter_map(key_str) {
                paths.push(with(&level, &[ck, &pk]));
            }
        }
        for p in paths {
            maps.push((with(&p, &["safe_state", "settle"]), "settle"));
        }
    }
    for (map, ctx) in maps {
        let mut y = &doc.yaml;
        for seg in &map {
            y = &y[seg.as_str()];
        }
        let Some(h) = y.as_hash() else { continue };
        for (k, v) in h {
            let Some(written) = key_str(k) else { continue };
            let (qual, bare) = match written.split_once('/') {
                Some((q, b)) => (Some(q), b),
                None => (None, written.as_str()),
            };
            let Some((_, _, _, unit)) = keys
                .iter()
                .find(|(e, c, kk, _)| c == ctx && kk == bare && qual.is_none_or(|q| q == e))
            else {
                continue;
            };
            let Some(name) = v.as_str().filter(|t| is_name(t)) else {
                continue;
            };
            let kpath = {
                let mut p = map.clone();
                p.push(written.clone());
                p
            };
            let dotted = kpath.join(".");
            let Some(r) = doc.key(&kpath) else {
                doc.skip(ID, &dotted, "key token not found");
                continue;
            };
            let vs = doc.value_start(&r);
            let ve = doc.inline_value_end(vs, doc.flow.contains(&kpath));
            if doc.src[vs..ve].trim() != name {
                doc.skip(ID, &dotted, "the value is not written as a plain name");
                continue;
            }
            out.push(doc.edit(ID, &dotted, vs..ve, format!("$(param {name}) {unit}")));
        }
    }
    out
}

/// Migrate one contract's text. An input that is not YAML is an error; an
/// input that parses as a contract must still parse after the rewrite, or
/// the migration is refused (a rewrite bug must not reach a file).
pub fn migrate_str(src: &str) -> Result<Migration, MigrateError> {
    let docs =
        YamlLoader::load_from_str(src).map_err(|e| MigrateError(format!("not YAML: {e}")))?;
    let yaml = docs.into_iter().next().unwrap_or(Yaml::Null);
    let idx = key_index(src);
    let doc = Doc {
        src,
        yaml,
        keys: idx.keys,
        flow: idx.flow,
        nodes: idx.nodes,
        skipped: Default::default(),
        platform: Default::default(),
    };
    let mut edits: Vec<Edit> = REWRITES.iter().flat_map(|r| (r.find)(&doc)).collect();
    // A realization moved out of the contract carries its value into the
    // platform file, so it must carry the current spelling: one that
    // overlaps another rewrite (an old key inside `early:`) waits for the
    // next pass, and its entries with it.
    let (moves, rest): (Vec<Edit>, Vec<Edit>) = edits
        .into_iter()
        .partition(|e| e.rewrite == "contract-realization");
    let mut deferred: Vec<String> = Vec::new();
    edits = rest;
    for m in moves {
        if edits
            .iter()
            .any(|e| e.range.start < m.range.end && m.range.start < e.range.end)
        {
            doc.skip(
                "contract-realization",
                &m.path,
                "moved on the next pass, once the rewrite inside it is applied",
            );
            deferred.push(m.path.clone());
        } else {
            edits.push(m);
        }
    }
    if !deferred.is_empty() {
        doc.platform.borrow_mut().retain(|p| {
            !deferred
                .iter()
                .any(|d| p.contract_path == *d || p.contract_path.starts_with(&format!("{d}.")))
        });
    }
    edits.sort_by_key(|e| (e.range.start, e.range.end));
    for w in edits.windows(2) {
        if w[0].range.end > w[1].range.start
            || (w[0].range.start == w[1].range.start
                && w[0].range.is_empty() == w[1].range.is_empty())
        {
            return Err(MigrateError(format!(
                "rewrites `{}` and `{}` overlap at `{}`",
                w[0].rewrite, w[1].rewrite, w[1].path
            )));
        }
    }
    let mut output = String::with_capacity(src.len() + 16 * edits.len());
    let mut at = 0;
    for e in &edits {
        output.push_str(&src[at..e.range.start]);
        output.push_str(&e.replacement);
        at = e.range.end;
    }
    output.push_str(&src[at..]);

    if !edits.is_empty()
        && crate::parse_manifest_str(src).is_ok()
        && let Err(e) = crate::parse_manifest_str(&output)
    {
        return Err(MigrateError(format!(
            "the migrated text no longer parses ({e}); nothing written"
        )));
    }
    let skipped = doc.skipped.into_inner();
    let platform = doc.platform.into_inner();
    Ok(Migration {
        output,
        edits,
        skipped,
        platform,
    })
}

/// Byte range of every mapping key token, by its path of key names
/// (sequence items by index). yaml-rust2's markers count characters, so the
/// index is translated to bytes, and a token is recorded only when the
/// source at that place spells the key (plain, or quoted without escapes).
struct KeyIndex {
    keys: HashMap<Vec<String>, Range<usize>>,
    flow: HashSet<Vec<String>>,
    nodes: HashMap<Vec<String>, usize>,
}

fn key_index(src: &str) -> KeyIndex {
    let mut rx = KeyReceiver {
        src,
        char_to_byte: src.char_indices().map(|(b, _)| b).collect(),
        frames: Vec::new(),
        keys: HashMap::new(),
        flow: HashSet::new(),
        nodes: HashMap::new(),
    };
    let mut parser = Parser::new_from_str(src);
    let _ = parser.load(&mut rx, false);
    KeyIndex {
        keys: rx.keys,
        flow: rx.flow,
        nodes: rx.nodes,
    }
}

struct Frame {
    seg: String,
    map: bool,
    flow: bool,
    expect_key: bool,
    pending: Option<String>,
    idx: usize,
}

struct KeyReceiver<'a> {
    src: &'a str,
    char_to_byte: Vec<usize>,
    frames: Vec<Frame>,
    keys: HashMap<Vec<String>, Range<usize>>,
    flow: HashSet<Vec<String>>,
    nodes: HashMap<Vec<String>, usize>,
}

impl KeyReceiver<'_> {
    fn path(&self) -> Vec<String> {
        self.frames.iter().skip(1).map(|f| f.seg.clone()).collect()
    }

    fn child_segment(&mut self) -> String {
        match self.frames.last_mut() {
            Some(f) if f.map => f.pending.take().unwrap_or_default(),
            Some(f) => f.idx.to_string(),
            None => String::new(),
        }
    }

    fn value_done(&mut self) {
        if let Some(f) = self.frames.last_mut() {
            if f.map {
                f.pending = None;
                f.expect_key = true;
            } else {
                f.idx += 1;
            }
        }
    }

    fn token_range(&self, mark: &Marker, key: &str) -> Option<Range<usize>> {
        let start = *self.char_to_byte.get(mark.index())?;
        let rest = &self.src[start..];
        if rest.starts_with(key) {
            return Some(start..start + key.len());
        }
        let q = rest.chars().next()?;
        if (q == '"' || q == '\'')
            && rest[1..].starts_with(key)
            && rest[1 + key.len()..].starts_with(q)
        {
            return Some(start..start + key.len() + 2);
        }
        None
    }
}

impl MarkedEventReceiver for KeyReceiver<'_> {
    fn on_event(&mut self, ev: Event, mark: Marker) {
        match ev {
            Event::MappingStart(..) | Event::SequenceStart(..) => {
                let map = matches!(ev, Event::MappingStart(..));
                let seg = self.child_segment();
                let start = self.char_to_byte.get(mark.index()).copied();
                let flow = start
                    .and_then(|b| self.src.as_bytes().get(b))
                    .is_some_and(|c| matches!(c, b'{' | b'['));
                if let Some(b) = start {
                    let mut path = self.path();
                    path.push(seg.clone());
                    self.nodes.entry(path).or_insert(b);
                }
                self.frames.push(Frame {
                    seg,
                    map,
                    flow,
                    expect_key: map,
                    pending: None,
                    idx: 0,
                });
            }
            Event::MappingEnd | Event::SequenceEnd => {
                self.frames.pop();
                self.value_done();
            }
            Event::Scalar(value, ..) => {
                let is_key = self.frames.last().is_some_and(|f| f.map && f.expect_key);
                if is_key {
                    let mut path = self.path();
                    path.push(value.clone());
                    if let Some(r) = self.token_range(&mark, &value) {
                        if self.frames.last().is_some_and(|f| f.flow) {
                            self.flow.insert(path.clone());
                        }
                        self.keys.entry(path).or_insert(r);
                    }
                    let f = self.frames.last_mut().unwrap();
                    f.pending = Some(value);
                    f.expect_key = false;
                } else {
                    if let Some(b) = self.char_to_byte.get(mark.index()).copied() {
                        let seg = match self.frames.last() {
                            Some(f) if f.map => f.pending.clone().unwrap_or_default(),
                            Some(f) => f.idx.to_string(),
                            None => String::new(),
                        };
                        let mut path = self.path();
                        path.push(seg);
                        self.nodes.entry(path).or_insert(b);
                    }
                    self.value_done();
                }
            }
            Event::Alias(_) => self.value_done(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LADDER: &str = "\
# the ladder -- comments survive
modes:
  driving:
    requires: [perception]
    fallback: [tor, stop]
  tor:
    min_dwell: 10s
    exit: { on: driver_took_over, to: manual }   # flow form
    reaction: sys.tor
  stop:
    reaction: sys.stop
  manual: {}
hazards:
  blind:
    integrity: ASIL_D
    monitors: [scan]
    reaction: driving    # a mode: becomes enters
  stale:
    monitors: [odom]
    reaction: sys.stop   # a path: stays
";

    #[test]
    fn g4_rewrites_rename_only_the_keys() {
        let m = migrate_str(LADDER).unwrap();
        let ids: Vec<_> = m
            .edits
            .iter()
            .map(|e| (e.rewrite, e.path.as_str(), e.line))
            .collect();
        assert_eq!(
            ids,
            vec![
                ("use-implicit", "use", 2),
                ("min-dwell-dwell", "modes.tor.min_dwell", 7),
                ("exit-on-holds", "modes.tor.exit.on", 8),
                ("hazard-reaction-enters", "hazards.blind.reaction", 17),
            ]
        );
        // E8: `severity: ASIL_D` on the implicit scale names it.
        let want = LADDER
            .replacen(
                "# the ladder -- comments survive\n",
                "# the ladder -- comments survive\nuse:\n  iso26262: \"^1\"\n",
                1,
            )
            .replace("exit: { on: driver", "exit: { holds: driver")
            .replace("    min_dwell: 10s\n", "    dwell: { min: 10s }\n")
            .replace("reaction: driving ", "leaves: driving ");
        assert_eq!(m.output, want);
        assert!(m.skipped.is_empty());
        // The exit becomes a transition on the next pass (it waits for
        // `exit-on-holds`), and then nothing is left to rewrite.
        let m2 = migrate_str(&m.output).unwrap();
        assert_eq!(
            m2.edits.iter().map(|e| e.rewrite).collect::<Vec<_>>(),
            ["exit-advance-transitions"]
        );
        assert!(m2.output.contains(
            "transitions: [{ to: manual, guard: { holds: driver_took_over } }]   # flow form"
        ));
        assert!(!migrate_str(&m2.output).unwrap().changed());
    }

    /// S3 (v0.3.19): `functions:` is `capabilities:`, a hazard's `enters:`
    /// is `leaves:`, and a client's `reaction:` naming a mode is `enters:`;
    /// a client's event chain stays `reaction:`.
    #[test]
    fn s3_renames_capabilities_leaves_and_call_enters() {
        let src = "functions:
  loc: [/loc/pose]
modes:
  driving: { requires: [loc], fallback: [stop] }
  stop: { requires: [], reaction: sys.stop }
hazards:
  blind:
    monitors: [loc]
    enters: driving
nodes:
  n:
    cli:
      op:
        call: blocking
        timeout: 1s
        on_timeout: { reaction: stop }
        on_rejected:
          reaction: sys.stop
      op2:
        call: blocking
        timeout: 1s
        on_timeout: { retry: { attempts: 2, backoff: 1ms }, then: { reaction: stop } }
";
        let m = migrate_str(src).unwrap();
        let ids: Vec<_> = m
            .edits
            .iter()
            .map(|e| (e.rewrite, e.path.as_str()))
            .collect();
        assert_eq!(
            ids,
            vec![
                ("functions-capabilities", "functions"),
                ("hazard-enters-leaves", "hazards.blind.enters"),
                ("call-reaction-enters", "nodes.n.cli.op.on_timeout.reaction"),
                (
                    "call-reaction-enters",
                    "nodes.n.cli.op2.on_timeout.then.reaction"
                ),
            ]
        );
        let want = src
            .replace("functions:\n", "capabilities:\n")
            .replace("    enters: driving", "    leaves: driving")
            .replace(
                "on_timeout: { reaction: stop }",
                "on_timeout: { enters: stop }",
            )
            .replace("then: { reaction: stop }", "then: { enters: stop }");
        assert_eq!(m.output, want);
        let parsed = crate::parse::parse_manifest_str(&m.output).unwrap();
        assert!(parsed.deprecated_spellings.is_empty());
        assert!(
            parsed.nodes["n"].cli["op"]
                .on_timeout
                .as_ref()
                .unwrap()
                .enters
        );
        assert!(!parsed.nodes["n"].cli["op"].on_rejected_enters);
        assert!(!migrate_str(&m.output).unwrap().changed());
        // The old file is refused (v0.3.27), naming the new spelling.
        let e = crate::parse::parse_manifest_str(src)
            .unwrap_err()
            .to_string();
        assert!(e.contains("refused since v0.3.27"), "{e}");
    }

    /// S3 (v0.3.20): a manifest level's `paths:` and a mode override's
    /// `paths:` become `event_chains:`; a node's `paths:` stays; an
    /// acknowledged path through the old key follows.
    #[test]
    fn s3_root_paths_become_event_chains() {
        let src = "event_chains_note: 0
nodes:
  n:
    paths:
      p: { trigger: { input: [a] }, output: [b], max_latency: 1ms }
paths:
  e2e: { trigger: { input: [a] }, output: [b], max_latency: 5ms }
modes:
  m:
    overrides:
      paths:
        e2e: { max_latency: 9ms }
acknowledged:
  - { rule: chain-latency, at: paths.e2e.max_latency, reason: r }
includes:
  sub:
    paths:
      inner: { trigger: { input: [a] }, output: [b], max_latency: 2ms }
"
        .replace("event_chains_note: 0\n", "");
        let m = migrate_str(&src).unwrap();
        let ids: Vec<_> = m
            .edits
            .iter()
            .map(|e| (e.rewrite, e.path.as_str()))
            .collect();
        assert_eq!(
            ids,
            vec![
                ("paths-event-chains", "paths"),
                ("paths-event-chains", "modes.m.overrides.paths"),
                ("acknowledged-deviations", "acknowledged"),
                ("rule-id-renamed", "acknowledged.0.at"),
                ("paths-event-chains", "includes.sub.paths"),
            ]
        );
        let want = src
            .replace("\npaths:\n  e2e", "\nevent_chains:\n  e2e")
            .replace(
                "      paths:\n        e2e",
                "      event_chains:\n        e2e",
            )
            .replace("    paths:\n      inner", "    event_chains:\n      inner")
            .replace(
                "at: paths.e2e.max_latency",
                "at: event_chains.e2e.max_latency",
            )
            .replace("\nacknowledged:\n", "\ndeviations:\n");
        assert_eq!(m.output, want);
        assert!(m.output.contains("    paths:\n      p:"));
        let parsed = crate::parse::parse_manifest_str(&m.output).unwrap();
        assert!(
            parsed.deprecated_spellings.is_empty(),
            "{:?}",
            parsed.deprecated_spellings
        );
        assert!(parsed.paths.contains_key("e2e"));
        assert_eq!(
            parsed.modes["m"].overrides[0].target,
            "event_chains.e2e.max_latency"
        );
        let e = crate::parse::parse_manifest_str(&src)
            .unwrap_err()
            .to_string();
        assert!(
            e.contains("refused since v0.3.27") && e.contains("event_chains"),
            "{e}"
        );
        assert!(!migrate_str(&m.output).unwrap().changed());
    }

    /// S3 (v0.3.21): every old rate key is renamed and its number gains
    /// `Hz`; a reference keeps its text; `acknowledged:` paths follow.
    #[test]
    fn s3_rates_gain_their_unit() {
        let src = "nodes:
  n:
    pub:
      o: { min_rate_hz: 10, max_rate_hz: 2.5 }
    sub:
      i:
        min_rate_hz: $(param rate) Hz
        arrival_curve: { rate_hz: 200, burst: 4 }
    paths:
      t:
        trigger: { timer: { rate_hz: { value: 50, source: allocated } } }
        output: [o]
      u:
        trigger:
          timer:
            rate_hz: 20   # a comment
        output: [o]
topics:
  /a: { type: T, rate_hz: 10 }
modes:
  m:
    overrides:
      topics: { /a: { rate_hz: 5 } }
acknowledged:
  - { rule: derivable-rate, at: topics./a.rate_hz, reason: kept }
";
        let m = migrate_str(src).unwrap();
        assert!(m.skipped.is_empty(), "{:?}", m.skipped);
        let want = src
            .replace(
                "{ min_rate_hz: 10, max_rate_hz: 2.5 }",
                "{ min_rate: 10Hz, max_rate: 2.5Hz }",
            )
            .replace(
                "min_rate_hz: $(param rate) Hz",
                "min_rate: $(param rate) Hz",
            )
            .replace("{ rate_hz: 200, burst: 4 }", "{ rate: 200Hz, burst: 4 }")
            .replace(
                "rate_hz: { value: 50, source",
                "rate: { value: 50Hz, source",
            )
            .replace("rate_hz: 20   # a comment", "rate: 20Hz   # a comment")
            .replace("{ type: T, rate_hz: 10 }", "{ type: T, rate: 10Hz }")
            .replace("{ /a: { rate_hz: 5 } }", "{ /a: { rate: 5Hz } }")
            .replace("at: topics./a.rate_hz", "at: topics./a.rate")
            .replace("\nacknowledged:\n", "\ndeviations:\n");
        assert_eq!(m.output, want);
        let parsed = crate::parse::parse_manifest_str(&m.output).unwrap();
        assert!(
            parsed.deprecated_spellings.is_empty(),
            "{:?}",
            parsed.deprecated_spellings
        );
        assert!(!migrate_str(&m.output).unwrap().changed());
    }

    #[test]
    fn non_ascii_before_a_key_keeps_byte_offsets_right() {
        let src = "# déjà vu — em dash\nmodes:\n  a:\n    min_dwell: 1s\n    exit:\n      on: f\n      to: b\n  b: {}\n";
        let m = migrate_str(src).unwrap();
        // `exit-advance-transitions` waits for `exit-on-holds` (next pass).
        assert_eq!(
            m.output,
            src.replace("      on: f", "      holds: f")
                .replace("min_dwell: 1s", "dwell: { min: 1s }")
        );
    }

    #[test]
    fn quoted_keys_keep_their_quotes() {
        let src = "modes:\n  a:\n    min_dwell: 1s\n    exit: { \"on\": f, to: b }\n  b: {}\n";
        let m = migrate_str(src).unwrap();
        assert_eq!(
            m.output,
            src.replace("\"on\"", "\"holds\"")
                .replace("min_dwell: 1s", "dwell: { min: 1s }")
        );
    }

    /// Register K27: a root `version` is deleted, the rest is untouched,
    /// and a second run changes nothing.
    #[test]
    fn a_root_version_is_deleted() {
        let src = "# head\nversion: 1\nrlm: \"0.3.42\"\ntopics: {}\n";
        let m = migrate_str(src).unwrap();
        assert_eq!(m.output, "# head\nrlm: \"0.3.42\"\ntopics: {}\n");
        assert_eq!(m.edits.len(), 1);
        assert_eq!(m.edits[0].rewrite, "manifest-version");
        assert!(!migrate_str(&m.output).unwrap().changed());
        let n = crate::parse_manifest_str(src).unwrap();
        assert!(n.deprecated_spellings.iter().any(|d| d.old == "version"));
    }

    #[test]
    fn a_file_with_nothing_to_rewrite_is_unchanged() {
        let src = "hazards:\n  h:\n    leaves: d\nmodes:\n  d: {}\n";
        let m = migrate_str(src).unwrap();
        assert!(!m.changed());
        assert_eq!(m.output, src);
    }

    fn ids(m: &Migration) -> Vec<&'static str> {
        m.edits.iter().map(|e| e.rewrite).collect()
    }

    #[test]
    fn g3_path_input_becomes_a_trigger_in_every_value_shape() {
        let src = "\
nodes:
  n:
    paths:
      a:
        input: x        # a scalar
        output: [o]
      b:
        input: [x, y]
        output: [o]
      c: { input: x, output: [o] }
      d:
        input:
          - x
          - \"$(var ns)/y\"
        output: [o]
      e:
        input: [x]
        trigger: { input: [x] }
        output: [o]
event_chains:
  e2e: { output: [/o], input: [/i] }
includes:
  inner:
    event_chains:
      p:
        input: /i
        output: [/o]
";
        let m = migrate_str(src).unwrap();
        assert!(m.skipped.is_empty(), "{:?}", m.skipped);
        assert_eq!(ids(&m), vec!["path-input-trigger"; 7]);
        let want = src
            .replace(
                "input: x        # a scalar",
                "trigger: { input: [x] }        # a scalar",
            )
            .replace(
                "        input: [x, y]\n",
                "        trigger: { input: [x, y] }\n",
            )
            .replace(
                "c: { input: x, output",
                "c: { trigger: { input: [x] }, output",
            )
            .replace(
                "        input:\n          - x\n          - \"$(var ns)/y\"\n",
                "        trigger: { input: [x, $(var ns)/y] }\n",
            )
            .replace("        input: [x]\n        trigger", "        trigger")
            .replace(
                "{ output: [/o], input: [/i] }",
                "{ output: [/o], trigger: { input: [/i] } }",
            )
            .replace("        input: /i\n", "        trigger: { input: [/i] }\n");
        assert_eq!(m.output, want);
        assert!(!migrate_str(&m.output).unwrap().changed());
        // The source is refused since v0.3.15; the migrated file reads every
        // path as input-triggered.
        let b = crate::parse_manifest_str(&m.output).unwrap();
        for (name, p) in &b.nodes["n"].paths {
            assert!(
                matches!(p.effective_trigger(), crate::EffectiveTrigger::Input(_)),
                "{name}"
            );
        }
    }

    #[test]
    fn g3_external_topics_become_the_topics_section_when_there_is_none() {
        let src = "\
nodes:
  c: { sub: [d] }
external_topics:
  /in:
    side: pub
    type: std_msgs/msg/String   # kept
  /out: { external: sub, type: std_msgs/msg/String }
";
        let m = migrate_str(src).unwrap();
        assert_eq!(
            m.output,
            src.replace("external_topics:", "topics:")
                .replace("side: pub", "external: pub")
        );
        assert!(!migrate_str(&m.output).unwrap().changed());
    }

    #[test]
    fn g3_external_topics_move_under_topics_and_merge_into_a_declared_topic() {
        let src = "\
nodes:
  c:
    sub: [d, e]
topics:
  /in:
    type: std_msgs/msg/String
    sub: [c/d]
  /other: { type: std_msgs/msg/String, sub: [c/e] }

external_topics:
  /in:
    external: pub
    type: std_msgs/msg/String
  /other:
    side: pub
  /far:
    side: sub   # nobody here reads it
    type: std_msgs/msg/Empty
    qos: { depth: 1 }

services: {}
";
        let m = migrate_str(src).unwrap();
        assert!(m.skipped.is_empty(), "{:?}", m.skipped);
        let want = "\
nodes:
  c:
    sub: [d, e]
topics:
  /in:
    external: pub
    type: std_msgs/msg/String
    sub: [c/d]
  /other: { external: pub, type: std_msgs/msg/String, sub: [c/e] }
  /far:
    external: sub   # nobody here reads it
    type: std_msgs/msg/Empty
    qos: { depth: 1 }

services: {}
";
        assert_eq!(m.output, want);
        let after = crate::parse_manifest_str(&m.output).unwrap();
        assert_eq!(
            after.topics["/far"].external,
            Some(crate::ExternalSide::Sub)
        );
        assert!(!migrate_str(&m.output).unwrap().changed());
    }

    #[test]
    fn g3_external_topics_that_disagree_with_topics_are_left_for_a_hand_edit() {
        let src = "\
topics:
  /in:
    type: a/msg/A
external_topics:
  /in:
    external: pub
    type: b/msg/B
";
        let m = migrate_str(src).unwrap();
        assert!(!m.changed());
        assert_eq!(m.skipped.len(), 1, "{:?}", m.skipped);
    }

    #[test]
    fn g3_an_untyped_external_topic_is_left_for_a_hand_edit() {
        let m = migrate_str("external_topics:\n  /in: { external: pub }\n").unwrap();
        assert!(!m.changed());
        assert!(
            m.skipped[0].contains("`/in` states no `type:`"),
            "{:?}",
            m.skipped
        );
    }

    #[test]
    fn g7_inline_all_of_guards_become_functions() {
        let src = "\
hazards:
  blind:
    guards:
      - /scan
      - all_of: [/ndt, /gnss]
    reaction: s.stop
  lost:
    guards: [/odom, { all_of: [/a, /b] }]
    reaction: s.stop
modes: {}
";
        // The removed spelling does not parse; the migrated text does.
        assert!(crate::parse_manifest_str(src).is_err());
        let m = migrate_str(src).unwrap();
        assert!(m.skipped.is_empty(), "{:?}", m.skipped);
        let want = "\
hazards:
  blind:
    monitors:
      - /scan
      - blind_all_of
    reaction: s.stop
  lost:
    monitors: [/odom, lost_all_of]
    reaction: s.stop
capabilities:
  blind_all_of: { all_of: [/ndt, /gnss] }
  lost_all_of: { all_of: [/a, /b] }
modes: {}
";
        assert_eq!(m.output, want);
        let after = crate::parse_manifest_str(&m.output).unwrap();
        assert!(after.functions["blind_all_of"].group.all_of);
        assert!(!migrate_str(&m.output).unwrap().changed());
    }

    #[test]
    fn g7_a_function_goes_into_an_existing_functions_block() {
        let src = "\
functions:
  pose: [/ndt]
hazards:
  h:
    guards: [{ all_of: [/a, /b] }]
    reaction: s.stop
";
        let m = migrate_str(src).unwrap();
        assert_eq!(
            m.output,
            "\
capabilities:
  pose: [/ndt]
  h_all_of: { all_of: [/a, /b] }
hazards:
  h:
    monitors: [h_all_of]
    reaction: s.stop
"
        );
    }

    const TRANSPORT: &str = "\
nodes:
  near:
    sub:
      objects: { max_transport: 0ms }   # its own wins
  far:
    sub:
      objects: { min_rate: 10Hz }
  empty:
    sub:
      objects: {}
  block:
    sub:
      objects:
        min_rate: 10Hz
        # a comment inside stays
topics:
  /objects:
    type: T
    sub: [near/objects, far/objects, empty/objects, block/objects]
    max_transport: { duration: 10ms, source: requirement }
  /flow: { type: T, max_transport: 3ms }
";

    /// rlm v0.3.25: a settle's string `observes:` becomes the map, and
    /// `early.drop` becomes `decrease`, in flow and block form.
    #[test]
    fn observes_becomes_a_map_and_drop_decrease() {
        let src = "\
nodes:
  op:
    paths:
      stop:
        trigger: { input: [a] }
        output: [o]
        safe_state:
          emits: o
          settle:
            duration: 2s
            supervise:
              reaction: r
              observes: h/kinematic_state   # kept
              early: { within: 1s, drop: 0.15 m/s }
";
        let m = migrate_str(src).unwrap();
        assert!(
            m.output
                .contains("observes: { input: h/kinematic_state }   # kept\n"),
            "{}",
            m.output
        );
        assert!(
            m.output
                .contains("early: { within: 1s, decrease: 0.15 m/s }"),
            "{}",
            m.output
        );
        // `early` itself is the platform file's (refused in a contract since
        // v0.3.36): it waits for the rename inside it, then moves on the
        // next pass carrying the current spelling.
        assert!(
            m.skipped.iter().any(|s| s.contains("early")),
            "{:?}",
            m.skipped
        );
        assert!(m.platform.is_empty(), "{:?}", m.platform);
        let next = migrate_str(&m.output).unwrap();
        assert!(!next.output.contains("early"), "{}", next.output);
        let flows: Vec<String> = next.platform.iter().map(|e| e.as_flow()).collect();
        assert_eq!(
            flows,
            [
                "realization: { nodes: { op: { supervise: { paths.stop.safe_state.settle: { early: { within: 1s, decrease: 0.15 m/s } } } } } }"
            ]
        );
        assert!(!migrate_str(&next.output).unwrap().changed());
    }

    /// rlm v0.3.24: an inline scale that is a reference profile's becomes
    /// `use:` of it; another scale is reported.
    #[test]
    fn integrity_levels_become_use_of_the_profile() {
        let src = "\
use:
  vehicle.braking: \"^1\"

integrity_levels: [QM, ASIL_A, ASIL_B, ASIL_C, ASIL_D]
hazards:
  h: { integrity: ASIL_B, ftti: 1s }
";
        let m = migrate_str(src).unwrap();
        assert!(m.output.contains("  iso26262: \"^1\"\n"), "{}", m.output);
        assert!(!m.output.contains("integrity_levels"), "{}", m.output);
        let src = "integrity_levels: [low, high]\nhazards: {}\n";
        let m = migrate_str(src).unwrap();
        assert!(m.output.contains("integrity_levels"), "{}", m.output);
        assert!(
            m.skipped.iter().any(|s| s.contains("no reference profile")),
            "{:?}",
            m.skipped
        );
    }

    /// rlm v0.3.24: a client's own transport becomes the link of its
    /// request leg; a service's is reported, since its clients may be in
    /// another contract.
    #[test]
    fn a_clients_transport_becomes_a_link_and_a_services_is_reported() {
        let src = "\
nodes:
  caller:
    cli:
      trigger: { max_transport: 2ms, timeout: 50ms }
services:
  /trigger: { type: T, max_transport: 3ms }
";
        let m = migrate_str(src).unwrap();
        let want = "\
nodes:
  caller:
    cli:
      trigger: { link: caller_trigger, timeout: 50ms }
services:
  /trigger: { type: T, max_transport: 3ms }

links:
  caller_trigger: { max_transport: 2ms }
";
        assert_eq!(m.output, want);
        assert!(
            m.skipped
                .iter()
                .any(|s| s.contains("services./trigger.max_transport")),
            "{:?}",
            m.skipped
        );
        // The service's value is left for the author, and refused (v0.3.27)
        // until it is moved onto a link its clients name.
        let e = crate::parse_manifest_str(&m.output)
            .unwrap_err()
            .to_string();
        assert!(
            e.contains("services./trigger.max_transport") && e.contains("link"),
            "{e}"
        );
        let back = crate::parse_manifest_str(
            &m.output
                .replace("{ type: T, max_transport: 3ms }", "{ type: T }"),
        )
        .unwrap();
        let cli = &back.nodes["caller"].cli["trigger"];
        assert_eq!(cli.link.as_deref(), Some("caller_trigger"));
        assert_eq!(crate::OptBound::ms(&cli.max_transport), Some(2.0));
    }

    #[test]
    fn s1_a_topic_transport_becomes_one_link_and_an_inline_one_its_own() {
        let m = migrate_str(TRANSPORT).unwrap();
        assert!(ids(&m).iter().all(|i| *i == "max-transport-link"));
        let want = "\
nodes:
  near:
    sub:
      objects: { link: near_objects }   # its own wins
  far:
    sub:
      objects: { min_rate: 10Hz, link: objects }
  empty:
    sub:
      objects: { link: objects }
  block:
    sub:
      objects:
        min_rate: 10Hz
        link: objects
        # a comment inside stays
topics:
  /objects:
    type: T
    sub: [near/objects, far/objects, empty/objects, block/objects]
  /flow: { type: T, max_transport: 3ms }

links:
  objects: { max_transport: { duration: 10ms, source: requirement } }
  near_objects: { max_transport: 0ms }
";
        assert_eq!(m.output, want);
        // `/flow` lists no subscriber here: the value may belong to another
        // contract's subscribers, so it is left, and said so.
        assert_eq!(m.skipped.len(), 1, "{:?}", m.skipped);
        assert!(m.skipped[0].contains("/flow") && m.skipped[0].contains("lists no subscriber"));
        // The transport each subscriber paid is its link's.
        let after = crate::parse_manifest_str(
            &m.output
                .replace("  /flow: { type: T, max_transport: 3ms }\n", ""),
        )
        .unwrap();
        for (n, paid) in [
            ("near", 0.0),
            ("far", 10.0),
            ("empty", 10.0),
            ("block", 10.0),
        ] {
            let sub = &after.nodes[n].subscribers["objects"];
            let link = sub.link.as_deref().expect("a link");
            assert_eq!(
                after.links[link]
                    .max_transport
                    .as_ref()
                    .and_then(|b| b.ms()),
                Some(paid),
                "{n}: the transport it paid is its link's"
            );
        }
    }

    #[test]
    fn s1_inline_transports_join_an_existing_links_block_under_fresh_names() {
        let src = "\
links:
  a_in: { max_transport: { duration: 1ms, source: requirement } }
nodes:
  a:
    sub:
      in:
        max_transport: 2ms
  b:
    sub:
      in: { max_transport: 4ms }
      other: { link: a_in }
";
        let m = migrate_str(src).unwrap();
        assert_eq!(
            m.output,
            "\
links:
  a_in: { max_transport: { duration: 1ms, source: requirement } }
  a_in_2: { max_transport: 2ms }
  b_in: { max_transport: 4ms }
nodes:
  a:
    sub:
      in:
        link: a_in_2
  b:
    sub:
      in: { link: b_in }
      other: { link: a_in }
"
        );
        crate::parse_manifest_str(&m.output).unwrap();
    }

    const TOLERANCE: &str = "\
nodes:
  n:
    paths:
      folded:
        sync: { policy: approximate }
        tolerance: 50ms
      same:
        sync: { policy: approximate, max_interval: 20ms }
        tolerance: 20ms
      differs:
        sync: { policy: approximate, max_interval: 20ms }
        tolerance: 30ms
      bare:
        tolerance: 50ms
";

    #[test]
    fn s1_tolerance_folds_into_an_existing_sync_only() {
        let m = migrate_str(TOLERANCE).unwrap();
        assert!(ids(&m).iter().all(|i| *i == "tolerance-sync"));
        assert_eq!(
            m.output,
            "\
nodes:
  n:
    paths:
      folded:
        sync: { policy: approximate, max_interval: 50ms }
      same:
        sync: { policy: approximate, max_interval: 20ms }
      differs:
        sync: { policy: approximate, max_interval: 20ms }
        tolerance: 30ms
      bare:
        tolerance: 50ms
"
        );
        assert_eq!(m.skipped.len(), 2, "{:?}", m.skipped);
        assert!(
            m.skipped
                .iter()
                .any(|s| s.contains("differs") && s.contains("two numbers"))
        );
        // No `sync:`: adding one changes the derived rate, so it is the
        // author's call, and the message says what each choice means.
        assert!(
            m.skipped
                .iter()
                .any(|s| s.contains("bare") && s.contains("SUM") && s.contains("MIN"))
        );
    }

    #[test]
    fn s1_tolerance_is_refused_naming_max_interval() {
        let e = crate::parse_manifest_str(TOLERANCE)
            .unwrap_err()
            .to_string();
        assert!(e.contains("max_interval") && e.contains("v0.3.16"), "{e}");
    }

    #[test]
    fn g3b_a_subscriber_in_another_file_leaves_the_topic_alone() {
        let src = "topics:\n  /t:\n    type: T\n    sub: [elsewhere/in]\n    max_transport: 5ms\n";
        let m = migrate_str(src).unwrap();
        assert!(!m.changed());
        assert!(m.skipped[0].contains("elsewhere/in"), "{:?}", m.skipped);
    }

    const NODE_DROP: &str = "\
nodes:
  a:
    pub:
      out: {}
    paths:
      main:
        output: [out]
        drop:
          max_count: 5 / 100
          max_consecutive: 3
  b:
    pub:
      x: {}
      y: {}
    paths:
      main:
        output: [x, y]
        drop: 1 / 10
  c:
    pub:
      z: {}
    paths:
      main: { output: [z], drop: 2 / 100 }
topics:
  a_out:
    type: T
    pub: [a/out]
  c_z: { type: T, pub: [c/z] }
event_chains:
  e2e:
    output: [a_out]
    drop: 1 / 10
";

    #[test]
    fn g3b_a_node_path_drop_moves_to_its_one_output_topic() {
        let m = migrate_str(NODE_DROP).unwrap();
        assert!(
            ids(&m)
                .iter()
                .all(|i| *i == "node-path-drop-topic" || *i == "chain-drop-removed")
        );
        let want = "\
nodes:
  a:
    pub:
      out: {}
    paths:
      main:
        output: [out]
  b:
    pub:
      x: {}
      y: {}
    paths:
      main:
        output: [x, y]
        drop: 1 / 10
  c:
    pub:
      z: {}
    paths:
      main: { output: [z] }
topics:
  a_out:
    type: T
    pub: [a/out]
    drop: { max_count: 5 / 100, max_consecutive: 3 }
  c_z: { type: T, pub: [c/z], drop: 2 / 100 }
event_chains:
  e2e:
    output: [a_out]
";
        assert_eq!(m.output, want);
        assert_eq!(m.skipped.len(), 2, "{:?}", m.skipped);
        assert!(
            m.skipped.iter().any(|s| s.contains("2 outputs (x, y)")),
            "{:?}",
            m.skipped
        );
        // The input does not parse (a node-path drop is refused); the output
        // would, but for `b`, which is a hand edit.
        assert!(crate::parse_manifest_str(NODE_DROP).is_err());
        let fixed = m.output.replace("        drop: 1 / 10\n  c:", "  c:");
        // A second pass deletes the moved drops (refused since v0.3.48):
        // neither topic has a subscriber here to carry a `max_outage`.
        let fixed = migrate_str(&fixed).unwrap().output;
        let after = crate::parse_manifest_str(&fixed).unwrap();
        assert!(after.topics["a_out"].lossless.is_none());
    }

    #[test]
    fn every_rewrite_has_a_distinct_id() {
        let mut ids: Vec<_> = REWRITES.iter().map(|r| r.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), REWRITES.len());
    }
}

#[cfg(test)]
mod phase94_tests {
    use super::*;

    /// A bare parameter name on a bundled `param` key becomes the read form,
    /// block and qualified spellings included; a value already a reference,
    /// a quantity, or a key of an extension the file does not carry is left.
    #[test]
    fn ext_param_read_rewrites_bare_names_only() {
        let src = "\
use: { vehicle.braking: \"^1\", my.ext: \"^1\" }
nodes:
  op:
    paths:
      p:
        output: [cmd]
        safe_state:
          emits: cmd
          settle:
            vehicle.braking/decel: target_acceleration   # qualified
            jerk: $(param target_jerk) m/s^3
            my.ext/decel: other
      q:
        output: [cmd]
        safe_state: { emits: cmd, settle: { decel: 2.5 m/s^2, jerk: target_jerk } }
";
        let m = migrate_str(src).unwrap();
        let paths: Vec<&str> = m.edits.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "nodes.op.paths.p.safe_state.settle.vehicle.braking/decel",
                "nodes.op.paths.q.safe_state.settle.jerk",
            ]
        );
        assert!(
            m.output.contains(
                "vehicle.braking/decel: $(param target_acceleration) m/s^2   # qualified"
            )
        );
        assert!(m.output.contains("jerk: $(param target_jerk) m/s^3 } }"));
        assert!(m.output.contains("my.ext/decel: other"));
        assert!(!migrate_str(&m.output).unwrap().changed());
    }
}

#[cfg(test)]
mod e8_tests {
    use super::*;

    fn run(src: &str) -> Migration {
        migrate_str(src).unwrap()
    }

    /// The vehicle keys without `use:`: the extension is added at the top
    /// of the body, the entry speed gains its unit, and the severity's scale
    /// is named; a second run changes nothing.
    #[test]
    fn e8_names_what_the_checker_would_load_implicitly() {
        let src = "\
# braking
hazards:
  blind:
    integrity: ASIL_B
    entry_speed: 8.33   # m/s
    monitors: [scan]
nodes:
  op:
    paths:
      p:
        output: [cmd]
        safe_state: { emits: cmd, settle: { decel: target_acceleration, jerk: target_jerk } }
";
        let m = run(src);
        assert_eq!(
            m.output,
            "\
# braking
use:
  vehicle.braking: \"^1\"
  iso26262: \"^1\"
hazards:
  blind:
    integrity: ASIL_B
    entry_speed: 8.33 m/s   # m/s
    monitors: [scan]
nodes:
  op:
    paths:
      p:
        output: [cmd]
        safe_state: { emits: cmd, settle: { decel: $(param target_acceleration) m/s^2, jerk: $(param target_jerk) m/s^3 } }
"
        );
        let ids: Vec<&str> = m.edits.iter().map(|e| e.rewrite).collect();
        assert_eq!(
            ids,
            [
                "use-implicit",
                "entry-speed-unit",
                "ext-param-read",
                "ext-param-read"
            ]
        );
        assert!(!run(&m.output).changed());
    }

    /// An existing `use:` is extended in either form; a used profile, or
    /// `integrity_levels:`, means the scale is named already.
    #[test]
    fn e8_extends_a_use_in_both_forms_and_respects_a_named_scale() {
        let flow = "use: { machine.iso13855: \"^1\" }\nhazards:\n  h:\n    integrity: SIL_2\n";
        assert_eq!(
            run(flow).output,
            "use: { machine.iso13855: \"^1\", iso26262: \"^1\" }\nhazards:\n  h:\n    integrity: SIL_2\n"
        );
        // Another extension may declare `entry_speed` itself: reported,
        // not guessed.
        let rail = "use: { rail.ebd: \"^0.1\", en50129: \"^1\" }\nhazards:\n  h:\n    integrity: SIL_4\n    entry_speed: 160 km/h\n";
        let m = run(rail);
        assert!(!m.changed());
        assert!(m.skipped[0].contains("rail.ebd"), "{:?}", m.skipped);
        let block = "use:\n  iec61508: \"^1\"\nhazards:\n  h:\n    integrity: SIL_2\n    entry_speed: 3 m/s\n";
        assert_eq!(
            run(block).output,
            "use:\n  iec61508: \"^1\"\n  vehicle.braking: \"^1\"\nhazards:\n  h:\n    integrity: SIL_2\n    entry_speed: 3 m/s\n"
        );
        let levels = "integrity_levels: [low, high]\nhazards:\n  h:\n    integrity: high\n";
        assert!(!run(levels).changed());
        // An undotted name that is not a reference profile may be one.
        let local = "use: { site_scale: \"^1\" }\nhazards:\n  h:\n    integrity: S2\n";
        let m = run(local);
        assert!(!m.changed());
        assert!(m.skipped[0].contains("may be a profile"), "{:?}", m.skipped);
    }

    /// A file with no root `version:` gets `use:` before its first key;
    /// one with a header gets it after the header's last key.
    #[test]
    fn e8_places_use_before_the_first_key_without_version() {
        let src = "# c\nhazards:\n  h:\n    integrity: ASIL_A\n";
        assert_eq!(
            run(src).output,
            "# c\nuse:\n  iso26262: \"^1\"\nhazards:\n  h:\n    integrity: ASIL_A\n"
        );
        let src = "rlm: v0.1.49\n\nhazards:\n  h:\n    integrity: ASIL_A\n";
        assert_eq!(
            run(src).output,
            "rlm: v0.1.49\nuse:\n  iso26262: \"^1\"\n\nhazards:\n  h:\n    integrity: ASIL_A\n"
        );
    }

    /// Phase 98 S4: a mode's `window:` is `min_dwell:`, block or flow, at
    /// the root and in an inline include.
    #[test]
    fn s4_renames_window_to_min_dwell() {
        let src = "modes:\n  tor:\n    window: { duration: 10s, param: h.t }\n  slow: { window: 2s, requires: [] }\nincludes:\n  sub:\n    modes:\n      m:\n        window: 1s\n";
        let m = run(src);
        assert_eq!(
            m.output,
            "modes:\n  tor:\n    min_dwell: { duration: 10s, param: h.t }\n  slow: { min_dwell: 2s, requires: [] }\nincludes:\n  sub:\n    modes:\n      m:\n        min_dwell: 1s\n"
        );
        assert!(
            m.edits.iter().all(|e| e.rewrite == "window-min-dwell"),
            "{:?}",
            m.edits
        );
        // The next pass takes `min_dwell:` on to `dwell:` (phase 107 D).
        let m2 = run(&m.output);
        assert!(
            m2.edits.iter().all(|e| e.rewrite == "min-dwell-dwell") && m2.edits.len() == 3,
            "{:?}",
            m2.edits
        );
        assert!(!run(&m2.output).changed());
    }

    /// Phase 98 N6: `guards`, `ingress`, `on_demand` and
    /// `trigger: spontaneous` become `monitors`, `arrival_curve`,
    /// `aperiodic` and `trigger: aperiodic`, block and flow, in an inline
    /// include too; a mapping writing both spellings is left.
    #[test]
    fn n6_renames_reach_every_level_and_form() {
        let src = "hazards:\n  h: { guards: [a], ftti: 1s }\nnodes:\n  n:\n    pub:\n      cmd: { on_demand: true }\n    sub:\n      in:\n        ingress: { rate_hz: 10, burst: 2 }\n    paths:\n      p: { trigger: spontaneous, output: [cmd] }\n      q:\n        trigger: \"spontaneous\"\nincludes:\n  sub:\n    hazards:\n      g:\n        guards: [b]\n        monitors: [c]\n";
        let m = run(src);
        assert_eq!(
            m.output,
            "hazards:\n  h: { monitors: [a], ftti: 1s }\nnodes:\n  n:\n    pub:\n      cmd: { aperiodic: true }\n    sub:\n      in:\n        arrival_curve: { rate: 10Hz, burst: 2 }\n    paths:\n      p: { trigger: aperiodic, output: [cmd] }\n      q:\n        trigger: \"aperiodic\"\nincludes:\n  sub:\n    hazards:\n      g:\n        guards: [b]\n        monitors: [c]\n"
        );
        assert_eq!(m.edits.len(), 7, "{:?}", m.edits);
        assert_eq!(m.skipped.len(), 1, "{:?}", m.skipped);
        assert!(
            m.skipped[0].contains("includes.sub.hazards.g.guards"),
            "{:?}",
            m.skipped
        );
    }

    /// play_launch phase 107 A4: a timer's `param` and `period_param` become
    /// the read form, block and flow; a rate in the map form, or one
    /// reading another parameter, is left. The output reads with no
    /// deprecated spelling.
    #[test]
    fn a_timer_param_becomes_the_read_form() {
        let src = "nodes:\n  n:\n    paths:\n      tick:\n        trigger: { timer: { rate: 10Hz, param: update_rate, jitter: 2ms } }\n        output: [b]\n      slow:\n        trigger:\n          timer:\n            rate: 2Hz\n            period_param: period_s   # seconds\n        output: [b]\n      last:\n        trigger: { timer: { rate: 5Hz, param: r } }\n        output: [b]\n      kept:\n        trigger: { timer: { rate: { value: 4Hz, source: allocated }, param: k } }\n        output: [b]\n    pub:\n      b: {}\n";
        let m = run(src);
        assert_eq!(
            m.output,
            "nodes:\n  n:\n    paths:\n      tick:\n        trigger: { timer: { rate: $(param update_rate) Hz, jitter: 2ms } }\n        output: [b]\n      slow:\n        trigger:\n          timer:\n            period: $(param period_s) s\n        output: [b]\n      last:\n        trigger: { timer: { rate: $(param r) Hz } }\n        output: [b]\n      kept:\n        trigger: { timer: { rate: { value: 4Hz, source: allocated }, param: k } }\n        output: [b]\n    pub:\n      b: {}\n"
        );
        assert!(
            m.edits.iter().all(|e| e.rewrite == "timer-param-read"),
            "{:?}",
            m.edits
        );
        // The jitter is a target fact (K12), reported separately.
        let timer: Vec<_> = m
            .skipped
            .iter()
            .filter(|s| s.starts_with("timer-param-read"))
            .collect();
        assert_eq!(timer.len(), 1, "{:?}", m.skipped);
        assert!(timer[0].contains("paths.kept"), "{:?}", m.skipped);
        assert!(
            m.skipped.iter().any(|s| s.starts_with("contract-measured")
                && s.contains("measured: { timers: { n/tick: { jitter: 2ms } } }")),
            "{:?}",
            m.skipped
        );
        assert!(!run(&m.output).changed());
    }

    /// rlm #108: `clock: synced` is reported with the platform-file entry
    /// that replaces it, never rewritten; `unsynced` says nothing.
    #[test]
    fn a_synced_link_clock_asks_for_the_targets_offset_bound() {
        let src = "links:\n  lan: { max_transport: 5ms, clock: synced }\n  ser: { max_transport: 9ms, clock: unsynced }\n";
        let m = run(src);
        let got: Vec<_> = m
            .skipped
            .iter()
            .filter(|s| s.starts_with("link-clock-offset"))
            .collect();
        assert_eq!(got.len(), 1, "{:?}", m.skipped);
        assert!(got[0].contains("links.lan.clock") && got[0].contains("clock_offset: { lan:"));
        assert!(!m.output.contains("clock_offset"), "nothing is written");
    }

    /// Register K11/K12: a bound's observations and a timer's jitter are
    /// reported with the platform-file `measured:` entry, never written.
    #[test]
    fn contract_measured_is_reported_with_the_platform_entry() {
        let src = "links:\n  ser:\n    max_transport: { duration: 56ms, source: { measured: { max: 46.42ms, n: 12, margin: 0.2, run: r1 } } }\nnodes:\n  n:\n    sub:\n      a: { max_latency: { duration: 30ms, source: { measured: { max: 25ms, margin: 0.2 } } } }\n";
        let m = run(src);
        assert_eq!(m.output, src, "nothing is written");
        let got: Vec<_> = m
            .skipped
            .iter()
            .filter(|s| s.starts_with("contract-measured"))
            .collect();
        assert_eq!(got.len(), 2, "{:?}", m.skipped);
        assert!(
            got.iter()
                .any(|s| s
                    .contains("measured: { links: { ser: { max: 46.42ms, n: 12, run: r1 } } }")),
            "{got:?}"
        );
        assert!(
            got.iter()
                .any(|s| s.contains("measured: { ages: { n/a: { max: 25ms } } }")),
            "{got:?}"
        );
    }

    /// play_launch phase 107 B: an input's `min_interarrival` moves under
    /// `arrival_curve:`, creating it, or adding to a flow or a block map.
    #[test]
    fn min_interarrival_moves_under_the_arrival_curve() {
        let src = "nodes:\n  n:\n    sub:\n      a: { min_rate: 10Hz, min_interarrival: 50ms }\n      b: { arrival_curve: { rate: 20Hz, burst: 2 }, min_interarrival: 10ms }\n      c:\n        arrival_curve:\n          rate: 5Hz\n          burst: 1\n        min_interarrival: 100ms\n    srv:\n      s: { max_response: 5ms, min_interarrival: 20ms }\n";
        let m = run(src);
        assert_eq!(
            m.output,
            "nodes:\n  n:\n    sub:\n      a: { min_rate: 10Hz, arrival_curve: { min_interarrival: 50ms } }\n      b: { arrival_curve: { rate: 20Hz, burst: 2, min_interarrival: 10ms } }\n      c:\n        arrival_curve:\n          rate: 5Hz\n          burst: 1\n          min_interarrival: 100ms\n    srv:\n      s: { max_response: 5ms, arrival_curve: { min_interarrival: 20ms } }\n"
        );
        assert!(m.skipped.is_empty(), "{:?}", m.skipped);
        let back = crate::parse_manifest_str(&m.output).unwrap();
        assert!(
            back.deprecated_spellings.is_empty(),
            "{:?}",
            back.deprecated_spellings
        );
        // The old place is refused since v0.3.36; the moved values are
        // the ones written.
        assert!(crate::parse_manifest_str(src).is_err());
        let ms = |d: Option<crate::duration::Duration>| d.map(|d| d.as_millis_f64());
        for (ep, want) in [("a", 50.0), ("b", 10.0), ("c", 100.0)] {
            assert_eq!(
                ms(back.nodes["n"].subscribers[ep].min_interarrival),
                Some(want),
                "{ep}"
            );
        }
        assert_eq!(
            back.nodes["n"].subscribers["b"]
                .arrival_curve
                .unwrap()
                .burst,
            2
        );
        assert_eq!(ms(back.nodes["n"].srv["s"].min_interarrival), Some(20.0));
        assert!(!run(&m.output).changed());
    }

    /// play_launch phase 107 N1: a miss's `tolerate` becomes `max` + `in`
    /// and its `consecutive` `max_consecutive`. A `drop:` is deleted
    /// (v0.3.48), its loss restated in time on the subscribers.
    #[test]
    fn miss_takes_the_weakly_hard_shape_and_drop_goes() {
        let src = "topics:\n  /a: { type: x/msg/A, drop: { max_count: 5 / 100, max_consecutive: 3 } }\n  /b:\n    type: x/msg/B\n    drop:\n      max_count: \"1 / 10\"\nnodes:\n  n:\n    paths:\n      p:\n        trigger: { input: [a] }\n        output: [o]\n        miss: { tolerate: 2 / 100, consecutive: 1 }\n    sub:\n      a: {}\n    pub:\n      o: {}\n";
        let m = run(src);
        assert_eq!(
            m.output,
            "topics:\n  /a: { type: x/msg/A }\n  /b:\n    type: x/msg/B\nnodes:\n  n:\n    paths:\n      p:\n        trigger: { input: [a] }\n        output: [o]\n        miss: { max: 2, in: 100, max_consecutive: 1 }\n    sub:\n      a: {}\n    pub:\n      o: {}\n"
        );
        assert!(crate::parse_manifest_str(src).is_err());
        let back = crate::parse_manifest_str(&m.output).unwrap();
        assert!(back.deprecated_spellings.is_empty());
        let at: Vec<_> = back.bounds().into_iter().map(|(k, _)| k).collect();
        assert_eq!(
            at,
            vec![
                "nodes.n.paths.p.miss.max",
                "nodes.n.paths.p.miss.max_consecutive",
            ]
        );
        assert!(!run(&m.output).changed());
    }

    /// nano-ros #6880 (v0.3.48): `max_age` becomes `max_latency` (the
    /// link's transport) and `max_outage` (the rest of the age); with no
    /// link, `max_outage` alone and a warning that the latency is
    /// unbudgeted. `param` and `source` stay.
    #[test]
    fn max_age_becomes_latency_and_outage() {
        let src = "links:\n  ser: { max_transport: 5ms }\nnodes:\n  n:\n    sub:\n      a: { link: ser, max_age: 50ms }\n      b: { max_age: { duration: 500ms, param: t, source: requirement } }\n      c:\n        link: ser\n        max_age: 4ms\n";
        let m = run(src);
        assert_eq!(
            m.output,
            "links:\n  ser: { max_transport: 5ms }\nnodes:\n  n:\n    sub:\n      a: { link: ser, max_outage: 45ms, max_latency: 5ms }\n      b: { max_outage: { duration: 500ms, param: t, source: requirement } }\n      c:\n        link: ser\n        max_outage: 4ms\n        max_latency: 5ms\n"
        );
        let back = crate::parse_manifest_str(&m.output).unwrap();
        let a = &back.nodes["n"].subscribers["a"];
        use crate::OptBound;
        assert_eq!(
            (a.max_latency.ms(), a.max_outage.ms()),
            (Some(5.0), Some(45.0))
        );
        assert!(
            m.skipped
                .iter()
                .any(|s| s.contains("nodes.n.sub.b.max_age")
                    && s.contains("latency is now unbudgeted")),
            "{:?}",
            m.skipped
        );
        assert!(
            m.skipped
                .iter()
                .any(|s| s.contains("nodes.n.sub.c.max_age") && s.contains("not below the age")),
            "{:?}",
            m.skipped
        );
        assert!(!run(&m.output).changed());
    }

    /// A `max_age` read from the launch tree (`$(param x) s`) cannot be
    /// split, so the key is renamed and `max_outage` keeps the read whole;
    /// with a link, `max_latency` is still the link's transport and a warning
    /// says the outage is looser by it. The result parses, and a second run
    /// changes nothing.
    #[test]
    fn a_param_read_max_age_becomes_max_outage() {
        let src = "links:\n  ser: { max_transport: 5ms }\nnodes:\n  n:\n    sub:\n      a: { max_age: $(param age) s }\n      b:\n        link: ser\n        max_age: $(param b_age) ms\n";
        let m = run(src);
        assert_eq!(
            m.output,
            "links:\n  ser: { max_transport: 5ms }\nnodes:\n  n:\n    sub:\n      a: { max_outage: $(param age) s }\n      b:\n        link: ser\n        max_outage: $(param b_age) ms\n        max_latency: 5ms\n"
        );
        crate::parse_manifest_str(&m.output).unwrap();
        assert!(
            m.skipped
                .iter()
                .any(|s| s.contains("nodes.n.sub.b.max_age") && s.contains("looser than the age")),
            "{:?}",
            m.skipped
        );
        assert!(
            m.skipped
                .iter()
                .any(|s| s.contains("nodes.n.sub.a.max_age")
                    && s.contains("latency is now unbudgeted")),
            "{:?}",
            m.skipped
        );
        assert!(!run(&m.output).changed());
    }

    /// nano-ros #6880 (v0.3.48): a topic's `drop` with `max_consecutive`
    /// K and a rate R becomes `max_outage: (K + 1) / R` on each subscriber;
    /// without them it is deleted naming the subscribers. An event chain's
    /// `drop` is deleted naming its last subscribers.
    #[test]
    fn drop_becomes_max_outage_or_a_warning() {
        let src = "topics:\n  /a: { type: T, rate: 10Hz, pub: [p/o], sub: [s/a, far/x], drop: { max: 1, in: 10, max_consecutive: 2 } }\n  /b: { type: T, sub: [s/b], drop: 1 / 10 }\nnodes:\n  s:\n    sub:\n      a: {}\n      b: {}\nevent_chains:\n  e: { output: [/b], max_latency: 1s, drop: 1 / 10 }\n";
        let m = run(src);
        assert_eq!(
            m.output,
            "topics:\n  /a: { type: T, rate: 10Hz, pub: [p/o], sub: [s/a, far/x] }\n  /b: { type: T, sub: [s/b] }\nnodes:\n  s:\n    sub:\n      a: { max_outage: 300ms }\n      b: {}\nevent_chains:\n  e: { output: [/b], max_latency: 1s }\n"
        );
        let warned = |path: &str, needle: &str| {
            m.skipped
                .iter()
                .any(|s| s.contains(path) && s.contains(needle))
        };
        assert!(warned("topics./a.drop", "`far/x`"), "{:?}", m.skipped);
        assert!(warned("topics./b.drop", "`s/b`"), "{:?}", m.skipped);
        assert!(warned("event_chains.e.drop", "`s/b`"), "{:?}", m.skipped);
        crate::parse_manifest_str(&m.output).unwrap();
        assert!(!run(&m.output).changed());
    }

    /// play_launch phase 107 N2-N6: the renamed keys follow, and so do the
    /// list's rule ids and paths.
    #[test]
    fn the_standard_names_follow() {
        let src = "acknowledged:\n  - { rule: ack-stale, at: hazards.h.detection, reason: r }\n  - rule: reaction-unguarded\n    at: nodes.n.sub.a.on_violation.within\n    reason: kept\nhazards:\n  h: { monitors: [/a], ftti: 1s, detection: 100ms, reaction: e }\nindependence:\n  - { of: [n, m], not_sharing: [process] }\nnodes:\n  n:\n    sub:\n      a:\n        state: true\n        on_violation: { on: [late], reaction: r }\n    paths:\n      r:\n        trigger: { input: [a] }\n        output: [o]\n    pub:\n      o: {}\n  m: {}\n";
        let m = run(src);
        assert_eq!(
            m.output,
            "deviations:\n  - { rule: deviation-stale, at: hazards.h.fdti, reason: r }\n  - rule: reaction-unguarded\n    at: nodes.n.sub.a.fault_reaction.within\n    reason: kept\nhazards:\n  h: { monitors: [/a], ftti: 1s, fdti: 100ms, reaction: e }\nindependence:\n  - { of: [n, m], coupling_factors: [process] }\nnodes:\n  n:\n    sub:\n      a:\n        sampled: true\n        fault_reaction: { on: [late], reaction: r }\n    paths:\n      r:\n        trigger: { input: [a] }\n        output: [o]\n    pub:\n      o: {}\n  m: {}\n"
        );
        assert!(m.skipped.is_empty(), "{:?}", m.skipped);
        let back = crate::parse_manifest_str(&m.output).unwrap();
        assert!(
            back.deprecated_spellings.is_empty(),
            "{:?}",
            back.deprecated_spellings
        );
        assert!(!run(&m.output).changed());
    }

    /// play_launch phase 107 D: the old mode keys become `dwell:`,
    /// `transitions:` and `{ lost: }` items, in flow and block form, and the
    /// result parses to the same modes.
    #[test]
    fn modes_take_dwell_and_transitions() {
        let src = "modes:\n  driving: { requires: [cam], fallback: [takeover, hold, stop] }\n  takeover:\n    requires: [cam]\n    min_dwell: { duration: { min: 8s, max: 15s }, param: h.t, source: requirement }\n    advance: { holds: margin }\n    exit: { holds: driver, to: manual }\n  hold:\n    requires: [steer]\n    requires_lost: [hpc]\n    min_dwell: 2s\n  side: { requires_lost: [a, b], min_dwell: { duration: 1s }, exit: { holds: c, to: manual } }\n  stop: {}\n  manual: {}\n";
        let m = run(src);
        assert_eq!(
            m.output,
            "modes:\n  driving: { requires: [cam], fallback: [takeover, hold, stop] }\n  takeover:\n    requires: [cam]\n    dwell: { min: 8s, max: 15s, param: h.t, source: requirement }\n    transitions: [{ to: manual, guard: { holds: driver } }, { to: hold, guard: { holds: margin } }]\n  hold:\n    requires: [steer, { lost: hpc }]\n    dwell: { min: 2s }\n  side: { requires: [{ lost: a }, { lost: b }], dwell: { min: 1s }, transitions: [{ to: manual, guard: { holds: c } }] }\n  stop: {}\n  manual: {}\n",
            "{:?}",
            m.skipped
        );
        assert!(m.skipped.is_empty(), "{:?}", m.skipped);
        assert!(crate::parse_manifest_str(src).is_err());
        let new = crate::parse_manifest_str(&m.output).unwrap();
        let t = &new.modes["takeover"];
        assert_eq!(t.exit.as_ref().unwrap().to, "manual");
        assert_eq!(t.advance.as_ref().unwrap().holds, "margin");
        assert_eq!(t.dwell_charged_ms(), Some(15000.0));
        assert_eq!(new.modes["hold"].requires_lost, ["hpc"]);
        assert_eq!(new.modes["side"].requires_lost, ["a", "b"]);
        assert!(
            new.deprecated_spellings.is_empty(),
            "{:?}",
            new.deprecated_spellings
        );
        assert!(!run(&m.output).changed());
    }

    /// An advance whose next level the file cannot name, and an exit to
    /// the next level, are left for a hand edit.
    #[test]
    fn a_transition_the_file_cannot_tell_apart_is_left() {
        let src = "modes:\n  a: { fallback: [t, x] }\n  b: { fallback: [t, y] }\n  t:\n    min_dwell: 2s\n    advance: { holds: m }\n  u:\n    min_dwell: 2s\n    exit: { holds: m, to: v }\n  c: { fallback: [u, v] }\n  x: {}\n  y: {}\n  v: {}\n";
        let m = run(src);
        assert!(
            m.edits
                .iter()
                .all(|e| e.rewrite != "exit-advance-transitions"),
            "{:?}",
            m.edits
        );
        assert_eq!(
            m.skipped
                .iter()
                .filter(|s| s.starts_with("exit-advance-transitions"))
                .count(),
            2,
            "{:?}",
            m.skipped
        );
    }

    /// play_launch phase 107 A1: a contract's reservation is reported, and
    /// nothing is written.
    #[test]
    fn a_contract_reservation_is_reported_not_moved() {
        let src = "nodes:\n  n:\n    sub:\n      a: { budget: 2ms, budget_period: 100ms }\n    srv:\n      t: { max_response: 5ms, budget: 1ms, budget_period: 20ms }\n";
        let m = run(src);
        assert!(!m.changed(), "{:?}", m.edits);
        assert_eq!(m.skipped.len(), 2, "{:?}", m.skipped);
        assert!(
            m.skipped
                .iter()
                .all(|s| s.starts_with("contract-reservation:")),
            "{:?}",
            m.skipped
        );
        let all = m.skipped.join("\n");
        for want in [
            "realization: { nodes: { n: { reservations: { sub.a: { budget: 2ms, period: 100ms } } } } }",
            "realization: { nodes: { n: { reservations: { srv.t: { budget: 1ms, period: 20ms } } } } }",
        ] {
            assert!(all.contains(want), "{want}\n{all}");
        }
    }

    /// Phase 107 C, nano-ros #6232: every realization key is deleted from
    /// the contract, so it parses again, and returned as the platform-file
    /// entry to write.
    #[test]
    fn contract_realization_is_moved_out() {
        let src = "nodes:\n  h:\n    sub:\n      scan: { fault_reaction: { on: omission, reaction: stop, mechanism: diagnostics } }\n    paths:\n      stop:\n        trigger: { input: [scan] }\n        output: [cmd]\n        max_latency: { duration: 5ms, supervise: { reaction: stop, mechanism: timer } }\n        miss: { max: 1, in: 10, action: skip_next }\nevent_chains:\n  e2e:\n    trigger: { input: [a] }\n    output: [b]\n    max_latency: 9ms\n    miss: { action: abort }\n";
        let m = run(src);
        assert_eq!(
            m.output,
            "nodes:\n  h:\n    sub:\n      scan: { fault_reaction: { on: omission, reaction: stop } }\n    paths:\n      stop:\n        trigger: { input: [scan] }\n        output: [cmd]\n        max_latency: { duration: 5ms, supervise: { reaction: stop } }\n        miss: { max: 1, in: 10 }\nevent_chains:\n  e2e:\n    trigger: { input: [a] }\n    output: [b]\n    max_latency: 9ms\n"
        );
        assert!(
            m.skipped
                .iter()
                .all(|s| !s.starts_with("contract-realization:")),
            "{:?}",
            m.skipped
        );
        let flows: Vec<String> = m.platform.iter().map(|e| e.as_flow()).collect();
        for want in [
            "realization: { nodes: { h: { fault_reaction: { scan: { mechanism: diagnostics } } } } }",
            "realization: { nodes: { h: { supervise: { paths.stop.max_latency: { mechanism: timer } } } } }",
            "realization: { nodes: { h: { deadline_policy: { stop: skip_next } } } }",
            "realization: { event_chains: { e2e: { deadline_policy: abort } } }",
        ] {
            assert!(flows.iter().any(|f| f == want), "{want} not in {flows:?}");
        }
        assert!(!run(&m.output).changed());
        // The contract the user was stuck with parses again.
        assert!(crate::parse_manifest_str(src).is_err());
        crate::parse_manifest_str(&m.output).unwrap();
    }

    /// A block mapping keeps the lines of what stays; two realization keys
    /// in one flow mapping are removed in one edit.
    #[test]
    fn contract_realization_block_and_shared_flow() {
        let src = "nodes:\n  h:\n    sub:\n      scan:\n        fault_reaction:\n          on: omission\n          reaction: stop\n          mechanism: diagnostics   # gone\n    paths:\n      stop:\n        trigger: { input: [scan] }\n        output: [cmd]\n        max_latency: { duration: 5ms, supervise: { reaction: stop, mechanism: timer, early: { after: 2ms } } }\n";
        let m = run(src);
        assert_eq!(
            m.output,
            "nodes:\n  h:\n    sub:\n      scan:\n        fault_reaction:\n          on: omission\n          reaction: stop\n    paths:\n      stop:\n        trigger: { input: [scan] }\n        output: [cmd]\n        max_latency: { duration: 5ms, supervise: { reaction: stop } }\n"
        );
        assert_eq!(m.platform.len(), 3, "{:?}", m.platform);
    }

    /// The entries merge into a platform file: appended when it has no
    /// `realization:`, merged into one it has, refused on a conflict.
    #[test]
    fn platform_entries_merge_into_a_platform_file() {
        let src = "nodes:\n  h:\n    sub:\n      scan: { fault_reaction: { on: omission, reaction: stop, mechanism: diagnostics } }\n";
        let m = run(src);
        let (out, changed) =
            merge_platform_entries("priority_assignment: manual\n", &m.platform).unwrap();
        assert!(changed);
        assert_eq!(
            out,
            "priority_assignment: manual\nrealization:\n  nodes:\n    h:\n      fault_reaction:\n        scan:\n          mechanism: diagnostics\n"
        );
        // Again: nothing to add.
        let (again, changed) = merge_platform_entries(&out, &m.platform).unwrap();
        assert!(!changed);
        assert_eq!(again, out);
        // Merged beside what the section holds, the rest of the file kept.
        let have = "# board\nrealization:\n  nodes:\n    g: { deadline_policy: { p: abort } }\noverrides: {}\n";
        let (out, _) = merge_platform_entries(have, &m.platform).unwrap();
        assert_eq!(
            out,
            "# board\nrealization:\n  nodes:\n    g:\n      deadline_policy:\n        p: abort\n    h:\n      fault_reaction:\n        scan:\n          mechanism: diagnostics\noverrides: {}\n"
        );
        // A different value is a conflict, and nothing is written.
        let other = "realization: \n  nodes:\n    h:\n      fault_reaction:\n        scan:\n          mechanism: watchdog\n";
        let e = merge_platform_entries(other, &m.platform).unwrap_err();
        assert!(e.0.contains("watchdog"), "{e}");
    }

    /// Phase 98: an acknowledgement of a renamed rule follows the rename,
    /// in block and flow form, quoted or not; other ids are left.
    #[test]
    fn an_acknowledged_old_rule_id_is_rewritten() {
        let src = "acknowledged:\n  - rule: severity-scale-conflict\n    at: integrity_levels\n    reason: kept\n  - { rule: \"severity-unknown\", at: x, reason: y }\n  - { rule: reaction-unguarded, at: modes.m.window, reason: w }\n";
        let m = run(src);
        assert_eq!(
            m.output,
            "deviations:\n  - rule: integrity-scale-conflict\n    at: integrity_levels\n    reason: kept\n  - { rule: \"integrity-unknown\", at: x, reason: y }\n  - { rule: reaction-unguarded, at: modes.m.dwell, reason: w }\n"
        );
        assert_eq!(m.edits.len(), 4, "{:?} {:?}", m.edits, m.skipped);
        assert!(!run(&m.output).changed());
    }

    /// Phase 98 N1: the integrity level's old key, at the root and in an
    /// inline include, beside `use-implicit` which reads either spelling.
    #[test]
    fn n1_renames_severity_to_integrity() {
        let src = "use: { iso26262: \"^1\" }\nseverity_levels: [QM, ASIL_A, ASIL_B, ASIL_C, ASIL_D]\nhazards:\n  h:\n    severity: ASIL_B   # kept\nincludes:\n  sub:\n    use: { iso26262: \"^1\" }\n    hazards:\n      g: { severity: QM }\n";
        let m = run(src);
        assert_eq!(
            m.output,
            "use: { iso26262: \"^1\" }\nintegrity_levels: [QM, ASIL_A, ASIL_B, ASIL_C, ASIL_D]\nhazards:\n  h:\n    integrity: ASIL_B   # kept\nincludes:\n  sub:\n    use: { iso26262: \"^1\" }\n    hazards:\n      g: { integrity: QM }\n"
        );
        assert!(
            m.edits.iter().all(|e| e.rewrite == "severity-integrity"),
            "{:?}",
            m.edits
        );
        // A second run takes the next step (v0.3.24): the scale is the
        // profile's, already used.
        let again = run(&m.output);
        assert!(
            again
                .edits
                .iter()
                .all(|e| e.rewrite == "integrity-levels-use"),
            "{:?}",
            again.edits
        );
        assert!(
            !again.output.contains("integrity_levels"),
            "{}",
            again.output
        );
        // Both spellings: the parser refuses it, migrate leaves it.
        let both = "hazards:\n  h:\n    severity: QM\n    integrity: QM\n";
        let m = run(both);
        assert!(m.edits.iter().all(|e| e.rewrite != "severity-integrity"));
        assert!(
            m.skipped.iter().any(|s| s.contains("both spellings")),
            "{:?}",
            m.skipped
        );
    }
}
