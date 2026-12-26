//! Core manifest types.

use serde::Serialize;
use std::collections::BTreeMap;

/// Argument declaration with optional type constraint.
#[derive(Debug, Clone, Default, Serialize)]
pub enum ArgDecl {
    /// Free string — no constraint (default).
    #[default]
    String,
    /// Boolean — only "true" or "false".
    Bool,
    /// Enum — one of the listed values.
    Choices(Vec<String>),
}

impl ArgDecl {
    /// Valid values for this arg type. None = unconstrained (free string).
    pub fn valid_values(&self) -> Option<Vec<&str>> {
        match self {
            ArgDecl::String => None,
            ArgDecl::Bool => Some(vec!["true", "false"]),
            ArgDecl::Choices(choices) => Some(choices.iter().map(|s| s.as_str()).collect()),
        }
    }
}

/// Top-level manifest.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Manifest {
    pub version: u32,
    /// The grammar release the file needs, as written in its `rlm:` header
    /// (`v0.1.49`, `0.1.49` or `>=0.1.49`; since v0.1.49). Checked against
    /// [`crate::GRAMMAR_VERSION`] before the body is read; `None` when the file
    /// states none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rlm: Option<String>,
    /// The extensions this contract uses (phase 91 E4), `use: { <name>:
    /// "<requirement>" }`, in the order written. A contract that uses one
    /// may write the keys it declares in the contexts it extends; without
    /// `use:` an unknown key stays an error.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub uses: Vec<UseDecl>,
    /// Manifest arguments — all mandatory. Values provided by scope args from record.json.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub args: BTreeMap<String, ArgDecl>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub nodes: BTreeMap<String, NodeDecl>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub topics: BTreeMap<String, TopicDecl>,
    /// Links (play_launch phase 97, `docs/design/links.md`): a transport
    /// stated once, with where its number comes from and how the system
    /// holds it, and named by the topics and subscribers that cross it.
    /// Visible to this manifest and its inline includes.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<String, LinkDecl>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub services: BTreeMap<String, ServiceDecl>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub actions: BTreeMap<String, ActionDecl>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub includes: BTreeMap<String, IncludeDecl>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub paths: BTreeMap<String, PathDecl>,
    /// Hazards (phase 71): the one place a fault-tolerant time interval is
    /// written. FDTI and FRTI are derived from the guards' detectors and the
    /// reaction's route; the FTTI is physics and belongs to the hazard.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub hazards: BTreeMap<String, HazardDecl>,
    /// Named guard groups (phase 75). A function is what a set of topics
    /// together provide; a mode requires functions, and a hazard may guard
    /// one by name instead of repeating its members.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub functions: BTreeMap<String, FunctionDecl>,
    /// Operational modes (phase 75): what each requires, and the ordered
    /// ladder to fall to when it is lost.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub modes: BTreeMap<String, ModeDecl>,
    /// Independence requirements (play_launch phase 101,
    /// `docs/design/fault-tolerance.md` §4.5): each entry names nodes or
    /// functions that must not share the listed deployment facts, pairwise.
    /// In the order written.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub independence: Vec<IndependenceDecl>,
    /// Findings the author has read and keeps (play_launch phase 85 D8), in
    /// the order written: `acknowledged: [{ rule, at, reason }]`. Only at a
    /// contract's root. The consumer reports a matching warning or info as
    /// acknowledged rather than dropping it, refuses an entry that matches an
    /// error, and warns on one that matches nothing.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub acknowledged: Vec<AckDecl>,
    /// `exports:` (since v0.3.68, register K55,
    /// `docs/design/visibility-and-exports.md`): this scope is CLOSED, and a
    /// topic, service or action declared inside it may be used from outside
    /// only as listed here. `None`: the scope is open and restricts nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exports: Option<ExportsDecl>,
    /// `let:` (play_launch phase 94): names for values, stated once and read
    /// as `$(let <name>)`, in the order written. Root only.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lets: Vec<crate::values::LetDecl>,
    /// Every value that reads the launch tree or a `let:` entry (`$(param
    /// …)`, `$(var …)`, `$(let …)`), by the dotted path of its scalar, with
    /// the expression and, once a consumer resolved the contract, the
    /// value and what it read. The value itself is in its key, as any
    /// written one; an unresolved one leaves its key absent.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub value_refs: Vec<crate::values::ValueRef>,
    /// Keys and values written under a spelling the S3 rename release
    /// (v0.3.19) replaced, read for one release and reported by the
    /// consumer as `deprecated-spelling`; `migrate` rewrites each.
    /// Collected for the whole file on the root manifest, each with its
    /// full dotted path. Not serialized: a serialized manifest is written
    /// in the new names.
    #[serde(skip)]
    pub deprecated_spellings: Vec<DeprecatedSpelling>,
    /// The items [`crate::filter_manifest`] removed because their
    /// `if:`/`unless:` is false (v0.3.53), by the dotted path a diagnostic
    /// names them with: `nodes.<n>`, `nodes.<n>.paths.<p>`, `topics.<t>`,
    /// `services.<s>`, `actions.<a>`, `event_chains.<c>`, `includes.<i>`
    /// (an include's own, under `includes.<i>.`). Such an item is not
    /// declared in this launch configuration: nothing under it is read,
    /// and a finding under it cannot occur
    /// ([`Manifest::undeclared_at`]). Empty before filtering.
    #[serde(skip)]
    pub undeclared: Vec<String>,
    // Where each budget comes from (phase 10 B7) is the `source` of its
    // [`crate::Bound`] (phase 90 G2); [`Manifest::budget_sources`] lists
    // them by dotted contract path.
}

/// `source:` on a bound (phase 10 B7): where the number comes from.
///
/// A measured budget is the largest value some runs observed, plus a margin;
/// it is NOT an upper bound, and a consumer must not present a total that
/// contains one as if it were.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BudgetSource {
    pub kind: SourceKind,
    /// `measured` only, and optional there: the observations the budget was
    /// sized from, which the consumer reproduces (`budget-rule`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub measured: Option<Measurement>,
    /// `derived` only, and optional there (phase 91 E1): what derived the
    /// value. An extension writes it when it fills a core bound; a contract
    /// may write one by hand, and the consumer reads the bound the same way
    /// either way. A bare `source: derived` carries none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub derived: Option<Box<Derivation>>,
}

/// The record of a derived value (phase 91 E1): the extension that
/// computed it, its identity, the inputs it read and the steps it took.
/// The consumer prints it (`derived by`) and never recomputes it; checking
/// that the record matches the extension is the extension system's job
/// (E4, E7).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Derivation {
    /// The extension, a dotted name (`vehicle.braking`).
    pub by: String,
    /// Its version, `MAJOR.MINOR.PATCH`.
    pub version: String,
    /// The sha256 of the extension's canonical ASCII form, 64 lowercase hex
    /// digits; `None` when the record does not say.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// The inputs read, name to value as written (`entry_speed: 8.33 m/s`),
    /// in the order written.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<(String, String)>,
    /// The steps, one line each, in order (`v_r = a^2/(2j) = 2.0833 m/s`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub trace: Vec<String>,
}

/// The provenances a budget can have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    /// Chosen: a hazard analysis, a decision, a configured parameter.
    Requirement,
    /// The observed maximum of runs plus a margin. Not a bound.
    Measured,
    /// Computed from other numbers of the contract or the image's parameters.
    Derived,
    /// An upper bound from an analysis (WCET, response time, link schedule).
    Analysed,
    /// Chosen inside a range the consumer derives from the rest of the
    /// contract (phase 93): a timer's period between what its executor can
    /// carry and what the hazards' intervals allow. The consumer refuses a
    /// value outside the range.
    Allocated,
}

impl SourceKind {
    pub const ALL: [SourceKind; 5] = [
        SourceKind::Requirement,
        SourceKind::Measured,
        SourceKind::Derived,
        SourceKind::Analysed,
        SourceKind::Allocated,
    ];

    /// The contract spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            SourceKind::Requirement => "requirement",
            SourceKind::Measured => "measured",
            SourceKind::Derived => "derived",
            SourceKind::Analysed => "analysed",
            SourceKind::Allocated => "allocated",
        }
    }
}

/// `supervise:` on a budget (phase 93): the runtime checks the budget while
/// the system runs, and a miss starts a fallback. The user states the
/// expectation and the fallback; the consumer derives the detection delay
/// and checks that the overrun case still fits the hazard's interval.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Supervision {
    /// What a miss starts.
    #[serde(flatten)]
    pub reaction: SuperviseReaction,
    /// What checks the budget. A realizer's choice, so since v0.3.34 the
    /// target's platform file states it (`realization:`); a contract's
    /// `mechanism:` is read this release with a warning. See
    /// [`Self::mechanism_from`] for which one this is.
    pub mechanism: SuperviseMechanism,
    /// Where [`Self::mechanism`] came from (play_launch phase 107 C). An
    /// [`Realized::Unstated`] mechanism holds a placeholder the consumer
    /// must not judge by: [`Manifest::apply_realization`] reports it.
    #[serde(skip)]
    pub mechanism_from: Realized,
    /// A settle's supervision only (v0.1.62; a map since v0.3.25): what the
    /// platform watches to see the safe state reached. The consumer derives
    /// how late it is seen from the input (its period + its transport) and
    /// adds that to the supervised deadline. Refused on any other budget.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observes: Option<Observes>,
    /// A settle's supervision only (v0.3.1): an earlier, weaker check of
    /// the same settle. At `within` after the command (+ the observation)
    /// the vehicle must have shed at least `drop` of its speed, or be at
    /// standstill; a vehicle that has not starts the same reaction, at that
    /// earlier due instead of the settle's end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub early: Option<EarlyCheck>,
    /// v0.3.2: the reaction hands its output back and resumes it. Once the
    /// reaction has run, the path that normally publishes the reaction's
    /// output takes it over again when it next runs; if that path then
    /// stays silent for `after`, the reaction resumes the output, once and
    /// for good. The consumer charges the gap (`after` + the supervision's
    /// detection delay) once on every overrun row whose fallback is this
    /// supervision's reaction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume: Option<Resume>,
}

/// `supervise: { ..., observes: { input, reached } }` on a settle (v0.3.25;
/// the bare string before it is `input` alone).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Observes {
    /// The subscriber the safe state is seen on, `<node>/<subscriber>`.
    pub input: String,
    /// The predicate on the input's message that holds once the safe state
    /// is reached. Its field is the one an `early` check measures.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reached: Option<ValuePredicate>,
}

// A predicate's numbers are parsed finite, never NaN.
impl Eq for Observes {}

/// `supervise: { ..., resume: { after } }` (v0.3.2): how long the output
/// the reaction handed back may stay silent before the reaction resumes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Resume {
    pub after: ResumeAfter,
}

/// `resume.after`: a count of the handing-back path's own periods
/// (`3 periods`: the consumer reads the period from that path's timer), or
/// a duration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ResumeAfter {
    Periods(u32),
    Duration(crate::duration::Duration),
}

/// `supervise: { ..., early: { within, decrease } }` on a settle (v0.3.1;
/// `decrease` since v0.3.25, `drop` before it): the response check. The
/// platform arms a second due, command + `within` + the observation, and
/// at it judges the observed field (`observes.reached.field`) against the
/// value it saw when it armed: met when it has decreased by at least
/// `decrease`, or `reached` holds. A miss starts the supervision's
/// reaction, as the settle's miss does, so a command that never took effect
/// is caught at `within` rather than at the end of the whole settle. The
/// consumer charges an overrun row for it and checks `decrease` against
/// what the nominal profile changes the field by `within` (for a speed, an
/// extension's `derive settle.speed_lost`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EarlyCheck {
    /// From the safe state's command to the check (the observation is
    /// added by the consumer, as on the settle's own due).
    pub within: crate::duration::Duration,
    /// The least decrease by then, in SI units of `decrease_dim`, positive.
    pub decrease_si: f64,
    /// The dimension `decrease` was written in (SI base exponents: m, kg,
    /// s, A, K, mol, cd).
    pub decrease_dim: [i32; 7],
    /// `decrease` as written (`0.15 m/s`), for messages.
    pub decrease_text: String,
}

// `decrease_si` is parsed from a finite, positive literal, never NaN.
impl Eq for EarlyCheck {}

impl EarlyCheck {
    /// The decrease as a speed, m/s, when it was written as one.
    pub fn speed_mps(&self) -> Option<f64> {
        (self.decrease_dim == [1, 0, -1, 0, 0, 0, 0]).then_some(self.decrease_si)
    }
}

/// What a supervised budget's miss starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SuperviseReaction {
    /// `reaction: <path>`: a path of the budget's own node (as
    /// `on_violation.reaction` names one), else a scope path of the manifest.
    /// The consumer resolves which.
    Reaction(String),
    /// `enters: <mode>`: the mode's `reaction:` scope path runs.
    Enters(String),
}

impl SuperviseReaction {
    /// The name written, path or mode.
    pub fn name(&self) -> &str {
        match self {
            SuperviseReaction::Reaction(n) | SuperviseReaction::Enters(n) => n,
        }
    }
}

/// Where a realization value came from (play_launch phase 107 C): the
/// contract (deprecated since v0.3.34), the target's platform file, or
/// neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Realized {
    /// Neither states it.
    #[default]
    Unstated,
    /// The contract states it (the old place, read with a warning).
    Contract,
    /// The target's platform file states it (`realization:`).
    Platform,
}

/// What checks a supervised budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SuperviseMechanism {
    /// Checked in the executor's spin loop: catches a slow callback once it
    /// returns, not one that never does.
    Executor,
    /// An independent timer and thread: catches a slow callback and a stuck
    /// one.
    Timer,
}

impl SuperviseMechanism {
    pub const ALL: [SuperviseMechanism; 2] =
        [SuperviseMechanism::Executor, SuperviseMechanism::Timer];

    /// The contract spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            SuperviseMechanism::Executor => "executor",
            SuperviseMechanism::Timer => "timer",
        }
    }
}

impl std::fmt::Display for SuperviseMechanism {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What a budget's evidence amounts to (phase 93). Derived from its
/// `source:` and `supervise:`, never written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BudgetLevel {
    /// A measured budget nothing supervises: an observation, not a bound.
    Unsupervised,
    /// The runtime checks the budget and a miss starts a fallback.
    Supervised,
    /// An analysed upper bound.
    Bound,
}

impl BudgetLevel {
    /// `source: analysed` -> bound; `supervise:` stated -> supervised;
    /// `source: measured` alone -> unsupervised; anything else (a
    /// requirement, a derived or allocated value, no source) -> `None`: not
    /// evidence about the implementation.
    pub fn of(source: Option<&BudgetSource>, supervise: Option<&Supervision>) -> Option<Self> {
        match (source.map(|s| s.kind), supervise) {
            (Some(SourceKind::Analysed), _) => Some(BudgetLevel::Bound),
            (_, Some(_)) => Some(BudgetLevel::Supervised),
            (Some(SourceKind::Measured), None) => Some(BudgetLevel::Unsupervised),
            _ => None,
        }
    }

    /// The name `--explain` prints.
    pub fn as_str(self) -> &'static str {
        match self {
            BudgetLevel::Unsupervised => "unsupervised",
            BudgetLevel::Supervised => "supervised",
            BudgetLevel::Bound => "bound",
        }
    }
}

impl std::fmt::Display for BudgetLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One entry of `acknowledged:` (play_launch phase 85 D8): a finding the
/// author keeps, named by its rule id and the dotted path the diagnostic
/// reports, with why. All three are required and non-empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AckDecl {
    /// The rule id, as the diagnostic prints it (`reaction-unguarded`).
    pub rule: String,
    /// The diagnostic's dotted path (`hazards.lost_pose.reaction`).
    pub at: String,
    /// Why the finding is kept. Printed beside it.
    pub reason: String,
}

/// `supervision:` in a platform file (since v0.3.22): the platform terms
/// of a supervision's detection delay.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SupervisionPlatform {
    /// The period the monitor's clock is read at: the executor's tick, the
    /// supervision timer's resolution.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tick: Option<crate::duration::Duration>,
    /// The interrupt plus the thread switch a `timer` mechanism adds before
    /// its reaction runs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub switch: Option<crate::duration::Duration>,
}

impl std::fmt::Display for SourceKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The observations behind a measured budget: one or more terms, each sized
/// as `period + max x (1 + margin)` rounded up to the next millisecond, and
/// summed. A term with a `period` is a timer tick: the period is the
/// parameter the image runs and takes no margin; only the lateness beyond it
/// (`max`) does.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Measurement {
    /// The margin over the observed maximum, as a fraction (`0.2` = 20 %).
    pub margin: f64,
    pub terms: Vec<MeasuredTerm>,
    /// Where the observations were made (phase 97): a run directory, a
    /// date, a method -- free text, printed beside the budget. `measure`
    /// writes the run it read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
}

/// One measured term of a budget.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MeasuredTerm {
    /// The term's name in the `terms:` map; `None` for the single-term form.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The largest value observed (for a timer tick: the largest lateness
    /// beyond `period`).
    pub max: crate::duration::Duration,
    /// How many samples the maximum is over.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub n: Option<u64>,
    /// A timer tick's period, charged without margin.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub period: Option<crate::duration::Duration>,
}

impl MeasuredTerm {
    /// `period + max x (1 + margin)`, rounded up to the next millisecond.
    pub fn budget_ms(&self, margin: f64) -> f64 {
        let raw = self.period.map_or(0.0, |p| p.as_millis_f64())
            + self.max.as_millis_f64() * (1.0 + margin);
        // A product such as 50 x 1.2 lands a hair above 60 in binary; it is
        // 60, not 61.
        (raw - 1e-9).ceil()
    }
}

impl Measurement {
    /// The budget the rule gives: the sum of the terms' budgets.
    pub fn budget_ms(&self) -> f64 {
        self.terms.iter().map(|t| t.budget_ms(self.margin)).sum()
    }
}

/// The parameter that sets a timer's period (phase 10 B1), on the path's
/// own node: `trigger: { timer: { rate_hz: 10, param: update_rate } }` (a
/// rate in Hz) or `period_param: <name>` (a period in seconds). The binding
/// is the one a bound's `param` is (phase 90 G2): a
/// [`crate::ParamBinding::Own`], since the parameter is the path's node's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TimerParam {
    /// The parameter holds the rate, Hz.
    Rate(crate::bound::ParamBinding),
    /// The parameter holds the period, seconds.
    Period(crate::bound::ParamBinding),
}

impl TimerParam {
    /// The parameter's name on the path's node.
    pub fn name(&self) -> &str {
        self.binding().name()
    }

    /// The parameter binding, whichever unit it holds.
    pub fn binding(&self) -> &crate::bound::ParamBinding {
        match self {
            TimerParam::Rate(b) | TimerParam::Period(b) => b,
        }
    }
}

/// One operational mode (phase 75, `docs/design/operational-modes.md`).
///
/// A mode is available while every function it `requires` holds. Losing one
/// walks `fallback` in order and takes the first rung that is still
/// available; the rung's `reaction` is the scope path reaching its safe
/// state. Autoware's diagnostic graph is exactly this shape — `and`/`or`
/// over diag units, modes over functions — and `mrm_handler` walks the
/// ladder at runtime.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ModeDecl {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Function (or bare topic) names this mode needs.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub requires: Vec<String>,
    /// Modes to fall to, in order, when this one is lost.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fallback: Vec<String>,
    /// The scope path that reaches this mode's safe state, when it is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reaction: Option<String>,
    /// Requirement values that apply IN THIS MODE, pinned over the scalar
    /// declared elsewhere (`contract-axes.md` §3.3's mitigation cashed in:
    /// no requirement becomes a map).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub overrides: Vec<ModeOverride>,
    /// A timed, TRANSITIONAL degradation level (v0.1.46; `window:` before
    /// v0.3.3): the system stays in this mode at least `min_dwell` (a
    /// least-time bound, phase 90 G2, the switched-systems dwell time) and
    /// then takes the next level of the fallback sequence, even while this
    /// one is still available. A takeover request is the case it exists
    /// for. A level with a dwell is not a safe state, so it cannot be the
    /// minimal risk condition (`dwell-at-mrc` in the consumer).
    ///
    /// `min_dwell: 10s` (a bare duration) parses as a dwell with no
    /// parameter -- UNBOUND: nothing in the image is tied to the number,
    /// which the consumer reports (`dwell-unbound`) rather than refuses.
    /// The map form `{ duration, param: <node>.<parameter>, source }` is a
    /// budget's (phase 90 G2); its `param` is a [`crate::ParamBinding::Node`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_dwell: Option<crate::bound::Bound>,
    /// The longest the level lasts while it stays available (v0.3.18, the
    /// range form `min_dwell: { duration: { min, max } }`): the next level
    /// starts no later than this after the level went on, so it is what
    /// every level below is charged. `min_dwell`'s value is then the range's
    /// `min`, the least time promised. `None` for a single duration, which
    /// is both.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dwell_max: Option<crate::duration::Duration>,
    /// The way down out of a dwelling level before its least time (v0.3.18):
    /// while the level is active, the named function holding takes the next
    /// level of the fallback sequence at once. Only on a level with a
    /// `min_dwell` (a parse error otherwise). It shortens the level, never
    /// lengthens it, so what the levels below are charged is unchanged.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub advance: Option<ModeAdvance>,
    /// Functions (or bare topics) of which at least one must be LOST for
    /// this level to be available (v0.3.18): a level entered on a loss, such
    /// as one that exists only while another computer is gone. The walk
    /// skips it for a hazard whose fault removes none of them. Disjoint
    /// from `requires` (a parse error otherwise).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub requires_lost: Vec<String>,
    /// This level's own deadline (v0.3.18): the longest from the fault to
    /// the level being entered (detection, the dwelling levels waited out
    /// above it, its route and its settle), judged for every hazard whose
    /// walk reaches it (`level-within`), beside the hazard's `ftti`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub within: Option<crate::bound::Bound>,
    /// The one way out of a dwelling level that is not the next level
    /// (v0.1.46): while this mode is active, the named function holding ends
    /// the fallback sequence successfully in `to`. Only a level with a
    /// `min_dwell` may carry one --
    /// a parse error otherwise -- which keeps general transitions out of the
    /// grammar.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit: Option<ModeExit>,
    /// What this level commands (play_launch phase 100,
    /// `docs/design/safety-functions.md` §5): while it is active, every
    /// message on each named topic satisfies every predicate listed for it.
    /// A topic named here is a final element; its arbiter, the invariant
    /// and silence are derived by the consumer. Keyed by topic as written.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub commands: BTreeMap<String, Vec<ValuePredicate>>,
}

/// One `independence:` entry: `{ of: [...], not_sharing: [...] }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IndependenceDecl {
    /// Nodes or functions, pairwise independent. At least two.
    pub of: Vec<String>,
    /// The deployment facts no two of them may share. At least one.
    pub not_sharing: Vec<SharedFact>,
}

/// A deployment fact an independence requirement can be checked against.
/// A closed set: the facts the model and play_launch have
/// (`fault-tolerance.md` §6 decision 3). A host is not one: one resolved
/// model runs on one host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SharedFact {
    /// One OS process (composables in one container, unless `isolated`).
    Process,
    /// One container, in any container mode.
    Container,
    /// An overlapping CPU set (the platform file's `cpus`).
    Cpus,
}

impl SharedFact {
    pub const ALL: [SharedFact; 3] = [SharedFact::Process, SharedFact::Container, SharedFact::Cpus];

    pub fn as_str(self) -> &'static str {
        match self {
            SharedFact::Process => "process",
            SharedFact::Container => "container",
            SharedFact::Cpus => "cpus",
        }
    }
}

/// A parameter named across the contract: `<node>.<parameter>`, split at
/// the FIRST dot. A ROS node name cannot contain a dot and a parameter name
/// can (`turning_hazard_on.emergency`), so the split is unambiguous.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ParamRef {
    /// The node's name as the contract's `nodes:` map spells it.
    pub node: String,
    /// The parameter name, as the node's `params:` map spells it.
    pub name: String,
}

impl std::fmt::Display for ParamRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}", self.node, self.name)
    }
}

/// `modes.<m>.exit` (v0.1.46): `{ holds: <function>, to: <mode> }`.
///
/// v0.1.59 renamed `on:` to `holds:`, so that `on` names fault classes only
/// (`hazards.<h>.on`, `on_violation.on`); `on:` is refused since v0.3.15.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModeExit {
    /// The function whose holding ends the ladder -- typically a value
    /// function (`of:` + `when:`), such as "the control mode is MANUAL".
    pub holds: String,
    /// The mode the exit ends in: outside every `fallback:` list, or
    /// (v0.3.18) a level above this one in a fallback sequence that lists
    /// both, which the exit re-enters (`mode-exit-target` in the consumer).
    pub to: String,
}

impl ModeDecl {
    /// The dwell's least time, ms: `min_dwell`'s value (a range's `min`).
    pub fn dwell_min_ms(&self) -> Option<f64> {
        self.min_dwell.as_ref().and_then(crate::bound::Bound::ms)
    }

    /// What every level below a dwelling level is charged for it, ms: the
    /// range's `max`, else the single duration (v0.3.18).
    pub fn dwell_charged_ms(&self) -> Option<f64> {
        match self.dwell_max {
            Some(d) if self.min_dwell.is_some() => Some(d.as_millis_f64()),
            _ => self.dwell_min_ms(),
        }
    }
}

/// `modes.<m>.advance` (v0.3.18): `{ holds: <function> }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModeAdvance {
    /// The function whose holding leaves the dwelling level early, downward:
    /// a value function (`of:` + `when:`) such as "the domain margin is
    /// exhausted".
    pub holds: String,
}

/// A named function (phase 75): a guard group, lost when its topics are,
/// and -- the `of:` + `when:` form, v0.1.46 -- also lost BY VALUE, when the
/// predicate holds on a sample of one of its topics.
///
/// The three older shapes (a bare topic, a list, `{ all_of: [...] }`) carry
/// no predicate: they are lost only by silence. A value function is lost by
/// either, because silence also means "not known to be in the state the
/// predicate excludes". Which fault removes which kind is the consumer's
/// ladder selection: a `reported` fault removes the value functions on its
/// topic, an omission, late or loss fault removes both kinds.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FunctionDecl {
    pub group: MonitorGroup,
    /// Present only for the `{ of: [...], when: {...} }` form.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub when: Option<ValuePredicate>,
    /// A redundant group's count (play_launch phase 101, IEC 61508's MooN):
    /// held while at least `m` of the `all_of` members hold. Only on an
    /// `all_of` group; absent means 1 (1ooN, held while any member holds).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub m: Option<u32>,
}

/// A predicate on ONE scalar field of a topic's message (v0.1.46):
/// `when: { field: autonomous, equals: false }`.
///
/// Deliberately the smallest thing that names a value fault: one field (a
/// dotted path reaches into nested messages), one operator, one constant.
/// There are no conjunctions -- a second condition is a second function. The
/// contract describes the predicate the application evaluates; it never
/// generates it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ValuePredicate {
    /// The field, a dotted path from the message root (`autonomous`,
    /// `status.mode`). Checked against the `.msg` definition when the
    /// consumer can resolve it (`when-field-unknown`).
    pub field: String,
    pub op: CompareOp,
    pub value: PredicateValue,
}

/// The operator of a [`ValuePredicate`]. A closed set, written as the key
/// that carries the constant: `equals: false`, `lt: 16.7`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CompareOp {
    Equals,
    NotEquals,
    Lt,
    Le,
    Gt,
    Ge,
}

impl CompareOp {
    /// Every operator, in the order the grammar documents them.
    pub const ALL: [CompareOp; 6] = [
        CompareOp::Equals,
        CompareOp::NotEquals,
        CompareOp::Lt,
        CompareOp::Le,
        CompareOp::Gt,
        CompareOp::Ge,
    ];

    /// The key the operator is written as.
    pub fn key(self) -> &'static str {
        match self {
            CompareOp::Equals => "equals",
            CompareOp::NotEquals => "not_equals",
            CompareOp::Lt => "lt",
            CompareOp::Le => "le",
            CompareOp::Gt => "gt",
            CompareOp::Ge => "ge",
        }
    }

    /// The operator as the mathematical symbol, for messages.
    pub fn symbol(self) -> &'static str {
        match self {
            CompareOp::Equals => "==",
            CompareOp::NotEquals => "!=",
            CompareOp::Lt => "<",
            CompareOp::Le => "<=",
            CompareOp::Gt => ">",
            CompareOp::Ge => ">=",
        }
    }

    /// An ordering operator needs a number: `lt: false` is meaningless.
    pub fn is_ordering(self) -> bool {
        matches!(
            self,
            CompareOp::Lt | CompareOp::Le | CompareOp::Gt | CompareOp::Ge
        )
    }
}

/// The constant a [`ValuePredicate`] compares against.
///
/// An identifier in upper snake case (`MANUAL`, `NO_COMMAND`) is a MESSAGE
/// CONSTANT NAME, resolved against the `.msg` that declares the field; any
/// other string is a string literal. This is the ROS convention for
/// constants, so the rule costs nothing in a real message definition.
#[derive(Debug, Clone, PartialEq)]
pub enum PredicateValue {
    Bool(bool),
    Int(i64),
    Float(f64),
    Constant(String),
    Str(String),
    /// A value read from the launch tree or a `let:` entry (v0.3.18), as
    /// written, whose number is not known: a contract read with no launch
    /// tree. A consumer that holds the launch tree evaluates it to a
    /// [`PredicateValue::Float`] (SI units). Never judged while unknown,
    /// and never read as held.
    Read(String),
}

impl PredicateValue {
    /// Classify a YAML string: upper snake case is a constant name.
    pub fn from_text(s: &str) -> Self {
        let mut chars = s.chars();
        let is_constant = chars.next().is_some_and(|c| c.is_ascii_uppercase())
            && chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
        if is_constant {
            PredicateValue::Constant(s.to_string())
        } else {
            PredicateValue::Str(s.to_string())
        }
    }

    /// The value as a number, when it is one.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            PredicateValue::Int(i) => Some(*i as f64),
            PredicateValue::Float(f) => Some(*f),
            _ => None,
        }
    }
}

impl std::fmt::Display for PredicateValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PredicateValue::Bool(b) => write!(f, "{b}"),
            PredicateValue::Int(i) => write!(f, "{i}"),
            PredicateValue::Float(x) => write!(f, "{x}"),
            PredicateValue::Constant(c) => write!(f, "{c}"),
            PredicateValue::Str(s) => write!(f, "{s:?}"),
            PredicateValue::Read(r) => write!(f, "{r}"),
        }
    }
}

impl Serialize for PredicateValue {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            PredicateValue::Bool(b) => s.serialize_bool(*b),
            PredicateValue::Int(i) => s.serialize_i64(*i),
            PredicateValue::Float(x) => s.serialize_f64(*x),
            PredicateValue::Constant(c) | PredicateValue::Str(c) | PredicateValue::Read(c) => {
                s.serialize_str(c)
            }
        }
    }
}

/// One `modes.<m>.overrides` entry: a requirement named by its contract
/// path, and the value it takes in this mode.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ModeOverride {
    /// `paths.<name>.max_latency`, `nodes.<n>.sub.<e>.min_rate_hz`, …
    pub target: String,
    /// The value, as written. Typed at use against the target's own field.
    pub value: String,
}

/// A hazard: an outcome the system must react to in time (phase 71,
/// `docs/design/fault-reaction-primitives.md`).
#[derive(Debug, Clone, Default, Serialize)]
pub struct HazardDecl {
    /// Integrity level from the team's HARA (`ASIL_D`, `SIL_3`, …). Consumed,
    /// never computed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub integrity: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// What is watched. Each group is one fault: a single topic, or an
    /// `all_of` set whose fault is the loss of EVERY member (a redundant
    /// pair). Any group faulting is the hazard.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub monitors: Vec<MonitorGroup>,
    /// Which fault classes the guards report, as a set: `on: omission` and
    /// `on: [omission, late]` both parse (phase 82). EMPTY means the key was
    /// omitted, which means `FaultKind::DEFAULT` (read it through
    /// `HazardDecl::classes`). An explicit `on: []` is a parse error, so
    /// empty is never ambiguous. Order is as written,
    /// duplicates dropped. `reported` names an application detector's
    /// output topic -- the fault is whatever that node checks.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub on: Vec<FaultKind>,
    /// The fault-tolerant time interval: fault → hazardous event, absent
    /// reaction. The only new number; `FDTI + FRTI` must fit inside it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ftti: Option<crate::bound::Bound>,
    /// Fault to detection, when that is physics rather than a detector's
    /// timeout (phase 91 E1): an occlusion builds pressure for minutes
    /// before any threshold can see it. The consumer charges it BEFORE the
    /// detection it derives from the detectors, so stating it never buys
    /// slack. Usually derived by an extension (`source: { derived: ... }`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detection: Option<crate::bound::Bound>,
    /// The check that is this hazard's requirement when the requirement is
    /// not a time (phase 91 E1): a safety distance, an end of authority.
    /// A hazard states `ftti`, `deadline_by`, or both.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deadline_by: Option<CheckRef>,
    /// Keys a used extension declares in `hazard` (phase 91 E4), as
    /// written; empty without `use:`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ext: Vec<ExtKey>,
    /// The mode this hazard takes away, `leaves:` (`enters:` from v0.1.59
    /// to v0.3.18, read for one release): the mode whose fallback sequence
    /// it walks to a safe state. Exactly one of `leaves` and `reaction` is
    /// written; the parser refuses both. The field keeps its old name, as
    /// the model's does, so a consumer's code does not move this release.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enters: Option<String>,
    /// The scope path whose route reaches the safe state: a one-rung
    /// reaction. Before v0.1.59 a hazard also wrote the MODE it enters here;
    /// that spelling still parses for one release, and the consumer tells
    /// the two apart by lookup (a mode of the hazard's scope first) and
    /// reports it as deprecated, naming `enters:`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reaction: Option<String>,
    /// The VALUE that is the fault (v0.1.46), for a hazard whose guard is a
    /// detector's output: `on: reported` says some node checks something,
    /// and this names what. Only meaningful with `reported` among the fault
    /// classes (`when-requires-reported` in the consumer).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub when: Option<ValuePredicate>,
    /// The requirement of the hazard analysis this hazard implements (play_launch
    /// phase 100): an id, and optionally where it is written. The consumer
    /// names it in every diagnostic about the hazard.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requirement: Option<RequirementRef>,
}

/// `hazards.<h>.requirement: { id, source }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RequirementRef {
    /// The requirement's id in the hazard analysis (`R1`, `SG-04`).
    pub id: String,
    /// Where it is written (`HARA rev 3, section 4.2`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

impl HazardDecl {
    /// The fault classes this hazard claims: its `on:`, or
    /// `FaultKind::DEFAULT` when `on:` was omitted.
    pub fn classes(&self) -> Vec<FaultKind> {
        if self.on.is_empty() {
            FaultKind::DEFAULT.to_vec()
        } else {
            self.on.clone()
        }
    }

    /// The name the hazard's reaction starts from: the mode it `enters`, or
    /// the `reaction` it names. The consumer resolves it the one way it
    /// always has (a mode of the hazard's scope first, else a scope path),
    /// so the deprecated `reaction: <mode>` spelling keeps its meaning.
    pub fn entry(&self) -> Option<&String> {
        self.enters.as_ref().or(self.reaction.as_ref())
    }

    /// The key of [`Self::entry`] in a diagnostic path: `leaves` or
    /// `reaction`. A path names the current spelling (`leaves`, since
    /// v0.3.19) even where the file wrote `enters:`, as an `acknowledged:`
    /// path through the old key is mapped onto it.
    pub fn entry_key(&self) -> &'static str {
        if self.enters.is_some() {
            "leaves"
        } else {
            "reaction"
        }
    }
}

/// One entry of `use:` (phase 91 E4): an extension and the versions the
/// contract accepts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UseDecl {
    /// The extension, a dotted name (`vehicle.braking`).
    pub name: String,
    /// The requirement as written (`^1`, `~0.2`, `=1.0.0`, `>=1.0.0`).
    pub req: VersionReq,
}

/// A version requirement with cargo's meaning (phase 91 E4): `^1.2.3`
/// accepts `>=1.2.3, <2.0.0` (`<0.3.0` for `^0.2.3`, `<0.0.4` for `^0.0.3`),
/// `~1.2.3` accepts `>=1.2.3, <1.3.0`, `=1.2.3` that version only, `>=1.2.3`
/// that version or any later one. Missing components read as 0, so `^1` is
/// `^1.0.0` and `^0.1` is `^0.1.0`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(into = "String")]
pub struct VersionReq {
    pub op: ReqOp,
    pub major: u64,
    pub minor: Option<u64>,
    pub patch: Option<u64>,
}

/// The operator of a [`VersionReq`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReqOp {
    Caret,
    Tilde,
    Exact,
    AtLeast,
}

impl VersionReq {
    /// Parse `^1`, `~0.2.1`, `=1.0.0`, `>=1.0.0`; `None` when it is none of
    /// these.
    pub fn parse(text: &str) -> Option<VersionReq> {
        let t = text.trim();
        let (op, rest) = if let Some(r) = t.strip_prefix(">=") {
            (ReqOp::AtLeast, r)
        } else if let Some(r) = t.strip_prefix('^') {
            (ReqOp::Caret, r)
        } else if let Some(r) = t.strip_prefix('~') {
            (ReqOp::Tilde, r)
        } else {
            (ReqOp::Exact, t.strip_prefix('=')?)
        };
        let parts: Vec<&str> = rest.trim().split('.').collect();
        if parts.is_empty()
            || parts.len() > 3
            || parts
                .iter()
                .any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()))
        {
            return None;
        }
        let num = |i: usize| parts.get(i).map(|p| p.parse::<u64>().ok());
        let major = num(0)??;
        let minor = match num(1) {
            None => None,
            Some(v) => Some(v?),
        };
        let patch = match num(2) {
            None => None,
            Some(v) => Some(v?),
        };
        if op == ReqOp::Exact && patch.is_none() {
            return None;
        }
        Some(VersionReq {
            op,
            major,
            minor,
            patch,
        })
    }

    /// Whether `version` (`MAJOR.MINOR.PATCH`) satisfies the requirement.
    pub fn matches(&self, version: &str) -> bool {
        let v: Vec<u64> = match version
            .split('.')
            .map(|p| p.parse::<u64>())
            .collect::<Result<Vec<_>, _>>()
        {
            Ok(v) if v.len() == 3 => v,
            _ => return false,
        };
        let have = (v[0], v[1], v[2]);
        let lo = (self.major, self.minor.unwrap_or(0), self.patch.unwrap_or(0));
        match self.op {
            ReqOp::Exact => have == lo,
            ReqOp::AtLeast => have >= lo,
            ReqOp::Tilde => {
                let hi = match self.minor {
                    Some(m) => (self.major, m + 1, 0),
                    None => (self.major + 1, 0, 0),
                };
                have >= lo && have < hi
            }
            ReqOp::Caret => {
                let hi = if self.major > 0 || self.minor.is_none() {
                    (self.major + 1, 0, 0)
                } else if self.minor.unwrap_or(0) > 0 || self.patch.is_none() {
                    (0, self.minor.unwrap_or(0) + 1, 0)
                } else {
                    (0, 0, self.patch.unwrap_or(0) + 1)
                };
                have >= lo && have < hi
            }
        }
    }
}

impl std::fmt::Display for VersionReq {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let op = match self.op {
            ReqOp::Caret => "^",
            ReqOp::Tilde => "~",
            ReqOp::Exact => "=",
            ReqOp::AtLeast => ">=",
        };
        write!(f, "{op}{}", self.major)?;
        if let Some(m) = self.minor {
            write!(f, ".{m}")?;
        }
        if let Some(p) = self.patch {
            write!(f, ".{p}")?;
        }
        Ok(())
    }
}

impl From<VersionReq> for String {
    fn from(r: VersionReq) -> String {
        r.to_string()
    }
}

/// A key an extension declares, as the contract wrote it (phase 91 E4).
/// The contract layer cannot type it -- only the extension knows its
/// dimension -- so it keeps the text and the consumer converts it with the
/// extension's value checker.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExtKey {
    pub key: String,
    pub value: ExtValue,
}

/// The value of an [`ExtKey`]: a scalar's text (`30 km/h`, `target_jerk`,
/// `15ms`) or a map's entries in order (a table: `{ 0 km/h: 0.75 m/s^2 }`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum ExtValue {
    Scalar(String),
    Map(Vec<(String, String)>),
}

/// `<extension>/<check>`: a check an extension declares (phase 91 E1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CheckRef {
    /// The extension, a dotted name (`machine.iso13855`).
    pub extension: String,
    /// The check's name inside it (`safety_distance`).
    pub check: String,
}

impl std::fmt::Display for CheckRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.extension, self.check)
    }
}

/// One guard: a topic, or a redundant set that faults only when all of its
/// members do.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MonitorGroup {
    pub members: Vec<String>,
    /// `true` for `all_of:`; `false` for a single topic (the degenerate
    /// all-of-one, spelled without the wrapper).
    pub all_of: bool,
}

/// What a detector detects. AADL EMV2's error-type library, restricted to
/// what the middleware can observe plus what a declared detector reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FaultKind {
    /// No message at all — liveliness lease expired.
    Omission,
    /// A message arrived, too late — QoS deadline or `max_latency` violated.
    Late,
    /// Samples lost: no on-time sample for longer than `max_outage`, or any
    /// loss on a `lossless` topic.
    Loss,
    /// An application detector published on the guarded topic; the fault is
    /// whatever it checks (covariance, plausibility, a value out of range).
    Reported,
    /// A supervised budget was overrun (phase 93): what a `supervise:`
    /// detects, for traces and verdicts. Not written in an `on:` list.
    Overrun,
    /// A message whose stamp equals the previous one from the same
    /// publisher (play_launch phase 101).
    Repetition,
    /// A message whose stamp is earlier than the previous one from the same
    /// publisher.
    Resequencing,
    /// A message from a publisher the contract does not name on the topic.
    Insertion,
}

impl FaultKind {
    /// The classes an omitted `on:` means (v0.3.15; play_launch phase 103 D5):
    /// the five the grammar had before v0.3.13. A class added since, or any
    /// later one, counts only where a hazard names it, so adding a class
    /// never changes what an existing `on:`-less hazard means. This is the
    /// one definition: the Linux and RTOS realizers both read it.
    pub const DEFAULT: [FaultKind; 5] = [
        FaultKind::Omission,
        FaultKind::Late,
        FaultKind::Loss,
        FaultKind::Reported,
        FaultKind::Overrun,
    ];
}

/// Where the runtime observer reads a violation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DetectMechanism {
    /// The subscription's QoS event callback (`on_deadline_missed`,
    /// `on_liveliness_changed`).
    #[default]
    Qos,
    /// A `diagnostic_updater` status on `/diagnostics`.
    Diagnostics,
    /// The node detects for itself, on its own clock for a silence: the
    /// reaction is then the path with that clock, never one the silent input
    /// triggers ([`crate::consequence::silence_is_noticed_by_the_node`]).
    Application,
}

/// The reaction edge (phase 71): declared on the SUBSCRIBER that detects,
/// because that is the party that times out and reacts — AUTOSAR WdgM's
/// "EXPIRED → configured reaction", the `cmd_vel` timeout of every mobile
/// base.
#[derive(Debug, Clone, Default, Serialize)]
pub struct OnViolation {
    /// Which fault classes trigger this reaction.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub on: Vec<FaultKind>,
    /// A path on THIS node the violation starts: one whose trigger includes
    /// the subscription, or a timer path that polls it (v0.3.44, register
    /// K34; [`crate::consequence::reaction_start`]).
    pub reaction: String,
    /// This hop's share of the fault reaction time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub within: Option<crate::bound::Bound>,
    #[serde(default)]
    pub mechanism: DetectMechanism,
    /// Where [`Self::mechanism`] came from (play_launch phase 107 C):
    /// unstated is the documented default, `qos`.
    #[serde(skip)]
    pub mechanism_from: Realized,
}

/// What a reaction path produces (phase 71): the topic it commands the safe
/// state on, and how long the plant takes to reach it — the one term of the
/// reaction time the software cannot derive. Expected to be measured.
#[derive(Debug, Clone, Default, Serialize)]
pub struct SafeState {
    pub emits: String,
    /// A written settle time: `settle: 2s`, shorthand for `settle: {
    /// duration: 2s }` (phase 90 G6), whose map form may also state its
    /// `source:`. Beside keys an extension derives the settle from, the
    /// written duration is what the consumer falls back to when a hazard
    /// does not write a key the derivation needs, and what it compares the
    /// derivation against (`settle-conflict`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settle: Option<crate::bound::Bound>,
    /// The vehicle's response (phase 10 B2; phase 90 G6 made it the
    /// settle's, not the profile's): `settle: { ..., response: <d> }`, the
    /// time from the braking command to the deceleration the plant then
    /// holds. Added to the settle, whether the settle is a written duration
    /// or derived by an extension; omitted means 0.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settle_response: Option<crate::bound::Bound>,
    /// The settle was written in its map form (`settle: { ... }`), so its
    /// bounds are keyed `settle.duration` and `settle.response`; the scalar
    /// `settle: 2s` is keyed `settle`.
    #[serde(skip)]
    pub settle_map: bool,
    /// `settle: { ..., supervise: { reaction | enters, mechanism, observes }
    /// }` (v0.1.62): the WHOLE settle is supervised, from the safe state's
    /// command to standstill: the derived profile (or the written
    /// duration) plus the response. The platform arms due = command +
    /// settle + how late it sees standstill, and a vehicle not at
    /// standstill by then starts the reaction. v0.1.61 kept a supervised
    /// written duration on its own bound; it lives here now, for either
    /// form.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settle_supervise: Option<Supervision>,
    /// Keys a used extension declares in `settle` (phase 91 E4), as
    /// written; without `use:`, only the legacy `decel` and `jerk`
    /// (v0.2.0, [`crate::extension::LEGACY_KEYS`]). With any, the settle
    /// may state no duration: an extension derives it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub settle_ext: Vec<ExtKey>,
}

impl SafeState {
    /// The vehicle's response in milliseconds: 0 when not written.
    pub fn response_ms(&self) -> f64 {
        use crate::bound::OptBound;
        self.settle_response.ms().unwrap_or(0.0)
    }

    /// The written settle in milliseconds, with the response added: what a
    /// written duration charges (`None` when no duration is written).
    pub fn written_settle_ms(&self) -> Option<f64> {
        use crate::bound::OptBound;
        self.settle.ms().map(|d| d + self.response_ms())
    }
}

/// Node declaration.
#[derive(Debug, Clone, Default, Serialize)]
pub struct NodeDecl {
    #[serde(rename = "if", skip_serializing_if = "Option::is_none")]
    pub if_condition: Option<String>,
    #[serde(rename = "unless", skip_serializing_if = "Option::is_none")]
    pub unless_condition: Option<String>,
    /// True if this is a ROS 2 lifecycle (managed) node. Rate, latency,
    /// and age contracts on this node's endpoints are runtime-gated on
    /// the node being in the Active state — publishers don't publish
    /// and subscribers don't run callbacks in Unconfigured/Inactive.
    /// Static checking is unaffected; this is a signal for runtime
    /// monitors to skip checks until the node is Active.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lifecycle: Option<bool>,
    #[serde(rename = "pub", skip_serializing_if = "BTreeMap::is_empty")]
    pub publishers: BTreeMap<String, EndpointProps>,
    #[serde(rename = "sub", skip_serializing_if = "BTreeMap::is_empty")]
    pub subscribers: BTreeMap<String, EndpointProps>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub srv: BTreeMap<String, SrvEndpointProps>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub cli: BTreeMap<String, EndpointProps>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub paths: BTreeMap<String, PathDecl>,
    /// Platform-agnostic scheduling criticality — a CLOSED set,
    /// `high` | `medium` | `low`, rejected with a parse error otherwise
    /// (phase 70: `urgent` used to schedule a node as if nothing had been
    /// declared, via a debug log). No priority numbers; a `SchedMapper`
    /// reads it as a rank.
    ///
    /// Since phase 72 the label is a CONSEQUENCE rather than a free
    /// declaration: a node that feeds, detects or reacts to a hazard takes
    /// that hazard's severity (max over hazards, mapped by
    /// [`crate::integrity::criticality_of`]), and `sched_derive` reads the
    /// derivation BEFORE any label. Since v0.1.59 a label on a node a hazard
    /// reaches is an error in the consumer (`derivable-criticality` when it
    /// agrees, `criticality-mismatch` when it does not; the fix is to delete
    /// it). The key stays live for the underivable case: a node no hazard
    /// reaches keeps its label, and it is the scheduler mapper's input there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub criticality: Option<String>,
    /// Which of this node's paths may NOT run concurrently (phase 67).
    ///
    /// Absent means **every path of this node serializes**, which is what both
    /// realizations already default to — `rclcpp`'s implicit per-node callback
    /// group is `MutuallyExclusive`, and embedded executors commonly default
    /// the same way. So nothing is written unless an author claims MORE
    /// concurrency than the safe answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concurrency: Option<ConcurrencyDecl>,
    /// The parameters this node declares, keyed by parameter name.
    ///
    /// Names and ROS 2 types only. The contract describes the node, and a
    /// capacity for a string or an array describes the board it is built
    /// for, so size bounds are deliberately NOT here. A map of
    /// `{ type: ... }` rather than a bare type so later fields (`read_only`,
    /// a description) are additive.
    ///
    /// Three states, and they stay distinct all the way to the model:
    ///
    /// - `None` -- no `params:` key: "not stated". The node keeps today's
    ///   behaviour everywhere, and a consumer that needs every node's
    ///   declarations (a store sized from them) must refuse, not guess.
    /// - `Some(empty)` -- `params: {}`: "declares no parameters". A statement,
    ///   so a launch value addressed to this node is undeclared.
    /// - `Some(names)` -- the parameters it declares.
    ///
    /// Serialized only when `Some`, so `{}` round trips as `{}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<BTreeMap<String, ParamDecl>>,
}

impl NodeDecl {
    /// The paths that read the sampled subscription `sub`: [`paths_reading`]
    /// over this node's paths.
    pub fn paths_reading(&self, sub: &str) -> Vec<&str> {
        paths_reading(&self.paths, sub)
    }

    /// Whether the timer path `path` can evaluate the subscription `sub` on
    /// its tick: [`crate::consequence::timer_polls`] over this node.
    pub fn timer_polls(&self, path: &str, sub: &str) -> bool {
        let sampled = self
            .subscribers
            .get(sub)
            .is_some_and(|s| s.state == Some(true));
        crate::consequence::timer_polls(path, sampled, &self.paths_reading(sub))
    }

    /// What [`crate::consequence::reaction_start`] needs to know about the
    /// fault reaction of `sub`. `None` when it states none. Call it once the
    /// platform file is applied: the mechanism is the target's.
    pub fn reaction_facts(&self, sub: &str) -> Option<crate::consequence::ReactionFacts> {
        self.reaction_facts_in(sub, None)
    }

    /// [`NodeDecl::reaction_facts`] with the QoS of the subscription's topic
    /// (`topics.<t>.qos`), which the subscriber's own `qos:` overrides field
    /// by field ([`QosDecl::effective`]): the detection time of a QoS event
    /// trigger is the effective deadline or lease (register K54).
    pub fn reaction_facts_in(
        &self,
        sub: &str,
        topic_qos: Option<&QosDecl>,
    ) -> Option<crate::consequence::ReactionFacts> {
        let props = self.subscribers.get(sub)?;
        let ov = props.on_violation.as_ref()?;
        let effective = QosDecl::effective(topic_qos, props.qos.as_ref());
        let qos = Some(&effective);
        let covers = |k: FaultKind| ov.on.is_empty() || ov.on.contains(&k);
        let det = crate::consequence::Detectors {
            deadline_ms: qos.and_then(|q| q.deadline).map(|d| d.as_millis_f64()),
            lease_ms: qos
                .and_then(|q| q.lease_duration)
                .map(|d| d.as_millis_f64()),
            max_outage_ms: props.max_outage.as_ref().and_then(crate::bound::Bound::ms),
            max_latency_ms: props.max_latency.as_ref().and_then(crate::bound::Bound::ms),
            mechanism: ov.mechanism,
        };
        Some(crate::consequence::ReactionFacts {
            polls: self.timer_polls(&ov.reaction, sub),
            silent: crate::consequence::silence_is_noticed_by_the_node(
                &ov.on,
                ov.mechanism,
                props.max_outage.is_some(),
            ),
            deadline_ms: qos.and_then(|q| q.deadline).map(|d| d.as_millis_f64()),
            lease_ms: qos
                .and_then(|q| q.lease_duration)
                .map(|d| d.as_millis_f64()),
            covers_late: covers(FaultKind::Late),
            covers_omission: covers(FaultKind::Omission),
            omission_detection_ms: crate::consequence::detection_ms(FaultKind::Omission, &det),
            late_detection_ms: crate::consequence::detection_ms(FaultKind::Late, &det),
        })
    }
}

/// The paths that read the sampled subscription `sub` (design issue 65):
/// the ones whose `reads:` names it, else, where no path names it, the
/// timer paths that state no `reads:` (the reading before v0.3.50: the node
/// caches the message and a timer path reads it; a timer path that writes
/// `reads:`, even `reads: []`, reads only what it lists, since v0.3.63, rlm
/// #46). One function, so every consumer lands a sampled read on the same
/// paths, whatever it holds a node's paths in.
pub fn paths_reading<'a>(paths: &'a BTreeMap<String, PathDecl>, sub: &str) -> Vec<&'a str> {
    let named: Vec<&str> = paths
        .iter()
        .filter(|(_, p)| p.reads.iter().any(|r| r == sub))
        .map(|(n, _)| n.as_str())
        .collect();
    if !named.is_empty() {
        return named;
    }
    paths
        .iter()
        .filter(|(_, p)| {
            !p.reads_stated && matches!(p.effective_trigger(), EffectiveTrigger::Timer { .. })
        })
        .map(|(n, _)| n.as_str())
        .collect()
}

/// One `nodes.<n>.params.<name>` entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ParamDecl {
    /// The ROS 2 parameter type. Required: a declaration without one says
    /// nothing a consumer could size or check.
    #[serde(rename = "type")]
    pub ty: ParamType,
    /// The value the contract assumes when no launch source sets the
    /// parameter (play_launch phase 94), as written: what a `$(param …)`
    /// reads then. Absent: an unset parameter is an error to read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
}

/// The ROS 2 parameter types (`rcl_interfaces/msg/ParameterType`, less
/// `NOT_SET`). A closed set: an unknown spelling is a parse error, never a
/// skip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ParamType {
    Bool,
    Integer,
    Double,
    String,
    ByteArray,
    BoolArray,
    IntegerArray,
    DoubleArray,
    StringArray,
}

impl ParamType {
    /// Every type, in `rcl_interfaces` order.
    pub const ALL: [ParamType; 9] = [
        ParamType::Bool,
        ParamType::Integer,
        ParamType::Double,
        ParamType::String,
        ParamType::ByteArray,
        ParamType::BoolArray,
        ParamType::IntegerArray,
        ParamType::DoubleArray,
        ParamType::StringArray,
    ];

    /// The contract spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            ParamType::Bool => "bool",
            ParamType::Integer => "integer",
            ParamType::Double => "double",
            ParamType::String => "string",
            ParamType::ByteArray => "byte_array",
            ParamType::BoolArray => "bool_array",
            ParamType::IntegerArray => "integer_array",
            ParamType::DoubleArray => "double_array",
            ParamType::StringArray => "string_array",
        }
    }
}

impl std::fmt::Display for ParamType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for ParamType {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        ParamType::ALL
            .into_iter()
            .find(|t| t.as_str() == s)
            .ok_or(())
    }
}

/// Publisher/subscriber endpoint properties (all optional).
#[derive(Debug, Clone, Default, Serialize)]
pub struct EndpointProps {
    /// Declare this endpoint only when the condition holds (since v0.3.59,
    /// autoware-contract #85): the code creates it only under some launch
    /// arguments. Evaluated and cleared by [`crate::filter_manifest`].
    #[serde(rename = "if", skip_serializing_if = "Option::is_none")]
    pub if_condition: Option<String>,
    /// Declare this endpoint unless the condition holds (since v0.3.59).
    #[serde(rename = "unless", skip_serializing_if = "Option::is_none")]
    pub unless_condition: Option<String>,
    /// A rate bound: the publisher's promise, or the subscriber's need.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_rate_hz: Option<crate::bound::Bound>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_rate_hz: Option<crate::bound::Bound>,
    /// Sub endpoint (since v0.3.48): the longest delay of a delivered
    /// sample over this one hop, publish to take. A REQUIREMENT: a sample
    /// later than this counts as lost. The transport of the link the
    /// subscriber names must fit in it (`link-exceeds-latency`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_latency: Option<crate::bound::Bound>,
    /// Sub endpoint (since v0.3.48, replacing `max_age`): the longest
    /// interval, on the receiver's own monotonic clock, with no on-time
    /// sample, from the subscription's creation. A REQUIREMENT, monitored
    /// at run time. Its `param` (`max_outage: { duration: 500ms, param:
    /// <name> }`) is the parameter of this node, in seconds, whose resolved
    /// launch value must equal it (`max-outage-param` in the consumer): a
    /// [`crate::ParamBinding::Own`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_outage: Option<crate::bound::Bound>,
    /// Sub endpoint (since v0.3.55): how old a sample may already be when it
    /// is published, from the instant its data describes to its
    /// publication. A REQUIREMENT that names no source: it is judged once a
    /// launch tree binds the subscriber to a topic, by walking upstream to
    /// where the sample's stamp starts (`publish-age-unbounded`,
    /// `publish-age-exceeds`). With [`Self::max_latency`] and
    /// [`Self::max_outage`] it splits the data age at the take into three
    /// disjoint spans, so the age stays derived.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_publish_age: Option<crate::bound::Bound>,
    /// Pub endpoint (since v0.3.55): the most time from the instant the
    /// published data describes to its publication. A FACT about where an
    /// age starts, so it belongs on a path that stamps its own output (a
    /// timer, once or aperiodic path); on a publisher whose paths all copy an
    /// input's stamp it is refused (`source-latency-forwarder`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_latency: Option<crate::bound::Bound>,
    /// Sub endpoint (since v0.3.63): `required`, the subscriber takes only
    /// E2E protected samples, so its topic must declare `e2e: { data_id }`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub e2e: Option<E2eRequirement>,
    /// Sub endpoint (since v0.3.48): the share of each window `over` during
    /// which [`Self::max_outage`] holds. Requires `max_outage`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub availability: Option<Availability>,
    /// Sub endpoint (since v0.3.55, rlm #38): at most `max` outage
    /// episodes start in any window `in`; an episode is a gap between
    /// on-time takes longer than the topic's nominal gap.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outages: Option<Outages>,
    /// Sub endpoint: read-latest, not causal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<bool>,
    /// Sub endpoint: must receive at least once before operational.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub required: Option<bool>,
    /// Per-endpoint QoS override. Field-level merge with topic-level
    /// `qos:` — fields declared here override the topic default; fields
    /// not declared here inherit from the topic.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub qos: Option<QosDecl>,
    /// The transport of this endpoint's hop (a subscriber) or request leg
    /// (a client): the value of the link it names (`link:`), filled by
    /// `transport::apply_links`. Never written on the endpoint (v0.3.27).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_transport: Option<crate::bound::Bound>,
    /// The `loss` bound of the link this subscriber names (since v0.3.48),
    /// filled by `transport::apply_links` like [`Self::max_transport`].
    /// Never written on the endpoint.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link_loss: Option<crate::bound::Bound>,
    /// Sub endpoint: the link this subscriber's hop crosses (phase 97).
    /// Its `max_transport` is put in [`Self::max_transport`] once the
    /// manifest is parsed; writing both is refused.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// Sub endpoint: buffering discipline for a `sampled: true` subscription
    /// (Vocabulary v2, Phase 44.1 §3). `latest` (default) — staleness is
    /// the failure mode; `queue` — backlog is the failure mode, drained
    /// batch-wise by the consuming timer. Only meaningful alongside
    /// `sampled: true`; parse-time error otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub buffer: Option<Buffer>,
    /// The reaction this subscriber owes when its assumption is violated
    /// (phase 71). Subscribers only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_violation: Option<OnViolation>,
    /// Publisher only: this endpoint publishes when asked (a service call,
    /// an operator's command) and promises NO rate (since v0.1.49). Not the
    /// same as leaving `min_rate_hz` out, which says nothing:
    /// `on_demand: true` is a statement a consumer acts on -- no minimum
    /// rate is derived for the topic, no rate monitor is generated for the
    /// endpoint, and a subscriber that requires a rate of it is an error.
    /// The parser refuses it beside `min_rate_hz` and on any side but
    /// `pub:`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aperiodic: Option<bool>,
    /// Subscriber only: what this endpoint is made to ABSORB (since v0.1.64,
    /// nano-ros RFC-0074 / issue 0760) -- a token bucket of `rate_hz` with
    /// `burst` messages back to back. Not a QoS policy and not a rate the
    /// subscriber needs (`min_rate_hz` is that): it bounds the work the
    /// transport may hand the device, and a consumer enforces it on the
    /// device's read path and at the router. Both keys are required, so an
    /// unstated burst can never read as unbounded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arrival_curve: Option<ArrivalCurveDecl>,
    /// Subscriber only (since v0.1.68, nano-ros RFC-0108 D1): the least time
    /// between two arrivals at this input. With it the callback is a
    /// SPORADIC task (T_min); without it, or a rate bound, or a `budget`, an
    /// event input's arrivals are unbounded and no response-time analysis
    /// can bound the interference its callback adds. Not the same statement
    /// as `max_rate_hz`: a rate bounds arrivals per second on average, a
    /// minimum inter-arrival bounds every pair. Refused under `pub:`/`cli:`,
    /// and when it exceeds `1 / min_rate_hz` (the input would have to arrive
    /// both at least that often and at most that often).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_interarrival: Option<crate::duration::Duration>,
    /// Subscriber only (since v0.1.68, nano-ros RFC-0108 D1): the execution
    /// budget Q the callback may use per `budget_period` P. With it the
    /// callback is SERVED: put behind a server (sporadic, deferrable or
    /// constant-bandwidth) and analysed as a periodic task (Q, P). Requires
    /// `budget_period`; refused when Q exceeds P.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub budget: Option<crate::duration::Duration>,
    /// The server period P of [`Self::budget`] (since v0.1.68). Required by,
    /// and only meaningful beside, `budget`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub budget_period: Option<crate::duration::Duration>,
    /// Subscriber only (since v0.3.72): how the target holds this input to
    /// its [`Self::arrival_curve`] (or `arrival_curve.min_interarrival`).
    /// Never written in a contract: filled from the platform file's
    /// `realization.nodes.<n>.arrival_ceiling.sub.<e>` by
    /// [`crate::Manifest::apply_realization`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arrival_ceiling: Option<ArrivalCeiling>,
    /// Client only (since v0.1.69, nano-ros RFC-0108 D8.3): whether the
    /// code waits for the response inside the callback that sends the
    /// request (`blocking`) or sends it and drains the response on a later
    /// release (`async`). Absent means not stated: a consumer that checks
    /// blocking calls across preemption levels checks only a stated one,
    /// and reports an unstated one. Refused under `pub:`/`sub:`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub call: Option<CallMode>,
    /// Client only (since v0.2.5, play_launch phase 95): how long the code
    /// waits for the response before it gives up (`spin_until_future_complete`
    /// with a timeout, a pending-request prune, a tick-counting poll). A FACT
    /// about the code, `$(param …)`-capable. Absent means the client may wait
    /// forever, which is rclcpp's default: a reaction route through such a
    /// call is unbounded unless the rung is supervised (`call-unbounded`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout: Option<CallTimeout>,
    /// Client only (since v0.2.5): what the code does when `timeout` passes,
    /// the client's counterpart of a subscriber's `on_violation`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_timeout: Option<OnTimeout>,
    /// Client only (since v0.2.5): what the code does when the server
    /// answers and refuses (`success: false`): the mode it falls to or the
    /// event chain it runs, `{ enters }` or `{ reaction }`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_rejected: Option<String>,
    /// `on_rejected` was written `enters:` (since v0.3.19): the name is a
    /// mode. `false` with a name is `reaction:`, an event chain (a mode
    /// there is the pre-v0.3.19 spelling the consumer reports).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub on_rejected_enters: bool,
    /// How many times the node's code creates this endpoint, the same
    /// (kind, type, topic) each time (since v0.3.48). A FACT: two helpers
    /// in one node may each subscribe the same topic, and they are one
    /// contract entry. Absent means 1. At least 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    /// When the code creates it (since v0.3.48): `init`, before the node's
    /// first spin, or `deferred`, after it. Absent means `init`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created: Option<Created>,
}

/// A client's `timeout:` (since v0.2.5). A value read from the launch tree
/// that has no number yet keeps the key's presence: the code DOES give up,
/// and how soon is unknown, which is not the same as waiting forever.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CallTimeout {
    /// The wait, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<crate::duration::Duration>,
    /// The reference as written, when the value reads the launch tree.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub read: Option<String>,
}

impl CallTimeout {
    /// The wait in milliseconds, when known.
    pub fn ms(&self) -> Option<f64> {
        self.duration.map(|d| d.as_secs_f64() * 1000.0)
    }
}

/// A client's `on_timeout:` (since v0.2.5): `{ reaction }`, or `{ retry: {
/// attempts, backoff }, then: { reaction } }`. The parser keeps a retry with
/// no `attempts` or no `then:`: the consumer reports it
/// (`call-retry-unbounded`) when the call is on a reaction route, and only
/// there.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OnTimeout {
    /// The mode the call falls to, or the event chain that runs: directly,
    /// or in `then:` after the retries.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reaction: Option<String>,
    /// The name was written `enters:` (since v0.3.19): a mode. `false` with
    /// a name is `reaction:`, an event chain (a mode there is the
    /// pre-v0.3.19 spelling the consumer reports).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub enters: bool,
    /// The retries before the reaction, when stated.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry: Option<RetryDecl>,
}

/// `on_timeout.retry` (since v0.2.5).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RetryDecl {
    /// The tries in all, the first included (>= 1). Absent: unbounded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attempts: Option<u32>,
    /// The wait between two tries.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backoff: Option<crate::duration::Duration>,
}

impl OnTimeout {
    /// The tries in all: 1 without a retry, `None` when a retry states no
    /// bound.
    pub fn attempts(&self) -> Option<u32> {
        match &self.retry {
            None => Some(1),
            Some(r) => r.attempts,
        }
    }

    /// The backoff in milliseconds (0 when not stated).
    pub fn backoff_ms(&self) -> f64 {
        self.retry
            .as_ref()
            .and_then(|r| r.backoff)
            .map_or(0.0, |d| d.as_secs_f64() * 1000.0)
    }
}

/// When the code creates an endpoint (`created:`, since v0.3.48).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Created {
    /// Before the node's first spin.
    Init,
    /// After the node's first spin.
    Deferred,
}

/// How a client waits for its response (`cli.<e>.call`, and
/// `actions.<a>.call`; since v0.1.69).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CallMode {
    /// The callback that sends the request waits for the response. Under a
    /// preemptive executor the server must run at a more urgent level, or
    /// the wait is a priority inversion (a less urgent server) or a
    /// deadlock (a server at the client's own level).
    Blocking,
    /// The request is sent and the response is taken by a later callback;
    /// the sender never waits.
    Async,
}

/// A subscriber's arrival curve, `sub.<e>.arrival_curve: { rate_hz, burst }`
/// (since v0.1.64). See [`EndpointProps::arrival_curve`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ArrivalCurveDecl {
    /// Sustained messages per second the endpoint absorbs. Finite and > 0.
    pub rate_hz: f64,
    /// Messages that may arrive back to back before pacing applies. >= 1.
    pub burst: u32,
}

/// How a target holds an input to its declared arrival curve (since
/// v0.3.72): the platform file's
/// `realization.nodes.<n>.arrival_ceiling.<sub|srv>.<e>`, which
/// [`crate::Manifest::apply_realization`] folds into
/// [`EndpointProps::arrival_ceiling`] / [`SrvEndpointProps::arrival_ceiling`].
/// A realizer's choice, never the contract's.
///
/// Also a platform file's `measured.<target>.interrupts[].ceiling`, where it
/// says how the image holds an interrupt source to its stated rate.
/// Deserialized from `monitor`, `{ enforce: defer }` or `{ enforce: drop }`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArrivalCeiling {
    /// The node counts arrivals per window against the endpoint's
    /// `arrival_curve` and reports and reacts. Its releases are not proved
    /// by this: it is a monitored rate.
    Monitor,
    /// Arrivals beyond the curve are deferred or dropped, and counted, so
    /// the callback's releases keep the curve, with the enforcing mechanism
    /// as the premise.
    Enforce(BeyondCurve),
}

/// What [`ArrivalCeiling::Enforce`] does with an arrival beyond the curve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BeyondCurve {
    /// The message waits behind the curve: at most q/ρ behind a token
    /// bucket of rate ρ, or q·m behind a `min_interarrival` m, where q is
    /// the deferral queue's depth (the subscription's QoS depth). The wait
    /// adds to the input's latency. An arrival that finds the queue full is
    /// dropped and counted: that is loss, against `max_outage`. So `defer`
    /// is lossless only where the input's own arrival curve is known to fit.
    Defer,
    /// The arrival is dropped and counted: loss, against `max_outage`.
    Drop,
}

impl ArrivalCeiling {
    pub fn as_str(self) -> &'static str {
        match self {
            ArrivalCeiling::Monitor => "monitor",
            ArrivalCeiling::Enforce(BeyondCurve::Defer) => "enforce: defer",
            ArrivalCeiling::Enforce(BeyondCurve::Drop) => "enforce: drop",
        }
    }
}

/// `sub.<ep>.availability` (since v0.3.48): in every window of length
/// `over`, the time the subscription spends past its `max_outage` is at
/// most `(1 - min) * over`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Availability {
    /// The least share of each window that is available, in (0, 1].
    pub min: f64,
    /// The window, on the receiver's monotonic clock.
    pub over: crate::duration::Duration,
}

impl Availability {
    /// The down-time a window may hold, `(1 - min) * over`.
    pub fn budget(&self) -> crate::duration::Duration {
        crate::duration::Duration::from_nanos(
            ((1.0 - self.min) * self.over.as_nanos() as f64).round() as i64,
        )
    }
}

/// `sub.<ep>.outages` (since v0.3.55, rlm #38): at most `max` outage
/// episodes start in any sliding window of length `within`, on the
/// receiver's monotonic clock. An outage episode is a gap between on-time
/// takes longer than the topic's nominal gap, the longest gap a healthy
/// topic shows (`consequence::outage_nominal_gap_ms`: the fastest producing
/// timer's period plus its jitter, plus the subscriber's `max_latency`); `max_outage` bounds each episode's length,
/// this key how often episodes begin. Together they let silence and
/// availability compose along a chain (proof-plan.md, decision 2).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Outages {
    /// The most episodes that may start in one window, >= 1.
    pub max: u32,
    /// The window (`in`), on the receiver's monotonic clock, sliding.
    #[serde(rename = "in")]
    pub within: crate::duration::Duration,
}

/// Buffering discipline for a `sampled: true` subscriber endpoint
/// (Vocabulary v2, Phase 44.1 §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Buffer {
    /// Read-latest; staleness is the failure mode (today's implicit
    /// semantics — the default when `buffer:` is unset).
    Latest,
    /// Bounded queue, drained batch-wise by the consuming timer callback;
    /// backlog is the failure mode.
    Queue,
}

/// Service endpoint properties.
#[derive(Debug, Clone, Default, Serialize)]
pub struct SrvEndpointProps {
    /// Declare this server only when the condition holds (since v0.3.59).
    #[serde(rename = "if", skip_serializing_if = "Option::is_none")]
    pub if_condition: Option<String>,
    /// Declare this server unless the condition holds (since v0.3.59).
    #[serde(rename = "unless", skip_serializing_if = "Option::is_none")]
    pub unless_condition: Option<String>,
    /// Max time from request to response (runtime monitoring only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_response: Option<crate::bound::Bound>,
    /// The least time between two requests (since v0.1.68, nano-ros
    /// RFC-0108 D1). See [`EndpointProps::min_interarrival`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_interarrival: Option<crate::duration::Duration>,
    /// The execution budget per `budget_period` (since v0.1.68). See
    /// [`EndpointProps::budget`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub budget: Option<crate::duration::Duration>,
    /// The server period of `budget` (since v0.1.68).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub budget_period: Option<crate::duration::Duration>,
    /// How the target holds this server's requests to its
    /// `arrival_curve.min_interarrival` (since v0.3.72). Filled from the
    /// platform file's `realization.nodes.<n>.arrival_ceiling.srv.<e>` by
    /// [`crate::Manifest::apply_realization`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arrival_ceiling: Option<ArrivalCeiling>,
    /// A repeated request has the effect of one (since v0.2.5): what licenses
    /// a client's `on_timeout.retry` (`call-retry-not-idempotent`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub idempotent: Option<bool>,
    /// The server refuses a request older than this, by the request's source
    /// timestamp (since v0.2.5): a request the client has probably given up
    /// on cannot act after the client's fallback (`call-late-effect`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stale_after: Option<crate::duration::Duration>,
    /// How many times the node's code creates this endpoint, the same
    /// (kind, type, topic) each time (since v0.3.48). A FACT: two helpers
    /// in one node may each subscribe the same topic, and they are one
    /// contract entry. Absent means 1. At least 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    /// When the code creates it (since v0.3.48): `init`, before the node's
    /// first spin, or `deferred`, after it. Absent means `init`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created: Option<Created>,
}

/// `links.<name>` (play_launch phase 97, `docs/design/links.md`): one
/// transport, stated once. A best-effort link (serial, TCP, DDS between
/// processes or hosts) has no derivable worst case: its `max_transport` is
/// measured and says so in `source:` (`link-unsourced` otherwise), and a
/// `monitor:` holds it at run time.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LinkDecl {
    /// The bound on one message's transport across the link. Required in
    /// the contract; `None` when it is read from the launch tree
    /// (`$(var hop) ms`, v0.3.53) and has no value yet: unknown, as an
    /// undeclared bound, never zero.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_transport: Option<crate::bound::Bound>,
    /// Whether the two ends' clocks are synchronised. It decides what can
    /// be measured and monitored: a stamp's age (synced), or only the gap
    /// between arrivals (unsynced, the default).
    pub clock: LinkClock,
    /// A FACT (since v0.3.48): at most `max` losses in any `in` consecutive
    /// messages across the link, the weakly-hard (m, k) form. What a
    /// `lossless` topic is checked against (`lossless-unbounded-link`).
    pub loss: Option<crate::bound::Bound>,
}

/// `links.<name>.clock` (phase 97).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkClock {
    /// One clock, or clocks synchronised across the link: a stamp's age at
    /// the receiver is the transport.
    Synced,
    /// The clocks are not comparable: only arrivals can be timed.
    #[default]
    Unsynced,
}

impl LinkClock {
    pub fn as_str(self) -> &'static str {
        match self {
            LinkClock::Synced => "synced",
            LinkClock::Unsynced => "unsynced",
        }
    }
}

/// Topic declaration.
#[derive(Debug, Clone, Serialize)]
pub struct TopicDecl {
    #[serde(rename = "if", skip_serializing_if = "Option::is_none")]
    pub if_condition: Option<String>,
    #[serde(rename = "unless", skip_serializing_if = "Option::is_none")]
    pub unless_condition: Option<String>,
    #[serde(rename = "type")]
    pub msg_type: String,
    #[serde(rename = "pub", skip_serializing_if = "Vec::is_empty")]
    pub publishers: Vec<String>,
    #[serde(rename = "sub", skip_serializing_if = "Vec::is_empty")]
    pub subscribers: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub qos: Option<QosDecl>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rate_hz: Option<f64>,
    /// A REQUIREMENT (since v0.3.48): no sample of this topic is lost.
    /// Checkable only against the `loss` bound of each subscriber's link
    /// (`lossless-unbounded-link`), and monitored at run time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lossless: Option<bool>,
    /// A FACT (since v0.3.48): this topic's samples are usable only after
    /// the latest sample of the named topic (delta frames on key frames).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depends_on: Option<String>,
    /// Per-topic external override. When set, the matching side
    /// (`pub`/`sub`/`both`) is treated as expected-external — the
    /// `dangling-entity` rule skips it. Equivalent to a
    /// per-topic-scoped entry in the manifest's deprecated `external_topics:`
    /// block (phase 90 G3: this is the one place).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external: Option<ExternalSide>,
    /// What the EXTERNAL consumer does when this topic goes quiet (play_launch
    /// phase 101, `fault-tolerance.md` §4.4): it reaches its safe state by
    /// itself after `after` of silence. Written in the map form
    /// `external: { side: sub, on_silence: { after: 500ms } }`; only with an
    /// external subscriber side.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_silence: Option<OnSilence>,
    /// The external PRODUCER's source latency (since v0.3.55): the most time
    /// from the instant a sample describes to its publication, inside a
    /// driver the launch tree does not contain. Written in the map form
    /// `external: { side: pub, source_latency: 30ms }`; only with an
    /// external publisher side. Where an age starts on this topic. Since
    /// v0.3.56 a bound like the endpoint's: a literal, the map
    /// `{ duration, source }`, or a value read from the launch tree
    /// (`$(var|param|let)`, an expression); a reference with no value yet
    /// leaves it `None` (unknown), its `ValueRef` kept.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_latency: Option<crate::bound::Bound>,
    /// A REQUIREMENT (since v0.3.63, nano-ros #7325): every sample of this
    /// topic travels E2E protected under this Data ID. How a target carries
    /// the protection is its realization (`realization.topics.<t>.e2e`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub e2e: Option<E2eDecl>,
    /// A REQUIREMENT (since v0.3.68, register K55): `private` means no
    /// consumer outside the declaring scope, as if the scope were closed and
    /// left the topic out of its exports; `public` is the default. Not with
    /// an `exports:` block on the same scope (`visibility-and-exports`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visibility: Option<Visibility>,
}

/// `topics.<t>.visibility` (since v0.3.68, register K55).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Visibility {
    /// No consumer outside the declaring scope.
    Private,
    /// Any consumer: the default.
    Public,
}

/// A scope's `exports:` block (since v0.3.68, register K55): what may be
/// used from outside a closed scope, by direction. Names are relative to
/// the scope's namespace, as a topic key is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ExportsDecl {
    /// Topics a consumer outside the scope may subscribe to.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub out: Vec<String>,
    /// Topics a producer outside the scope may publish to.
    #[serde(rename = "in", skip_serializing_if = "Vec::is_empty")]
    pub inbound: Vec<String>,
    /// Services served to (`server`) or called from (`client`) outside.
    #[serde(skip_serializing_if = "ExportSides::is_empty")]
    pub services: ExportSides,
    /// Actions, likewise.
    #[serde(skip_serializing_if = "ExportSides::is_empty")]
    pub actions: ExportSides,
}

/// `exports.services` / `exports.actions` (since v0.3.68).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ExportSides {
    /// Served to outside: a client outside the scope may call it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub server: Vec<String>,
    /// Called from inside on a server outside the scope.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub client: Vec<String>,
}

impl ExportSides {
    pub fn is_empty(&self) -> bool {
        self.server.is_empty() && self.client.is_empty()
    }
}

/// `topics.<t>.e2e` (since v0.3.63): the topic's E2E protection.
///
/// The Data ID names the data element, so it is stated once, on the topic,
/// and both sides read it: a sender frames every sample with it and a
/// receiver refuses a frame that carries another. The carrier is how one
/// target realizes the protection, so the contract cannot state it: it is
/// folded in from the platform file by [`crate::Manifest::apply_realization`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct E2eDecl {
    pub data_id: u16,
    /// From the target's platform file; `None` until folded in, or when it
    /// states none (`e2e-carrier-unstated`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub carrier: Option<E2eCarrier>,
}

/// How a target carries a topic's E2E protection
/// (`realization.topics.<t>.e2e.carrier`, since v0.3.63).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum E2eCarrier {
    /// Each sample is framed on a companion topic, `/si/e2e<topic>`
    /// (`std_msgs/msg/UInt8MultiArray`; play_launch's E2E library, 19-byte
    /// header, then the sample's CDR). What a stock ROS 2 publisher can do.
    Companion,
    /// The transport's own E2E header (nano-ros RFC-0028).
    Native,
}

/// A subscriber's `e2e:` (since v0.3.63): what it requires of its input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum E2eRequirement {
    /// The subscriber takes only E2E protected samples: its topic must
    /// declare `e2e: { data_id }` (`e2e-required-undeclared`).
    Required,
}

/// `topics.<t>.external.on_silence`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OnSilence {
    /// Silence after which the external consumer is in its safe state.
    pub after: crate::duration::Duration,
}

/// Side of a topic that is provided/consumed by an external system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ExternalSide {
    /// Producer is external. The local manifest tree may declare
    /// subscribers but no internal publisher is required.
    Pub,
    /// Consumer is external. The local manifest tree may declare
    /// publishers but no internal subscriber is required.
    Sub,
    /// Both producer and consumer are external — passthrough we don't
    /// model on either side.
    Both,
}

/// Side of a service or action that is provided/consumed by an external
/// system.
///
/// The sibling of [`ExternalSide`], and a separate type rather than a reuse:
/// a topic's sides are `pub`/`sub` and a service's are `server`/`client`, so
/// one enum would have to accept `pub` on a service, where it means nothing.
/// The vocabulary a contract is written in is the thing being checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ExternalEndpointSide {
    /// The server is external. The local manifest tree may declare clients
    /// and no internal server is required -- the pattern a client-only image
    /// has whenever its server is a separate process.
    Server,
    /// The client is external. Nothing in the tree calls this service; some
    /// other system does.
    Client,
    /// Both sides are external -- declared here only so a type or a QoS can
    /// be stated about a service this tree merely passes through.
    Both,
}

/// Service declaration.
#[derive(Debug, Clone, Serialize)]
pub struct ServiceDecl {
    #[serde(rename = "if", skip_serializing_if = "Option::is_none")]
    pub if_condition: Option<String>,
    #[serde(rename = "unless", skip_serializing_if = "Option::is_none")]
    pub unless_condition: Option<String>,
    #[serde(rename = "type")]
    pub srv_type: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub server: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub client: Vec<String>,
    /// Per-service external override, the counterpart of
    /// [`TopicDecl::external`]. When set, the matching side is treated as
    /// expected-external and `dangling-entity` skips it.
    ///
    /// Without this a client-only manifest could not be written at all: a
    /// service with clients and no server is an ERROR, not a warning, so the
    /// author's only options were to declare a server the image does not run
    /// or to leave the service out of the contract entirely.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external: Option<ExternalEndpointSide>,
}

/// Action declaration.
#[derive(Debug, Clone, Serialize)]
pub struct ActionDecl {
    #[serde(rename = "if", skip_serializing_if = "Option::is_none")]
    pub if_condition: Option<String>,
    #[serde(rename = "unless", skip_serializing_if = "Option::is_none")]
    pub unless_condition: Option<String>,
    #[serde(rename = "type")]
    pub action_type: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub server: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub client: Vec<String>,
    /// Per-action external override. Same meaning and same reason as
    /// [`ServiceDecl::external`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external: Option<ExternalEndpointSide>,
    /// How every client listed in `client` waits for its result (since
    /// v0.1.69). See [`EndpointProps::call`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub call: Option<CallMode>,
}

/// Include declaration: an inline scope.
///
/// Carries its own condition, like every other declaration in this grammar
/// (issue #0043): a launch file puts `if=` on the `<group>` an inline include
/// comes from, so the contract has to be able to say the same thing.
/// [`crate::filter_manifest`] drops a whole include whose condition is false,
/// and the refs pointing into it, the way it drops a node.
///
/// The inline form IS a nested manifest, so `if:` sits at that manifest's
/// root. A root condition on a *standalone* manifest is refused by the parser
/// — there is no include entry there for it to belong to. The file-reference
/// form (`includes.<name>: { manifest: <file> }`) was removed in v0.1.59
/// (phase 90 G7): nothing loaded the file, so it declared nothing.
#[derive(Debug, Clone, Serialize)]
pub struct IncludeDecl {
    #[serde(rename = "if", skip_serializing_if = "Option::is_none")]
    pub if_condition: Option<String>,
    #[serde(rename = "unless", skip_serializing_if = "Option::is_none")]
    pub unless_condition: Option<String>,
    #[serde(flatten)]
    pub kind: IncludeKind,
}

impl IncludeDecl {
    /// An include with no condition on it.
    pub fn new(kind: IncludeKind) -> Self {
        Self {
            if_condition: None,
            unless_condition: None,
            kind,
        }
    }

    /// The inline manifest. An `Option` because the include had two forms
    /// before v0.1.59; it is always `Some` now.
    pub fn inline(&self) -> Option<&Manifest> {
        match &self.kind {
            IncludeKind::Inline(inner) => Some(inner),
        }
    }
}

/// The form of an [`IncludeDecl`]: since v0.1.59 only the inline one (the
/// file-reference form `External { manifest }` was removed, phase 90 G7).
///
/// Serialized untagged, and flattened into the entry by [`IncludeDecl`], so
/// the serialized shape is the shape the parser reads back.
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum IncludeKind {
    /// Inline: embedded manifest (from <group> block).
    Inline(Box<Manifest>),
}

/// QoS declaration.
#[derive(Debug, Clone, Default, Serialize)]
pub struct QosDecl {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reliability: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub durability: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depth: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub history: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lifespan: Option<crate::duration::Duration>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub liveliness: Option<String>,
    /// `deadline` QoS — the maximum time DDS will allow between messages
    /// before it reports a violation (phase 67).
    ///
    /// The runtime-enforced counterpart of a subscriber's `min_rate_hz`, and
    /// one of only two ROS 2 QoS policies that turn a declared timing
    /// requirement into a callback. Enforcement is opt-in on the node's side:
    /// `rclcpp`'s `QosOverridingOptions()` defaults to "no overrides allowed",
    /// so a derived value can be applied only where the author opted in, and
    /// must be REPORTED rather than silently dropped where they did not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline: Option<crate::duration::Duration>,
    /// `liveliness` lease duration (phase 67).
    ///
    /// `liveliness` alone names a policy kind; the lease is the actual
    /// fault-detection interval, and is the closest thing this vocabulary has
    /// to ISO 26262's FDTI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lease_duration: Option<crate::duration::Duration>,
}

impl QosDecl {
    /// Compute the effective QoS for an endpoint by overlaying the
    /// endpoint's per-field overrides on top of the topic-level default.
    /// Each field follows: `endpoint.<f> ?? topic.<f>`. Fields unspecified
    /// on both sides remain `None` and are skipped by `qos-match`.
    pub fn effective(topic: Option<&QosDecl>, endpoint: Option<&QosDecl>) -> QosDecl {
        let pick_str = |f: fn(&QosDecl) -> Option<&String>| -> Option<String> {
            endpoint.and_then(f).or_else(|| topic.and_then(f)).cloned()
        };
        QosDecl {
            reliability: pick_str(|q| q.reliability.as_ref()),
            durability: pick_str(|q| q.durability.as_ref()),
            depth: endpoint
                .and_then(|q| q.depth)
                .or_else(|| topic.and_then(|q| q.depth)),
            history: pick_str(|q| q.history.as_ref()),
            lifespan: endpoint
                .and_then(|q| q.lifespan)
                .or_else(|| topic.and_then(|q| q.lifespan)),
            liveliness: pick_str(|q| q.liveliness.as_ref()),
            deadline: endpoint
                .and_then(|q| q.deadline)
                .or_else(|| topic.and_then(|q| q.deadline)),
            lease_duration: endpoint
                .and_then(|q| q.lease_duration)
                .or_else(|| topic.and_then(|q| q.lease_duration)),
        }
    }
}

/// Named causal path.
#[derive(Debug, Clone, Default, Serialize)]
pub struct PathDecl {
    #[serde(rename = "if", skip_serializing_if = "Option::is_none")]
    pub if_condition: Option<String>,
    #[serde(rename = "unless", skip_serializing_if = "Option::is_none")]
    pub unless_condition: Option<String>,
    /// Node paths: endpoint names. Scope paths: topic names (relative/absolute).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub output: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_latency: Option<crate::bound::Bound>,
    /// Explicit closed-taxonomy cause of this path's output (Vocabulary
    /// v2, Phase 44.1 §1). When absent, [`PathDecl::effective_trigger`]
    /// applies the legacy derivation from `input:`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trigger: Option<Trigger>,
    /// Fan-in synchronization policy for an input-triggered path with
    /// ≥2 endpoints (Vocabulary v2, Phase 44.1 §2).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sync: Option<Sync>,
    /// Tolerable variation in this path's contribution to end-to-end latency
    /// (phase 67).
    ///
    /// A *spread*, not a second budget: control stability depends on how much
    /// latency VARIES, not only on its maximum, which is why AADL treats
    /// latency jitter as a first-class analysis output rather than a
    /// by-product. Checking it needs a lower bound as well as an upper one —
    /// see [`PathDecl::min_latency`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_jitter: Option<crate::bound::Bound>,
    /// Best-case latency for this path (phase 67).
    ///
    /// Optional, and expected to be *measured* rather than authored in most
    /// cases — a measurement of the running system yields per-invocation
    /// distributions. It exists because every other bound this vocabulary
    /// carries is an upper one, so `max_jitter` would otherwise be
    /// unfalsifiable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_latency: Option<crate::bound::Bound>,
    /// What a missed deadline costs and what to do about it (phase 67).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub miss: Option<MissSpec>,
    /// What this path produces when it is a reaction (phase 71).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safe_state: Option<SafeState>,
    /// The parameter that sets this path's timer period (phase 10 B1),
    /// written inside `trigger: { timer: { ... } }` and kept here so the
    /// [`Trigger::Timer`] variant every consumer matches stays unchanged
    /// (`timer-param` in the consumer).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timer_param: Option<TimerParam>,
    /// Where the timer's `rate_hz` comes from (phase 93), written in its
    /// map form `rate_hz: { value, source }` and kept here for the same
    /// reason as [`Self::timer_param`]. `None` for the bare number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timer_rate_source: Option<BudgetSource>,
    /// A timer whose `rate_hz` is a reference the parser could not evaluate
    /// (`rate_hz: $(param rate) Hz` with no launch tree to read it from):
    /// the reference text. The path IS timer-triggered, so `explicit-trigger`
    /// stays quiet; only the period is unknown, so [`Self::trigger`] stays
    /// `None` (a timer is never given a guessed rate) and a rule that needs
    /// the period says so where it would have used it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timer_rate_unread: Option<String>,
    /// The sampled subscriptions this path reads without being triggered by
    /// them (since v0.3.50, design issue 65): each names a `sampled: true`
    /// subscriber of the same node. A route from a sampled input lands on
    /// the paths that read it ([`NodeDecl::paths_reading`]) and waits for
    /// the reader's next release ([`crate::consequence::read_wait_ms`]).
    /// Empty: the path reads no cache; a sampled subscription no path
    /// names is read by the node's timer paths, as before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reads: Vec<String>,
    /// The `reads:` entries that are selectors (since v0.3.68, register
    /// K56), keyed by the entry, with the subscribers of the node each
    /// selects among: a selector decides which stored input the output is
    /// computed from and carries none of its own content to the output, so a
    /// route never passes from it to the path's output. It is still read for
    /// every other purpose ([`crate::NodeDecl::paths_reading`], the read
    /// wait, takes).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub selects: BTreeMap<String, Vec<String>>,
    /// `reads:` is written, even empty (since v0.3.63, rlm #46): the path
    /// reads exactly [`Self::reads`], so a timer path with `reads: []` is
    /// not one of the default readers of an unnamed sampled subscription.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reads_stated: bool,
    /// Event chains: which of the chain's routes its bounds are judged on
    /// (since v0.3.54). `None` is [`ChainRoute::Latest`], the reading
    /// before the key existed. Refused on a node path, which is one
    /// callback and has one route.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<ChainRoute>,
    /// Node-internal modes (since v0.3.59, autoware-contract #122), by mode
    /// name: on a node path, the value each mode has while the path runs (a
    /// gate whose external path publishes only in EXTERNAL gate mode); on an
    /// event chain, the value each mode is judged at, so a node path whose
    /// `in_mode` gives a named mode another value is not on the chain's
    /// routes ([`Self::runs_in`]). Empty: the path runs in every mode, and
    /// the chain is judged over the routes of every mode.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub in_mode: BTreeMap<String, String>,
}

/// Which route of an event chain its `max_latency`, `max_jitter` and the
/// derived chain are judged on (since v0.3.54).
///
/// An input reaches an output along every route the graph has between them.
/// Where the routes are alternatives (two paths that each read the input
/// and each lead to the output, with no `sync:` joining them), the output
/// first reflects the input along the EARLIEST route, and every route has
/// carried it by the LATEST. Where they join at a `sync:` path, that path
/// waits for its matched set, so it takes its slowest input under either
/// reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChainRoute {
    /// The bound holds for the last route to deliver: every route from the
    /// input has reached the output (the longest route, max at every
    /// join). The default.
    #[default]
    Latest,
    /// The bound holds for the first output that reflects the input: the
    /// route that delivers first (the shortest route, min wherever routes
    /// are alternatives, max at a `sync:` join).
    Earliest,
}

impl ChainRoute {
    /// The spelling a contract writes.
    pub fn as_str(self) -> &'static str {
        match self {
            ChainRoute::Latest => "latest",
            ChainRoute::Earliest => "earliest",
        }
    }
}

impl PathDecl {
    /// Whether this node path is on the routes of a chain judged at
    /// `chain_modes` (an event chain's `in_mode`, since v0.3.59): false
    /// exactly when the path runs only at a value of a mode the chain fixes
    /// at another. A mode the chain does not fix excludes nothing.
    pub fn runs_in(&self, chain_modes: &BTreeMap<String, String>) -> bool {
        self.in_mode
            .iter()
            .all(|(mode, value)| chain_modes.get(mode).is_none_or(|v| v == value))
    }

    /// The route an event chain is judged on: [`ChainRoute::Latest`] unless
    /// `route:` says otherwise.
    pub fn chain_route(&self) -> ChainRoute {
        self.route.unwrap_or_default()
    }

    /// Whether the path resamples: a timer reading a cache, or a `sync:`
    /// path emitting one output per matched set. Its outputs do not
    /// correspond to its inputs message for message, so a loss upstream is
    /// not a loss downstream (composition-proofs.md theorem 5, register
    /// K18).
    pub fn resamples(&self) -> bool {
        self.sync.is_some() || matches!(self.effective_trigger(), EffectiveTrigger::Timer { .. })
    }

    /// The release jitter of this path's timer trigger (`trigger: { timer: {
    /// rate_hz, jitter } }`, v0.1.49), or `None` for any other trigger or a
    /// timer that states none. Kept off [`EffectiveTrigger`] on purpose:
    /// that enum's `Timer` variant is matched by every consumer, and a
    /// period is all most of them need.
    pub fn timer_jitter(&self) -> Option<&crate::bound::Bound> {
        match &self.trigger {
            Some(Trigger::Timer { jitter, .. }) => jitter.as_ref(),
            _ => None,
        }
    }

    /// Derive the trigger actually in effect for this path (Vocabulary
    /// v2, Phase 44.1 §1): an explicit `trigger:` always wins; otherwise
    /// a non-empty legacy `input:` list derives an input trigger (today's
    /// 75+ contracts parse identically under this rule); otherwise the
    /// path is [`EffectiveTrigger::Unclassified`] — no trigger fact is
    /// derived, never silently assumed to be a timer.
    pub fn effective_trigger(&self) -> EffectiveTrigger {
        if let Some(trigger) = &self.trigger {
            return match trigger {
                Trigger::Timer { rate_hz, .. } => EffectiveTrigger::Timer { rate_hz: *rate_hz },
                Trigger::Input(endpoints) => EffectiveTrigger::Input(endpoints.clone()),
                Trigger::Once => EffectiveTrigger::Once,
                Trigger::Aperiodic => EffectiveTrigger::Aperiodic,
                Trigger::Event { kind, endpoints } => EffectiveTrigger::Event {
                    kind: *kind,
                    endpoints: endpoints.clone(),
                },
                Trigger::E2eVerdict(v) => EffectiveTrigger::E2eVerdict(v.clone()),
            };
        }
        EffectiveTrigger::Unclassified
    }
}

/// Explicit closed taxonomy of what causes a path's output (Vocabulary
/// v2, Phase 44.1 §1). YAML forms:
///
/// ```yaml
/// trigger: { timer: { rate_hz: 10 } }
/// trigger: { input: [a, b] }
/// trigger: once
/// trigger: aperiodic
/// ```
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
// `Timer` carries an inline `Bound`; boxing it would change the public
// variant shape every consumer matches on. A path holds one trigger, so
// the size costs nothing that matters.
#[allow(clippy::large_enum_variant)]
pub enum Trigger {
    /// Periodic self-clocked callback. `rate_hz` is a REAL scheduling
    /// input (mapper fact); must be > 0.
    ///
    /// `jitter` is the timer's RELEASE jitter (since v0.1.49): how
    /// late a tick may be released after its nominal instant, so that a
    /// message the path reads on its tick waits up to `1/rate_hz + jitter`.
    /// A fact about the executor and the board, measured, never derived;
    /// less than one period. Absent means the ticks are released on time
    /// (the reading before v0.1.49).
    Timer {
        rate_hz: f64,
        #[serde(skip_serializing_if = "Option::is_none")]
        jitter: Option<crate::bound::Bound>,
    },
    /// Output caused by these input endpoint/topic names. Rate is
    /// inherited from upstream, not authored here.
    Input(Vec<String>),
    /// Published once (startup latch); scheduling-irrelevant.
    Once,
    /// Caused outside the graph (operator, network, hardware); event-like,
    /// no upstream inheritance.
    Aperiodic,
    /// A QoS event of these subscribers of the same node (since v0.3.68,
    /// register K54): `{ event: { deadline_missed: [ep] } }` fires once per
    /// missed deadline period of `ep` (its `qos.deadline`),
    /// `{ event: { liveliness_lost: [ep] } }` when `ep`'s writer loses its
    /// liveliness (`qos.lease_duration`). Never released by a take: a job
    /// starts at the QoS event callback. For data flow it is like
    /// `aperiodic`, with no incoming data hop and no inherited rate; a fault
    /// reaction route enters it from the subscription's silence.
    Event {
        kind: QosEvent,
        endpoints: Vec<String>,
    },
    /// The E2E verdicts of these protected topics (since v0.3.70, nano-ros
    /// #7776): `{ event: { e2e_verdict: { topics: all | [/t, ...], depth: N
    /// } } }`. Written under `event:` beside the QoS events, but a sibling
    /// variant here, because a verdict is no QoS event and names topics, not
    /// subscribers. A release is a verdict (a refused or reported frame) of
    /// a checking subscription of a listed topic, never a take; for data
    /// flow it is like `aperiodic`, as [`Trigger::Event`] is.
    #[serde(rename = "e2e_verdict")]
    E2eVerdict(E2eVerdictTrigger),
}

/// `trigger: { event: { e2e_verdict: { topics, depth } } }` (since v0.3.70,
/// nano-ros #7776).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct E2eVerdictTrigger {
    /// Whose verdicts release the path.
    pub topics: VerdictTopics,
    /// The verdict queue depth, >= 1. Required: no default.
    pub depth: u32,
}

/// The topics an [`E2eVerdictTrigger`] listens to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerdictTopics {
    /// `all`: every E2E-protected topic a subscriber receives in the node's
    /// unit (process or image). Resolved by the consumer, which knows the
    /// unit; one manifest cannot.
    All,
    /// These absolute topic names, non-empty.
    Listed(Vec<String>),
}

impl Serialize for VerdictTopics {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            VerdictTopics::All => s.serialize_str("all"),
            VerdictTopics::Listed(topics) => topics.serialize(s),
        }
    }
}

/// The same two shapes the contract writes: the string `all`, or a list.
impl<'de> serde::Deserialize<'de> for VerdictTopics {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        #[serde(untagged)]
        enum Shape {
            Word(String),
            List(Vec<String>),
        }
        match Shape::deserialize(d)? {
            Shape::Word(w) if w == "all" => Ok(VerdictTopics::All),
            Shape::Word(w) => Err(serde::de::Error::custom(format!(
                "`{w}` is neither `all` nor a list of topics"
            ))),
            Shape::List(l) => Ok(VerdictTopics::Listed(l)),
        }
    }
}

/// The QoS event an [`Trigger::Event`] path is released by (register K54).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QosEvent {
    /// The subscription's requested `qos.deadline` passed with no sample.
    DeadlineMissed,
    /// The matched writer's liveliness lease (`qos.lease_duration`) expired.
    LivelinessLost,
}

impl QosEvent {
    /// The key as written under `trigger.event`.
    pub fn key(self) -> &'static str {
        match self {
            QosEvent::DeadlineMissed => "deadline_missed",
            QosEvent::LivelinessLost => "liveliness_lost",
        }
    }

    /// The subscriber QoS key whose value is the detection time, and
    /// without which the event can never fire.
    pub fn qos_key(self) -> &'static str {
        match self {
            QosEvent::DeadlineMissed => "deadline",
            QosEvent::LivelinessLost => "lease_duration",
        }
    }

    /// The detection time in ms from an endpoint's effective QoS: the
    /// deadline, or the lease duration. `None` when not stated.
    pub fn detection_ms(self, qos: &QosDecl) -> Option<f64> {
        match self {
            QosEvent::DeadlineMissed => qos.deadline,
            QosEvent::LivelinessLost => qos.lease_duration,
        }
        .map(|d| d.as_millis_f64())
    }
}

/// The trigger actually in effect for a path — either the explicit
/// [`Trigger`] or the legacy-derived / unclassified fallback (Vocabulary
/// v2, Phase 44.1 §1). See [`PathDecl::effective_trigger`].
#[derive(Debug, Clone, PartialEq)]
pub enum EffectiveTrigger {
    Timer {
        rate_hz: f64,
    },
    Input(Vec<String>),
    Once,
    Aperiodic,
    /// A QoS event of these subscribers ([`Trigger::Event`], K54).
    Event {
        kind: QosEvent,
        endpoints: Vec<String>,
    },
    /// The E2E verdicts of these topics ([`Trigger::E2eVerdict`], since
    /// v0.3.70).
    E2eVerdict(E2eVerdictTrigger),
    /// No explicit `trigger:` and no (non-empty) legacy `input:` list —
    /// trigger facts are not derivable. Never silently assumed to be a
    /// timer.
    Unclassified,
}

/// Fan-in synchronization policy on an input-triggered path with ≥2
/// endpoints (Vocabulary v2, Phase 44.1 §2).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Sync {
    pub policy: SyncPolicy,
    /// Match window for `exact`/`approximate` (required for those
    /// policies).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_interval: Option<crate::duration::Duration>,
    /// Collect-until-timeout duration for `timeout_any` (required for
    /// that policy).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout: Option<crate::duration::Duration>,
}

/// Fan-in sync matching policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncPolicy {
    /// message_filters ExactTime.
    Exact,
    /// message_filters ApproximateTime.
    Approximate,
    /// Collect-until-timeout, publish partial set.
    TimeoutAny,
}

/// A weakly-hard count: N events per W consecutive (a `miss:` block, a
/// link's `loss:`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DropCount {
    pub n: u32,
    pub w: u32,
}

/// Deadline-miss tolerance and handling (phase 67).
///
/// A job's deadline miss, a scheduling property, not a transmission one:
/// a sample's loss is stated in time on its subscriber (`max_outage`).
#[derive(Debug, Clone, Serialize, Default)]
pub struct MissSpec {
    /// "N / W" format: at most N missed deadlines per W releases — the
    /// weakly-hard (m,K) model.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tolerate: Option<crate::bound::Bound>,
    /// Maximum consecutive misses. Distinct from `tolerate`: a controller can
    /// survive a scattered 2-in-100 and be destabilised by 2 in a row.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub consecutive: Option<crate::bound::Bound>,
    /// What to do when a deadline IS missed. An executor's policy, so
    /// since v0.3.34 the target's platform file states it
    /// (`realization.nodes.<n>.deadline_policy`); a contract's `action:` is
    /// read this release with a warning.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<MissAction>,
    /// Where [`Self::action`] came from (play_launch phase 107 C).
    #[serde(skip)]
    pub action_from: Realized,
}

/// What happens to a job that misses its deadline.
///
/// The three from the weakly-hard literature. They are **not equally
/// realizable on Linux**, which is a fact about the platform rather than the
/// vocabulary: `Continue` is what CBS already does, while `SkipNext` and
/// `Abort` describe an obligation on the node — `rclcpp` offers no hook to
/// interrupt a callback mid-execution. A realizer that cannot deliver the
/// requested action must say so rather than silently substituting `Continue`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MissAction {
    /// Run the job to completion past its deadline.
    #[default]
    Continue,
    /// Discard the next release rather than the overrunning job.
    SkipNext,
    /// Abandon the overrunning job at its deadline.
    Abort,
}

/// Which of a node's paths may not run concurrently (phase 67).
///
/// An **exclusion relation**, from which callback groups are derived — a
/// maximal mutually exclusive set IS a group. The group is a consequence, so
/// it is never authored; a realizer may infer groups from causal coupling
/// and treat a declaration as an override.
#[derive(Debug, Clone, Serialize, Default)]
pub struct ConcurrencyDecl {
    /// Sets of path names that must not run concurrently with one another.
    ///
    /// An empty declaration is meaningful and is NOT the same as omitting the
    /// field: `concurrency: { exclusive: [] }` says every path of this node may
    /// run concurrently, while an absent `concurrency:` means none may.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclusive: Vec<Vec<String>>,
}

impl DropCount {
    /// Per-message drop probability.
    pub fn drop_rate(&self) -> f64 {
        if self.w == 0 {
            0.0
        } else {
            self.n as f64 / self.w as f64
        }
    }

    /// Delivery rate (1 - drop_rate).
    pub fn delivery_rate(&self) -> f64 {
        1.0 - self.drop_rate()
    }
}

impl std::fmt::Display for DropCount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} / {}", self.n, self.w)
    }
}

/// Parse "N / W" string into DropCount.
impl std::str::FromStr for DropCount {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let parts: Vec<&str> = s.split('/').map(|p| p.trim()).collect();
        if parts.len() != 2 {
            return Err(format!("expected 'N / W' format, got '{s}'"));
        }
        let n: u32 = parts[0]
            .parse()
            .map_err(|_| format!("invalid drop count: '{}'", parts[0]))?;
        let w: u32 = parts[1]
            .parse()
            .map_err(|_| format!("invalid window size: '{}'", parts[1]))?;
        if w == 0 {
            return Err("window size must be > 0".into());
        }
        Ok(DropCount { n, w })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_drop_count_parse() {
        let dc: DropCount = "5 / 100".parse().unwrap();
        assert_eq!(dc.n, 5);
        assert_eq!(dc.w, 100);
        assert!((dc.drop_rate() - 0.05).abs() < 1e-9);
        assert!((dc.delivery_rate() - 0.95).abs() < 1e-9);
    }

    #[test]
    fn test_drop_count_display() {
        let dc = DropCount { n: 3, w: 50 };
        assert_eq!(dc.to_string(), "3 / 50");
    }

    #[test]
    fn test_drop_count_invalid() {
        assert!("abc".parse::<DropCount>().is_err());
        assert!("5".parse::<DropCount>().is_err());
        assert!("5 / 0".parse::<DropCount>().is_err());
    }

    #[test]
    fn test_endpoint_props_default() {
        let ep = EndpointProps::default();
        assert!(ep.min_rate_hz.is_none());
        assert!(ep.state.is_none());
        assert!(ep.required.is_none());
    }
}

/// A key or value written under a spelling a rename or a move replaced
/// (see [`Manifest::deprecated_spellings`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeprecatedSpelling {
    /// Dotted contract path of the key (for a value, of the key holding it).
    pub at: String,
    /// The old spelling as written.
    pub old: &'static str,
    /// What to write instead.
    pub new: &'static str,
    /// Why, for a key that is not renamed but moves elsewhere or is written
    /// another way (play_launch phase 107): one sentence the consumer
    /// prints after the replacement. Empty for a plain rename, whose
    /// message needs nothing more.
    pub note: &'static str,
}
