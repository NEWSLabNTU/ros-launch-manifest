//! v2 platform-file schema (YAML): `target` + `priority_assignment` (`mapper`
//! before phase 98 N6, refused since v0.3.9) + `resources` +
//! `overrides`. One file names one target; `resources`/`overrides` value
//! vocabulary is per-target. `posix` (Linux RT) is typed concretely here; any
//! other target (`zephyr`, `freertos`, ...) is kept as a raw
//! [`serde_yaml_ng::Value`] passthrough — the realizer for that target
//! validates its own vocabulary, this crate only guarantees the file parses and
//! the `posix` shape is well-formed.
//!
//! The legacy `system.toml` scheduling schema (tiers + `[[assign]]`) and its
//! `.toml` bridge were removed in rlm v0.3.0 (play_launch phase 41.6): a
//! `.toml` platform file is refused with the v2 form.

use std::{collections::BTreeMap, path::Path};

use serde::{Deserialize, Serialize};

/// Errors parsing a platform file (either schema).
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum PlatformError {
    #[error("failed to read platform file {path}: {reason}")]
    Io { path: String, reason: String },
    #[error("failed to parse platform file as YAML: {0}")]
    Yaml(String),
    #[error(
        "failed to parse platform file's `resources`/`overrides` for target `{target}`: {reason}"
    )]
    TargetShape { target: String, reason: String },
    #[error("platform file `target` must be non-empty")]
    EmptyTarget,
    #[error("platform file `priority_assignment` must be non-empty")]
    EmptyMapper,
    #[error(
        "platform file needs `priority_assignment:` (`rate_monotonic`, `deadline_monotonic`, \
         `chain_aware` or `manual`)"
    )]
    MissingPriorityAssignment,
    #[error(
        "platform file: `mapper:` was renamed `priority_assignment:` in rlm v0.3.7 (phase 98): \
         the policy that orders the nodes is a priority assignment. Rename the key; the value \
         (`rate_monotonic`, `deadline_monotonic`, `chain_aware` or `manual`) is unchanged"
    )]
    RenamedMapper,
    #[error("unsupported platform file extension: {0:?} (expected `.yaml`/`.yml`)")]
    UnknownExtension(Option<String>),
    #[error(
        "{path}: the legacy `system.toml` scheduling schema (`[tiers.*]` + `[[assign]]`) was \
         removed in rlm v0.3.0. Write a v2 platform file `<stem>.system.posix.yaml`: \
         `target: posix`, `priority_assignment: manual`, and one `overrides:` entry per node \
         with its `priority`, `sched_class` and `cpus`; or let a priority assignment derive \
         them (`priority_assignment: rate_monotonic` with `resources.rt_priority_band`)"
    )]
    LegacyToml { path: String },
    #[error(
        "`resources.rt_priority_band` {{ min: {min}, max: {max} }} is invalid for target \
         `posix`: {reason}"
    )]
    InvalidPriorityBand { min: i64, max: i64, reason: String },
    #[error("overrides.{node}: {reason}")]
    InvalidOverride { node: String, reason: String },
    #[error("`reservations` must be `off` or `required`, got {value:?}")]
    UnknownReservationMode { value: String },
}

/// `posix` (Linux RT) platform facts — `resources:` for `target: posix`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PosixResources {
    /// The RT priority band the mapper must spread derived priorities
    /// within (and the band `--sched-apply` clamps/violations are checked
    /// against).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rt_priority_band: Option<PriorityBand>,
    /// CPU cores reserved for isolated (RT) workloads (advisory; consumed by
    /// a realizer's placement policy, not enforced by this crate).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub isolated_cpus: Vec<u32>,
    /// The host's `SCHED_RR` time slice.
    ///
    /// A platform *fact*, which is why it lives here: on Linux the slice is a
    /// global sysctl (`/proc/sys/kernel/sched_rr_timeslice_ms`, default
    /// **100 ms**), not a per-task value, so `TaskPlatformSpec::time_slice`
    /// cannot express it. The mapper needs it to decide whether `SCHED_RR` is
    /// worth deriving at all: at 100 ms, two tied 10 Hz nodes get a slice as
    /// long as their entire period, so RR degenerates to FIFO while looking
    /// like it solved starvation.
    ///
    /// Absent means "unknown" — the mapper then declines to derive RR rather
    /// than assuming the default, since assuming is how a cosmetic change gets
    /// presented as a real one.
    ///
    /// Phase 63: spelled `rr_timeslice: 100ms`, with `rr_timeslice_us: 100000`
    /// still accepted. Reading it as `100ms` rather than `100000` is the point
    /// of the campaign — this is a field whose whole job is to be compared
    /// against a node's period, and a bare six-digit integer is exactly where
    /// a factor-of-1000 slip hides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rr_timeslice: Option<ros_launch_manifest_types::duration::Duration>,
}

/// An inclusive RT priority band, e.g. `{ min: 10, max: 40 }`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PriorityBand {
    pub min: i64,
    pub max: i64,
}

/// The legal POSIX RT priority range for `SCHED_FIFO`/`SCHED_RR` on Linux
/// (`sched_get_priority_min(2)`/`max` are 1 and 99 for both policies).
pub const POSIX_RT_PRIORITY_MIN: i64 = 1;
/// See [`POSIX_RT_PRIORITY_MIN`].
pub const POSIX_RT_PRIORITY_MAX: i64 = 99;

impl PriorityBand {
    /// `true` when `min <= max` (a non-degenerate, orderable band).
    pub fn is_valid(&self) -> bool {
        self.min <= self.max
    }

    /// `true` when `priority` falls within `[min, max]`.
    pub fn contains(&self, priority: i64) -> bool {
        priority >= self.min && priority <= self.max
    }

    /// Validate this band for the `posix` target: ordered (`min <= max`) and
    /// entirely inside Linux's legal `SCHED_FIFO`/`SCHED_RR` priority range
    /// (1..=99). Returns a human-readable reason on failure. Only meaningful
    /// for `posix` — other targets have their own priority vocabularies and
    /// are not validated by this crate (raw passthrough).
    pub fn validate_posix(&self) -> Result<(), String> {
        if self.min > self.max {
            return Err(format!("min ({}) > max ({})", self.min, self.max));
        }
        if self.min < POSIX_RT_PRIORITY_MIN || self.max > POSIX_RT_PRIORITY_MAX {
            return Err(format!(
                "band must lie within the POSIX SCHED_FIFO/SCHED_RR real-time priority range \
                 {POSIX_RT_PRIORITY_MIN}..={POSIX_RT_PRIORITY_MAX}"
            ));
        }
        Ok(())
    }
}

/// `posix` override entry — `overrides.<node>` for `target: posix`.
///
/// An override always beats a derived value. Validation is at parse time
/// ([`validate_posix_override`]) so a malformed override is a schema error
/// naming the node, not an `EINVAL` from a syscall after spawn.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PosixOverride {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<i64>,
    /// Single-CPU pin. Kept as a one-element alias for [`Self::cpus`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub core: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sched_class: Option<String>,
    /// CPU mask. Mutually exclusive with `core`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cpus: Vec<u32>,
    /// CFS nice value, `-20..=19`. Only meaningful for `SCHED_OTHER` and
    /// `SCHED_BATCH`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nice: Option<i32>,
    /// Utilization-clamp floor, `0..=1024`.
    ///
    /// A **no-op on RT policies**: they default to `1024`/`1024` and already
    /// request the maximum performance point under `schedutil`. Setting it on
    /// `SCHED_FIFO`/`RR` is accepted and warned about, because silently doing
    /// nothing is worse than saying so. The system-wide equivalent is
    /// `sched_util_clamp_min_rt_default`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uclamp_min: Option<u32>,
    /// Utilization-clamp ceiling, `0..=1024`. The useful RT knob: it lets an
    /// RT thread run *below* the maximum performance point.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uclamp_max: Option<u32>,
    /// Declared execution cost.
    ///
    /// The field `TaskDef::budget` has always meant "execution-time budget —
    /// EDF/sporadic", but only the deprecated v1 TOML bridge could populate
    /// it, so on every v2 path it was `None` and the derivation substituted a
    /// path's *deadline* for its cost. This is what makes cost authorable, and
    /// it is the only legitimate source for a `SCHED_DEADLINE` reservation's
    /// runtime.
    ///
    /// Not a proven WCET — there is no static analysis here. It is a declared
    /// high-percentile observed cost, used *as* an upper bound.
    ///
    /// Phase 63: spelled `budget: 8000us`, with `budget_us: 8000` still
    /// accepted. This is the field a measuring tool writes, and it was
    /// missed by the W2 sweep — that wave scoped itself to the fields it
    /// believed "the v2 schema has none of", which was true of `TaskDef` and
    /// false here. The result was a shipped verb whose output the loader
    /// rejected outright: `deny_unknown_fields` turned `budget:` into
    /// "unknown field", so a measured budget could not be pasted into the
    /// platform file it was generated for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget: Option<ros_launch_manifest_types::duration::Duration>,
    /// Declared execution cost per PATH of the node (since v0.3.70, rlm
    /// #143): path name -> the longest CPU time of the callback the path
    /// runs in, the executor's work around it included (a measured cost
    /// includes the chores). Paths that run in one callback state the same
    /// number, counted once for that callback. A path with no entry takes
    /// [`Self::budget`] ([`Self::path_budget`]), so a file without `budgets`
    /// means what it meant before. `SCHED_DEADLINE` keeps reading `budget`:
    /// a reservation belongs to a thread, not to a path. A key naming a path
    /// the node's contract does not have is the consumer's to refuse, since
    /// only it holds the contract.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub budgets: BTreeMap<String, ros_launch_manifest_types::duration::Duration>,
    /// The CPU time the node's executor spends from reading the clock to
    /// starting its sleep (since v0.3.70, play_launch #336). An executor
    /// that sleeps for a LENGTH (`rcl_wait`'s timeout) computes that length
    /// from a clock read, so anything that runs in between, its own setup
    /// and any more urgent work, makes a timer fire late by as much. A
    /// consumer charges it as release jitter on the node's timers: the
    /// least `w` with `w = sleep_setup + more urgent work in w`. `0us`
    /// states an executor that sleeps until a point in time, which has no
    /// such gap. Absent: not stated, and the consumer names it missing.
    /// Per node, not per host: the setup walks the wait set, so it grows
    /// with what the executor holds (the reason `overheads.pass_chores`
    /// was deprecated). Nodes that share one executor state the same
    /// number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sleep_setup: Option<ros_launch_manifest_types::duration::Duration>,
}

impl PosixOverride {
    /// The declared cost of `path`: its `budgets` entry, else the node's
    /// `budget`. A consumer that splits a node's cost across its paths (as
    /// `derive`'s `DeriveFacts::exec_ms_for` does) must not take the
    /// fallback for a node with several paths, where `budget` is the
    /// node's sum.
    pub fn path_budget(&self, path: &str) -> Option<ros_launch_manifest_types::duration::Duration> {
        self.budgets.get(path).copied().or(self.budget)
    }
}

/// The parsed `resources:` block, typed for known targets and raw otherwise.
#[derive(Clone, Debug, PartialEq)]
pub enum PlatformResources {
    Posix(PosixResources),
    /// Unknown target: kept as the raw parsed YAML value, untouched.
    Raw(serde_yaml_ng::Value),
}

impl Default for PlatformResources {
    fn default() -> Self {
        PlatformResources::Posix(PosixResources::default())
    }
}

/// One parsed `overrides.<node>` entry, typed for known targets and raw
/// otherwise (mirrors [`PlatformResources`]).
#[derive(Clone, Debug, PartialEq)]
pub enum PlatformOverrideEntry {
    Posix(PosixOverride),
    Raw(serde_yaml_ng::Value),
}

/// Whether the mapper may derive `SCHED_DEADLINE` reservations.
///
/// Opt-in, and deliberately not a member of `resources:`. `resources:` holds
/// platform *facts* — what the machine has; `mapper:` holds *policy* — what to
/// do with them. Whether to reserve is a policy choice, so it sits beside
/// `mapper:` rather than among the facts.
///
/// The opt-in exists because reservations are all-or-nothing within a band: a
/// node with a reservation preempts every fixed-priority thread regardless of
/// priority, so a band containing both loses the ordering the mapper computed.
/// Without an explicit switch, adding a single `budget_us` would turn that
/// rule into a hard error the author did not ask for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReservationMode {
    /// Budgets are parsed, carried and shown, but never select a policy.
    #[default]
    Off,
    /// Every node in the RT band that carries a timing fact must also carry a
    /// budget, or resolution fails naming the ones that do not.
    Required,
}

/// A parsed v2 platform file.
#[derive(Clone, Debug, PartialEq)]
pub struct PlatformFile {
    pub target: String,
    /// The `priority_assignment:` policy (the registry's mapper name).
    /// `mapper:` before rlm v0.3.7, refused since v0.3.9.
    pub priority_assignment: String,
    /// Whether reservations may be derived. See [`ReservationMode`].
    pub reservations: ReservationMode,
    pub resources: PlatformResources,
    /// Explicit per-node pins, keyed by node selector (same selector
    /// vocabulary as `[[assign]]`'s `nodes`: full FQN or bare name).
    pub overrides: BTreeMap<String, PlatformOverrideEntry>,
    /// `supervision: { tick, switch }` (since v0.3.22): the platform terms
    /// of a supervised budget's detection delay on this target, for any
    /// target. A contract stated them before v0.3.22.
    pub supervision: Option<ros_launch_manifest_types::SupervisionPlatform>,
    /// `realization:` (since v0.3.34, play_launch phase 107 C): how this
    /// target realizes the contracts -- each fault reaction's detection
    /// mechanism, each supervision's mechanism, `early` and `resume`, and
    /// each path's deadline policy. A contract stated them before v0.3.34.
    /// Folded into a parsed contract by
    /// [`ros_launch_manifest_types::Manifest::apply_realization`].
    pub realization: Option<ros_launch_manifest_types::realization::Realization>,
    /// `measured:` (since v0.3.37, contract-semantics.md section 7 decision
    /// 4): what runs observed on this target -- link transport, timer
    /// release jitter, path response and data age. Target facts, which a
    /// contract does not carry because it is read for every target.
    pub measured: ros_launch_manifest_types::measured::Measured,
    /// `requires:` (host-facts.md section 2): `<target>` -> the premises the
    /// platform must meet, checked and cited, never charged. The host terms
    /// an analysis charges are `measured.<target>`
    /// ([`ros_launch_manifest_types::measured::Measured::targets`]).
    pub requires: ros_launch_manifest_types::host_facts::RequiresSection,
    /// `discovery: { allowance }` (since v0.3.48, nano-ros #6880): how long
    /// discovery may take on this target, added to the FIRST interval of
    /// every subscriber's `max_outage` (creation to the first on-time
    /// take) and to no other. Absent: the first interval is judged from
    /// creation, strictly.
    pub discovery: Option<Discovery>,
}

/// `discovery:` in a platform file (since v0.3.48).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Discovery {
    /// Added to the first interval of a subscriber's `max_outage`.
    pub allowance: ros_launch_manifest_types::duration::Duration,
}

/// `supervision:` as written in a platform file.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSupervision {
    #[serde(default)]
    tick: Option<ros_launch_manifest_types::duration::Duration>,
    #[serde(default)]
    switch: Option<ros_launch_manifest_types::duration::Duration>,
}

/// Raw top-level shape, deserialized before per-target validation of
/// `resources`/`overrides` (whose vocabulary depends on the sibling
/// `target` field, which plain derived `Deserialize` can't express).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPlatformFile {
    target: String,
    #[serde(default)]
    priority_assignment: Option<String>,
    /// `mapper:`, the old key: read only to refuse it naming the new one.
    #[serde(default)]
    mapper: Option<serde_yaml_ng::Value>,
    #[serde(default)]
    reservations: ReservationMode,
    #[serde(default)]
    resources: serde_yaml_ng::Value,
    #[serde(default)]
    overrides: serde_yaml_ng::Value,
    #[serde(default)]
    supervision: Option<RawSupervision>,
    /// Read by the contract grammar's own parser (`early` and `resume`
    /// are the contract's shapes).
    #[serde(default)]
    realization: Option<serde_yaml_ng::Value>,
    #[serde(default)]
    measured: ros_launch_manifest_types::measured::Measured,
    #[serde(default)]
    requires: ros_launch_manifest_types::host_facts::RequiresSection,
    #[serde(default)]
    discovery: Option<Discovery>,
}

fn is_posix(target: &str) -> bool {
    matches!(target, "posix" | "native")
}

/// Reject override combinations Linux cannot execute, at parse time.
///
/// Every rule here was previously unenforced, so a malformed override reached
/// the syscall layer and came back as an `EINVAL` with no node name attached.
/// Failing at parse means the message can name the file, the node and the
/// field.
pub fn validate_posix_override(node: &str, ov: &PosixOverride) -> Result<(), PlatformError> {
    use crate::posix::{PosixPolicyKind, UCLAMP_MAX};

    let bad = |reason: String| PlatformError::InvalidOverride {
        node: node.to_string(),
        reason,
    };

    // Fails closed: an unrecognized class used to become SCHED_OTHER in
    // silence, so `SCHED_FIF0` dropped a node out of real-time.
    let kind = match ov.sched_class.as_deref() {
        Some(sc) => Some(PosixPolicyKind::parse(sc).map_err(|e| bad(e.to_string()))?),
        None => None,
    };

    if let Some(kind) = kind {
        // A priority on a CFS policy, or a nice value on an RT one, is not a
        // harmless extra field — it is a statement about scheduling that the
        // kernel cannot honour, and it is how `SCHED_OTHER 10` reached
        // system_model.yaml once already.
        if ov.priority.is_some() && !matches!(kind, PosixPolicyKind::Fifo | PosixPolicyKind::Rr) {
            return Err(bad(format!(
                "`priority` is only meaningful for SCHED_FIFO/SCHED_RR, not {}",
                kind.as_str()
            )));
        }
        if ov.nice.is_some() && !matches!(kind, PosixPolicyKind::Other | PosixPolicyKind::Batch) {
            return Err(bad(format!(
                "`nice` is only meaningful for SCHED_OTHER/SCHED_BATCH, not {}",
                kind.as_str()
            )));
        }
        if matches!(kind, PosixPolicyKind::Deadline) && (ov.core.is_some() || !ov.cpus.is_empty()) {
            return Err(bad(
                "SCHED_DEADLINE cannot take a CPU pin: a deadline thread's affinity may not \
                 be narrower than the root domain it was created on (sched_setattr returns \
                 EPERM). Use an exclusive cpuset partition."
                    .to_string(),
            ));
        }
    }

    if let Some(p) = ov.priority
        && !(POSIX_RT_PRIORITY_MIN..=POSIX_RT_PRIORITY_MAX).contains(&p)
    {
        return Err(bad(format!(
            "`priority` {p} is outside the POSIX real-time range \
             {POSIX_RT_PRIORITY_MIN}..={POSIX_RT_PRIORITY_MAX}"
        )));
    }

    if let Some(n) = ov.nice
        && !(-20..=19).contains(&n)
    {
        return Err(bad(format!("`nice` {n} is outside -20..=19")));
    }

    if ov.core.is_some() && !ov.cpus.is_empty() {
        return Err(bad(
            "`core` and `cpus` are mutually exclusive (`core` is the single-CPU alias)".to_string(),
        ));
    }

    for (field, v) in [("uclamp_min", ov.uclamp_min), ("uclamp_max", ov.uclamp_max)] {
        if let Some(v) = v
            && v > UCLAMP_MAX
        {
            return Err(bad(format!(
                "`{field}` {v} is outside 0..={UCLAMP_MAX} (the kernel's scale is not a percentage)"
            )));
        }
    }
    if let (Some(min), Some(max)) = (ov.uclamp_min, ov.uclamp_max)
        && min > max
    {
        return Err(bad(format!(
            "`uclamp_min` {min} exceeds `uclamp_max` {max}"
        )));
    }

    if ov.budget.map(|d| d.as_micros()) == Some(0) {
        return Err(bad(
            "`budget` 0 is not a cost — omit the field to say the cost is unknown. \
             Absent and zero are different answers."
                .to_string(),
        ));
    }
    if let Some((p, _)) = ov.budgets.iter().find(|(_, d)| d.as_micros() == 0) {
        return Err(bad(format!(
            "`budgets.{p}` 0 is not a cost — omit the entry to say the cost is unknown \
             (the path then takes the node's `budget`)"
        )));
    }

    Ok(())
}

/// Parse a v2 platform file from a YAML string.
pub fn parse_platform_file_yaml(input: &str) -> Result<PlatformFile, PlatformError> {
    let raw: RawPlatformFile =
        serde_yaml_ng::from_str(input).map_err(|e| PlatformError::Yaml(e.to_string()))?;

    if raw.target.trim().is_empty() {
        return Err(PlatformError::EmptyTarget);
    }
    if raw.mapper.is_some() {
        return Err(PlatformError::RenamedMapper);
    }
    let Some(priority_assignment) = raw.priority_assignment else {
        return Err(PlatformError::MissingPriorityAssignment);
    };
    if priority_assignment.trim().is_empty() {
        return Err(PlatformError::EmptyMapper);
    }

    let resources = if is_posix(&raw.target) {
        let posix: PosixResources =
            serde_yaml_ng::from_value(raw.resources).map_err(|e| PlatformError::TargetShape {
                target: raw.target.clone(),
                reason: e.to_string(),
            })?;
        if let Some(band) = &posix.rt_priority_band {
            band.validate_posix()
                .map_err(|reason| PlatformError::InvalidPriorityBand {
                    min: band.min,
                    max: band.max,
                    reason,
                })?;
        }
        PlatformResources::Posix(posix)
    } else {
        PlatformResources::Raw(raw.resources)
    };

    let mut overrides = BTreeMap::new();
    if let serde_yaml_ng::Value::Mapping(mapping) = raw.overrides {
        for (key, value) in mapping {
            let key = key.as_str().ok_or_else(|| PlatformError::TargetShape {
                target: raw.target.clone(),
                reason: "`overrides` keys must be strings".to_string(),
            })?;
            let entry = if is_posix(&raw.target) {
                let posix: PosixOverride =
                    serde_yaml_ng::from_value(value).map_err(|e| PlatformError::TargetShape {
                        target: raw.target.clone(),
                        reason: format!("overrides.{key}: {e}"),
                    })?;
                validate_posix_override(key, &posix)?;
                PlatformOverrideEntry::Posix(posix)
            } else {
                PlatformOverrideEntry::Raw(value)
            };
            overrides.insert(key.to_string(), entry);
        }
    } else if !matches!(raw.overrides, serde_yaml_ng::Value::Null) {
        return Err(PlatformError::TargetShape {
            target: raw.target.clone(),
            reason: "`overrides` must be a mapping".to_string(),
        });
    }

    let supervision = match raw.supervision {
        None => None,
        Some(sv) => {
            for (key, d) in [("tick", sv.tick), ("switch", sv.switch)] {
                if let Some(d) = d
                    && (d.as_nanos() < 0 || (key == "tick" && d.as_nanos() == 0))
                {
                    return Err(PlatformError::TargetShape {
                        target: raw.target.clone(),
                        reason: format!(
                            "supervision.{key}: must be a {} duration, got {d}",
                            if key == "tick" {
                                "positive"
                            } else {
                                "non-negative"
                            }
                        ),
                    });
                }
            }
            Some(ros_launch_manifest_types::SupervisionPlatform {
                tick: sv.tick,
                switch: sv.switch,
            })
        }
    };

    if let Some(d) = raw.discovery
        && d.allowance.as_nanos() < 0
    {
        return Err(PlatformError::TargetShape {
            target: raw.target.clone(),
            reason: format!(
                "discovery.allowance: must be a non-negative duration, got {}",
                d.allowance
            ),
        });
    }

    let realization = match raw.realization {
        None | Some(serde_yaml_ng::Value::Null) => None,
        Some(v) => {
            let text =
                serde_yaml_ng::to_string(&v).map_err(|e| PlatformError::Yaml(e.to_string()))?;
            Some(
                ros_launch_manifest_types::parse::parse_realization_str(&text).map_err(|e| {
                    PlatformError::TargetShape {
                        target: raw.target.clone(),
                        reason: e.to_string(),
                    }
                })?,
            )
        }
    };

    Ok(PlatformFile {
        target: raw.target,
        priority_assignment,
        reservations: raw.reservations,
        resources,
        overrides,
        supervision,
        realization,
        measured: raw.measured,
        requires: raw.requires,
        discovery: raw.discovery,
    })
}

/// Parse a platform file from disk, dispatching on extension: `.yaml`/`.yml`
/// selects the v2 schema; `.toml` (the legacy schema, removed in v0.3.0) is
/// refused with the v2 form.
pub fn parse_platform_file(path: &Path) -> Result<PlatformFile, PlatformError> {
    let text = std::fs::read_to_string(path).map_err(|e| PlatformError::Io {
        path: path.display().to_string(),
        reason: e.to_string(),
    })?;

    match path.extension().and_then(|e| e.to_str()) {
        Some("yaml") | Some("yml") => parse_platform_file_yaml(&text),
        Some("toml") => Err(PlatformError::LegacyToml {
            path: path.display().to_string(),
        }),
        other => Err(PlatformError::UnknownExtension(other.map(str::to_string))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_posix_platform_file() {
        let src = r#"
target: posix
priority_assignment: rate_monotonic
resources:
  rt_priority_band: { min: 10, max: 40 }
  isolated_cpus: [0]
overrides:
  control_node: { priority: 20, core: 0 }
"#;
        let file = parse_platform_file_yaml(src).expect("must parse");
        assert_eq!(file.target, "posix");
        assert_eq!(file.priority_assignment, "rate_monotonic");
        let PlatformResources::Posix(res) = &file.resources else {
            panic!("expected posix resources");
        };
        assert_eq!(
            res.rt_priority_band,
            Some(PriorityBand { min: 10, max: 40 })
        );
        assert_eq!(res.isolated_cpus, vec![0]);
        let PlatformOverrideEntry::Posix(ov) = file.overrides.get("control_node").unwrap() else {
            panic!("expected posix override");
        };
        assert_eq!(ov.priority, Some(20));
        assert_eq!(ov.core, Some(0));
    }

    /// host-facts.md section 7's example reads as written, and the reserved
    /// names cannot name a target in either section.
    #[test]
    fn host_facts_read_from_the_platform_file() {
        let doc = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/design/host-facts.md"),
        )
        .unwrap();
        let start = doc.find("## 7. Example").unwrap();
        let body = &doc[start..];
        let yaml = &body[body.find("```yaml\n").unwrap() + 8..];
        let yaml = &yaml[..yaml.find("```").unwrap()];
        let yaml = format!("{yaml}priority_assignment: manual\n");
        let file = parse_platform_file_yaml(&yaml).expect("the note's example parses");
        let req = file.requires.get("host").unwrap();
        assert_eq!(req.rt_cores.as_deref(), Some(&[2, 3][..]));
        let host = &file.measured.targets["host"];
        assert_eq!(host.interrupts[0].name, "nvme0q1");
        assert!(host.kernel_blocking.is_none(), "unstated stays unstated");
        assert_eq!(host.reservation_partition.unwrap().cores, 2);

        for (bad, why) in [
            (
                "measured: { links: { a: { max: 1ms } }, host: { kernel_blockng: {} } }",
                "unknown field",
            ),
            (
                "measured: { paths: {}, ages: {}, link: { a: { max: 1ms } } }",
                "did you mean `measured.links`",
            ),
            ("requires: { timers: { cores: 2 } }", "reserved"),
            (
                "measured: { host: { kernel_blocking: { min: 1us, source: stated, run: r } } }",
                "is a cost",
            ),
        ] {
            let src = format!("target: posix\npriority_assignment: manual\n{bad}\n");
            let e = parse_platform_file_yaml(&src).unwrap_err().to_string();
            assert!(e.contains(why), "{bad}: {e}");
        }
        let old = "target: posix\npriority_assignment: manual\n\
                   measured: { links: { s: { max: 46.42ms, n: 12, run: r1 } } }\n";
        let file = parse_platform_file_yaml(old).unwrap();
        assert!(file.measured.targets.is_empty() && file.requires.is_empty());
        assert_eq!(file.measured.link_max_ms("s"), Some(46.42));
    }

    /// v0.3.34 (phase 107 C): `realization:` is read by the contract's own
    /// rules, for any target, and refused with the contract parser's message.
    #[test]
    fn realization_is_a_platform_section_of_any_target() {
        for target in ["posix", "nuttx"] {
            let src = format!(
                "target: {target}\npriority_assignment: manual\nrealization:\n  nodes:\n    /a/h:\n      fault_reaction: {{ scan: {{ mechanism: diagnostics }} }}\n      supervise:\n        paths.stop.safe_state.settle: {{ mechanism: timer, early: {{ within: 1s, decrease: 0.5 m/s }}, resume: {{ after: 3 periods }} }}\n      deadline_policy: {{ stop: skip_next }}\n  event_chains:\n    e2e: {{ deadline_policy: abort }}\n"
            );
            let file = parse_platform_file_yaml(&src).expect("parses");
            let r = file.realization.expect("realization");
            assert_eq!(r.entries().len(), 4, "{:?}", r.entries());
        }
        let bad = "target: posix\npriority_assignment: manual\nrealization: { nodes: { h: { supervise: { paths.p.max_latency: { mechanism: watchdog } } } } }\n";
        let err = parse_platform_file_yaml(bad).unwrap_err().to_string();
        assert!(err.contains("watchdog"), "{err}");
        let unknown = "target: posix\npriority_assignment: manual\nrealization: { nodes: { h: { priority: 3 } } }\n";
        assert!(parse_platform_file_yaml(unknown).is_err());
    }

    /// v0.3.35: one input's reservation is a `realization:` entry of any
    /// target, read with its durations and refused when it overruns its
    /// period.
    #[test]
    fn a_reservation_is_a_realization_entry() {
        for target in ["posix", "zephyr"] {
            let src = format!(
                "target: {target}\npriority_assignment: manual\nrealization:\n  nodes:\n    /a/mrm_handler:\n      reservations:\n        srv.operation_mode_state: {{ budget: 2ms, period: 100ms }}\n"
            );
            let file = parse_platform_file_yaml(&src).expect("parses");
            let r = file.realization.expect("realization");
            let rr = &r.nodes["/a/mrm_handler"].reservations["srv.operation_mode_state"];
            assert_eq!(rr.budget.as_millis_f64(), 2.0);
            assert_eq!(rr.period.as_millis_f64(), 100.0);
            assert_eq!(
                r.entries(),
                vec!["realization.nodes./a/mrm_handler.reservations.srv.operation_mode_state"]
            );
        }
        let over = "target: posix\npriority_assignment: manual\nrealization: { nodes: { h: { reservations: { sub.a: { budget: 2s, period: 1s } } } } }\n";
        let err = parse_platform_file_yaml(over).unwrap_err().to_string();
        assert!(err.contains("exceeds"), "{err}");
    }

    /// v0.3.48 (nano-ros #6880): the discovery allowance is a fact of the
    /// target, added to a subscriber's first `max_outage` interval only.
    #[test]
    fn discovery_allowance_is_a_platform_fact() {
        let file = parse_platform_file_yaml(
            "target: posix\npriority_assignment: manual\ndiscovery: { allowance: 3s }\n",
        )
        .unwrap();
        assert_eq!(file.discovery.unwrap().allowance.as_millis_f64(), 3000.0);
        let none =
            parse_platform_file_yaml("target: posix\npriority_assignment: manual\n").unwrap();
        assert!(none.discovery.is_none());
        for body in ["{ allowance: -1s }", "{ allowance: 1s, extra: 1 }", "{}"] {
            let src = format!("target: posix\npriority_assignment: manual\ndiscovery: {body}\n");
            assert!(parse_platform_file_yaml(&src).is_err(), "{body}");
        }
    }

    /// v0.3.22 (S3): the supervision terms are a platform fact, for any
    /// target; a tick must be positive and an unknown key is refused.
    #[test]
    fn supervision_is_a_platform_fact_of_any_target() {
        for target in ["posix", "zephyr"] {
            let src = format!(
                "target: {target}\npriority_assignment: manual\nsupervision: {{ tick: 1ms, switch: 50us }}\n"
            );
            let file = parse_platform_file_yaml(&src).expect("must parse");
            let sv = file.supervision.expect("supervision");
            assert_eq!(sv.tick.unwrap().as_millis_f64(), 1.0);
            assert_eq!(sv.switch.unwrap().as_millis_f64(), 0.05);
        }
        let none =
            parse_platform_file_yaml("target: posix\npriority_assignment: manual\n").unwrap();
        assert!(none.supervision.is_none());
        for (body, needle) in [
            ("{ tick: 0ms }", "must be a positive duration"),
            ("{ tick: 1 }", "unit"),
            ("{ tick: 1ms, tock: 2ms }", "tock"),
        ] {
            let src = format!("target: posix\npriority_assignment: manual\nsupervision: {body}\n");
            let e = parse_platform_file_yaml(&src).unwrap_err().to_string();
            assert!(e.contains(needle), "{body}: {e}");
        }
    }

    /// The RR slice parses with a unit; the legacy spelling is refused.
    ///
    /// This field's whole job is to be compared against a node's period, so a
    /// factor-of-1000 slip here does not crash — it silently decides that RR
    /// is or is not worth deriving. `100ms` says out loud what `100000` only
    /// implies.
    #[test]
    fn an_rr_timeslice_needs_a_unit() {
        let slice = |body: &str| {
            let src =
                format!("target: posix\npriority_assignment: chain_aware\nresources:\n{body}");
            let file = parse_platform_file_yaml(&src).expect("must parse");
            let PlatformResources::Posix(res) = &file.resources else {
                panic!("posix resources");
            };
            res.rr_timeslice.map(|d| d.as_micros())
        };
        assert_eq!(slice("  rr_timeslice: 100ms\n"), Some(100_000));
        // v0.3.0 (phase 63 W6): the `_us` spelling and a bare number are
        // refused, the first as an unknown field, the second asking for a unit.
        for refused in ["  rr_timeslice_us: 100000\n", "  rr_timeslice: 100000\n"] {
            let src =
                format!("target: posix\npriority_assignment: chain_aware\nresources:\n{refused}");
            assert!(parse_platform_file_yaml(&src).is_err(), "{refused}");
        }
        assert_eq!(slice("  rr_timeslice: 100000us\n"), Some(100_000));
        // Absent stays absent — the mapper declines to derive RR rather than
        // assuming the 100 ms kernel default, and a zero would be a different
        // claim entirely.
        assert_eq!(slice("  isolated_cpus: [2]\n"), None);
    }

    /// A budget parses with its unit; the legacy spelling is refused.
    ///
    /// The unit-suffixed form is not cosmetic here: a measuring tool
    /// emits `budget: <n>us`, and while this struct carried only `budget_us`
    /// under `deny_unknown_fields`, that output was rejected as an unknown
    /// field — a verb whose whole purpose is to produce a pasteable fragment
    /// produced one the loader refused. Neither spelling may regress.
    #[test]
    fn a_budget_parses_with_a_unit_and_the_legacy_spelling_is_refused() {
        let with_unit = r#"
target: posix
priority_assignment: chain_aware
overrides:
  obstacle_detector: { budget: 8000us }
"#;
        let legacy = r#"
target: posix
priority_assignment: chain_aware
overrides:
  obstacle_detector: { budget_us: 8000 }
"#;
        let cost = |src: &str| {
            let file = parse_platform_file_yaml(src).expect("must parse");
            let PlatformOverrideEntry::Posix(ov) = file.overrides.get("obstacle_detector").unwrap()
            else {
                panic!("posix override");
            };
            ov.budget.map(|d| d.as_micros())
        };
        assert_eq!(cost(with_unit), Some(8000));
        // v0.3.0 (phase 63 W6): the `budget_us` spelling is refused, naming
        // the canonical one.
        let err = parse_platform_file_yaml(legacy).unwrap_err().to_string();
        assert!(
            err.contains("budget_us") && err.contains("`budget`"),
            "{err}"
        );

        // Milliseconds are the same cost written differently — a unit is read,
        // not assumed.
        let millis = r#"
target: posix
priority_assignment: chain_aware
overrides:
  obstacle_detector: { budget: 8ms }
"#;
        assert_eq!(cost(millis), Some(8000));
    }

    /// Canonical emission uses the unit-suffixed spelling, so a file this
    /// crate writes back does not seed the deprecated form.
    #[test]
    fn a_budget_is_emitted_with_its_unit() {
        let src = r#"
target: posix
priority_assignment: chain_aware
overrides:
  obstacle_detector: { budget: 8000us }
"#;
        let file = parse_platform_file_yaml(src).expect("must parse");
        let PlatformOverrideEntry::Posix(ov) = file.overrides.get("obstacle_detector").unwrap()
        else {
            panic!("posix override");
        };
        let out = serde_yaml_ng::to_string(ov).expect("serialize");
        assert!(
            out.contains("budget: 8ms") || out.contains("budget: 8000us"),
            "{out}"
        );
        assert!(
            !out.contains("budget_us:"),
            "must not re-emit the deprecated name:\n{out}"
        );
    }

    #[test]
    fn override_vocabulary_parses() {
        let src = r#"
target: posix
priority_assignment: chain_aware
reservations: required
resources:
  rt_priority_band: { min: 10, max: 40 }
  isolated_cpus: [2, 3]
  rr_timeslice: 100ms
overrides:
  obstacle_detector:
    budget: 8000us
    uclamp_max: 800
  telemetry_logger:
    sched_class: SCHED_BATCH
    nice: 10
    uclamp_min: 256
  planner:
    cpus: [4, 5]
"#;
        let file = parse_platform_file_yaml(src).expect("must parse");
        assert_eq!(file.reservations, ReservationMode::Required);
        let PlatformResources::Posix(res) = &file.resources else {
            panic!("expected posix resources");
        };
        assert_eq!(res.rr_timeslice.map(|d| d.as_micros()), Some(100_000));

        let PlatformOverrideEntry::Posix(det) = file.overrides.get("obstacle_detector").unwrap()
        else {
            panic!("posix override");
        };
        assert_eq!(det.budget.map(|d| d.as_micros()), Some(8000));
        assert_eq!(det.uclamp_max, Some(800));

        let PlatformOverrideEntry::Posix(log) = file.overrides.get("telemetry_logger").unwrap()
        else {
            panic!("posix override");
        };
        assert_eq!(log.sched_class.as_deref(), Some("SCHED_BATCH"));
        assert_eq!(log.nice, Some(10));

        let PlatformOverrideEntry::Posix(pl) = file.overrides.get("planner").unwrap() else {
            panic!("posix override");
        };
        assert_eq!(pl.cpus, vec![4, 5]);
    }

    #[test]
    fn reservations_defaults_to_off() {
        let file =
            parse_platform_file_yaml("target: posix\npriority_assignment: chain_aware\n").unwrap();
        assert_eq!(file.reservations, ReservationMode::Off);
    }

    /// Parse a one-override file and return the error text, so each rejection
    /// below reads as the YAML that causes it.
    fn override_err(body: &str) -> String {
        let src =
            format!("target: posix\npriority_assignment: chain_aware\noverrides:\n  n:\n{body}");
        parse_platform_file_yaml(&src)
            .expect_err("expected this override to be rejected")
            .to_string()
    }

    /// rlm #143: a cost per path beside the node's budget; a path without
    /// an entry falls back to `budget`, and a zero entry is refused.
    #[test]
    fn a_path_budget_wins_over_the_node_budget() {
        let src = "target: posix\npriority_assignment: chain_aware\noverrides:\n  n:\n    budget: 16ms\n    budgets: { on_scan: 8ms, tick: 8ms }\n";
        let file = parse_platform_file_yaml(src).unwrap();
        let PlatformOverrideEntry::Posix(ov) = file.overrides.get("n").unwrap() else {
            panic!("posix override")
        };
        assert_eq!(ov.path_budget("on_scan").map(|d| d.as_micros()), Some(8000));
        assert_eq!(ov.path_budget("other").map(|d| d.as_micros()), Some(16000));
        let none = PosixOverride::default();
        assert_eq!(none.path_budget("x"), None);
        let e = override_err("    budgets: { tick: 0us }\n");
        assert!(e.contains("budgets.tick"), "{e}");
        let e = override_err("    budgets: { tick: 8 }\n");
        assert!(!e.is_empty());
    }

    /// play_launch #336: the executor's clock-read-to-sleep time, where zero
    /// is a real answer (an executor that sleeps until a point in time).
    #[test]
    fn sleep_setup_is_per_node_and_zero_is_an_answer() {
        let src = "target: posix\npriority_assignment: chain_aware\noverrides:\n  a: { sleep_setup: 40us }\n  b: { sleep_setup: 0us }\n";
        let file = parse_platform_file_yaml(src).unwrap();
        let get = |n: &str| match file.overrides.get(n).unwrap() {
            PlatformOverrideEntry::Posix(ov) => ov.sleep_setup.map(|d| d.as_micros()),
            _ => panic!("posix override"),
        };
        assert_eq!(get("a"), Some(40));
        assert_eq!(get("b"), Some(0));
        assert_eq!(PosixOverride::default().sleep_setup, None);
        let e = override_err("    sleep_setup: 40\n");
        assert!(!e.is_empty());
    }

    #[test]
    fn unknown_sched_class_is_an_error_not_a_silent_sched_other() {
        // The whole point of failing closed: this used to become SCHED_OTHER
        // and drop the node out of real-time with no diagnostic at all.
        let e = override_err("    sched_class: SCHED_FIF0\n");
        assert!(e.contains("SCHED_FIF0"), "{e}");
        assert!(
            e.contains("SCHED_FIFO"),
            "should list the legal values: {e}"
        );
    }

    #[test]
    fn priority_and_nice_must_match_the_policy() {
        let e = override_err("    sched_class: SCHED_OTHER\n    priority: 20\n");
        assert!(e.contains("priority"), "{e}");
        assert!(e.contains("SCHED_OTHER"), "{e}");

        let e = override_err("    sched_class: SCHED_FIFO\n    nice: 5\n");
        assert!(e.contains("nice"), "{e}");
        assert!(e.contains("SCHED_FIFO"), "{e}");
    }

    #[test]
    fn deadline_override_cannot_pin_cpus() {
        let e = override_err("    sched_class: SCHED_DEADLINE\n    core: 2\n");
        assert!(e.contains("EPERM") || e.contains("cpuset"), "{e}");
    }

    #[test]
    fn out_of_range_values_are_rejected() {
        assert!(override_err("    sched_class: SCHED_FIFO\n    priority: 0\n").contains("1..=99"));
        assert!(override_err("    sched_class: SCHED_BATCH\n    nice: 20\n").contains("-20..=19"));
        assert!(override_err("    uclamp_min: 2000\n").contains("0..=1024"));
        assert!(override_err("    uclamp_min: 900\n    uclamp_max: 100\n").contains("exceeds"));
    }

    #[test]
    fn core_and_cpus_are_mutually_exclusive() {
        let e = override_err("    core: 1\n    cpus: [2, 3]\n");
        assert!(e.contains("mutually exclusive"), "{e}");
    }

    #[test]
    fn zero_budget_is_rejected_because_absent_and_zero_differ() {
        let e = override_err("    budget: 0us\n");
        assert!(e.contains("Absent and zero"), "{e}");
    }

    #[test]
    fn empty_target_is_rejected() {
        let src = "target: \"\"\npriority_assignment: manual\n";
        let err = parse_platform_file_yaml(src).unwrap_err();
        assert_eq!(err, PlatformError::EmptyTarget);
    }

    #[test]
    fn the_old_mapper_key_is_refused_naming_priority_assignment() {
        for src in [
            "target: posix\nmapper: manual\n",
            "target: posix\nmapper: manual\npriority_assignment: manual\n",
        ] {
            let err = parse_platform_file_yaml(src).unwrap_err();
            assert_eq!(err, PlatformError::RenamedMapper);
            assert!(err.to_string().contains("`priority_assignment:`"), "{err}");
        }
        let new = parse_platform_file_yaml("target: posix\npriority_assignment: manual\n").unwrap();
        assert_eq!(new.priority_assignment, "manual");
        assert_eq!(
            parse_platform_file_yaml("target: posix\n"),
            Err(PlatformError::MissingPriorityAssignment)
        );
    }

    #[test]
    fn empty_priority_assignment_is_rejected() {
        let src = "target: posix\npriority_assignment: \"\"\n";
        let err = parse_platform_file_yaml(src).unwrap_err();
        assert_eq!(err, PlatformError::EmptyMapper);
    }

    #[test]
    fn posix_band_outside_rt_range_is_rejected() {
        // max beyond 99
        let src = r#"
target: posix
priority_assignment: rate_monotonic
resources:
  rt_priority_band: { min: 10, max: 200 }
"#;
        let err = parse_platform_file_yaml(src).unwrap_err();
        let PlatformError::InvalidPriorityBand { min, max, reason } = &err else {
            panic!("expected InvalidPriorityBand, got: {err:?}");
        };
        assert_eq!((*min, *max), (10, 200));
        assert!(
            reason.contains("1..=99"),
            "reason should cite the range: {reason}"
        );

        // min below 1 (0 is not a valid RT priority)
        let src = r#"
target: posix
priority_assignment: rate_monotonic
resources:
  rt_priority_band: { min: 0, max: 40 }
"#;
        let err = parse_platform_file_yaml(src).unwrap_err();
        assert!(matches!(err, PlatformError::InvalidPriorityBand { .. }));
    }

    #[test]
    fn posix_band_min_above_max_is_rejected_at_parse() {
        let src = r#"
target: posix
priority_assignment: rate_monotonic
resources:
  rt_priority_band: { min: 40, max: 10 }
"#;
        let err = parse_platform_file_yaml(src).unwrap_err();
        let PlatformError::InvalidPriorityBand { reason, .. } = &err else {
            panic!("expected InvalidPriorityBand, got: {err:?}");
        };
        assert!(
            reason.contains("min") && reason.contains("max"),
            "got: {reason}"
        );
    }

    #[test]
    fn posix_band_at_full_rt_range_is_accepted() {
        let src = r#"
target: posix
priority_assignment: rate_monotonic
resources:
  rt_priority_band: { min: 1, max: 99 }
"#;
        let file = parse_platform_file_yaml(src).expect("full 1..=99 band is legal");
        let PlatformResources::Posix(res) = &file.resources else {
            panic!("expected posix resources");
        };
        assert_eq!(res.rt_priority_band, Some(PriorityBand { min: 1, max: 99 }));
    }

    #[test]
    fn unknown_target_band_is_not_range_validated() {
        // Zephyr priorities can be negative (coop) and use a different
        // range entirely — an unknown target's "band" must pass through raw,
        // unvalidated (the consumer validates its own vocabulary).
        let src = r#"
target: zephyr
priority_assignment: rate_monotonic
resources:
  rt_priority_band: { min: -16, max: 200 }
"#;
        let file = parse_platform_file_yaml(src).expect("unknown target is never range-validated");
        assert!(matches!(file.resources, PlatformResources::Raw(_)));
    }

    #[test]
    fn unknown_target_keeps_raw_passthrough() {
        let src = r#"
target: zephyr
priority_assignment: manual
resources:
  stack_bytes: 8192
  custom_key: [1, 2, 3]
overrides:
  control_node: { anything: "goes" }
"#;
        let file = parse_platform_file_yaml(src).expect("must parse");
        assert_eq!(file.target, "zephyr");
        assert!(matches!(file.resources, PlatformResources::Raw(_)));
        assert!(matches!(
            file.overrides.get("control_node"),
            Some(PlatformOverrideEntry::Raw(_))
        ));
    }

    #[test]
    fn minimal_posix_file_with_no_resources_or_overrides_parses() {
        let src = "target: posix\npriority_assignment: manual\n";
        let file = parse_platform_file_yaml(src).expect("must parse");
        let PlatformResources::Posix(res) = &file.resources else {
            panic!("expected posix resources");
        };
        assert_eq!(res.rt_priority_band, None);
        assert!(file.overrides.is_empty());
    }

    #[test]
    fn unknown_field_in_posix_resources_is_rejected() {
        let src = r#"
target: posix
priority_assignment: manual
resources:
  bogus_field: 1
"#;
        let err = parse_platform_file_yaml(src).unwrap_err();
        assert!(matches!(err, PlatformError::TargetShape { .. }));
    }

    #[test]
    fn dispatches_by_extension() {
        let dir = std::env::temp_dir().join(format!(
            "sched_platform_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();

        let yaml_path = dir.join("bringup.system.posix.yaml");
        std::fs::write(&yaml_path, "target: posix\npriority_assignment: manual\n").unwrap();
        let file = parse_platform_file(&yaml_path).expect("yaml parses");
        assert_eq!(file.priority_assignment, "manual");

        // The legacy schema is refused, naming the v2 form (v0.3.0).
        let toml_path = dir.join("system.toml");
        std::fs::write(&toml_path, "[tiers.control]\n").unwrap();
        let err = parse_platform_file(&toml_path).unwrap_err();
        assert!(matches!(err, PlatformError::LegacyToml { .. }), "{err}");
        let msg = err.to_string();
        assert!(msg.contains("removed in rlm v0.3.0"), "{msg}");
        assert!(msg.contains("priority_assignment: manual"), "{msg}");

        let bogus_path = dir.join("bringup.json");
        std::fs::write(&bogus_path, "{}").unwrap();
        let err = parse_platform_file(&bogus_path).unwrap_err();
        assert!(matches!(err, PlatformError::UnknownExtension(_)));

        std::fs::remove_dir_all(&dir).ok();
    }
}
