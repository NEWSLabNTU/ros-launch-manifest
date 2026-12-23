//! Scheduling task types: a task's portable head and per-platform
//! sub-tables (`system.toml` `[tasks.*]`, the model's `execution.tasks`,
//! spelled `execution.tiers` before schema 5), and the selector rule that
//! binds nodes to a task.

use serde::{Deserialize, Serialize};

/// `[tasks.<name>]` — the generic (portable) head plus per-platform sub-tables.
/// The head carries NO priority number; placement lives in the sub-tables.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskDef {
    /// `best_effort | real_time | time_triggered | interrupt`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    /// Generic relative deadline; a platform sub-table may tighten it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline: Option<ros_launch_manifest_types::duration::Duration>,
    /// Callback period for periodic / time_triggered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period: Option<ros_launch_manifest_types::duration::Duration>,
    /// Execution-time budget (µs) — EDF/sporadic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget: Option<ros_launch_manifest_types::duration::Duration>,
    /// `ignore | warn | skip | fault`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline_policy: Option<String>,
    /// Executor spin period (µs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spin_period: Option<ros_launch_manifest_types::duration::Duration>,
    /// `above = "transport"`: this task is placed above a reserved SYSTEM
    /// band rather than in the application pool (nano-ros RFC-0079 section
    /// 6, "crossing into a reserved band requires naming it"). Portable: it
    /// states something about the system, not about one kernel's numbering,
    /// so it lives on the head, not in a platform sub-table. The band names
    /// are a closed set; an unknown one is a parse error.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub above: Option<ReservedBand>,

    // Per-platform placement sub-tables. `posix` is Linux RT.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub posix: Option<TaskPlatformSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub freertos: Option<TaskPlatformSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zephyr: Option<TaskPlatformSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threadx: Option<TaskPlatformSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nuttx: Option<TaskPlatformSpec>,
}

/// A reserved band a task may be placed above (`[tasks.<name>] above`).
///
/// The bands themselves are a port's address plan (which priorities the
/// transport tasks hold); this names one, and the realizer that owns the
/// plan places the task. `transport` is the only band a task may name: it is
/// the one the application's executors wait behind (the zenoh read, lease
/// and flush tasks).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReservedBand {
    /// The transport tasks' band.
    Transport,
}

impl ReservedBand {
    /// The band's name as written (`"transport"`), which is also its key in
    /// a port's `reserved.*` plan.
    pub fn as_str(self) -> &'static str {
        match self {
            ReservedBand::Transport => "transport",
        }
    }
}

impl TaskDef {
    /// Pick the placement sub-table for a resolve target.
    pub fn platform(&self, target: &str) -> Option<&TaskPlatformSpec> {
        match target {
            "posix" | "native" => self.posix.as_ref(),
            "freertos" => self.freertos.as_ref(),
            "zephyr" => self.zephyr.as_ref(),
            "threadx" => self.threadx.as_ref(),
            "nuttx" => self.nuttx.as_ref(),
            _ => None,
        }
    }
}

/// A task's priority on one platform: a level, or the scheduler's default
/// policy.
///
/// `Default` is `SCHED_OTHER` on Linux (CFS, tuned by `nice`), and on an RTOS
/// whatever its scheduler gives a thread no priority was asked for. It is
/// **not** "no constraint", and never the top level: a fixed-priority
/// response-time analysis does not analyse such a task, so it gets no
/// response time. A task that wants `SCHED_OTHER`, `SCHED_BATCH` or
/// `SCHED_IDLE` writes `priority: default` instead of a priority 0 the policy
/// has no use for. Written `default`; a level is an integer.
///
/// Ordering: every level is above `Default`; levels compare by number, as
/// the platform's own scale does (a realizer whose scale runs the other way
/// sorts itself).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Priority {
    Level(i64),
    Default,
}

impl Priority {
    /// The level, or `None` for the scheduler's default policy.
    pub fn level(self) -> Option<i64> {
        match self {
            Priority::Level(p) => Some(p),
            Priority::Default => None,
        }
    }

    pub fn is_default(self) -> bool {
        self == Priority::Default
    }
}

/// The scheduler's default policy. The synthesized default task (the nodes no
/// task claims, [`crate::DEFAULT_TASK`]) is the background `SCHED_OTHER` task,
/// which is exactly this: read as `Level(0)` it would pass for an analysable
/// fixed-priority level to anything that sorts by priority.
impl Default for Priority {
    fn default() -> Self {
        Priority::Default
    }
}

impl From<i64> for Priority {
    fn from(p: i64) -> Self {
        Priority::Level(p)
    }
}

impl PartialEq<i64> for Priority {
    fn eq(&self, other: &i64) -> bool {
        *self == Priority::Level(*other)
    }
}

impl Ord for Priority {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering::*;
        match (self, other) {
            (Priority::Level(a), Priority::Level(b)) => a.cmp(b),
            (Priority::Default, Priority::Default) => Equal,
            (Priority::Default, Priority::Level(_)) => Less,
            (Priority::Level(_), Priority::Default) => Greater,
        }
    }
}

impl PartialOrd for Priority {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl std::fmt::Display for Priority {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Priority::Level(p) => write!(f, "{p}"),
            Priority::Default => f.write_str("default"),
        }
    }
}

impl Serialize for Priority {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Priority::Level(p) => s.serialize_i64(*p),
            Priority::Default => s.serialize_str("default"),
        }
    }
}

impl<'de> Deserialize<'de> for Priority {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl serde::de::Visitor<'_> for V {
            type Value = Priority;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a priority level (an integer) or `default`")
            }
            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Priority, E> {
                Ok(Priority::Level(v))
            }
            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Priority, E> {
                i64::try_from(v)
                    .map(Priority::Level)
                    .map_err(|_| E::custom(format!("priority {v} is out of range")))
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Priority, E> {
                match v.trim() {
                    "default" => Ok(Priority::Default),
                    other => Err(E::custom(format!(
                        "priority `{other}`: an integer level, or `default` for the scheduler's \
                         default policy"
                    ))),
                }
            }
        }
        d.deserialize_any(V)
    }
}

/// Utilization clamp on the kernel's `0..=1024` scale (Linux uclamp). An
/// absent bound is the kernel's own (`min` 0, `max` 1024).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Uclamp {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<u32>,
}

/// `[tasks.<name>.<target>]` — concrete per-platform placement. Same shape on
/// every platform. A level is `i64` to admit Zephyr negative coop priorities.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskPlatformSpec {
    /// A level, or `default` (the scheduler's default policy; see
    /// [`Priority`]).
    pub priority: Priority,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stack_bytes: Option<u32>,
    /// CPU core to pin to (SMP); `None` ⇒ unpinned. One CPU; several are
    /// [`Self::cpus`], and a spec states one or the other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub core: Option<u32>,
    /// CPUs the task may run on (an affinity mask), when more than one.
    /// Not with `core`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpus: Option<Vec<u32>>,
    /// POSIX scheduler class (e.g. `"SCHED_FIFO"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sched_class: Option<String>,
    /// CFS nice value, `-20..=19`: `SCHED_OTHER` and `SCHED_BATCH` only, so
    /// with `priority: default`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nice: Option<i32>,
    /// Utilization clamp (Linux uclamp). `min` is a no-op on an RT policy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uclamp: Option<Uclamp>,
    /// ThreadX preemption threshold (ignored elsewhere).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preempt_threshold: Option<i64>,
    /// Per-platform deadline override (µs), tighter than the generic head.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline: Option<ros_launch_manifest_types::duration::Duration>,
    /// Per-platform sporadic execution budget (µs): lets ONE platform's kernel
    /// sporadic server (NuttX SCHED_SPORADIC) engage without flipping every
    /// other platform's executor into cooperative Sporadic gating (a GENERIC
    /// head budget applies everywhere). Same sub-table-override precedent as
    /// `deadline_us`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget: Option<ros_launch_manifest_types::duration::Duration>,
    /// Per-platform sporadic replenishment period (µs) — pairs with
    /// `budget_us` (both required for a sporadic policy).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period: Option<ros_launch_manifest_types::duration::Duration>,
    /// Per-platform round-robin time slice (µs): requests
    /// time-slicing among same-priority tasks. ThreadX-only today (its
    /// `tx_thread_create` takes a per-thread slice); ignored elsewhere.
    /// Same sub-table-scoped precedent as `preempt_threshold`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_slice: Option<ros_launch_manifest_types::duration::Duration>,
}

/// A sparse binding rule. A node matches if it is named in `nodes` OR falls
/// under `scope`. Explicit `nodes` matches win over `scope` matches.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssignRule {
    pub task: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
}
