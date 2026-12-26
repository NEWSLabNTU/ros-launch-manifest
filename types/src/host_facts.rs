//! Host facts in the platform file: `requires.<target>` and
//! `measured.<target>` (docs/design/host-facts.md).
//!
//! A response-time bound rests on facts about the platform as well as the
//! contract. `requires.<target>` states **premises** the platform must meet:
//! they are checked and cited, never charged. `measured.<target>` states the
//! **terms** an analysis charges, each in one of four classes (blocking and
//! release latency, interfering work, overheads, supply).
//!
//! ```yaml
//! requires:
//!   host:
//!     cores: host
//!     rt_cores: [2, 3]
//!     tick_us: none
//!     linux: { preempt_rt: true, kernel: ">= 6.12" }
//! measured:
//!   host:
//!     kernel_release_latency:
//!       { max: 80us, source: measured, n: 86400000, run: "rtla timerlat 24h" }
//!     overheads:
//!       context_switch: { included_in: kernel_release_latency, run: "a switch is in each sample" }
//! ```
//!
//! The vocabulary is closed: every key has a stable id ([`HOST_FACTS`]) that a
//! certificate cites, and an unknown key is refused. Each term carries its
//! own provenance ([`Term`]); the bound it must state follows the safe
//! direction of its [`Role`]: a cost states `max`, a spacing states `min`.
//! Unstated never means 0.
//!
//! # Reserved names
//!
//! The target is a key chosen by the author (`host` on play_launch's Linux
//! target, the board's name on nano-ros). So that a user's board name
//! rarely collides with a key rlm adds later, a new host category goes inside
//! a target section (`measured.<target>.callbacks`, say) or into an existing
//! one. The direct children of `measured:` that are not targets
//! ([`RESERVED`]) are entity measurements and cannot name a target in either
//! section. A new reserved name comes only with a CHANGELOG entry and a
//! refusal of the target it now excludes (`discovery`, v0.3.70).

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

use serde::{
    Deserialize, Serialize,
    de::{self, Deserializer, MapAccess, Visitor},
    ser::{SerializeMap, Serializer},
};

use crate::duration::Duration;

/// Keys of `measured:` that are not targets. No target may take one of these
/// names, in `measured:` or in `requires:`. A name is added only with a
/// CHANGELOG entry and that refusal (`discovery`, v0.3.70).
pub const RESERVED: &[&str] = &["links", "timers", "paths", "ages", "discovery"];

/// What an analysis does with a host fact: the shape it must have and the
/// bound it must state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// A premise in `requires.<target>`: checked against a probe and cited,
    /// never charged.
    Premise,
    /// A duration that delays (a handler, a latency, a hold time, a budget).
    /// The safe bound is the largest value, so `max` is required.
    Cost,
    /// A gap between events (`min_interarrival`, `window`, `period`). The
    /// safe bound is the smallest gap, so `min` is required.
    Spacing,
    /// A plain resource fact with no provenance (a partition's cores).
    Resource,
    /// A group whose members carry the roles (interrupt rows, interfering
    /// work, a supply): cited by its id, its members by their own.
    Group,
}

/// One host fact: its stable id, where it sits under the target section, and
/// its role.
#[derive(Clone, Copy, Debug)]
pub struct HostFact {
    /// The id a certificate cites. Permanent once tagged.
    pub id: &'static str,
    /// `requires.<target>.<path>` or `measured.<target>.<path>`; `[]` marks a
    /// row of a list, `<level>` a key chosen by the author.
    pub path: &'static str,
    pub role: Role,
}

const fn fact(id: &'static str, path: &'static str, role: Role) -> HostFact {
    HostFact { id, path, role }
}

/// Every host fact, its id and its role: the one table the parser, the
/// checker and both realizers read (host-facts.md sections 2 and 3).
pub const HOST_FACTS: &[HostFact] = &[
    // requires.<target>: common keys (2.1)
    fact("R.cores", "requires.cores", Role::Premise),
    fact("R.rt_cores", "requires.rt_cores", Role::Premise),
    fact(
        "R.priority_levels",
        "requires.priority_levels",
        Role::Premise,
    ),
    fact("R.tick_us", "requires.tick_us", Role::Premise),
    fact("R.preemptive", "requires.preemptive", Role::Premise),
    // executor and kernel capabilities (2.2)
    fact(
        "R.cap.budgets",
        "requires.capabilities.budgets",
        Role::Premise,
    ),
    fact(
        "R.cap.sporadic_server",
        "requires.capabilities.sporadic_server",
        Role::Premise,
    ),
    fact(
        "R.cap.arrival_waits_pass",
        "requires.capabilities.arrival_waits_pass",
        Role::Premise,
    ),
    // Linux (2.3)
    fact("R.linux.kernel", "requires.linux.kernel", Role::Premise),
    fact(
        "R.linux.preempt_rt",
        "requires.linux.preempt_rt",
        Role::Premise,
    ),
    fact("R.linux.governor", "requires.linux.governor", Role::Premise),
    fact("R.linux.memlock", "requires.linux.memlock", Role::Premise),
    fact("R.linux.swap", "requires.linux.swap", Role::Premise),
    fact(
        "R.linux.interrupts_off_rt_cores",
        "requires.linux.interrupts_off_rt_cores",
        Role::Premise,
    ),
    fact(
        "R.linux.rt_throttle",
        "requires.linux.rt_throttle",
        Role::Premise,
    ),
    // blocking and release latency (3.1)
    fact(
        "M.kernel_release_latency",
        "measured.kernel_release_latency",
        Role::Cost,
    ),
    fact("M.kernel_blocking", "measured.kernel_blocking", Role::Cost),
    fact(
        "M.interrupts_off_max",
        "measured.interrupts_off_max",
        Role::Cost,
    ),
    fact(
        "M.middleware_locks",
        "measured.middleware_locks",
        Role::Cost,
    ),
    // interfering work (3.2)
    fact("M.interrupts", "measured.interrupts[]", Role::Group),
    fact(
        "M.interrupts.handler",
        "measured.interrupts[].handler",
        Role::Cost,
    ),
    fact(
        "M.interrupts.min_interarrival",
        "measured.interrupts[].min_interarrival",
        Role::Spacing,
    ),
    fact(
        "M.middleware_threads",
        "measured.middleware_threads",
        Role::Group,
    ),
    fact(
        "M.parameter_services",
        "measured.parameter_services",
        Role::Group,
    ),
    fact(
        "M.middleware_threads.cost",
        "measured.middleware_threads.cost",
        Role::Cost,
    ),
    fact(
        "M.middleware_threads.min_interarrival",
        "measured.middleware_threads.min_interarrival",
        Role::Spacing,
    ),
    fact(
        "M.middleware_threads.jitter",
        "measured.middleware_threads.jitter",
        Role::Cost,
    ),
    fact(
        "M.middleware_threads.window",
        "measured.middleware_threads.window",
        Role::Spacing,
    ),
    fact(
        "M.parameter_services.cost",
        "measured.parameter_services.cost",
        Role::Cost,
    ),
    fact(
        "M.parameter_services.min_interarrival",
        "measured.parameter_services.min_interarrival",
        Role::Spacing,
    ),
    fact(
        "M.parameter_services.jitter",
        "measured.parameter_services.jitter",
        Role::Cost,
    ),
    fact(
        "M.parameter_services.window",
        "measured.parameter_services.window",
        Role::Spacing,
    ),
    // overheads (3.3)
    fact("M.ovh.release", "measured.overheads.release", Role::Cost),
    fact(
        "M.ovh.scheduling",
        "measured.overheads.scheduling",
        Role::Cost,
    ),
    fact(
        "M.ovh.context_switch",
        "measured.overheads.context_switch",
        Role::Cost,
    ),
    fact(
        "M.ovh.tick_handler",
        "measured.overheads.tick_handler",
        Role::Cost,
    ),
    fact(
        "M.ovh.interrupt",
        "measured.overheads.interrupt",
        Role::Cost,
    ),
    fact("M.ovh.ipi", "measured.overheads.ipi", Role::Cost),
    fact("M.ovh.crpd", "measured.overheads.crpd", Role::Cost),
    fact(
        "M.ovh.monitor_check",
        "measured.overheads.monitor_check",
        Role::Cost,
    ),
    fact(
        "M.ovh.pass_chores",
        "measured.overheads.pass_chores",
        Role::Cost,
    ),
    fact(
        "M.ovh.idle_poll",
        "measured.overheads.idle_poll",
        Role::Cost,
    ),
    // supply (3.4)
    fact(
        "M.reservation_partition",
        "measured.reservation_partition",
        Role::Resource,
    ),
    fact("M.supply", "measured.supply.<level>", Role::Group),
    // clock agreement (5, rlm #108): this target's clock against the far end
    // of a link it judges
    fact("M.clock_offset", "measured.clock_offset.<link>", Role::Cost),
    fact(
        "M.supply.budget",
        "measured.supply.<level>.budget",
        Role::Cost,
    ),
    fact(
        "M.supply.period",
        "measured.supply.<level>.period",
        Role::Spacing,
    ),
];

/// The table row for an id.
pub fn by_id(id: &str) -> Option<&'static HostFact> {
    HOST_FACTS.iter().find(|f| f.id == id)
}

/// The table row for a path (as [`HostFact::path`] spells it).
pub fn by_path(path: &str) -> Option<&'static HostFact> {
    HOST_FACTS.iter().find(|f| f.path == path)
}

fn role_of(path: &str) -> Role {
    by_path(path)
        .unwrap_or_else(|| panic!("host fact `{path}` is not in HOST_FACTS"))
        .role
}

// ───────────────────────────── requires ─────────────────────────────

/// `requires.<target>` (host-facts.md section 2). Every key is optional;
/// absent means unstated, never a default.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Requires {
    /// R.cores: the cores the image may use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cores: Option<Cores>,
    /// R.rt_cores: the cores the real-time work runs on, kept for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rt_cores: Option<Vec<u32>>,
    /// R.priority_levels: distinct priorities the scheduler offers the plan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority_levels: Option<u32>,
    /// R.tick_us: the scheduler tick, or a tickless target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tick_us: Option<Tick>,
    /// R.preemptive: a more urgent task preempts at once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preemptive: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<Capabilities>,
    /// `requires.host.linux`: Linux-only premises.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linux: Option<LinuxRequires>,
}

/// R.cores: a count, or `host` (all the probe finds).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cores {
    Count(u32),
    Host,
}

impl Serialize for Cores {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Cores::Count(n) => s.serialize_u32(*n),
            Cores::Host => s.serialize_str("host"),
        }
    }
}

impl<'de> Deserialize<'de> for Cores {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl Visitor<'_> for V {
            type Value = Cores;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a number of cores, or `host`")
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Cores, E> {
                match u32::try_from(v) {
                    Ok(n) if n > 0 => Ok(Cores::Count(n)),
                    _ => Err(E::custom(format!(
                        "`cores: {v}`: a count of at least 1, or `host`"
                    ))),
                }
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Cores, E> {
                match u64::try_from(v) {
                    Ok(u) => self.visit_u64(u),
                    Err(_) => Err(E::custom(format!(
                        "`cores: {v}`: a count of at least 1, or `host`"
                    ))),
                }
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Cores, E> {
                match v {
                    "host" => Ok(Cores::Host),
                    _ => Err(E::custom(format!(
                        "`cores: {v}`: a count of at least 1, or `host`"
                    ))),
                }
            }
        }
        d.deserialize_any(V)
    }
}

/// R.tick_us: a duration (a bare integer is read in microseconds, the unit
/// the key's name states), or `none` for a tickless target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    Period(Duration),
    None,
}

impl Serialize for Tick {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Tick::Period(d) => d.serialize(s),
            Tick::None => s.serialize_str("none"),
        }
    }
}

impl<'de> Deserialize<'de> for Tick {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl Visitor<'_> for V {
            type Value = Tick;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a duration (`1ms`, or a bare number of microseconds), or `none`")
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Tick, E> {
                let us = i64::try_from(v).map_err(|_| E::custom("`tick_us` is too large"))?;
                if us == 0 {
                    return Err(E::custom(
                        "`tick_us: 0`: write `none` for a tickless target",
                    ));
                }
                Ok(Tick::Period(Duration::from_micros(us)))
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Tick, E> {
                match u64::try_from(v) {
                    Ok(u) => self.visit_u64(u),
                    Err(_) => Err(E::custom(format!("`tick_us: {v}` is negative"))),
                }
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Tick, E> {
                if v == "none" {
                    return Ok(Tick::None);
                }
                let d: Duration = v.parse().map_err(E::custom)?;
                if d.as_nanos() <= 0 {
                    return Err(E::custom(format!(
                        "`tick_us: {v}`: a tick is positive; write `none` for a tickless target"
                    )));
                }
                Ok(Tick::Period(d))
            }
        }
        d.deserialize_any(V)
    }
}

/// `requires.<target>.capabilities` (2.2): what the platform does. They
/// decide which analysis applies and charge nothing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Capabilities {
    /// R.cap.budgets: a task's CPU time can be capped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budgets: Option<bool>,
    /// R.cap.sporadic_server: budgets replenish as a sporadic server.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sporadic_server: Option<bool>,
    /// R.cap.arrival_waits_pass: an arrival waits for the executor's next
    /// pass rather than being taken at once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrival_waits_pass: Option<bool>,
}

/// `requires.<target>.linux` (2.3).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinuxRequires {
    /// R.linux.kernel: a version range, `">= 6.12"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kernel: Option<VersionRange>,
    /// R.linux.preempt_rt: `/sys/kernel/realtime` reads 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preempt_rt: Option<bool>,
    /// R.linux.governor: the cpufreq governor on `rt_cores`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub governor: Option<Governor>,
    /// R.linux.memlock: the hard RLIMIT_MEMLOCK real-time nodes start under.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memlock: Option<Memlock>,
    /// R.linux.swap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swap: Option<Swap>,
    /// R.linux.interrupts_off_rt_cores: no device interrupt runs on
    /// `rt_cores`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interrupts_off_rt_cores: Option<bool>,
    /// R.linux.rt_throttle: `off`, or the throttle's (before 6.12) or the
    /// fair server's (after) runtime and period.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rt_throttle: Option<RtThrottle>,
}

/// A comparison against a kernel version: `">= 6.12"`, `"6.12.8"` (equal).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionRange {
    pub op: VersionOp,
    /// Major, minor, patch; a part not written is 0 and compares as such.
    pub version: Vec<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VersionOp {
    Ge,
    Gt,
    Le,
    Lt,
    Eq,
}

impl VersionOp {
    fn symbol(self) -> &'static str {
        match self {
            VersionOp::Ge => ">=",
            VersionOp::Gt => ">",
            VersionOp::Le => "<=",
            VersionOp::Lt => "<",
            VersionOp::Eq => "=",
        }
    }
}

impl VersionRange {
    /// Whether a kernel release (`6.12.8-rt5`, `5.15.148-tegra`) satisfies
    /// this range. Only the leading numeric `major.minor.patch` is read.
    pub fn admits(&self, release: &str) -> Option<bool> {
        let have = leading_version(release)?;
        let want = &self.version;
        let n = have.len().max(want.len());
        let part = |v: &[u32], i: usize| v.get(i).copied().unwrap_or(0);
        let ord = (0..n)
            .map(|i| part(&have, i).cmp(&part(want, i)))
            .find(|o| o.is_ne())
            .unwrap_or(std::cmp::Ordering::Equal);
        use std::cmp::Ordering::*;
        Some(match self.op {
            VersionOp::Ge => ord != Less,
            VersionOp::Gt => ord == Greater,
            VersionOp::Le => ord != Greater,
            VersionOp::Lt => ord == Less,
            VersionOp::Eq => ord == Equal,
        })
    }
}

fn leading_version(s: &str) -> Option<Vec<u32>> {
    let numeric: String = s
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let parts: Vec<u32> = numeric
        .trim_end_matches('.')
        .split('.')
        .map(|p| p.parse().ok())
        .collect::<Option<_>>()?;
    (!parts.is_empty() && parts.len() <= 3).then_some(parts)
}

impl std::str::FromStr for VersionRange {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        let t = s.trim();
        let (op, rest) = [
            (">=", VersionOp::Ge),
            ("<=", VersionOp::Le),
            ("==", VersionOp::Eq),
            (">", VersionOp::Gt),
            ("<", VersionOp::Lt),
            ("=", VersionOp::Eq),
        ]
        .iter()
        .find_map(|(p, op)| t.strip_prefix(p).map(|r| (*op, r)))
        .unwrap_or((VersionOp::Eq, t));
        let rest = rest.trim();
        let bad = || {
            format!(
                "`kernel: {s}`: one comparison and a version of up to three numbers, \
                 e.g. `\">= 6.12\"` or `\"5.15.148\"`"
            )
        };
        if rest.is_empty() || !rest.chars().all(|c| c.is_ascii_digit() || c == '.') {
            return Err(bad());
        }
        let version = leading_version(rest).ok_or_else(bad)?;
        if version
            .iter()
            .map(|v| v.to_string())
            .collect::<Vec<_>>()
            .join(".")
            != rest
        {
            return Err(bad());
        }
        Ok(VersionRange { op, version })
    }
}

impl fmt::Display for VersionRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let v: Vec<String> = self.version.iter().map(|p| p.to_string()).collect();
        write!(f, "{} {}", self.op.symbol(), v.join("."))
    }
}

impl Serialize for VersionRange {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for VersionRange {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl Visitor<'_> for V {
            type Value = VersionRange;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a kernel version range in quotes, e.g. `\">= 6.12\"`")
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<VersionRange, E> {
                v.parse().map_err(E::custom)
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<VersionRange, E> {
                Err(E::custom(format!(
                    "`kernel: {v}` is a number, and `6.10` would read as `6.1`: quote it, `\"= {v}\"`"
                )))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<VersionRange, E> {
                self.visit_str(&v.to_string())
            }
        }
        d.deserialize_any(V)
    }
}

/// R.linux.governor: the cpufreq governors of mainline Linux.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Governor {
    Performance,
    Powersave,
    Schedutil,
    Ondemand,
    Conservative,
    Userspace,
}

/// R.linux.memlock: `unlimited`, or a number of bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Memlock {
    Unlimited,
    Bytes(u64),
}

impl Serialize for Memlock {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Memlock::Unlimited => s.serialize_str("unlimited"),
            Memlock::Bytes(b) => s.serialize_u64(*b),
        }
    }
}

impl<'de> Deserialize<'de> for Memlock {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl Visitor<'_> for V {
            type Value = Memlock;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("`unlimited` or a number of bytes")
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Memlock, E> {
                Ok(Memlock::Bytes(v))
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Memlock, E> {
                u64::try_from(v)
                    .map(Memlock::Bytes)
                    .map_err(|_| E::custom(format!("`memlock: {v}` is negative")))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Memlock, E> {
                match v {
                    "unlimited" => Ok(Memlock::Unlimited),
                    _ => Err(E::custom(format!(
                        "`memlock: {v}`: `unlimited` or a number of bytes"
                    ))),
                }
            }
        }
        d.deserialize_any(V)
    }
}

/// R.linux.swap. A YAML 1.1 reader may hand `off` over as `false`; both
/// spellings are one value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Swap {
    Off,
    On,
}

impl Serialize for Swap {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(match self {
            Swap::Off => "off",
            Swap::On => "on",
        })
    }
}

impl<'de> Deserialize<'de> for Swap {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl Visitor<'_> for V {
            type Value = Swap;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("`off` or `on`")
            }
            fn visit_bool<E: de::Error>(self, v: bool) -> Result<Swap, E> {
                Ok(if v { Swap::On } else { Swap::Off })
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Swap, E> {
                match v {
                    "off" => Ok(Swap::Off),
                    "on" => Ok(Swap::On),
                    _ => Err(E::custom(format!("`swap: {v}`: `off` or `on`"))),
                }
            }
        }
        d.deserialize_any(V)
    }
}

/// R.linux.rt_throttle: `off`, or `{ runtime, period }`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RtThrottle {
    Off,
    Limit { runtime: Duration, period: Duration },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RtLimit {
    runtime: Duration,
    period: Duration,
}

impl Serialize for RtThrottle {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            RtThrottle::Off => s.serialize_str("off"),
            RtThrottle::Limit { runtime, period } => RtLimit {
                runtime: *runtime,
                period: *period,
            }
            .serialize(s),
        }
    }
}

impl<'de> Deserialize<'de> for RtThrottle {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = RtThrottle;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("`off` or `{ runtime, period }`")
            }
            fn visit_bool<E: de::Error>(self, v: bool) -> Result<RtThrottle, E> {
                if v {
                    Err(E::custom("`rt_throttle`: `off` or `{ runtime, period }`"))
                } else {
                    Ok(RtThrottle::Off)
                }
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<RtThrottle, E> {
                match v {
                    "off" => Ok(RtThrottle::Off),
                    _ => Err(E::custom(format!(
                        "`rt_throttle: {v}`: `off` or `{{ runtime, period }}`"
                    ))),
                }
            }
            fn visit_map<A: MapAccess<'de>>(self, m: A) -> Result<RtThrottle, A::Error> {
                let l = RtLimit::deserialize(de::value::MapAccessDeserializer::new(m))?;
                if l.runtime > l.period || l.period.as_nanos() <= 0 {
                    return Err(de::Error::custom(
                        "`rt_throttle`: `runtime` is at most `period`, and `period` is positive",
                    ));
                }
                Ok(RtThrottle::Limit {
                    runtime: l.runtime,
                    period: l.period,
                })
            }
        }
        d.deserialize_any(V)
    }
}

// ───────────────────────────── provenance ─────────────────────────────

/// Where a term comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// Observed on the target: `n` and `run` say how.
    Measured,
    /// A datasheet, a vendor, an analysed bound, a configured value: `run`
    /// names the reference.
    Stated,
}

/// Where a term was measured (host-facts.md section 4). Every condition is
/// a premise: a probe that contradicts one leaves the term unverified for
/// that run.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Conditions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kernel: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clock_hz: Option<u64>,
}

/// One host term with its provenance: `{ max, min?, source, n?, run,
/// conditions?, configured? }`.
///
/// Which bound is required depends on the term's [`Role`], so a term is
/// checked where it sits ([`Term::check`]), never on its own: a cost states
/// `max`, a spacing states `min`, and the opposite alone is refused.
/// `source` is required here; rlm's older [`crate::measured::Observed`]
/// keeps it optional for compatibility.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Term {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<Duration>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<Duration>,
    pub source: Source,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub n: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conditions: Option<Conditions>,
    /// What guarantees the bound when it is configured rather than observed
    /// (rlm K32): such a term has no `n`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub configured: Option<String>,
}

impl Term {
    /// The bound the analysis charges: `max` for a cost, `min` for a
    /// spacing. `None` only for a term that failed [`Term::check`].
    pub fn bound(&self, role: Role) -> Option<Duration> {
        match role {
            Role::Spacing => self.min,
            _ => self.max,
        }
    }

    /// Check this term as the fact at `path` (a [`HOST_FACTS`] path). `at`
    /// is where it is written, for the message.
    pub fn check(&self, path: &str, at: &str) -> Result<(), String> {
        let role = role_of(path);
        match role {
            Role::Cost if self.max.is_none() => {
                return Err(format!(
                    "`{at}` is a cost, so it states `max` (the safe bound is the largest value){}",
                    if self.min.is_some() {
                        "; a cost with only `min` is refused"
                    } else {
                        ""
                    }
                ));
            }
            Role::Spacing if self.min.is_none() => {
                return Err(format!(
                    "`{at}` is a spacing, so it states `min` (the safe bound is the smallest gap){}",
                    if self.max.is_some() {
                        "; a spacing with only `max` is refused"
                    } else {
                        ""
                    }
                ));
            }
            Role::Cost | Role::Spacing => {}
            _ => unreachable!("`{path}` is not a term"),
        }
        if let (Some(min), Some(max)) = (self.min, self.max)
            && min > max
        {
            return Err(format!("`{at}`: `min` ({min}) is above `max` ({max})"));
        }
        for d in [self.min, self.max].into_iter().flatten() {
            if d.as_nanos() < 0 {
                return Err(format!("`{at}`: a duration is not negative ({d})"));
            }
        }
        if role == Role::Spacing && self.min.is_some_and(|d| d.as_nanos() == 0) {
            return Err(format!("`{at}`: a spacing of 0 bounds nothing"));
        }
        if self.configured.is_none() && self.run.is_none() {
            return Err(format!(
                "`{at}` states no `run`: a measured term names the run, a stated one its reference"
            ));
        }
        if self.source == Source::Measured && self.configured.is_none() && self.n.is_none() {
            return Err(format!("`{at}` is `source: measured`, so it states `n`"));
        }
        if self.configured.is_some() && self.n.is_some() {
            return Err(format!("`{at}` is `configured`, so it has no `n`"));
        }
        Ok(())
    }
}

// ───────────────────────────── measured ─────────────────────────────

/// `measured.<target>` (host-facts.md section 3): the terms an analysis
/// charges on this target.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostTerms {
    /// M.kernel_release_latency: charged as release jitter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kernel_release_latency: Option<Term>,
    /// M.kernel_blocking: blocking, once per job.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kernel_blocking: Option<Term>,
    /// M.interrupts_off_max: blocking, once per job.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interrupts_off_max: Option<Term>,
    /// M.middleware_locks: blocking, only under a protocol that bounds it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub middleware_locks: Option<Term>,
    /// M.interrupts: each row a sporadic task above every level.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub interrupts: Vec<InterruptSource>,
    /// M.middleware_threads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub middleware_threads: Option<Work>,
    /// M.parameter_services.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameter_services: Option<Work>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overheads: Option<Overheads>,
    /// M.reservation_partition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reservation_partition: Option<Partition>,
    /// M.supply: `<level>` -> the server it runs under.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub supply: BTreeMap<String, Supply>,
    /// M.clock_offset: `<link>` -> the most this target's clock and the
    /// clock at the far end of the link can differ (rlm #108). Unstated:
    /// the two clocks are not known to agree, and only arrivals can be
    /// timed across the link.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub clock_offset: BTreeMap<String, Term>,
}

/// One interrupt source: a sporadic task above every level. `name` is
/// opaque per target, unique within it and stable: a certificate cites the
/// row by name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InterruptSource {
    pub name: String,
    pub handler: Term,
    pub min_interarrival: Term,
    /// How the image holds this source to its stated rate (since v0.3.72):
    /// `monitor` counts its arrivals at run time against the rate;
    /// `{ enforce: defer }` throttles, holding the line until the rate
    /// allows; `{ enforce: drop }` coalesces or drops beyond the rate,
    /// counted. Absent: the stated rate is not checked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ceiling: Option<crate::types::ArrivalCeiling>,
}

/// The level interfering work runs at: `all` (above every level), `own`
/// (play_launch: the level of the thread it delays) or a level by name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Above {
    All,
    Own,
    Level(String),
}

impl Serialize for Above {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(match self {
            Above::All => "all",
            Above::Own => "own",
            Above::Level(l) => l,
        })
    }
}

impl<'de> Deserialize<'de> for Above {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl Visitor<'_> for V {
            type Value = Above;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("`all`, `own`, or a level")
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Above, E> {
                Ok(Above::Level(v.to_string()))
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Above, E> {
                Ok(Above::Level(v.to_string()))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Above, E> {
                match v.trim() {
                    "" => Err(E::custom("`above`: `all`, `own`, or a level")),
                    "all" => Ok(Above::All),
                    "own" => Ok(Above::Own),
                    l => Ok(Above::Level(l.to_string())),
                }
            }
        }
        d.deserialize_any(V)
    }
}

/// `middleware_threads` / `parameter_services` (3.2): sporadic when the
/// arrival is known, rate-limited otherwise.
// A platform file holds a handful of these, parsed once: boxing buys nothing.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged, try_from = "RawWork")]
pub enum Work {
    /// `{ cost, min_interarrival, jitter, above }`. An absent `jitter` is
    /// missing, not 0.
    Sporadic {
        cost: Term,
        min_interarrival: Term,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        jitter: Option<Term>,
        above: Above,
    },
    /// `{ cost, window, above }`: at most `cost` of CPU time in any window of
    /// length `window`.
    RateLimited {
        cost: Term,
        window: Term,
        above: Above,
    },
}

impl Work {
    /// The level it runs at.
    pub fn above(&self) -> &Above {
        match self {
            Work::Sporadic { above, .. } | Work::RateLimited { above, .. } => above,
        }
    }

    /// The sporadic task this work fits: `(cost, period, jitter)`. A
    /// rate-limited form fits `(cost, window, window - cost)`, a consequence
    /// of its definition (the cost may come at the end of one window and
    /// again at the start of the next), never an assumption. `jitter` is
    /// `None` when a sporadic form leaves it unstated: missing, not 0.
    pub fn as_task(&self) -> (Duration, Duration, Option<Duration>) {
        match self {
            Work::Sporadic {
                cost,
                min_interarrival,
                jitter,
                ..
            } => (
                cost.max.unwrap_or_default(),
                min_interarrival.min.unwrap_or_default(),
                jitter.as_ref().and_then(|j| j.max),
            ),
            Work::RateLimited { cost, window, .. } => {
                let c = cost.max.unwrap_or_default();
                let w = window.min.unwrap_or_default();
                (
                    c,
                    w,
                    Some(Duration::from_nanos(w.as_nanos() - c.as_nanos())),
                )
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawWork {
    cost: Option<Term>,
    min_interarrival: Option<Term>,
    jitter: Option<Term>,
    window: Option<Term>,
    above: Option<Above>,
}

impl TryFrom<RawWork> for Work {
    type Error = String;
    fn try_from(r: RawWork) -> Result<Work, String> {
        let forms = "the sporadic form is `{ cost, min_interarrival, jitter, above }`, \
                     the rate-limited form `{ cost, window, above }`";
        let cost = r
            .cost
            .ok_or_else(|| format!("interfering work states `cost`: {forms}"))?;
        let above = r
            .above
            .ok_or_else(|| format!("interfering work states `above`: {forms}"))?;
        match (r.window, r.min_interarrival) {
            (Some(window), None) if r.jitter.is_none() => Ok(Work::RateLimited {
                cost,
                window,
                above,
            }),
            (None, Some(min_interarrival)) => Ok(Work::Sporadic {
                cost,
                min_interarrival,
                jitter: r.jitter,
                above,
            }),
            (None, None) => Err(format!(
                "interfering work states `min_interarrival` or `window`: {forms}"
            )),
            _ => Err(format!("one form, not both: {forms}")),
        }
    }
}

/// `measured.<target>.overheads` (3.3): each a duration charged per
/// mechanism, or covered by another term.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Overheads {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release: Option<Overhead>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduling: Option<Overhead>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_switch: Option<Overhead>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tick_handler: Option<Overhead>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interrupt: Option<Overhead>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ipi: Option<Overhead>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crpd: Option<Overhead>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monitor_check: Option<Overhead>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pass_chores: Option<Overhead>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idle_poll: Option<Overhead>,
}

impl Overheads {
    /// `(key, entry)` for each stated overhead, in table order.
    pub fn entries(&self) -> Vec<(&'static str, &Overhead)> {
        [
            ("release", &self.release),
            ("scheduling", &self.scheduling),
            ("context_switch", &self.context_switch),
            ("tick_handler", &self.tick_handler),
            ("interrupt", &self.interrupt),
            ("ipi", &self.ipi),
            ("crpd", &self.crpd),
            ("monitor_check", &self.monitor_check),
            ("pass_chores", &self.pass_chores),
            ("idle_poll", &self.idle_poll),
        ]
        .into_iter()
        .filter_map(|(k, v)| v.as_ref().map(|v| (k, v)))
        .collect()
    }
}

/// One overhead: a charged term, or `{ included_in, run }` where the
/// measuring method provably includes it in another term of the same
/// target. Anything else left unstated is missing; inclusion is never
/// assumed.
// A platform file holds a handful of these, parsed once: boxing buys nothing.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged, try_from = "RawOverhead")]
pub enum Overhead {
    Included { included_in: String, run: String },
    Term(Term),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawOverhead {
    included_in: Option<String>,
    max: Option<Duration>,
    min: Option<Duration>,
    source: Option<Source>,
    n: Option<u64>,
    run: Option<String>,
    conditions: Option<Conditions>,
    configured: Option<String>,
}

impl TryFrom<RawOverhead> for Overhead {
    type Error = String;
    fn try_from(r: RawOverhead) -> Result<Overhead, String> {
        if let Some(included_in) = r.included_in {
            if r.max.is_some()
                || r.min.is_some()
                || r.source.is_some()
                || r.n.is_some()
                || r.conditions.is_some()
                || r.configured.is_some()
            {
                return Err(format!(
                    "`included_in: {included_in}` takes only `run`: an overhead is either charged \
                     or covered by another term, not both"
                ));
            }
            let run = r.run.filter(|s| !s.trim().is_empty()).ok_or_else(|| {
                format!(
                    "`included_in: {included_in}` states `run`, saying why the measuring method \
                     includes this overhead"
                )
            })?;
            return Ok(Overhead::Included { included_in, run });
        }
        let source = r.source.ok_or_else(|| {
            "an overhead states `source` (`measured` or `stated`), or `included_in` another term"
                .to_string()
        })?;
        Ok(Overhead::Term(Term {
            max: r.max,
            min: r.min,
            source,
            n: r.n,
            run: r.run,
            conditions: r.conditions,
            configured: r.configured,
        }))
    }
}

/// M.reservation_partition: the cores of the root domain that
/// `SCHED_DEADLINE` threads share (Linux).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Partition {
    pub cores: u32,
}

/// M.supply: a server a level runs under.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Supply {
    pub budget: Term,
    pub period: Term,
}

/// The single terms of a target section, by key: what `included_in` may
/// name besides another overhead.
const SINGLE_TERMS: &[&str] = &[
    "kernel_release_latency",
    "kernel_blocking",
    "interrupts_off_max",
    "middleware_locks",
];

impl HostTerms {
    /// ε of a link, ms: the stated bound on the offset between this
    /// target's clock and the far end's (M.clock_offset). `None`: the clocks
    /// are not known to agree.
    pub fn clock_offset_ms(&self, link: &str) -> Option<f64> {
        self.clock_offset
            .get(link)
            .and_then(|t| t.bound(Role::Cost))
            .map(|d| d.as_millis_f64())
    }

    fn single(&self, key: &str) -> Option<&Term> {
        match key {
            "kernel_release_latency" => self.kernel_release_latency.as_ref(),
            "kernel_blocking" => self.kernel_blocking.as_ref(),
            "interrupts_off_max" => self.interrupts_off_max.as_ref(),
            "middleware_locks" => self.middleware_locks.as_ref(),
            _ => None,
        }
    }

    /// Every rule a target section must meet beyond its shape: each term's
    /// bound and provenance, unique interrupt names, and `included_in`
    /// naming a stated term of the same target with no cycle.
    pub fn validate(&self, target: &str) -> Result<(), String> {
        let at = |rest: &str| format!("measured.{target}.{rest}");
        for key in SINGLE_TERMS {
            if let Some(t) = self.single(key) {
                t.check(&format!("measured.{key}"), &at(key))?;
            }
        }
        let mut names = BTreeSet::new();
        for (i, row) in self.interrupts.iter().enumerate() {
            if row.name.trim().is_empty() {
                return Err(format!(
                    "`{}` has an empty `name`",
                    at(&format!("interrupts[{i}]"))
                ));
            }
            if !names.insert(row.name.as_str()) {
                return Err(format!(
                    "`{}`: two interrupt rows are named `{}`; a certificate cites a row by its name",
                    at("interrupts"),
                    row.name
                ));
            }
            let here = at(&format!("interrupts[{}]", row.name));
            row.handler
                .check("measured.interrupts[].handler", &format!("{here}.handler"))?;
            row.min_interarrival.check(
                "measured.interrupts[].min_interarrival",
                &format!("{here}.min_interarrival"),
            )?;
        }
        for (key, work) in [
            ("middleware_threads", &self.middleware_threads),
            ("parameter_services", &self.parameter_services),
        ] {
            let Some(work) = work else { continue };
            let here = at(key);
            match work {
                Work::Sporadic {
                    cost,
                    min_interarrival,
                    jitter,
                    ..
                } => {
                    cost.check(&format!("measured.{key}.cost"), &format!("{here}.cost"))?;
                    min_interarrival.check(
                        &format!("measured.{key}.min_interarrival"),
                        &format!("{here}.min_interarrival"),
                    )?;
                    if let Some(j) = jitter {
                        j.check(&format!("measured.{key}.jitter"), &format!("{here}.jitter"))?;
                    }
                }
                Work::RateLimited { cost, window, .. } => {
                    cost.check(&format!("measured.{key}.cost"), &format!("{here}.cost"))?;
                    window.check(&format!("measured.{key}.window"), &format!("{here}.window"))?;
                    if cost.max > window.min {
                        return Err(format!(
                            "`{here}`: `cost` is more than its `window` can hold"
                        ));
                    }
                }
            }
        }
        if let Some(p) = &self.reservation_partition
            && p.cores == 0
        {
            return Err(format!("`{}` has no cores", at("reservation_partition")));
        }
        for (level, s) in &self.supply {
            let here = at(&format!("supply.{level}"));
            s.budget
                .check("measured.supply.<level>.budget", &format!("{here}.budget"))?;
            s.period
                .check("measured.supply.<level>.period", &format!("{here}.period"))?;
            if s.budget.max > s.period.min {
                return Err(format!("`{here}`: `budget` is more than its `period`"));
            }
        }
        for (link, t) in &self.clock_offset {
            if link.trim().is_empty() {
                return Err(format!("`{}` names an empty link", at("clock_offset")));
            }
            t.check(
                "measured.clock_offset.<link>",
                &at(&format!("clock_offset.{link}")),
            )?;
        }
        if let Some(ovh) = &self.overheads {
            for (key, entry) in ovh.entries() {
                if let Overhead::Term(t) = entry {
                    t.check(
                        &format!("measured.overheads.{key}"),
                        &at(&format!("overheads.{key}")),
                    )?;
                }
            }
            self.check_inclusions(target, ovh)?;
        }
        Ok(())
    }

    /// `included_in` names a term of this target, by key (`kernel_release_latency`,
    /// `overheads.context_switch` or a bare overhead name) or by id; that
    /// term is stated (being inside a missing term is missing), and
    /// following the chain reaches a charged term without a cycle.
    fn check_inclusions(&self, target: &str, ovh: &Overheads) -> Result<(), String> {
        enum Node<'a> {
            Single,
            Overhead(&'a Overhead),
        }
        let entries: BTreeMap<&str, &Overhead> = ovh.entries().into_iter().collect();
        let resolve = |name: &str| -> Result<(String, Node), String> {
            let name = name.trim();
            let key = by_id(name)
                .and_then(|f| f.path.strip_prefix("measured."))
                .unwrap_or(name);
            let bare = key.strip_prefix("overheads.").unwrap_or(key);
            if SINGLE_TERMS.contains(&key) {
                return match self.single(key) {
                    Some(_) => Ok((key.to_string(), Node::Single)),
                    None => Err(format!(
                        "names `{key}`, which `measured.{target}` does not state: inside a missing \
                         term is missing"
                    )),
                };
            }
            if by_path(&format!("measured.overheads.{bare}")).is_some() {
                return match entries.get(bare) {
                    Some(o) => Ok((format!("overheads.{bare}"), Node::Overhead(o))),
                    None => Err(format!(
                        "names `overheads.{bare}`, which `measured.{target}` does not state: inside \
                         a missing term is missing"
                    )),
                };
            }
            Err(format!(
                "names `{name}`, which is no term of `measured.{target}`: one of {}, or an \
                 overhead",
                SINGLE_TERMS.join(", ")
            ))
        };
        for (key, entry) in &entries {
            let Overhead::Included { .. } = entry else {
                continue;
            };
            let start = format!("overheads.{key}");
            let mut seen = vec![start.clone()];
            let mut cur: &Overhead = entry;
            while let Overhead::Included { included_in, .. } = cur {
                let (name, node) = resolve(included_in)
                    .map_err(|e| format!("`measured.{target}.{start}.included_in` {e}"))?;
                if seen.contains(&name) {
                    seen.push(name);
                    return Err(format!(
                        "`measured.{target}.{start}.included_in` is a cycle: {}",
                        seen.join(" -> ")
                    ));
                }
                seen.push(name);
                match node {
                    Node::Single => break,
                    Node::Overhead(o) => cur = o,
                }
            }
        }
        Ok(())
    }
}

/// Deserialize a map keyed by target, refusing a [`RESERVED`] name and
/// validating each section with `check`.
fn target_map<'de, A, T>(
    mut m: A,
    section: &str,
    check: impl Fn(&str, &T) -> Result<(), String>,
) -> Result<BTreeMap<String, T>, A::Error>
where
    A: MapAccess<'de>,
    T: Deserialize<'de>,
{
    let mut out = BTreeMap::new();
    while let Some(target) = m.next_key::<String>()? {
        if RESERVED.contains(&target.as_str()) {
            return Err(de::Error::custom(format!(
                "`{section}.{target}`: `{target}` cannot name a target; {} are reserved",
                RESERVED.join(", ")
            )));
        }
        let v: T = m.next_value()?;
        check(&target, &v).map_err(de::Error::custom)?;
        if out.insert(target.clone(), v).is_some() {
            return Err(de::Error::custom(format!(
                "`{section}.{target}` is stated twice"
            )));
        }
    }
    Ok(out)
}

/// `requires:` in a platform file: `<target>` -> [`Requires`]. A
/// [`RESERVED`] name cannot name a target.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(transparent)]
pub struct RequiresSection(pub BTreeMap<String, Requires>);

impl<'de> Deserialize<'de> for RequiresSection {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = RequiresSection;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("`requires: { <target>: { ... } }`")
            }
            fn visit_map<A: MapAccess<'de>>(self, m: A) -> Result<RequiresSection, A::Error> {
                target_map(m, "requires", |target, r: &Requires| {
                    if let Some(cores) = &r.rt_cores {
                        let mut seen = BTreeSet::new();
                        if let Some(c) = cores.iter().find(|c| !seen.insert(**c)) {
                            return Err(format!(
                                "`requires.{target}.rt_cores` lists core {c} twice"
                            ));
                        }
                    }
                    if r.priority_levels == Some(0) {
                        return Err(format!("`requires.{target}.priority_levels` is at least 1"));
                    }
                    Ok(())
                })
                .map(RequiresSection)
            }
        }
        d.deserialize_map(V)
    }
}

impl RequiresSection {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn get(&self, target: &str) -> Option<&Requires> {
        self.0.get(target)
    }
}

/// Read the target sections of `measured:` while a caller's visitor walks
/// it: `next_value` for a key that is not one of [`RESERVED`].
pub(crate) fn next_target<'de, A: MapAccess<'de>>(
    m: &mut A,
    target: &str,
) -> Result<HostTerms, A::Error> {
    if let Some(r) = RESERVED
        .iter()
        .find(|r| r.strip_suffix('s') == Some(target))
    {
        return Err(de::Error::custom(format!(
            "`measured.{target}` reads as a target section; did you mean `measured.{r}`?"
        )));
    }
    let terms: HostTerms = m.next_value()?;
    terms.validate(target).map_err(de::Error::custom)?;
    Ok(terms)
}

/// Write `measured:`'s target sections after its reserved keys.
pub(crate) fn serialize_targets<M: SerializeMap>(
    m: &mut M,
    targets: &BTreeMap<String, HostTerms>,
) -> Result<(), M::Error> {
    for (k, v) in targets {
        m.serialize_entry(k, v)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terms(json: serde_json::Value) -> Result<HostTerms, String> {
        let t: HostTerms = serde_json::from_value(json).map_err(|e| e.to_string())?;
        t.validate("host")?;
        Ok(t)
    }

    #[test]
    fn every_term_path_in_the_validator_is_in_the_table() {
        // role_of panics on a path missing from HOST_FACTS; exercise every
        // path the validator names.
        for p in [
            "measured.kernel_release_latency",
            "measured.kernel_blocking",
            "measured.interrupts_off_max",
            "measured.middleware_locks",
            "measured.interrupts[].handler",
            "measured.interrupts[].min_interarrival",
            "measured.middleware_threads.cost",
            "measured.middleware_threads.min_interarrival",
            "measured.middleware_threads.jitter",
            "measured.middleware_threads.window",
            "measured.parameter_services.cost",
            "measured.parameter_services.min_interarrival",
            "measured.parameter_services.jitter",
            "measured.parameter_services.window",
            "measured.supply.<level>.budget",
            "measured.supply.<level>.period",
            "measured.clock_offset.<link>",
        ] {
            role_of(p);
        }
        for f in HOST_FACTS {
            assert!(f.path.starts_with("requires.") || f.path.starts_with("measured."));
        }
    }

    #[test]
    fn a_clock_offset_is_a_cost_per_link() {
        let ok = serde_json::json!({
            "clock_offset": { "lan": { "max": "1ms", "source": "measured", "n": 86400,
                "run": "chronyc tracking 24h" } }
        });
        let t = terms(ok).unwrap();
        assert_eq!(t.clock_offset_ms("lan"), Some(1.0));
        assert_eq!(
            t.clock_offset_ms("wan"),
            None,
            "unstated: not known to agree"
        );
        let min_only = serde_json::json!({
            "clock_offset": { "lan": { "min": "1ms", "source": "stated", "run": "r" } }
        });
        let e = terms(min_only).unwrap_err();
        assert!(
            e.contains("clock_offset.lan") && e.contains("is a cost"),
            "{e}"
        );
    }

    #[test]
    fn ids_and_paths_are_unique() {
        let ids: BTreeSet<_> = HOST_FACTS.iter().map(|f| f.id).collect();
        let paths: BTreeSet<_> = HOST_FACTS.iter().map(|f| f.path).collect();
        assert_eq!(ids.len(), HOST_FACTS.len());
        assert_eq!(paths.len(), HOST_FACTS.len());
    }

    #[test]
    fn a_cost_states_max_and_a_spacing_states_min() {
        let ok = serde_json::json!({
            "interrupts": [{ "name": "nvme0q1",
                "handler": { "max": "60us", "source": "measured", "n": 5, "run": "osnoise" },
                "min_interarrival": { "min": "1ms", "source": "stated", "run": "coalescing" } }]
        });
        terms(ok).unwrap();
        let cost_min = serde_json::json!({
            "kernel_blocking": { "min": "5us", "source": "stated", "run": "r" }
        });
        let e = terms(cost_min).unwrap_err();
        assert!(
            e.contains("is a cost") && e.contains("only `min` is refused"),
            "{e}"
        );
        let spacing_max = serde_json::json!({
            "interrupts": [{ "name": "a",
                "handler": { "max": "6us", "source": "stated", "run": "r" },
                "min_interarrival": { "max": "1ms", "source": "stated", "run": "r" } }]
        });
        let e = terms(spacing_max).unwrap_err();
        assert!(
            e.contains("is a spacing") && e.contains("only `max` is refused"),
            "{e}"
        );
    }

    #[test]
    fn a_term_states_its_source_and_a_measured_one_its_n_and_run() {
        let e = serde_json::from_value::<HostTerms>(serde_json::json!({
            "kernel_blocking": { "max": "5us", "run": "r" }
        }))
        .unwrap_err()
        .to_string();
        assert!(e.contains("source"), "{e}");
        let e = terms(serde_json::json!({
            "kernel_blocking": { "max": "5us", "source": "measured", "run": "r" }
        }))
        .unwrap_err();
        assert!(e.contains("states `n`"), "{e}");
        let e = terms(serde_json::json!({
            "kernel_blocking": { "max": "5us", "source": "stated" }
        }))
        .unwrap_err();
        assert!(e.contains("no `run`"), "{e}");
    }

    #[test]
    fn unknown_keys_are_refused_at_every_level() {
        for bad in [
            serde_json::json!({ "kernel_blockng": {} }),
            serde_json::json!({ "kernel_blocking": { "max": "1us", "source": "stated", "run": "r", "margin": 1 } }),
            serde_json::json!({ "overheads": { "context_swich": { "included_in": "kernel_blocking", "run": "r" } } }),
            serde_json::json!({ "middleware_threads": { "cost": { "max": "1us", "source": "stated", "run": "r" },
                "window": { "min": "1ms", "source": "stated", "run": "r" }, "above": "all", "burst": 2 } }),
            serde_json::json!({ "interrupts": [{ "name": "a", "burst": 1,
                "handler": { "max": "1us", "source": "stated", "run": "r" },
                "min_interarrival": { "min": "1ms", "source": "stated", "run": "r" } }] }),
        ] {
            assert!(
                serde_json::from_value::<HostTerms>(bad.clone()).is_err(),
                "{bad}"
            );
        }
    }

    fn t(v: &str) -> serde_json::Value {
        serde_json::json!({ "max": v, "source": "stated", "run": "r" })
    }
    fn sp(v: &str) -> serde_json::Value {
        serde_json::json!({ "min": v, "source": "stated", "run": "r" })
    }

    #[test]
    fn rate_limited_work_fits_a_task_with_jitter_window_minus_cost() {
        let h = terms(serde_json::json!({
            "middleware_threads": { "cost": t("200us"), "window": sp("10ms"), "above": "all" }
        }))
        .unwrap();
        let w = h.middleware_threads.unwrap();
        assert_eq!(w.above(), &Above::All);
        assert_eq!(
            w.as_task(),
            (
                Duration::from_micros(200),
                Duration::from_micros(10_000),
                Some(Duration::from_micros(9_800))
            )
        );
        let s = terms(serde_json::json!({
            "parameter_services": { "cost": t("100us"), "min_interarrival": sp("100ms"), "above": 3 }
        }))
        .unwrap()
        .parameter_services
        .unwrap();
        assert_eq!(s.above(), &Above::Level("3".into()));
        assert_eq!(s.as_task().2, None, "an absent jitter is missing, not 0");
        let both = serde_json::from_value::<HostTerms>(serde_json::json!({
            "middleware_threads": { "cost": t("1us"), "window": sp("1ms"), "min_interarrival": sp("1ms"), "above": "all" }
        }))
        .unwrap_err()
        .to_string();
        assert!(both.contains("one form, not both"), "{both}");
    }

    #[test]
    fn included_in_names_a_stated_term_of_the_same_target_without_a_cycle() {
        let inc = |to: &str| serde_json::json!({ "included_in": to, "run": "why" });
        terms(serde_json::json!({
            "kernel_release_latency": t("80us"),
            "overheads": { "context_switch": inc("kernel_release_latency"),
                           "scheduling": inc("overheads.context_switch"),
                           "release": inc("M.ovh.scheduling") }
        }))
        .unwrap();
        let e = terms(serde_json::json!({
            "overheads": { "context_switch": inc("kernel_release_latency") }
        }))
        .unwrap_err();
        assert!(e.contains("does not state") && e.contains("missing"), "{e}");
        let e = terms(serde_json::json!({
            "overheads": { "context_switch": inc("scheduling"), "scheduling": inc("context_switch") }
        }))
        .unwrap_err();
        assert!(e.contains("cycle"), "{e}");
        let e = terms(serde_json::json!({
            "overheads": { "context_switch": inc("context_switch") }
        }))
        .unwrap_err();
        assert!(e.contains("cycle"), "{e}");
        let e = terms(serde_json::json!({
            "overheads": { "context_switch": inc("links") }
        }))
        .unwrap_err();
        assert!(e.contains("no term"), "{e}");
        let e = serde_json::from_value::<HostTerms>(serde_json::json!({
            "overheads": { "context_switch": { "included_in": "kernel_blocking" } }
        }))
        .unwrap_err()
        .to_string();
        assert!(e.contains("states `run`"), "{e}");
    }

    /// `interrupts[].ceiling` (v0.3.72): the three forms of an arrival
    /// ceiling, absent when unstated, and a bad value refused.
    #[test]
    fn an_interrupt_states_its_ceiling() {
        use crate::types::{ArrivalCeiling, BeyondCurve};
        let row = |ceiling: Option<serde_json::Value>| {
            let mut r = serde_json::json!({ "name": "a",
                "handler": { "max": "1us", "source": "stated", "run": "r" },
                "min_interarrival": { "min": "1ms", "source": "stated", "run": "r" } });
            if let Some(c) = ceiling {
                r["ceiling"] = c;
            }
            serde_json::from_value::<HostTerms>(serde_json::json!({ "interrupts": [r] }))
                .map(|h| h.interrupts[0].ceiling)
                .map_err(|e| e.to_string())
        };
        assert_eq!(row(None).unwrap(), None);
        assert_eq!(
            row(Some("monitor".into())).unwrap(),
            Some(ArrivalCeiling::Monitor)
        );
        assert_eq!(
            row(Some(serde_json::json!({ "enforce": "defer" }))).unwrap(),
            Some(ArrivalCeiling::Enforce(BeyondCurve::Defer))
        );
        assert_eq!(
            row(Some(serde_json::json!({ "enforce": "drop" }))).unwrap(),
            Some(ArrivalCeiling::Enforce(BeyondCurve::Drop))
        );
        for bad in [
            serde_json::json!("throttle"),
            serde_json::json!({ "enforce": "queue" }),
            serde_json::json!({ "enforce": "drop", "depth": 3 }),
            serde_json::json!(3),
        ] {
            assert!(row(Some(bad.clone())).is_err(), "{bad}");
        }
    }

    #[test]
    fn interrupt_names_are_unique() {
        let row =
            serde_json::json!({ "name": "a", "handler": t("1us"), "min_interarrival": sp("1ms") });
        let e = terms(serde_json::json!({ "interrupts": [row.clone(), row] })).unwrap_err();
        assert!(e.contains("two interrupt rows"), "{e}");
    }

    #[test]
    fn requires_reads_each_premise() {
        let r: RequiresSection = serde_json::from_value(serde_json::json!({
            "host": { "cores": "host", "rt_cores": [2, 3], "priority_levels": 99,
                      "tick_us": 1000, "preemptive": true,
                      "capabilities": { "budgets": true },
                      "linux": { "kernel": ">= 6.12", "preempt_rt": true, "governor": "performance",
                                 "memlock": "unlimited", "swap": "off",
                                 "interrupts_off_rt_cores": true,
                                 "rt_throttle": { "runtime": "950ms", "period": "1s" } } },
            "board": { "cores": 2, "tick_us": "none" }
        }))
        .unwrap();
        let h = r.get("host").unwrap();
        assert_eq!(h.cores, Some(Cores::Host));
        assert_eq!(h.tick_us, Some(Tick::Period(Duration::from_micros(1000))));
        let l = h.linux.as_ref().unwrap();
        assert_eq!(l.kernel.as_ref().unwrap().admits("6.12.8-rt5"), Some(true));
        assert_eq!(
            l.kernel.as_ref().unwrap().admits("5.15.148-tegra"),
            Some(false)
        );
        assert_eq!(r.get("board").unwrap().tick_us, Some(Tick::None));
        for (bad, why) in [
            (serde_json::json!({ "links": {} }), "reserved"),
            (
                serde_json::json!({ "host": { "corse": 2 } }),
                "unknown field",
            ),
            (
                serde_json::json!({ "host": { "linux": { "kernel": "latest" } } }),
                "kernel",
            ),
            (
                serde_json::json!({ "host": { "rt_cores": [1, 1] } }),
                "twice",
            ),
            (serde_json::json!({ "host": { "tick_us": 0 } }), "none"),
        ] {
            let e = serde_json::from_value::<RequiresSection>(bad)
                .unwrap_err()
                .to_string();
            assert!(e.contains(why), "{why}: {e}");
        }
    }

    /// The field table documents exactly the keys these types read: every
    /// key a fully stated value serializes is a row of its context, and
    /// every row of a platform context is such a key.
    #[test]
    fn the_field_table_and_the_types_name_the_same_keys() {
        use crate::field_table::{Context, FIELDS, allowed};
        use serde_json::{Value, json};
        let term = json!({ "max": "2us", "min": "1us", "source": "measured", "n": 3, "run": "r",
            "conditions": { "runner": "a", "commit": "b", "build": "c", "load": "d",
                            "kernel": "e", "cpu": "f", "clock_hz": 1 } });
        let req: RequiresSection = serde_json::from_value(json!({ "host": {
            "cores": 2, "rt_cores": [1], "priority_levels": 9, "tick_us": 1000, "preemptive": true,
            "capabilities": { "budgets": true, "sporadic_server": true, "arrival_waits_pass": false },
            "linux": { "kernel": ">= 6", "preempt_rt": true, "governor": "performance",
                       "memlock": 1, "swap": "off", "interrupts_off_rt_cores": true,
                       "rt_throttle": { "runtime": "1ms", "period": "2ms" } } } }))
        .unwrap();
        let ovh: serde_json::Map<String, Value> = [
            "release",
            "scheduling",
            "context_switch",
            "tick_handler",
            "interrupt",
            "ipi",
            "crpd",
            "monitor_check",
            "pass_chores",
            "idle_poll",
        ]
        .iter()
        .map(|k| (k.to_string(), term.clone()))
        .collect();
        let sp = json!({ "max": "9ms", "min": "8ms", "source": "stated", "run": "r" });
        let h = terms(json!({
            "kernel_release_latency": term, "kernel_blocking": term, "interrupts_off_max": term,
            "middleware_locks": term,
            "interrupts": [{ "name": "a", "handler": term, "min_interarrival": sp,
                             "ceiling": "monitor" }],
            "middleware_threads": { "cost": term, "min_interarrival": sp, "jitter": term, "above": "all" },
            "parameter_services": { "cost": term, "window": sp, "above": "own" },
            "overheads": Value::Object(ovh),
            "reservation_partition": { "cores": 2 },
            "supply": { "l": { "budget": term, "period": sp } },
            "clock_offset": { "lan": term }
        }))
        .unwrap();
        let r = serde_json::to_value(&req).unwrap();
        let m = serde_json::to_value(&h).unwrap();
        let keys =
            |v: &Value| -> BTreeSet<String> { v.as_object().unwrap().keys().cloned().collect() };
        let mut sporadic = keys(&m["middleware_threads"]);
        sporadic.extend(keys(&m["parameter_services"]));
        let mut termkeys = keys(&m["kernel_blocking"]);
        // `configured` excludes `n`, and `included_in` is the overhead form:
        // read each from a value of its own.
        let configured: Term = serde_json::from_value(
            json!({ "max": "1us", "source": "stated", "configured": "TSN schedule" }),
        )
        .unwrap();
        termkeys.extend(keys(&serde_json::to_value(&configured).unwrap()));
        let included: Overhead =
            serde_json::from_value(json!({ "included_in": "kernel_blocking", "run": "r" }))
                .unwrap();
        termkeys.extend(keys(&serde_json::to_value(&included).unwrap()));
        let typed: Vec<(Context, BTreeSet<String>)> = vec![
            (Context::HostRequires, keys(&r["host"])),
            (Context::HostCapabilities, keys(&r["host"]["capabilities"])),
            (Context::HostLinux, keys(&r["host"]["linux"])),
            (
                Context::RtThrottle,
                keys(&r["host"]["linux"]["rt_throttle"]),
            ),
            (Context::HostMeasured, keys(&m)),
            (Context::HostTerm, termkeys),
            (
                Context::HostConditions,
                keys(&m["kernel_blocking"]["conditions"]),
            ),
            (Context::HostInterrupt, keys(&m["interrupts"][0])),
            (Context::HostWork, sporadic),
            (Context::HostOverheads, keys(&m["overheads"])),
            (Context::HostPartition, keys(&m["reservation_partition"])),
            (Context::HostSupply, keys(&m["supply"]["l"])),
        ];
        let mut covered = BTreeSet::new();
        for (ctx, want) in typed {
            let rows: BTreeSet<String> = allowed(ctx).map(|f| f.key.to_string()).collect();
            assert_eq!(rows, want, "{}", ctx.label());
            covered.insert(ctx);
        }
        for f in FIELDS.iter().filter(|f| f.context.is_platform()) {
            assert!(
                covered.contains(&f.context),
                "{} is not checked",
                f.context.label()
            );
        }
    }

    #[test]
    fn version_ranges() {
        let r: VersionRange = "5.15.148".parse().unwrap();
        assert_eq!(r.op, VersionOp::Eq);
        assert_eq!(r.admits("5.15.148-tegra"), Some(true));
        assert_eq!(r.admits("5.15.149"), Some(false));
        assert_eq!(
            "< 6".parse::<VersionRange>().unwrap().admits("5.19"),
            Some(true)
        );
        assert!(">= 6.x".parse::<VersionRange>().is_err());
        assert!(">= 6.1.2.3".parse::<VersionRange>().is_err());
    }
}
