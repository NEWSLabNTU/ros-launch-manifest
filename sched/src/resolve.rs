//! Selector-based task resolution.

use std::collections::{BTreeMap, BTreeSet};

use crate::types::{AssignRule, TaskDef};

/// The synthesized task for nodes matched by no assign rule.
pub const DEFAULT_TASK: &str = "default";

/// One node as seen by the resolver — dependency-free (no parser types).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SchedNode {
    /// Fully-qualified node name (e.g. `/perception/lidar/ndt_localizer`).
    pub name: String,
    /// The node's namespace / scope path (e.g. `/perception/lidar`).
    pub scope: String,
}

/// Errors from parsing or resolving the scheduling spec.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SchedError {
    #[error("failed to parse system scheduling TOML: {0}")]
    Parse(String),
    #[error("assign rule node selector `{selector}` matches no node in the system")]
    UnknownNodeSelector { selector: String },
    #[error("assign rule scope selector `{selector}` matches no node's scope in the system")]
    UnknownScopeSelector { selector: String },
    #[error(
        "node `{node}` is matched by two tasks (`{task_a}` and `{task_b}`); \
         a node must belong to exactly one task"
    )]
    NodeMatchedByMultipleTasks {
        node: String,
        task_a: String,
        task_b: String,
    },
    #[error("assign rule references task `{task}`, which has no [tasks.{task}] definition")]
    UnknownTask { task: String },
    #[error("task `{task}` has no [tasks.{task}.{target}] sub-table for the resolve target")]
    MissingPlatformSpec { task: String, target: String },
    #[error("task `{task}`: {source}")]
    Posix {
        task: String,
        #[source]
        source: crate::posix::PosixError,
    },
}

/// Normalize a namespace/scope path: ensure a single leading slash, no trailing.
fn norm_scope(s: &str) -> String {
    let trimmed = s.trim_matches('/');
    if trimmed.is_empty() {
        "/".to_string()
    } else {
        format!("/{trimmed}")
    }
}

/// A node selector matches a node by full name or by its bare (last-segment) name.
fn node_selector_matches(selector: &str, node: &SchedNode) -> bool {
    node.name == selector || node.name.rsplit('/').next() == Some(selector)
}

/// A scope selector matches a node whose scope equals it or is a descendant.
fn scope_selector_matches(selector: &str, node: &SchedNode) -> bool {
    let sel = norm_scope(selector);
    let ns = norm_scope(&node.scope);
    ns == sel || ns.starts_with(&format!("{}/", sel.trim_end_matches('/')))
}

/// Insert a node→task assignment; error if it conflicts with a prior one.
fn assign_one<'a>(
    map: &mut BTreeMap<String, &'a str>,
    node: &str,
    task: &'a str,
) -> Result<(), SchedError> {
    if let Some(prev) = map.insert(node.to_string(), task)
        && prev != task
    {
        return Err(SchedError::NodeMatchedByMultipleTasks {
            node: node.to_string(),
            task_a: prev.to_string(),
            task_b: task.to_string(),
        });
    }
    Ok(())
}

/// Build task-name → sorted member node names. Unmatched nodes → `DEFAULT_TASK`.
pub(crate) fn bind_nodes(
    assigns: &[AssignRule],
    nodes: &[SchedNode],
) -> Result<BTreeMap<String, Vec<String>>, SchedError> {
    let mut node_task: BTreeMap<String, &str> = BTreeMap::new();
    // Tracks nodes assigned by an explicit `nodes` rule (pass 1 only).
    // Scope rules (pass 2) skip these without error; scope-vs-scope conflicts
    // are detected by `assign_one` since the node is in `node_task` but NOT here.
    let mut explicit_nodes: BTreeSet<String> = BTreeSet::new();

    // Pass 1: explicit node selectors (highest precedence).
    for rule in assigns {
        for sel in &rule.nodes {
            let hits: Vec<&SchedNode> = nodes
                .iter()
                .filter(|n| node_selector_matches(sel, n))
                .collect();
            if hits.is_empty() {
                return Err(SchedError::UnknownNodeSelector {
                    selector: sel.clone(),
                });
            }
            for n in hits {
                assign_one(&mut node_task, &n.name, &rule.task)?;
                explicit_nodes.insert(n.name.clone());
            }
        }
    }

    // Pass 2: scope selectors.
    // - Nodes claimed by an explicit node rule (pass 1) are skipped silently: explicit wins.
    // - Nodes claimed by a prior scope rule raise NodeMatchedByMultipleTasks via assign_one.
    for rule in assigns {
        if let Some(scope_sel) = &rule.scope {
            let hits: Vec<&SchedNode> = nodes
                .iter()
                .filter(|n| scope_selector_matches(scope_sel, n))
                .collect();
            if hits.is_empty() {
                return Err(SchedError::UnknownScopeSelector {
                    selector: scope_sel.clone(),
                });
            }
            for n in hits {
                if explicit_nodes.contains(&n.name) {
                    continue; // explicit node rule wins
                }
                assign_one(&mut node_task, &n.name, &rule.task)?;
            }
        }
    }

    // Collect members, defaulting the unmatched.
    let mut members: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for n in nodes {
        let task = node_task
            .get(&n.name)
            .copied()
            .unwrap_or(DEFAULT_TASK)
            .to_string();
        members.entry(task).or_default().push(n.name.clone());
    }
    for v in members.values_mut() {
        v.sort();
    }
    Ok(members)
}

/// One resolved task: generic policy + concrete placement for one target.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResolvedTask {
    pub name: String,
    /// A level, or the scheduler's default policy, which a fixed-priority
    /// analysis does not analyse ([`crate::types::Priority`]).
    pub priority: crate::types::Priority,
    pub stack_bytes: Option<u32>,
    pub core: Option<u32>,
    pub sched_class: Option<String>,
    pub preempt_threshold: Option<i64>,
    pub class: Option<String>,
    pub period_us: Option<u64>,
    pub budget_us: Option<u64>,
    /// Effective deadline: platform override if present, else the generic head.
    pub deadline_us: Option<u64>,
    pub deadline_policy: Option<String>,
    pub spin_period_us: Option<u64>,
    /// Typed `posix` placement (Phase 60).
    ///
    /// Additive beside the `sched_class`/`priority`/`core` trio above, which
    /// stays readable-but-deprecated for one release. When present this is
    /// authoritative: it is the only form that can express `SCHED_DEADLINE`,
    /// a multi-CPU mask, a cpuset partition, or a uclamp range, and it cannot
    /// represent the illegal combinations the trio could (a priority on
    /// `SCHED_OTHER`, an affinity mask on `SCHED_DEADLINE`).
    pub posix: Option<crate::posix::PosixPlacement>,
    /// Member node names, sorted.
    pub members: Vec<String>,
}

impl ResolvedTask {
    pub(crate) fn default_task(members: Vec<String>) -> Self {
        ResolvedTask {
            name: DEFAULT_TASK.to_string(),
            members,
            ..Default::default()
        }
    }
}

/// The ordered task table for one target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedTaskTable {
    /// Highest RTOS/OS priority first.
    pub tasks: Vec<ResolvedTask>,
}

impl ResolvedTaskTable {
    /// True when the whole system collapsed to the single synthesized default.
    pub fn is_single_task(&self) -> bool {
        self.tasks.len() == 1 && self.tasks[0].name == DEFAULT_TASK
    }
}

/// Resolve tasks + assign rules against the system's nodes for one target.
pub fn resolve(
    tasks: &std::collections::BTreeMap<String, TaskDef>,
    assigns: &[AssignRule],
    nodes: &[SchedNode],
    target: &str,
) -> Result<ResolvedTaskTable, SchedError> {
    // Every assign rule must name a real task (the synthesized default excepted).
    for rule in assigns {
        if rule.task != DEFAULT_TASK && !tasks.contains_key(&rule.task) {
            return Err(SchedError::UnknownTask {
                task: rule.task.clone(),
            });
        }
    }

    let members_by_task = bind_nodes(assigns, nodes)?;

    let mut out: Vec<ResolvedTask> = Vec::with_capacity(members_by_task.len());
    for (name, members) in members_by_task {
        // The default task needs no [tasks.default] table.
        if name == DEFAULT_TASK && !tasks.contains_key(DEFAULT_TASK) {
            out.push(ResolvedTask::default_task(members));
            continue;
        }
        let def = tasks
            .get(&name)
            .ok_or_else(|| SchedError::UnknownTask { task: name.clone() })?;
        let spec = def
            .platform(target)
            .ok_or_else(|| SchedError::MissingPlatformSpec {
                task: name.clone(),
                target: target.to_string(),
            })?;
        // Lower the stringly-typed trio into the typed placement. Only the
        // `posix` target has one — every other target keeps its own
        // vocabulary, which this crate does not interpret.
        let posix = if matches!(target, "posix" | "native") {
            Some(
                posix_placement_from_spec(spec).map_err(|source| SchedError::Posix {
                    task: name.clone(),
                    source,
                })?,
            )
        } else {
            None
        };

        out.push(ResolvedTask {
            name,
            posix,
            priority: spec.priority,
            stack_bytes: spec.stack_bytes,
            core: spec.core,
            sched_class: spec.sched_class.clone(),
            preempt_threshold: spec.preempt_threshold,
            class: def.class.clone(),
            // W2 seam: TaskDef now carries durations, ResolvedTask still
            // speaks microseconds because it is the wire to the realizers.
            // Both sides of that boundary move together in W4,
            // under one tag; converting here keeps W2 inside this repo.
            period_us: def.period.map(|d| d.as_micros()),
            budget_us: def.budget.map(|d| d.as_micros()),
            deadline_us: spec.deadline.or(def.deadline).map(|d| d.as_micros()),
            deadline_policy: def.deadline_policy.clone(),
            spin_period_us: def.spin_period.map(|d| d.as_micros()),
            members,
        });
    }

    // Highest priority first; ties by name for determinism.
    out.sort_by(|a, b| b.priority.cmp(&a.priority).then(a.name.cmp(&b.name)));
    Ok(ResolvedTaskTable { tasks: out })
}

/// Lower a `[tasks.<name>.posix]` sub-table into the typed placement.
///
/// This is where the v1/legacy path stops failing open: an unrecognized
/// `sched_class` used to become `SCHED_OTHER` silently, so `SCHED_FIF0`
/// dropped a node out of real-time with no diagnostic. It is now an error
/// naming the six legal values.
///
/// An absent `sched_class` still means `SCHED_OTHER` — that is a real default,
/// not a parse failure, and it is what an unmatched node has always gotten.
fn posix_placement_from_spec(
    spec: &crate::types::TaskPlatformSpec,
) -> Result<crate::posix::PosixPlacement, crate::posix::PosixError> {
    use crate::posix::{PosixAffinity, PosixPolicyKind, PosixSched};

    let kind = match spec.sched_class.as_deref() {
        Some(s) => PosixPolicyKind::parse(s)?,
        None => PosixPolicyKind::Other,
    };

    use crate::posix::PosixError;

    // A level is `i64` to admit RTOS negative cooperative priorities, so it
    // is narrowed here rather than at the schema. Out-of-range values are
    // caught by `PosixPlacement::validate`, which reports the real bound.
    let level = spec
        .priority
        .level()
        .map(|p| p.clamp(i32::MIN as i64, i32::MAX as i64) as i32);
    let rt_level = |class: &str| {
        level.ok_or_else(|| PosixError::Spec {
            reason: format!("{class} needs a priority level, not `priority: default`"),
        })
    };
    if spec.nice.is_some() && !matches!(kind, PosixPolicyKind::Other | PosixPolicyKind::Batch) {
        return Err(PosixError::Spec {
            reason: format!(
                "`nice` applies to SCHED_OTHER and SCHED_BATCH, not {}",
                kind.as_str()
            ),
        });
    }
    let nice = spec.nice.unwrap_or(0);

    let sched = match kind {
        PosixPolicyKind::Fifo => PosixSched::Fifo {
            priority: rt_level("SCHED_FIFO")?,
        },
        PosixPolicyKind::Rr => PosixSched::Rr {
            priority: rt_level("SCHED_RR")?,
        },
        PosixPolicyKind::Idle => PosixSched::Idle,
        PosixPolicyKind::Batch => PosixSched::Batch { nice },
        PosixPolicyKind::Other => PosixSched::Other { nice },
        PosixPolicyKind::Deadline => {
            // v1 cannot author a reservation: it has no per-task runtime, and
            // substituting one would invent a number. Deriving SCHED_DEADLINE
            // is the v2 mapper's job.
            return Err(crate::posix::PosixError::UnknownSchedClass {
                value: "SCHED_DEADLINE (not authorable in the v1 task schema \
                        — use a v2 platform file with a declared budget)"
                    .to_string(),
            });
        }
    };

    let affinity = match (spec.core, &spec.cpus) {
        (Some(_), Some(_)) => {
            return Err(PosixError::Spec {
                reason: "`core` and `cpus` both set: `core` is one CPU, `cpus` several".to_string(),
            });
        }
        (Some(cpu), None) => PosixAffinity::Cpus { cpus: vec![cpu] },
        (None, Some(cpus)) => PosixAffinity::Cpus { cpus: cpus.clone() },
        (None, None) => PosixAffinity::Inherit,
    };

    let placement = crate::posix::PosixPlacement::new(sched, affinity)?;
    match spec.uclamp {
        Some(u) => placement.with_uclamp(
            u.min.unwrap_or(0),
            u.max.unwrap_or(crate::posix::UCLAMP_MAX),
        ),
        None => Ok(placement),
    }
}

#[cfg(test)]
mod bind_tests {
    use super::*;

    fn node(name: &str, scope: &str) -> SchedNode {
        SchedNode {
            name: name.to_string(),
            scope: scope.to_string(),
        }
    }

    fn rule_nodes(task: &str, names: &[&str]) -> AssignRule {
        AssignRule {
            task: task.to_string(),
            nodes: names.iter().map(|s| s.to_string()).collect(),
            scope: None,
        }
    }

    fn rule_scope(task: &str, scope: &str) -> AssignRule {
        AssignRule {
            task: task.to_string(),
            nodes: vec![],
            scope: Some(scope.to_string()),
        }
    }

    #[test]
    fn unmatched_nodes_go_to_default() {
        let nodes = vec![node("/a", "/"), node("/b", "/")];
        let m = bind_nodes(&[], &nodes).unwrap();
        assert_eq!(m.len(), 1);
        assert_eq!(m[DEFAULT_TASK], vec!["/a".to_string(), "/b".to_string()]);
    }

    #[test]
    fn explicit_node_selector_by_bare_name() {
        let nodes = vec![node("/ns/ndt_localizer", "/ns"), node("/ns/other", "/ns")];
        let m = bind_nodes(&[rule_nodes("control", &["ndt_localizer"])], &nodes).unwrap();
        assert_eq!(m["control"], vec!["/ns/ndt_localizer".to_string()]);
        assert_eq!(m[DEFAULT_TASK], vec!["/ns/other".to_string()]);
    }

    #[test]
    fn scope_selector_matches_subtree() {
        let nodes = vec![
            node("/perception/lidar/a", "/perception/lidar"),
            node("/perception/lidar/deep/b", "/perception/lidar/deep"),
            node("/control/c", "/control"),
        ];
        let m = bind_nodes(&[rule_scope("perception", "/perception/lidar")], &nodes).unwrap();
        assert_eq!(
            m["perception"],
            vec![
                "/perception/lidar/a".to_string(),
                "/perception/lidar/deep/b".to_string()
            ]
        );
        assert_eq!(m[DEFAULT_TASK], vec!["/control/c".to_string()]);
    }

    #[test]
    fn explicit_node_wins_over_scope() {
        let nodes = vec![node("/p/a", "/p"), node("/p/b", "/p")];
        let assigns = vec![rule_scope("bg", "/p"), rule_nodes("control", &["/p/a"])];
        let m = bind_nodes(&assigns, &nodes).unwrap();
        assert_eq!(m["control"], vec!["/p/a".to_string()]);
        assert_eq!(m["bg"], vec!["/p/b".to_string()]);
    }

    #[test]
    fn conflicting_node_rules_error() {
        let nodes = vec![node("/a", "/")];
        let assigns = vec![rule_nodes("hi", &["/a"]), rule_nodes("lo", &["/a"])];
        let err = bind_nodes(&assigns, &nodes).unwrap_err();
        assert!(matches!(err, SchedError::NodeMatchedByMultipleTasks { .. }));
    }

    #[test]
    fn scope_scope_conflict_errors() {
        // Two scope rules for different tasks, both matching the same node — must error.
        let nodes = vec![node("/p/a", "/p"), node("/p/b", "/p")];
        let assigns = vec![rule_scope("hi", "/p"), rule_scope("lo", "/p")];
        let err = bind_nodes(&assigns, &nodes).unwrap_err();
        assert!(matches!(err, SchedError::NodeMatchedByMultipleTasks { .. }));
    }

    #[test]
    fn scope_selector_false_prefix_excluded() {
        // Selector "/per" must NOT match namespace "/perception" — boundary proof.
        let nodes = vec![node("/perception/a", "/perception")];
        let err = bind_nodes(&[rule_scope("hi", "/per")], &nodes).unwrap_err();
        assert!(matches!(err, SchedError::UnknownScopeSelector { .. }));
    }

    #[test]
    fn unknown_node_selector_errors() {
        let nodes = vec![node("/a", "/")];
        let err = bind_nodes(&[rule_nodes("hi", &["ghost"])], &nodes).unwrap_err();
        assert!(matches!(err, SchedError::UnknownNodeSelector { .. }));
    }

    #[test]
    fn unknown_scope_selector_errors() {
        let nodes = vec![node("/a", "/")];
        let err = bind_nodes(&[rule_scope("hi", "/nowhere")], &nodes).unwrap_err();
        assert!(matches!(err, SchedError::UnknownScopeSelector { .. }));
    }
}

#[cfg(test)]
mod resolve_tests {
    use super::*;

    /// A tasks + assign spec, as the tests write it in TOML. The file
    /// format itself was removed in v0.3.0; `resolve` keeps the selector
    /// binding for callers that build tasks and rules in memory.
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Spec {
        #[serde(default)]
        tasks: BTreeMap<String, TaskDef>,
        #[serde(default)]
        assign: Vec<AssignRule>,
    }

    fn parse_system_sched(input: &str) -> Result<Spec, toml::de::Error> {
        toml::from_str(input)
    }

    fn node(name: &str, scope: &str) -> SchedNode {
        SchedNode {
            name: name.to_string(),
            scope: scope.to_string(),
        }
    }

    #[test]
    fn no_assigns_degenerates_to_single_default_task() {
        let sched = parse_system_sched("").unwrap();
        let table = resolve(&sched.tasks, &sched.assign, &[node("/a", "/")], "posix").unwrap();
        assert!(table.is_single_task());
        assert_eq!(table.tasks[0].members, vec!["/a".to_string()]);
        assert!(table.tasks[0].priority.is_default());
    }

    #[test]
    fn resolves_platform_numbers_and_effective_deadline() {
        let src = r#"
[tasks.control]
class = "real_time"
deadline = "50000us"

[tasks.control.posix]
priority = 80
sched_class = "SCHED_FIFO"
core = 1
deadline = "40000us"

[[assign]]
task = "control"
nodes = ["/a"]
"#;
        let sched = parse_system_sched(src).unwrap();
        let table = resolve(&sched.tasks, &sched.assign, &[node("/a", "/")], "posix").unwrap();
        let t = table.tasks.iter().find(|t| t.name == "control").unwrap();
        assert_eq!(t.priority, 80);
        assert_eq!(t.core, Some(1));
        assert_eq!(t.class.as_deref(), Some("real_time"));
        assert_eq!(t.deadline_us, Some(40000)); // platform override wins (ResolvedTask still speaks us)
        assert_eq!(t.members, vec!["/a".to_string()]);
    }

    #[test]
    fn orders_tasks_highest_priority_first() {
        let src = r#"
[tasks.hi.posix]
priority = 80
[tasks.lo.posix]
priority = 10

[[assign]]
task = "hi"
nodes = ["/a"]
[[assign]]
task = "lo"
nodes = ["/b"]
"#;
        let sched = parse_system_sched(src).unwrap();
        let nodes = vec![node("/a", "/"), node("/b", "/")];
        let table = resolve(&sched.tasks, &sched.assign, &nodes, "posix").unwrap();
        assert_eq!(table.tasks[0].name, "hi");
        assert_eq!(table.tasks[0].priority, 80);
        assert_eq!(table.tasks[1].name, "lo");
    }

    #[test]
    fn unknown_task_in_assign_errors() {
        let src = r#"
[[assign]]
task = "ghost"
nodes = ["/a"]
"#;
        let sched = parse_system_sched(src).unwrap();
        let err = resolve(&sched.tasks, &sched.assign, &[node("/a", "/")], "posix").unwrap_err();
        assert!(matches!(err, SchedError::UnknownTask { .. }));
    }

    #[test]
    fn missing_platform_spec_errors() {
        let src = r#"
[tasks.hi.freertos]
priority = 5

[[assign]]
task = "hi"
nodes = ["/a"]
"#;
        let sched = parse_system_sched(src).unwrap();
        // resolving for posix must fail: only freertos declared.
        let err = resolve(&sched.tasks, &sched.assign, &[node("/a", "/")], "posix").unwrap_err();
        assert!(matches!(err, SchedError::MissingPlatformSpec { .. }));
    }

    #[test]
    fn deadline_falls_back_to_generic_head_when_platform_omits_it() {
        let src = r#"
[tasks.rt]
deadline = "50000us"

[tasks.rt.posix]
priority = 40

[[assign]]
task = "rt"
nodes = ["/a"]
"#;
        let sched = parse_system_sched(src).unwrap();
        let table = resolve(&sched.tasks, &sched.assign, &[node("/a", "/")], "posix").unwrap();
        let t = table.tasks.iter().find(|t| t.name == "rt").unwrap();
        // Platform sub-table has no deadline_us → falls back to the generic head's 50000.
        assert_eq!(t.deadline_us, Some(50000));
    }

    #[test]
    fn ties_broken_by_name() {
        let src = r#"
[tasks.b.posix]
priority = 50
[tasks.a.posix]
priority = 50

[[assign]]
task = "b"
nodes = ["/b_node"]
[[assign]]
task = "a"
nodes = ["/a_node"]
"#;
        let sched = parse_system_sched(src).unwrap();
        let nodes = vec![node("/a_node", "/"), node("/b_node", "/")];
        let table = resolve(&sched.tasks, &sched.assign, &nodes, "posix").unwrap();
        // Equal priority → sorted by name ascending.
        assert_eq!(table.tasks[0].name, "a");
        assert_eq!(table.tasks[1].name, "b");
    }

    fn posix_of(spec: &str) -> Result<ResolvedTask, SchedError> {
        let src = format!("[tasks.t.posix]\n{spec}\n[[assign]]\ntask = \"t\"\nnodes = [\"/a\"]\n");
        let sched = parse_system_sched(&src).unwrap();
        let table = resolve(&sched.tasks, &sched.assign, &[node("/a", "/")], "posix")?;
        Ok(table.tasks.into_iter().find(|t| t.name == "t").unwrap())
    }

    /// play_launch #0137: `nice`, several `cpus` and `uclamp` reach the
    /// typed placement, and `priority = "default"` asks for the scheduler's
    /// default policy rather than a level the policy has no use for.
    #[test]
    fn the_default_policy_nice_cpus_and_uclamp_reach_the_placement() {
        use crate::posix::{PosixAffinity, PosixSched};
        let t = posix_of(
            "priority = \"default\"\nsched_class = \"SCHED_BATCH\"\nnice = 5\n\
             cpus = [2, 3]\nuclamp = { max = 512 }",
        )
        .unwrap();
        assert!(t.priority.is_default());
        let p = t.posix.unwrap();
        assert_eq!(p.sched, PosixSched::Batch { nice: 5 });
        assert_eq!(p.affinity, PosixAffinity::Cpus { cpus: vec![2, 3] });
        assert_eq!(p.uclamp, Some((0, 1024 / 2)));

        let other = posix_of("priority = \"default\"\nnice = -3").unwrap();
        assert_eq!(other.posix.unwrap().sched, PosixSched::Other { nice: -3 });
        let fifo = posix_of(
            "priority = 40\nsched_class = \"SCHED_FIFO\"\nuclamp = { min = 0, max = 800 }",
        )
        .unwrap();
        assert_eq!(fifo.posix.unwrap().uclamp, Some((0, 800)));
    }

    #[test]
    fn a_placement_that_cannot_run_is_refused() {
        for (spec, why) in [
            (
                "priority = \"default\"\nsched_class = \"SCHED_FIFO\"",
                "needs a priority level",
            ),
            (
                "priority = 40\nsched_class = \"SCHED_RR\"\nnice = 1",
                "`nice` applies",
            ),
            (
                "priority = \"default\"\ncore = 1\ncpus = [1, 2]",
                "both set",
            ),
            ("priority = \"default\"\ncpus = []", "empty CPU mask"),
            ("priority = \"default\"\nnice = 30", "-20..=19"),
            (
                "priority = \"default\"\nuclamp = { min = 900, max = 100 }",
                "uclamp",
            ),
            ("priority = \"top\"", "`default`"),
        ] {
            let e = match parse_system_sched(&format!("[tasks.t.posix]\n{spec}\n")) {
                Err(e) => e.to_string(),
                Ok(_) => posix_of(spec).unwrap_err().to_string(),
            };
            assert!(e.contains(why), "{spec}: {e}");
        }
    }

    /// The scheduler's default policy is never the top level: every level
    /// sorts above it, so no reader takes it for the most urgent task.
    #[test]
    fn the_default_policy_sorts_below_every_level() {
        use crate::types::Priority;
        let mut v = [
            Priority::Default,
            Priority::Level(-5),
            Priority::Level(0),
            Priority::Level(80),
        ];
        v.sort();
        assert_eq!(v[0], Priority::Default);
        assert!(Priority::Default < Priority::Level(i64::MIN));
        assert_eq!(Priority::Level(7), 7);
        assert_eq!(Priority::Default.level(), None);
        let yaml: crate::types::TaskPlatformSpec =
            serde_yaml_ng::from_str("priority: default\nnice: 2\n").unwrap();
        assert_eq!(
            serde_yaml_ng::to_string(&yaml).unwrap(),
            "priority: default\nnice: 2\n"
        );
        let old: crate::types::TaskPlatformSpec =
            serde_yaml_ng::from_str("priority: 80\n").unwrap();
        assert_eq!(old.priority, 80);
    }
}
