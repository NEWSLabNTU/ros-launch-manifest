//! Unit tests, on models hand-lowered from the checker fixtures under
//! `tests/fixtures` (`manifest_pipeline`, `manifest_periodic`,
//! `manifest_chain_a`, `manifest_parallel_pipeline`, `manifest_multi_scope`)
//! the way a resolver lowers them: names fully qualified,
//! endpoints as `"<node FQN>/<endpoint>"` refs, durations in milliseconds,
//! and the trigger as the checker's `effective_trigger()`. This repository
//! has no resolver, so the lowering is by hand; R3's fixture model is the
//! resolver's own output.

use std::collections::BTreeMap;

use ros_launch_manifest_model::{
    ChainRoute, Contracts, NodeInstance, PathContract, PubContract, ScopeInfo, SrvContract,
    Structure, SubContract, SystemModel, TopicContract, TopicWiring,
};
use ros_launch_manifest_sched::{
    ChainElement, ConcurrencyContract, Criticality, EffectiveTrigger, ElementRole, MapperMiss,
    SegmentNode, chain_aware_rank,
};

use super::*;

// ---------------------------------------------------------------------------
// builders
// ---------------------------------------------------------------------------

fn s(v: &str) -> String {
    v.to_string()
}

fn refs(node: &str, eps: &[&str]) -> Vec<String> {
    eps.iter().map(|e| format!("{node}/{e}")).collect()
}

struct Model(SystemModel);

impl Model {
    fn new(scopes: &[(&str, Option<&str>)]) -> Self {
        let mut m = SystemModel::default();
        for (id, parent) in scopes {
            m.structure.scopes.insert(
                s(id),
                ScopeInfo {
                    parent: parent.map(s),
                    ..Default::default()
                },
            );
        }
        Model(m)
    }

    fn node(mut self, fqn: &str, scope: &str, criticality: Option<&str>) -> Self {
        self.0.structure.nodes.insert(
            s(fqn),
            NodeInstance {
                scope: s(scope),
                criticality: criticality.map(s),
                ..Default::default()
            },
        );
        self
    }

    /// A node path. `trigger` is the checker's effective trigger; `inputs`
    /// are the Input trigger's endpoint refs (empty otherwise).
    fn path(
        mut self,
        node: &str,
        name: &str,
        trigger: Option<EffectiveTrigger>,
        outputs: &[&str],
        max_latency_ms: Option<f64>,
    ) -> Self {
        let input = match &trigger {
            Some(EffectiveTrigger::Input(eps)) => eps.clone(),
            _ => Vec::new(),
        };
        self.0.contracts.node_paths.insert(
            format!("{node}/{name}"),
            PathContract {
                input,
                output: refs(node, outputs),
                max_latency_ms,
                trigger,
                ..Default::default()
            },
        );
        self
    }

    fn timer(
        self,
        node: &str,
        name: &str,
        rate_hz: f64,
        outputs: &[&str],
        ms: Option<f64>,
    ) -> Self {
        self.path(
            node,
            name,
            Some(EffectiveTrigger::Timer { rate_hz }),
            outputs,
            ms,
        )
    }

    fn input(
        self,
        node: &str,
        name: &str,
        inputs: &[&str],
        outputs: &[&str],
        ms: Option<f64>,
    ) -> Self {
        self.path(
            node,
            name,
            Some(EffectiveTrigger::Input(refs(node, inputs))),
            outputs,
            ms,
        )
    }

    fn topic(mut self, fqn: &str, pubs: &[&str], subs: &[&str]) -> Self {
        self.0.structure.topics.insert(
            s(fqn),
            TopicWiring {
                msg_type: s("t"),
                publishers: pubs.iter().map(|p| s(p)).collect(),
                subscribers: subs.iter().map(|p| s(p)).collect(),
                ..Default::default()
            },
        );
        self
    }

    /// `sub.<ep>.max_transport`: this subscriber's own hop cost, charged
    /// on the edges that end here.
    fn sub_transport(mut self, ep_ref: &str, ms: f64) -> Self {
        self.0
            .contracts
            .sub_endpoints
            .entry(s(ep_ref))
            .or_default()
            .max_transport_ms = Some(ms);
        self
    }

    fn state_sub(mut self, ep_ref: &str) -> Self {
        self.0.contracts.sub_endpoints.insert(
            s(ep_ref),
            SubContract {
                state: true,
                ..Default::default()
            },
        );
        self
    }

    fn scope_path(
        mut self,
        scope: &str,
        name: &str,
        inputs: &[&str],
        outputs: &[&str],
        ms: Option<f64>,
    ) -> Self {
        self.0.contracts.event_chains.insert(
            format!("{scope}/{name}"),
            PathContract {
                input: inputs.iter().map(|t| s(t)).collect(),
                output: outputs.iter().map(|t| s(t)).collect(),
                max_latency_ms: ms,
                ..Default::default()
            },
        );
        self
    }

    fn concurrency(mut self, node: &str, exclusive: Vec<Vec<&str>>) -> Self {
        self.0.contracts.node_concurrency.insert(
            s(node),
            ConcurrencyContract {
                exclusive: exclusive
                    .iter()
                    .map(|g| g.iter().map(|p| s(p)).collect())
                    .collect(),
            },
        );
        self
    }

    /// `structure.services.<name>`: server and client endpoint refs.
    fn service(mut self, name: &str, servers: &[&str], clients: &[&str]) -> Self {
        self.0.structure.services.insert(
            s(name),
            ros_launch_manifest_model::ServiceWiring {
                srv_type: s("t"),
                server: servers.iter().map(|e| s(e)).collect(),
                client: clients.iter().map(|e| s(e)).collect(),
                ..Default::default()
            },
        );
        self
    }

    /// `reads:` on a node path, written (even empty).
    fn reads(mut self, node: &str, path: &str, eps: &[&str]) -> Self {
        let pc = self
            .0
            .contracts
            .node_paths
            .get_mut(&format!("{node}/{path}"))
            .expect("the path exists");
        pc.reads = refs(node, eps);
        pc.reads_stated = true;
        self
    }

    /// `reads: [{ ep, selects }]` on a node path (register K56): `eps` read,
    /// each a selector.
    fn selector_reads(mut self, node: &str, path: &str, eps: &[&str]) -> Self {
        let pc = self
            .0
            .contracts
            .node_paths
            .get_mut(&format!("{node}/{path}"))
            .expect("the path exists");
        pc.reads = refs(node, eps);
        pc.selector_reads = refs(node, eps);
        pc.reads_stated = true;
        self
    }

    /// `route:` on an event chain.
    fn route(mut self, key: &str, route: ChainRoute) -> Self {
        self.0
            .contracts
            .event_chains
            .get_mut(key)
            .expect("the chain exists")
            .route = Some(route);
        self
    }

    fn done(self) -> SystemModel {
        self.0
    }
}

fn node_of<'a>(input: &'a MapperInput, fqn: &str) -> &'a MapperNode {
    input
        .nodes
        .iter()
        .find(|n| n.name == fqn)
        .unwrap_or_else(|| panic!("no node {fqn}"))
}

fn path_of<'a>(input: &'a MapperInput, fqn: &str, path: &str) -> &'a MapperPath {
    node_of(input, fqn)
        .paths
        .iter()
        .find(|p| p.name == path)
        .unwrap_or_else(|| panic!("no path {fqn}/{path}"))
}

fn segment(nodes: &[(&str, &str)]) -> ChainElement {
    ChainElement::Segment {
        nodes_in_topo_order: nodes
            .iter()
            .map(|(n, p)| SegmentNode {
                node: s(n),
                path: s(p),
            })
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// fixtures
// ---------------------------------------------------------------------------

/// `manifest_pipeline`, resolved under `/perception`: an INPUT chain
/// `lidar -> cropbox -> ground_filter -> fusion -> tracker`, with a STATE
/// edge into `fusion` from a camera branch that must not join the route.
fn pipeline() -> SystemModel {
    Model::new(&[("/perception", None)])
        .node("/perception/cropbox", "/perception", Some("medium"))
        .node("/perception/ground_filter", "/perception", None)
        .node("/perception/camera_detector", "/perception", Some("low"))
        .node("/perception/fusion", "/perception", Some("high"))
        .node("/perception/tracker", "/perception", Some("MEDIUM"))
        .input(
            "/perception/cropbox",
            "main",
            &["raw_points"],
            &["cropped_points"],
            Some(5.0),
        )
        .input(
            "/perception/ground_filter",
            "filter",
            &["input_points"],
            &["no_ground", "ground"],
            Some(15.0),
        )
        .input(
            "/perception/camera_detector",
            "detect",
            &["image"],
            &["objects"],
            Some(90.0),
        )
        .input(
            "/perception/fusion",
            "main",
            &["lidar_objects"],
            &["fused_objects"],
            Some(10.0),
        )
        .input(
            "/perception/tracker",
            "main",
            &["detected_objects"],
            &["tracked_objects"],
            Some(20.0),
        )
        .topic(
            "/sensing/lidar/pointcloud",
            &[],
            &["/perception/cropbox/raw_points"],
        )
        .topic(
            "/sensing/camera/image",
            &[],
            &["/perception/camera_detector/image"],
        )
        .topic(
            "/perception/cropped_points",
            &["/perception/cropbox/cropped_points"],
            &["/perception/ground_filter/input_points"],
        )
        .topic(
            "/perception/no_ground_points",
            &["/perception/ground_filter/no_ground"],
            &["/perception/fusion/lidar_objects"],
        )
        .topic(
            "/perception/camera_detections",
            &["/perception/camera_detector/objects"],
            &["/perception/fusion/camera_objects"],
        )
        .topic(
            "/perception/fused_objects",
            &["/perception/fusion/fused_objects"],
            &["/perception/tracker/detected_objects"],
        )
        .topic(
            "/perception/tracked_objects",
            &["/perception/tracker/tracked_objects"],
            &[],
        )
        .state_sub("/perception/fusion/camera_objects")
        .scope_path(
            "/perception",
            "perception",
            &["/sensing/lidar/pointcloud"],
            &["/perception/tracked_objects"],
            Some(60.0),
        )
        .done()
}

/// The `rt_workspace` shape that `manifest_graph`'s acceptance test pins
/// (`chain_checks` reports it as 25 ms = 15 ms segment + 10 ms sampling):
/// a TIMER chain, `sensor (100 Hz) -> filter -> control`.
fn timer_chain() -> SystemModel {
    Model::new(&[("/", None)])
        .node("/perception/sensor_node", "/", Some("low"))
        .node("/perception/filter_component", "/", Some("medium"))
        .node("/control/control_node", "/", Some("high"))
        .timer(
            "/perception/sensor_node",
            "tick",
            100.0,
            &["points_raw"],
            None,
        )
        .input(
            "/perception/filter_component",
            "filter",
            &["points_raw"],
            &["points_filtered"],
            Some(5.0),
        )
        .input(
            "/control/control_node",
            "control",
            &["points_filtered"],
            &["cmd"],
            Some(10.0),
        )
        .topic(
            "/perception/points_raw",
            &["/perception/sensor_node/points_raw"],
            &["/perception/filter_component/points_raw"],
        )
        .topic(
            "/perception/points_filtered",
            &["/perception/filter_component/points_filtered"],
            &["/control/control_node/points_filtered"],
        )
        .topic("/control/cmd", &["/control/control_node/cmd"], &[])
        .scope_path(
            "/",
            "sensing_to_actuation",
            &["/perception/points_raw"],
            &["/control/cmd"],
            Some(20.0),
        )
        .done()
}

/// `manifest_periodic`: three timer nodes whose subscriptions are all
/// `state: true`, plus the `min_rate_hz` promises an older realizer-side
/// derivation read the rate from.
fn periodic() -> SystemModel {
    let mut m = Model::new(&[("/", None)])
        .node("/localization", "/", None)
        .node("/trajectory_planner", "/", None)
        .node("/controller", "/", None)
        .timer(
            "/localization",
            "periodic",
            50.0,
            &["current_pose"],
            Some(2.0),
        )
        .timer(
            "/trajectory_planner",
            "periodic",
            10.0,
            &["trajectory"],
            Some(30.0),
        )
        .timer("/controller", "periodic", 30.0, &["control_cmd"], Some(5.0))
        .topic(
            "/current_pose",
            &["/localization/current_pose"],
            &["/trajectory_planner/current_pose"],
        )
        .topic(
            "/trajectory",
            &["/trajectory_planner/trajectory"],
            &["/controller/trajectory"],
        )
        .topic("/control_cmd", &["/controller/control_cmd"], &[])
        .state_sub("/trajectory_planner/current_pose")
        .state_sub("/controller/trajectory")
        .scope_path(
            "/",
            "pose_to_cmd",
            &["/current_pose"],
            &["/control_cmd"],
            Some(50.0),
        )
        .done();
    for (ep, hz) in [
        ("/localization/current_pose", 50.0),
        ("/trajectory_planner/trajectory", 10.0),
        ("/controller/control_cmd", 30.0),
    ] {
        m.contracts.pub_endpoints.insert(
            s(ep),
            PubContract {
                min_rate_hz: Some(hz),
                ..Default::default()
            },
        );
    }
    m.contracts.topics.insert(
        s("/trajectory"),
        TopicContract {
            rate_hz: Some(10.0),
            ..Default::default()
        },
    );
    m
}

/// A ONCE loader feeding an input path: `map_loader (once) -> planner`.
/// The loader's output promises a `min_rate_hz` of 1, which the old
/// derivation would have read as a 1 Hz timer.
fn once_loader() -> SystemModel {
    let mut m = Model::new(&[("/", None)])
        .node("/map_loader", "/", Some("low"))
        .node("/planner", "/", Some("high"))
        .path(
            "/map_loader",
            "load",
            Some(EffectiveTrigger::Once),
            &["map"],
            Some(500.0),
        )
        .input("/planner", "plan", &["map"], &["route"], Some(40.0))
        .topic("/map", &["/map_loader/map"], &["/planner/map"])
        .topic("/route", &["/planner/route"], &[])
        .scope_path("/", "map_to_route", &["/map"], &["/route"], Some(1000.0))
        .done();
    m.contracts.pub_endpoints.insert(
        s("/map_loader/map"),
        PubContract {
            min_rate_hz: Some(1.0),
            ..Default::default()
        },
    );
    m
}

// ---------------------------------------------------------------------------
// the pre-#52 model: trigger absent everywhere
// ---------------------------------------------------------------------------

/// A model resolved before R1 carries `trigger: None` on every path. Every
/// path is `Unclassified` -- the timer with a 50 Hz `min_rate_hz` promise
/// included -- the report names them all, no chain resolves, and the
/// ranker ranks nothing. Loud, not wrong.
#[test]
fn a_model_without_triggers_is_unclassified_everywhere_and_says_so() {
    let mut model = periodic();
    for pc in model.contracts.node_paths.values_mut() {
        pc.trigger = None;
    }
    let (input, report) = mapper_input_from_model(&model, &DeriveFacts::default());

    assert_eq!(
        report.paths_without_trigger,
        vec![
            "/localization/periodic",
            "/trajectory_planner/periodic",
            "/controller/periodic"
        ],
        "every path, in node order"
    );
    for node in &input.nodes {
        assert_eq!(node.rate_hz, None, "{}: no trigger, no rate", node.name);
        for p in &node.paths {
            assert_eq!(p.effective_trigger, EffectiveTrigger::Unclassified);
        }
    }
    assert!(input.chains.is_empty());
    assert!(chain_aware_rank(&input).items.is_empty(), "ranks nothing");
}

/// The same model with its triggers: nothing is reported, and the rate is
/// the timer's.
#[test]
fn a_migrated_model_reports_no_path_without_trigger() {
    let (input, report) = mapper_input_from_model(&periodic(), &DeriveFacts::default());
    assert!(report.paths_without_trigger.is_empty());
    assert_eq!(node_of(&input, "/localization").rate_hz, Some(50.0));
    assert_eq!(
        path_of(&input, "/localization", "periodic").effective_trigger,
        EffectiveTrigger::Timer { rate_hz: 50.0 }
    );
}

// ---------------------------------------------------------------------------
// per-node facts
// ---------------------------------------------------------------------------

/// `rate_hz` comes from timer triggers and from nothing else. The planner
/// promises 10 Hz on its endpoint AND on its topic; delete the trigger's
/// rate and the promises must not fill the gap.
#[test]
fn rate_hz_is_the_fastest_timer_and_ignores_every_promise() {
    let mut model = periodic();
    model
        .contracts
        .node_paths
        .get_mut("/trajectory_planner/periodic")
        .unwrap()
        .trigger = Some(EffectiveTrigger::Input(vec![s(
        "/trajectory_planner/current_pose",
    )]));
    let (input, _) = mapper_input_from_model(&model, &DeriveFacts::default());
    assert_eq!(
        node_of(&input, "/trajectory_planner").rate_hz,
        None,
        "a 10 Hz min_rate_hz promise is not a timer"
    );
    assert_eq!(node_of(&input, "/controller").rate_hz, Some(30.0));

    // Two timers on one node: the fastest.
    let model = Model::new(&[("/", None)])
        .node("/n", "/", None)
        .timer("/n", "slow", 1.0, &["a"], None)
        .timer("/n", "fast", 25.0, &["b"], None)
        .path(
            "/n",
            "event",
            Some(EffectiveTrigger::Aperiodic),
            &["c"],
            None,
        )
        .done();
    let (input, _) = mapper_input_from_model(&model, &DeriveFacts::default());
    assert_eq!(node_of(&input, "/n").rate_hz, Some(25.0));
}

/// `manifest_chain_a`: a spontaneous path beside a 1 Hz timer. The timer
/// gives the rate; the spontaneous path gives nothing and ranks nowhere.
#[test]
fn chain_a_spontaneous_beside_a_timer() {
    let model = Model::new(&[("/link", None)])
        .node("/link/producer", "/link", None)
        .path(
            "/link/producer",
            "make",
            Some(EffectiveTrigger::Aperiodic),
            &["out"],
            Some(40.0),
        )
        .timer("/link/producer", "make_slow", 1.0, &["out2"], Some(5.0))
        .topic("/link/out", &["/link/producer/out"], &[])
        .topic("/link/out2", &["/link/producer/out2"], &[])
        .done();
    let (input, report) = mapper_input_from_model(&model, &DeriveFacts::default());
    let producer = node_of(&input, "/link/producer");
    assert_eq!(producer.rate_hz, Some(1.0));
    assert_eq!(producer.deadline_us, Some(5_000));
    assert!(
        !producer.claims_concurrency,
        "no declaration: everything serialises"
    );
    assert!(report.paths_without_trigger.is_empty());
    let ranked = chain_aware_rank(&input);
    assert_eq!(ranked.items.len(), 1);
    assert_eq!(ranked.items[0].path, "make_slow");
}

/// A `once` loader is not a timer, whatever its output promises, and is a
/// segment link on the route it starts, never a boundary.
#[test]
fn a_once_loader_is_neither_a_timer_nor_a_boundary() {
    let (input, report) = mapper_input_from_model(&once_loader(), &DeriveFacts::default());
    let loader = node_of(&input, "/map_loader");
    assert_eq!(
        loader.rate_hz, None,
        "`min_rate: 1Hz` on its output is a promise, not a timer"
    );
    assert_eq!(
        path_of(&input, "/map_loader", "load").effective_trigger,
        EffectiveTrigger::Once
    );
    assert_eq!(report.chains_resolved, vec!["//map_to_route"]);
    assert_eq!(input.chains.len(), 1);
    assert_eq!(
        input.chains[0].elements,
        vec![segment(&[("/map_loader", "load"), ("/planner", "plan")])]
    );
    assert_eq!(
        input.chains[0].criticality,
        Criticality::High,
        "max over members"
    );
}

#[test]
fn deadline_is_the_tightest_of_path_budgets_and_service_bounds() {
    let mut model = Model::new(&[("/", None)])
        .node("/svc", "/", None)
        .node("/quiet", "/", None)
        .input("/svc", "loose", &["a"], &["x"], Some(50.0))
        .input("/svc", "tight", &["b"], &["y"], Some(10.0))
        .done();
    model.contracts.srv_endpoints.insert(
        s("/svc/lookup"),
        SrvContract {
            max_response_ms: Some(2.5),
            ..Default::default()
        },
    );
    let (input, _) = mapper_input_from_model(&model, &DeriveFacts::default());
    let svc = node_of(&input, "/svc");
    assert_eq!(
        svc.deadline_us,
        Some(2_500),
        "the service bound is the tightest claim"
    );
    assert_eq!(svc.path_budget_ms, Some(2.5));
    let quiet = node_of(&input, "/quiet");
    assert_eq!(quiet.deadline_us, None);
    assert_eq!(quiet.path_budget_ms, None);
    assert!(quiet.paths.is_empty());
}

/// The effective map wins over the label; the label is read where the
/// map has no entry; case-insensitive; unrecognised is `None`.
#[test]
fn criticality_prefers_the_effective_map_over_the_label() {
    let mut model = Model::new(&[("/", None)])
        .node("/hazard_reaches", "/", Some("low"))
        .node("/label_only", "/", Some("HIGH"))
        .node("/nonsense", "/", Some("urgent"))
        .node("/silent", "/", None)
        .done();
    model
        .contracts
        .node_criticality
        .insert(s("/hazard_reaches"), Criticality::High);
    let (input, _) = mapper_input_from_model(&model, &DeriveFacts::default());
    assert_eq!(
        node_of(&input, "/hazard_reaches").criticality,
        Some(Criticality::High)
    );
    assert_eq!(
        node_of(&input, "/label_only").criticality,
        Some(Criticality::High)
    );
    assert_eq!(node_of(&input, "/nonsense").criticality, None);
    assert_eq!(node_of(&input, "/silent").criticality, None);
}

/// The merged-group rule, on the case the two consumers disagreed on:
/// `[[a, b], [c]]` over `{a, b, c}` leaves `a` and `c` free to run at once.
#[test]
fn claims_concurrency_by_the_merged_group_rule() {
    fn claims(paths: &[&str], decl: Option<Vec<Vec<&str>>>) -> bool {
        let mut m = Model::new(&[("/", None)]).node("/n", "/", None);
        for p in paths {
            m = m.input("/n", p, &["in"], &["out"], Some(1.0));
        }
        if let Some(decl) = decl {
            m = m.concurrency("/n", decl);
        }
        let (input, _) = mapper_input_from_model(&m.done(), &DeriveFacts::default());
        node_of(&input, "/n").claims_concurrency
    }
    assert!(
        !claims(&["a", "b", "c"], None),
        "absent: everything serialises"
    );
    assert!(
        claims(&["a", "b"], Some(vec![])),
        "exclusive: [] claims full concurrency"
    );
    assert!(
        !claims(&["a"], Some(vec![])),
        "one path cannot contend with itself"
    );
    assert!(
        claims(&["a", "b", "c"], Some(vec![vec!["a", "b"], vec!["c"]])),
        "[[a,b],[c]]: a and c may run together"
    );
    assert!(
        !claims(&["a", "b", "c"], Some(vec![vec!["a", "b"], vec!["b", "c"]])),
        "[[a,b],[b,c]] merges to one group"
    );
    assert!(
        claims(&["a", "b", "health"], Some(vec![vec!["a", "b"]])),
        "an unnamed path is concurrent"
    );
}

/// Per-path facts read straight through, and paths come out sorted by name.
#[test]
fn jitter_miss_inputs_and_outputs_read_through() {
    let mut model = timer_chain();
    let pc = model
        .contracts
        .node_paths
        .get_mut("/perception/filter_component/filter")
        .unwrap();
    pc.max_jitter_ms = Some(4.0);
    pc.miss = Some(MapperMiss {
        tolerate_n: Some(1),
        tolerate_w: Some(10),
        ..Default::default()
    });
    let (input, _) = mapper_input_from_model(&model, &DeriveFacts::default());
    let filter = path_of(&input, "/perception/filter_component", "filter");
    assert_eq!(filter.max_jitter_ms, Some(4.0));
    assert_eq!(filter.miss.as_ref().and_then(|m| m.tolerate_w), Some(10));
    assert_eq!(
        filter.inputs,
        vec!["/perception/filter_component/points_raw"]
    );
    assert_eq!(
        filter.outputs,
        vec!["/perception/filter_component/points_filtered"]
    );
    assert_eq!(filter.max_latency_ms, Some(5.0));
    let tick = path_of(&input, "/perception/sensor_node", "tick");
    assert!(tick.inputs.is_empty());
    // Node order is the model's launch-traversal order.
    let names: Vec<&str> = input.nodes.iter().map(|n| n.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "/perception/sensor_node",
            "/perception/filter_component",
            "/control/control_node"
        ]
    );
}

// ---------------------------------------------------------------------------
// exec_ms attribution
// ---------------------------------------------------------------------------

/// A per-path fact reaches its path. A per-node fact reaches a path only
/// when the node has exactly one; a bare node name selects too. The same
/// answer lands on a chain boundary. Nothing is invented from a deadline.
#[test]
fn exec_ms_is_attributed_by_the_one_path_rule_on_paths_and_boundaries() {
    let mut model = timer_chain();
    // Give the sensor a second path so its node budget has no home.
    model.contracts.node_paths.insert(
        s("/perception/sensor_node/diag"),
        PathContract {
            output: vec![s("/perception/sensor_node/diag")],
            trigger: Some(EffectiveTrigger::Timer { rate_hz: 1.0 }),
            ..Default::default()
        },
    );
    let facts = DeriveFacts {
        path_exec_ms: BTreeMap::from([(s("/control/control_node/control"), 3.0)]),
        node_exec_ms: BTreeMap::from([
            (s("/perception/sensor_node"), 2.0),
            (s("filter_component"), 1.5),
            (s("/control/control_node"), 9.0),
        ]),
    };
    let (input, _) = mapper_input_from_model(&model, &facts);
    assert_eq!(
        path_of(&input, "/control/control_node", "control").exec_ms,
        Some(3.0),
        "the path fact wins over the node fact"
    );
    assert_eq!(
        path_of(&input, "/perception/filter_component", "filter").exec_ms,
        Some(1.5),
        "a bare-name node fact selects a single-path node"
    );
    assert_eq!(
        path_of(&input, "/perception/sensor_node", "tick").exec_ms,
        None,
        "a node budget is not split over two paths"
    );
    assert_eq!(
        path_of(&input, "/perception/sensor_node", "diag").exec_ms,
        None
    );

    // The boundary follows the same rule: absent here...
    let chain = &input.chains[0];
    match &chain.elements[0] {
        ChainElement::Boundary { node, exec_ms, .. } => {
            assert_eq!(node, "/perception/sensor_node");
            assert_eq!(
                *exec_ms, None,
                "a deadline is never a cost, and a node budget is not split"
            );
        }
        other => panic!("expected a boundary, got {other:?}"),
    }
    // ...and present once the fact is per path.
    let facts = DeriveFacts {
        path_exec_ms: BTreeMap::from([(s("/perception/sensor_node/tick"), 0.4)]),
        ..Default::default()
    };
    let chains = resolve_chains(&model, &facts);
    match &chains[0].elements[0] {
        ChainElement::Boundary { exec_ms, .. } => assert_eq!(*exec_ms, Some(0.4)),
        other => panic!("expected a boundary, got {other:?}"),
    }
}

#[test]
fn no_facts_means_no_exec_ms_anywhere() {
    let (input, _) = mapper_input_from_model(&pipeline(), &DeriveFacts::default());
    assert!(
        input
            .nodes
            .iter()
            .flat_map(|n| &n.paths)
            .all(|p| p.exec_ms.is_none())
    );
}

// ---------------------------------------------------------------------------
// chains
// ---------------------------------------------------------------------------

/// The input chain of `manifest_pipeline`: one segment along the lidar
/// branch. The camera branch reaches `fusion` over a `state: true`
/// subscription, so it is neither on the route nor a fan-in the route
/// waits on; its Low criticality does not dilute the chain's High.
#[test]
fn an_input_chain_is_one_segment_and_a_state_edge_stays_off_it() {
    let (input, report) = mapper_input_from_model(&pipeline(), &DeriveFacts::default());
    assert_eq!(report.chains_resolved, vec!["/perception/perception"]);
    assert!(report.chains_skipped.is_empty());
    assert_eq!(input.chains.len(), 1);
    let chain = &input.chains[0];
    assert_eq!(chain.name, "perception");
    assert_eq!(chain.max_latency_ms, 60.0);
    assert_eq!(chain.criticality, Criticality::High);
    assert_eq!(
        chain.elements,
        vec![segment(&[
            ("/perception/cropbox", "main"),
            ("/perception/ground_filter", "filter"),
            ("/perception/fusion", "main"),
            ("/perception/tracker", "main"),
        ])]
    );
    // Same answer from the standalone entry point.
    assert_eq!(
        resolve_chains(&pipeline(), &DeriveFacts::default()),
        input.chains
    );
}

/// The timer chain: the 100 Hz tick is a boundary of one 10 ms period,
/// followed by one segment. Criticality is the max over members.
#[test]
fn a_timer_chain_starts_with_a_boundary() {
    let (input, report) = mapper_input_from_model(&timer_chain(), &DeriveFacts::default());
    assert_eq!(report.chains_resolved, vec!["//sensing_to_actuation"]);
    let chain = &input.chains[0];
    assert_eq!(chain.criticality, Criticality::High);
    assert_eq!(
        chain.elements,
        vec![
            ChainElement::Boundary {
                node: s("/perception/sensor_node"),
                path: s("tick"),
                period_ms: 10.0,
                exec_ms: None,
                role: Some(ElementRole::Stimulus),
            },
            segment(&[
                ("/perception/filter_component", "filter"),
                ("/control/control_node", "control"),
            ]),
        ]
    );
    // The ranker sees the chain: every member ranks under its name.
    let ranked = chain_aware_rank(&input);
    assert_eq!(ranked.items.len(), 3);
    assert!(
        ranked
            .items
            .iter()
            .all(|i| i.coarse_group.as_deref() == Some("sensing_to_actuation")),
        "{:?}",
        ranked.items
    );
}

/// `manifest_periodic`: every hop is a `state: true` subscription read by a
/// timer. Until v0.3.66 the route did not exist (`NoRoute`): derive routed
/// over triggering hops only. The definition charges a full period per
/// timer boundary anywhere on a route (ros-launch-manifest#20 (1),
/// autoware-contract #144), so the route crosses the two reads, each timer a
/// boundary. Its 133 ms of sampling against the 50 ms bound is the
/// feasibility check's to report, not a missing route.
#[test]
fn a_state_only_topology_routes_through_its_reads() {
    let (input, report) = mapper_input_from_model(&periodic(), &DeriveFacts::default());
    assert!(
        report.chains_skipped.is_empty(),
        "{:?}",
        report.chains_skipped
    );
    assert_eq!(input.chains.len(), 1);
    assert_eq!(
        input.chains[0].elements,
        vec![
            ChainElement::Boundary {
                node: s("/trajectory_planner"),
                path: s("periodic"),
                period_ms: 100.0,
                exec_ms: None,
                role: None,
            },
            ChainElement::Boundary {
                node: s("/controller"),
                path: s("periodic"),
                period_ms: 1000.0 / 30.0,
                exec_ms: None,
                role: None,
            },
        ]
    );
}

/// A triggering cycle elsewhere in the scope (a diagnostics round between
/// two nodes the chain never passes) does not stop the chain's route: only a
/// cycle on it does (play_launch's `between_ends`, autoware-contract #46/#47,
/// its fixture `contract_chain_cycle_elsewhere`). Before, derive gave up on
/// any cycle in the scope's graph (`Cycle`).
#[test]
fn a_cycle_off_the_route_does_not_stop_the_chain() {
    let model = Model::new(&[("/", None)])
        .node("/src", "/", None)
        .node("/mid", "/", None)
        .node("/diag_a", "/", None)
        .node("/diag_b", "/", None)
        .timer("/src", "tick", 10.0, &["a"], Some(1.0))
        .input("/mid", "main", &["a"], &["b"], Some(2.0))
        .input("/diag_a", "ping", &["pong"], &["ping"], Some(1.0))
        .input("/diag_b", "pong", &["ping"], &["pong"], Some(1.0))
        .topic("/a", &["/src/a"], &["/mid/a"])
        .topic("/b", &["/mid/b"], &[])
        .topic("/ping", &["/diag_a/ping"], &["/diag_b/ping"])
        .topic("/pong", &["/diag_b/pong"], &["/diag_a/pong"])
        .scope_path("/", "a_to_b", &["/a"], &["/b"], Some(50.0))
        .done();
    let (input, report) = mapper_input_from_model(&model, &DeriveFacts::default());
    assert!(
        report.chains_skipped.is_empty(),
        "{:?}",
        report.chains_skipped
    );
    assert_eq!(
        input.chains[0].elements,
        vec![
            ChainElement::Boundary {
                node: s("/src"),
                path: s("tick"),
                period_ms: 100.0,
                exec_ms: None,
                role: Some(ElementRole::Stimulus),
            },
            segment(&[("/mid", "main")]),
        ]
    );
}

/// autoware-contract #144, the tracker shape: the detections reach the
/// tracker through a sampled subscription its 10 Hz publish timer reads,
/// mid-route. The chain from the points to the tracked objects is the
/// lidar's stimulus, a segment (the detector), then the tracker's timer as a
/// boundary; before v0.3.66 it was `NoRoute`.
#[test]
fn a_chain_crosses_a_sampled_read_mid_route() {
    let model = Model::new(&[("/", None)])
        .node("/lidar", "/", None)
        .node("/detector", "/", None)
        .node("/tracker", "/", None)
        .timer("/lidar", "scan", 10.0, &["points"], Some(1.0))
        .input("/detector", "detect", &["points"], &["objects"], Some(40.0))
        .timer("/tracker", "publish", 10.0, &["tracked"], Some(5.0))
        .state_sub("/tracker/objects")
        .topic("/points", &["/lidar/points"], &["/detector/points"])
        .topic("/objects", &["/detector/objects"], &["/tracker/objects"])
        .topic("/tracked", &["/tracker/tracked"], &[])
        .scope_path(
            "/",
            "points_to_tracked",
            &["/points"],
            &["/tracked"],
            Some(300.0),
        )
        .done();
    let (input, report) = mapper_input_from_model(&model, &DeriveFacts::default());
    assert!(
        report.chains_skipped.is_empty(),
        "{:?}",
        report.chains_skipped
    );
    assert_eq!(
        input.chains[0].elements,
        vec![
            ChainElement::Boundary {
                node: s("/lidar"),
                path: s("scan"),
                period_ms: 100.0,
                exec_ms: None,
                role: Some(ElementRole::Stimulus),
            },
            segment(&[("/detector", "detect")]),
            ChainElement::Boundary {
                node: s("/tracker"),
                path: s("publish"),
                period_ms: 100.0,
                exec_ms: None,
                role: None,
            },
        ]
    );
}

/// A feedback loop closed by a `state: true` subscription that the planner
/// READS resolves; the same loop with a causal subscription is a cycle and
/// is reported as one. So is a sampled subscription the path is also
/// triggered by: a triggered consumer is an ordinary triggering hop
/// (RFC-0155 D3 as amended 2026-12-18), so `sampled: true` there does not
/// break the loop.
#[test]
fn a_state_edge_breaks_a_cycle_and_a_causal_one_does_not() {
    #[derive(Clone, Copy)]
    enum Feedback {
        Read,
        Causal,
        SampledAndTriggering,
    }
    let loop_model = |fb: Feedback| {
        let inputs: &[&str] = match fb {
            Feedback::Read => &["odom"],
            _ => &["odom", "feedback"],
        };
        let mut m = Model::new(&[("/", None)])
            .node("/planner", "/", None)
            .node("/controller", "/", None)
            .input("/planner", "plan", inputs, &["traj"], Some(20.0))
            .input(
                "/controller",
                "ctl",
                &["traj"],
                &["cmd", "feedback"],
                Some(5.0),
            )
            .topic("/odom", &[], &["/planner/odom"])
            .topic("/traj", &["/planner/traj"], &["/controller/traj"])
            .topic(
                "/feedback",
                &["/controller/feedback"],
                &["/planner/feedback"],
            )
            .topic("/cmd", &["/controller/cmd"], &[])
            .scope_path("/", "odom_to_cmd", &["/odom"], &["/cmd"], Some(30.0));
        if !matches!(fb, Feedback::Causal) {
            m = m.state_sub("/planner/feedback");
        }
        let mut model = m.done();
        if matches!(fb, Feedback::Read) {
            model
                .contracts
                .node_paths
                .get_mut("/planner/plan")
                .expect("the path")
                .reads = vec![s("/planner/feedback")];
        }
        model
    };
    let (input, report) =
        mapper_input_from_model(&loop_model(Feedback::Read), &DeriveFacts::default());
    assert_eq!(report.chains_resolved, vec!["//odom_to_cmd"]);
    assert_eq!(
        input.chains[0].elements,
        vec![segment(&[("/planner", "plan"), ("/controller", "ctl")])]
    );

    for fb in [Feedback::Causal, Feedback::SampledAndTriggering] {
        let (input, report) = mapper_input_from_model(&loop_model(fb), &DeriveFacts::default());
        assert!(input.chains.is_empty());
        assert_eq!(report.chains_skipped[0].reason, ChainSkip::Cycle);
        // The skip names the cycle, so a consumer can report it.
        assert_eq!(
            report.chains_skipped[0].cycles,
            vec![vec![s("/controller/ctl"), s("/planner/plan")]]
        );
    }
}

/// `manifest_parallel_pipeline`: at a join only the slowest branch counts,
/// and the route is that branch. `max(50, 30) + 20`, never the sum.
#[test]
fn a_fork_join_route_is_the_slowest_branch() {
    let model = Model::new(&[("/p", None)])
        .node("/p/lidar_detector", "/p", None)
        .node("/p/camera_detector", "/p", None)
        .node("/p/fusion", "/p", None)
        .input(
            "/p/lidar_detector",
            "main",
            &["input"],
            &["out"],
            Some(50.0),
        )
        .input(
            "/p/camera_detector",
            "main",
            &["input"],
            &["out"],
            Some(30.0),
        )
        .input(
            "/p/fusion",
            "main",
            &["lidar", "camera"],
            &["out"],
            Some(20.0),
        )
        .topic(
            "/sensor/raw",
            &[],
            &["/p/lidar_detector/input", "/p/camera_detector/input"],
        )
        .topic(
            "/p/lidar_objects",
            &["/p/lidar_detector/out"],
            &["/p/fusion/lidar"],
        )
        .topic(
            "/p/camera_objects",
            &["/p/camera_detector/out"],
            &["/p/fusion/camera"],
        )
        .topic("/p/fused_objects", &["/p/fusion/out"], &[])
        .scope_path(
            "/p",
            "pipeline",
            &["/sensor/raw"],
            &["/p/fused_objects"],
            Some(70.0),
        )
        .done();
    let chains = resolve_chains(&model, &DeriveFacts::default());
    assert_eq!(
        chains[0].elements,
        vec![segment(&[
            ("/p/lidar_detector", "main"),
            ("/p/fusion", "main")
        ])]
    );

    // The graph's own arithmetic, for the total the checker would report.
    let view = view::ModelView::from_model(&model);
    let graph = graph::build_global_graph(&view);
    let sg = graph::subgraph_for_scope_path(
        &graph,
        graph::subtree_scopes(&view, "/p"),
        &[s("/sensor/raw")],
        &[s("/p/fused_objects")],
    );
    let route = graph::critical_path(&sg, ChainRoute::Latest).expect("fork-join has a route");
    assert_eq!(route.total_ms, 70.0);
    assert_eq!(route.sampling_cost_ms, 0.0);
}

/// `manifest_endpoint_transport`: one topic, two subscribers, one
/// transport each, charged on the edges that END at that subscriber (design
/// issue #55). Since v0.3.15 a transport is stated on the subscriber only.
///
/// Two scope paths, one per branch, because one route total cannot fail in
/// both directions: ignoring the override moves the collocated branch and
/// leaves the remote one, applying it everywhere does the opposite.
#[test]
fn each_subscriber_transport_is_charged_on_its_own_edge() {
    let model = Model::new(&[("/p", None)])
        .node("/p/producer", "/p", None)
        .node("/p/collocated", "/p", None)
        .node("/p/remote", "/p", None)
        .input("/p/producer", "main", &["input"], &["objects"], Some(10.0))
        .input("/p/collocated", "main", &["objects"], &["out"], Some(20.0))
        .input("/p/remote", "main", &["objects"], &["out"], Some(5.0))
        .topic("/sensor/raw", &[], &["/p/producer/input"])
        .topic(
            "/p/objects",
            &["/p/producer/objects"],
            &["/p/collocated/objects", "/p/remote/objects"],
        )
        .topic("/p/fast", &["/p/collocated/out"], &[])
        .topic("/p/slow", &["/p/remote/out"], &[])
        .sub_transport("/p/remote/objects", 10.0)
        .sub_transport("/p/collocated/objects", 0.0)
        .scope_path(
            "/p",
            "collocated_route",
            &["/sensor/raw"],
            &["/p/fast"],
            Some(30.0),
        )
        .scope_path(
            "/p",
            "remote_route",
            &["/sensor/raw"],
            &["/p/slow"],
            Some(25.0),
        )
        .done();

    // The resolution itself, before any route is walked.
    let view = view::ModelView::from_model(&model);
    let objects = &view.topics["/p/objects"];
    assert_eq!(
        objects.transport_ms("/p/collocated/objects"),
        Some(0.0),
        "the subscriber's own"
    );
    assert_eq!(
        objects.transport_ms("/p/remote/objects"),
        Some(10.0),
        "the remote subscriber's own"
    );
    assert_eq!(objects.sub_max_transport_ms.len(), 2);
    assert_eq!(
        view.topics["/p/fast"].transport_ms("/p/collocated/out"),
        None,
        "an undeclared hop stays absent, and is charged 0"
    );

    // And the totals it moves. 0 and 10 are both on the same topic.
    let graph = graph::build_global_graph(&view);
    let total = |sink: &str| {
        let sg = graph::subgraph_for_scope_path(
            &graph,
            graph::subtree_scopes(&view, "/p"),
            &[s("/sensor/raw")],
            &[s(sink)],
        );
        graph::critical_path(&sg, ChainRoute::Latest)
            .expect("a route")
            .total_ms
    };
    assert_eq!(
        total("/p/fast"),
        30.0,
        "10 + 0 (the override) + 20; reading the topic would give 40"
    );
    assert_eq!(
        total("/p/slow"),
        25.0,
        "10 + 10 (the default) + 5; leaking the override would give 15"
    );
}

/// play_launch #0116, ported (design issue #52: one derivation): a chain's
/// ends are PATHS. The gate caches the odometry (`state: true`) and
/// forwards the controller's command on arrival; its 10 Hz status timer
/// reads the cache but publishes neither the command nor anything leading
/// to it. With node-level ends the status timer alone was a route, one
/// period plus its 100 ms budget = 200 ms. The route is the controller's
/// timer (one 30 Hz period + 5 ms) and the gate's forward path (2 ms).
#[test]
fn a_chain_starts_at_a_path_that_reads_its_input_and_ends_at_one_that_publishes_its_output() {
    let model = Model::new(&[("/c", None)])
        .node("/c/controller", "/c", None)
        .node("/c/gate", "/c", None)
        .timer("/c/controller", "control", 30.0, &["cmd"], Some(5.0))
        .input("/c/gate", "forward", &["cmd"], &["out"], Some(2.0))
        .timer("/c/gate", "status", 10.0, &["status"], Some(100.0))
        .topic("/odom", &[], &["/c/controller/odom", "/c/gate/odom"])
        .topic("/c/cmd", &["/c/controller/cmd"], &["/c/gate/cmd"])
        .topic("/c/out", &["/c/gate/out"], &[])
        .topic("/c/status", &["/c/gate/status"], &[])
        .state_sub("/c/controller/odom")
        .state_sub("/c/gate/odom")
        .scope_path("/c", "odom_to_cmd", &["/odom"], &["/c/out"], Some(50.0))
        .done();
    let view = view::ModelView::from_model(&model);
    let graph = graph::build_global_graph(&view);
    let sg = graph::subgraph_for_scope_path(
        &graph,
        graph::subtree_scopes(&view, "/c"),
        &[s("/odom")],
        &[s("/c/out")],
    );
    assert!(sg.source_paths.contains(&(s("/c/gate"), Some(s("status")))));
    assert!(!sg.sink_paths.contains(&(s("/c/gate"), Some(s("status")))));
    let route = graph::critical_path(&sg, ChainRoute::Latest).expect("a route");
    assert_eq!(
        route.vertices,
        vec![
            (s("/c/controller"), Some(s("control"))),
            (s("/c/gate"), Some(s("forward"))),
        ]
    );
    let period = 1000.0 / 30.0;
    assert!(
        (route.total_ms - (period + 5.0 + 2.0)).abs() < 1e-9,
        "{} ms, not the status timer's 200",
        route.total_ms
    );
    assert!((route.sampling_cost_ms - period).abs() < 1e-9);
}

/// The input side of the same rule: on a node the input triggers, only
/// the path it triggers starts the route. A sibling path triggered by
/// another input, which publishes the output too, is reached only by its
/// own input, and is no start for this chain.
#[test]
fn a_path_the_input_does_not_trigger_does_not_start_the_route() {
    let model = Model::new(&[("/p", None)])
        .node("/p/fuse", "/p", None)
        .input("/p/fuse", "on_a", &["a"], &["out"], Some(3.0))
        .input("/p/fuse", "on_b", &["b"], &["out"], Some(40.0))
        .topic("/a", &[], &["/p/fuse/a"])
        .topic("/b", &[], &["/p/fuse/b"])
        .topic("/p/out", &["/p/fuse/out"], &[])
        .scope_path("/p", "a_to_out", &["/a"], &["/p/out"], Some(10.0))
        .done();
    let view = view::ModelView::from_model(&model);
    let graph = graph::build_global_graph(&view);
    let sg = graph::subgraph_for_scope_path(
        &graph,
        graph::subtree_scopes(&view, "/p"),
        &[s("/a")],
        &[s("/p/out")],
    );
    let route = graph::critical_path(&sg, ChainRoute::Latest).expect("a route");
    assert_eq!(route.total_ms, 3.0, "on_a, not on_b's 40 ms");
    assert_eq!(route.vertices, vec![(s("/p/fuse"), Some(s("on_a")))]);
}

/// The model of [`a_scope_path_is_confined_to_its_subtree`].
fn multi_scope() -> SystemModel {
    Model::new(&[
        ("/", None),
        ("/perception", Some("/")),
        ("/planning", Some("/")),
    ])
    .node("/driver", "/", None)
    .node("/perception/cropbox", "/perception", None)
    .node("/perception/detector", "/perception", None)
    .node("/planning/planner", "/planning", None)
    .timer("/driver", "periodic", 10.0, &["raw_points"], Some(1.0))
    .input(
        "/perception/cropbox",
        "main",
        &["input"],
        &["cropped"],
        Some(5.0),
    )
    .input(
        "/perception/detector",
        "main",
        &["points"],
        &["objects"],
        Some(30.0),
    )
    .input(
        "/planning/planner",
        "main",
        &["obstacles"],
        &["trajectory"],
        Some(20.0),
    )
    .topic(
        "/raw_points",
        &["/driver/raw_points"],
        &["/perception/cropbox/input"],
    )
    .topic(
        "/perception/filtered_points",
        &["/perception/cropbox/cropped"],
        &["/perception/detector/points"],
    )
    .topic(
        "/detections_topic",
        &["/perception/detector/objects"],
        &["/planning/planner/obstacles"],
    )
    .topic(
        "/planning/trajectory",
        &["/planning/planner/trajectory"],
        &[],
    )
    .scope_path(
        "/perception",
        "detect",
        &["/raw_points"],
        &["/detections_topic"],
        Some(40.0),
    )
    .scope_path(
        "/perception",
        "overreach",
        &["/raw_points"],
        &["/planning/trajectory"],
        Some(40.0),
    )
    .scope_path(
        "/",
        "end_to_end",
        &["/raw_points"],
        &["/planning/trajectory"],
        Some(80.0),
    )
    .scope_path(
        "/",
        "unbudgeted",
        &["/raw_points"],
        &["/planning/trajectory"],
        None,
    )
    .done()
}

/// K49's shared case: [`multi_scope`] is checked in as
/// `tests/fixtures/chain_reach_subtree.system_model.yaml`, which play_launch's
/// `chain-latency` loads, so both consumers are held to one model. Rewrite
/// it with `UPDATE_CHAIN_REACH_FIXTURE=1`.
#[test]
fn the_chain_reach_fixture_is_this_model() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/chain_reach_subtree.system_model.yaml");
    let header = "# K49 (autoware-contract #144): an event chain routes within its scope's\n\
                  # subtree. `/perception/overreach` needs the planner, outside\n\
                  # `/perception`, so it has no route (NoEndpoints); `//end_to_end` spans\n\
                  # both children. derive's `a_scope_path_is_confined_to_its_subtree` and\n\
                  # play_launch's chain-latency judge this one model. Generated from\n\
                  # `multi_scope()` in derive/src/tests.rs: rewrite with\n\
                  # UPDATE_CHAIN_REACH_FIXTURE=1 cargo test -p ros-launch-manifest-derive.\n";
    // A versioned model, so a reader that refuses an unversioned one loads it.
    let mut model = multi_scope();
    model.meta.version = ros_launch_manifest_model::SCHEMA_VERSION;
    let yaml = model.to_yaml_string().unwrap();
    if std::env::var_os("UPDATE_CHAIN_REACH_FIXTURE").is_some() {
        std::fs::write(&path, format!("{header}{yaml}")).unwrap();
    }
    let on_disk = std::fs::read_to_string(&path).expect("the fixture");
    assert_eq!(
        SystemModel::from_yaml_str(&on_disk).unwrap(),
        model,
        "{} is stale: rewrite it with UPDATE_CHAIN_REACH_FIXTURE=1",
        path.display()
    );
}

/// `manifest_multi_scope`: a scope path sees only its subtree. The
/// perception path stops at perception's border; the root path spans
/// both children; a path whose output is only published outside its
/// subtree has no sink.
#[test]
fn a_scope_path_is_confined_to_its_subtree() {
    let (input, report) = mapper_input_from_model(&multi_scope(), &DeriveFacts::default());
    assert_eq!(
        report.chains_resolved,
        vec!["//end_to_end", "/perception/detect"]
    );
    assert_eq!(
        report.chains_skipped,
        vec![
            SkippedChain {
                scope_path: s("//unbudgeted"),
                reason: ChainSkip::NoBudget,
                cycles: Vec::new(),
            },
            SkippedChain {
                scope_path: s("/perception/overreach"),
                reason: ChainSkip::NoEndpoints,
                cycles: Vec::new(),
            },
        ]
    );
    let by_name = |n: &str| input.chains.iter().find(|c| c.name == n).unwrap();
    assert_eq!(
        by_name("detect").elements,
        vec![segment(&[
            ("/perception/cropbox", "main"),
            ("/perception/detector", "main")
        ])],
        "the driver's timer is outside /perception and must not lead the route"
    );
    assert_eq!(
        by_name("end_to_end").elements,
        vec![
            ChainElement::Boundary {
                node: s("/driver"),
                path: s("periodic"),
                period_ms: 100.0,
                exec_ms: None,
                role: Some(ElementRole::Stimulus),
            },
            segment(&[
                ("/perception/cropbox", "main"),
                ("/perception/detector", "main"),
                ("/planning/planner", "main"),
            ]),
        ]
    );
}

/// A route through a node that declares no path lands on the node's
/// fallback vertex, which carries no trigger fact: it is skipped from the
/// elements, and a route made only of such hops yields no chain.
#[test]
fn a_hop_through_an_undeclared_node_is_not_an_element() {
    let model = Model::new(&[("/", None)])
        .node("/src", "/", None)
        .node("/relay", "/", None)
        .node("/sink", "/", None)
        .timer("/src", "tick", 20.0, &["out"], None)
        .input("/sink", "main", &["in"], &["done"], Some(3.0))
        .topic("/a", &["/src/out"], &["/relay/in"])
        .topic("/b", &["/relay/out"], &["/sink/in"])
        .topic("/done", &["/sink/done"], &[])
        .scope_path("/", "through_relay", &["/a"], &["/done"], Some(100.0))
        .done();
    let chains = resolve_chains(&model, &DeriveFacts::default());
    assert_eq!(
        chains[0].elements,
        vec![
            ChainElement::Boundary {
                node: s("/src"),
                path: s("tick"),
                period_ms: 50.0,
                exec_ms: None,
                role: Some(ElementRole::Stimulus),
            },
            segment(&[("/sink", "main")]),
        ],
        "the relay is crossed but has no path to name"
    );

    let mut model = model;
    model.contracts.node_paths.clear();
    let (_, report) = mapper_input_from_model(&model, &DeriveFacts::default());
    assert_eq!(report.chains_skipped[0].reason, ChainSkip::NoPathOnRoute);
}

/// A trigger lowered with bare endpoint names resolves the same route as
/// one lowered with refs.
#[test]
fn a_bare_endpoint_name_in_a_trigger_matches_the_ref() {
    let mut model = timer_chain();
    model
        .contracts
        .node_paths
        .get_mut("/perception/filter_component/filter")
        .unwrap()
        .trigger = Some(EffectiveTrigger::Input(vec![s("points_raw")]));
    let chains = resolve_chains(&model, &DeriveFacts::default());
    assert_eq!(chains.len(), 1);
    assert_eq!(chains[0].elements.len(), 2);
    assert!(view::endpoint_matches(
        "points_raw",
        "/a/b",
        "/a/b/points_raw"
    ));
    assert!(!view::endpoint_matches(
        "points_raw",
        "/a",
        "/a/b/points_raw"
    ));
    assert!(!view::endpoint_matches(
        "/x/points_raw",
        "/a/b",
        "/a/b/points_raw"
    ));
}

/// The model's own round trip carries everything the derivation reads: a
/// model written to YAML and read back derives byte-identically.
#[test]
fn the_derivation_survives_the_model_round_trip() {
    let model = timer_chain();
    let yaml = model.to_yaml_string().unwrap();
    let back = SystemModel::from_yaml_str(&yaml).unwrap();
    assert_eq!(
        mapper_input_from_model(&model, &DeriveFacts::default()),
        mapper_input_from_model(&back, &DeriveFacts::default())
    );
    // The model types used by the builders above are all reachable.
    let _ = (Contracts::default(), Structure::default());
}

/// R5 of issue 52: `MapperNode::scope` is the node's NAMESPACE, which is
/// what `sched`'s `[[assign]] scope =` selector matches, and not the
/// owning launch-file scope id the model happens to key nodes by.
#[test]
fn mapper_node_scope_is_the_namespace_not_the_scope_id() {
    assert_eq!(node_namespace("/perception/lidar/a"), "/perception/lidar");
    assert_eq!(node_namespace("/control/c"), "/control");
    // A node at the root has the root namespace, not an empty string: an
    // empty scope would match no selector, and `norm_scope("")` is not `/`.
    assert_eq!(node_namespace("/a"), "/");
    // Defensive: a name that carries no separator at all.
    assert_eq!(node_namespace("a"), "/");
}

/// The namespace this crate derives is the one `sched` would bind against.
/// Stated as the selector rule itself so the two cannot drift apart:
/// a selector matches when it equals the namespace or is an ancestor of it.
#[test]
fn derived_scope_binds_under_the_selector_rule() {
    let ns = node_namespace("/perception/lidar/deep/b");
    assert_eq!(ns, "/perception/lidar/deep");
    let matches = |sel: &str| ns == sel || ns.starts_with(&format!("{}/", sel));
    assert!(matches("/perception/lidar/deep"));
    assert!(matches("/perception/lidar"));
    assert!(matches("/perception"));
    // A false prefix is not an ancestor.
    assert!(!matches("/perception/lid"));
}

/// R5 end to end, on a fixture where the two trees genuinely disagree:
/// `timer_chain` declares one launch scope, `/`, and puts nodes at
/// `/perception/...` and `/control/...` inside it. Copying the scope id
/// gave every node the scope `/`, so a platform file's
/// `[[assign]] scope = "/perception"` selected NOTHING and the nodes fell
/// to the default task -- silently, because an unmatched selector is only
/// an error when it matches no node in the SYSTEM, and `/` always does.
#[test]
fn a_node_below_its_launch_scope_carries_its_own_namespace() {
    let (input, _) = mapper_input_from_model(&timer_chain(), &DeriveFacts::default());

    let scope_of = |name: &str| {
        input
            .nodes
            .iter()
            .find(|n| n.name == name)
            .unwrap_or_else(|| panic!("{name} missing from the derived input"))
            .scope
            .clone()
    };

    assert_eq!(scope_of("/perception/sensor_node"), "/perception");
    assert_eq!(scope_of("/perception/filter_component"), "/perception");
    assert_eq!(scope_of("/control/control_node"), "/control");

    // The model's own scope id is untouched: it is a different tree, and
    // `graph.rs` still tests subtree membership with it.
    assert_eq!(
        timer_chain().structure.nodes["/perception/sensor_node"].scope,
        "/"
    );

    // The point of the fix: a `/perception` selector now binds the two
    // perception nodes and leaves the control node alone.
    // Sorted: the derived order is the ranking's business, not this test's.
    let under = |sel: &str| {
        let mut v = input
            .nodes
            .iter()
            .filter(|n| n.scope == sel || n.scope.starts_with(&format!("{sel}/")))
            .map(|n| n.name.as_str())
            .collect::<Vec<_>>();
        v.sort_unstable();
        v
    };
    assert_eq!(
        under("/perception"),
        vec!["/perception/filter_component", "/perception/sensor_node"]
    );
    assert_eq!(under("/control"), vec!["/control/control_node"]);
}

/// Design issue 65: a sampled input lands on the paths that `reads:` it.
/// The gate caches the kinematics and reads them in `fwd`, which the
/// command releases; its 10 Hz `status` timer publishes only status. A
/// chain from the kinematics starts at `fwd`, not at the unrelated timer
/// (autoware-contract #31); without `reads:` it starts at the timer, which
/// reaches no output of the chain.
#[test]
fn a_sampled_input_starts_at_the_path_that_reads_it() {
    let build = |reads: bool| {
        let mut model = Model::new(&[("/", None)])
            .node("/gate", "/", None)
            .input("/gate", "fwd", &["cmd"], &["out"], Some(2.0))
            .timer("/gate", "status", 10.0, &["state"], Some(1.0))
            .state_sub("/gate/kin")
            .topic("/kin", &[], &["/gate/kin"])
            .topic("/cmd", &[], &["/gate/cmd"])
            .topic("/out", &["/gate/out"], &[])
            .topic("/state", &["/gate/state"], &[])
            .scope_path("/", "kin_to_out", &["/kin"], &["/out"], Some(100.0))
            .done();
        if reads {
            model
                .contracts
                .node_paths
                .get_mut("/gate/fwd")
                .expect("the path")
                .reads = vec![s("/gate/kin")];
        }
        model
    };
    let chains = resolve_chains(&build(true), &DeriveFacts::default());
    assert_eq!(chains.len(), 1);
    assert_eq!(chains[0].elements, vec![segment(&[("/gate", "fwd")])]);
    let (_, report) = mapper_input_from_model(&build(false), &DeriveFacts::default());
    assert!(report.chains_resolved.is_empty(), "{report:?}");
}

/// rlm #46: a timer path that writes `reads: []` reads nothing, so it is
/// not a default reader of a sampled subscription no path names; with the
/// key absent it still is.
#[test]
fn a_timer_path_with_empty_reads_reads_nothing() {
    let build = |stated: bool| {
        let mut model = Model::new(&[("/", None)])
            .node("/gate", "/", None)
            .timer("/gate", "status", 10.0, &["state"], Some(1.0))
            .state_sub("/gate/kin")
            .topic("/kin", &[], &["/gate/kin"])
            .topic("/state", &["/gate/state"], &[])
            .done();
        model
            .contracts
            .node_paths
            .get_mut("/gate/status")
            .expect("the path")
            .reads_stated = stated;
        model
    };
    let readers = |m: &ros_launch_manifest_model::SystemModel| -> Vec<String> {
        let v = crate::view::ModelView::from_model(m);
        v.node("/gate")
            .expect("the node")
            .paths_reading("/gate/kin")
            .into_iter()
            .map(String::from)
            .collect()
    };
    assert_eq!(readers(&build(false)), vec!["status".to_string()]);
    assert!(readers(&build(true)).is_empty());
}

/// RFC-0155 D3 as amended 2026-12-18: a path triggered by a sampled
/// subscription (an rclcpp callback that stores the message and publishes
/// too) is an ordinary triggering hop of the nominal route. `relay` caches
/// /a and republishes it on /b in the same callback; the chain /a -> /c runs
/// relay -> sink. Before, the sampled edge carried nothing and the chain had
/// no route.
#[test]
fn a_storing_path_that_publishes_is_a_triggered_hop() {
    let model = Model::new(&[("/", None)])
        .node("/src", "/", None)
        .node("/relay", "/", None)
        .node("/sink", "/", None)
        .timer("/src", "tick", 10.0, &["a"], Some(1.0))
        .input("/relay", "store", &["a"], &["b"], Some(2.0))
        .input("/sink", "main", &["b"], &["c"], Some(3.0))
        .state_sub("/relay/a")
        .topic("/a", &["/src/a"], &["/relay/a"])
        .topic("/b", &["/relay/b"], &["/sink/b"])
        .topic("/c", &["/sink/c"], &[])
        .scope_path("/", "a_to_c", &["/a"], &["/c"], Some(50.0))
        .done();
    let chains = resolve_chains(&model, &DeriveFacts::default());
    assert_eq!(chains.len(), 1, "the chain has a route");
    assert_eq!(
        chains[0].elements,
        vec![
            ChainElement::Boundary {
                node: s("/src"),
                path: s("tick"),
                period_ms: 100.0,
                exec_ms: None,
                role: Some(ElementRole::Stimulus),
            },
            segment(&[("/relay", "store"), ("/sink", "main")]),
        ]
    );
}

/// docs/design/feedback-loops.md, the EKF and NDT shape: the EKF's timer
/// publishes the pose, NDT's scan callback reads it as its initial guess
/// (a sampled read) and publishes its own pose, which the EKF's timer reads
/// (a sampled read). A loop chain on the pose is routed once around: from
/// the publication it starts at, charged nothing, through NDT, to the EKF's
/// next publication, which is charged.
fn localization_loop(input: &[&str], output: &[&str]) -> SystemModel {
    let mut model = Model::new(&[("/", None)])
        .node("/lidar", "/", None)
        .node("/ekf", "/", None)
        .node("/ndt", "/", None)
        .timer("/lidar", "scan", 10.0, &["points"], Some(1.0))
        .timer("/ekf", "predict", 50.0, &["pose"], Some(2.0))
        .input("/ndt", "align", &["points"], &["ndt_pose"], Some(30.0))
        .state_sub("/ndt/initial")
        .state_sub("/ekf/ndt_pose")
        .topic("/points", &["/lidar/points"], &["/ndt/points"])
        .topic("/pose", &["/ekf/pose"], &["/ndt/initial"])
        .topic("/ndt_pose", &["/ndt/ndt_pose"], &["/ekf/ndt_pose"])
        .scope_path("/", "loc_loop", input, output, Some(300.0))
        .done();
    model
        .contracts
        .node_paths
        .get_mut("/ndt/align")
        .expect("the path")
        .reads = vec![s("/ndt/initial")];
    model
}

#[test]
fn a_feedback_loop_is_routed_once_from_its_input_back_to_it() {
    let (input, report) = mapper_input_from_model(
        &localization_loop(&["/pose"], &["/pose"]),
        &DeriveFacts::default(),
    );
    assert_eq!(report.chains_resolved, vec!["//loc_loop"], "{report:?}");
    assert_eq!(
        input.chains[0].elements,
        // The stimulus, the EKF's publication the loop starts at, is the
        // same path as the one that closes it: one element, the last.
        vec![
            segment(&[("/ndt", "align")]),
            ChainElement::Boundary {
                node: s("/ekf"),
                path: s("predict"),
                period_ms: 20.0,
                exec_ms: None,
                role: None,
            },
        ]
    );
}

#[test]
fn loop_ends_other_than_one_topic_are_refused() {
    let (input, report) = mapper_input_from_model(
        &localization_loop(&["/pose", "/points"], &["/pose"]),
        &DeriveFacts::default(),
    );
    assert!(input.chains.is_empty());
    assert_eq!(report.chains_skipped[0].reason, ChainSkip::LoopEnds);
}

/// A loop of triggering hops alone has no delay element: an algebraic loop,
/// a release cycle. It is refused, naming the cycle, never routed by the
/// vertex split.
#[test]
fn an_algebraic_loop_is_refused_naming_its_cycle() {
    let model = Model::new(&[("/", None)])
        .node("/a", "/", None)
        .node("/b", "/", None)
        .input("/a", "fwd", &["y"], &["x"], Some(1.0))
        .input("/b", "back", &["x"], &["y"], Some(1.0))
        .topic("/x", &["/a/x"], &["/b/x"])
        .topic("/y", &["/b/y"], &["/a/y"])
        .scope_path("/", "x_loop", &["/x"], &["/x"], Some(10.0))
        .done();
    let (input, report) = mapper_input_from_model(&model, &DeriveFacts::default());
    assert!(input.chains.is_empty());
    assert_eq!(report.chains_skipped[0].reason, ChainSkip::Cycle);
    assert_eq!(
        report.chains_skipped[0].cycles,
        vec![vec![s("/a/fwd"), s("/b/back")]]
    );
}

/// `route:` (since v0.3.54). The input reaches the output two ways, as
/// alternatives: a fast path (5 ms) and a slow one (40 ms), each publishing
/// a topic the forwarding path is triggered by (10 ms, no `sync:`). The
/// latest route, the default, is the slow one, 50 ms; the earliest is the
/// fast one, 15 ms, and only its paths are on the derived chain.
#[test]
fn an_earliest_chain_is_judged_and_derived_on_the_route_that_delivers_first() {
    let build = |route: Option<ChainRoute>, sync: bool| {
        let mut model = Model::new(&[("/p", None)])
            .node("/p/fast", "/p", None)
            .node("/p/slow", "/p", None)
            .node("/p/sink", "/p", None)
            .input("/p/fast", "main", &["in"], &["a"], Some(5.0))
            .input("/p/slow", "main", &["in"], &["b"], Some(40.0))
            .input("/p/sink", "fwd", &["a", "b"], &["out"], Some(10.0))
            .topic("/in", &[], &["/p/fast/in", "/p/slow/in"])
            .topic("/p/a", &["/p/fast/a"], &["/p/sink/a"])
            .topic("/p/b", &["/p/slow/b"], &["/p/sink/b"])
            .topic("/p/out", &["/p/sink/out"], &[])
            .scope_path("/p", "in_to_out", &["/in"], &["/p/out"], Some(20.0))
            .done();
        model
            .contracts
            .event_chains
            .get_mut("/p/in_to_out")
            .expect("the chain")
            .route = route;
        if sync {
            model
                .contracts
                .node_paths
                .get_mut("/p/sink/fwd")
                .expect("the join")
                .sync = Some(ros_launch_manifest_model::SyncContract {
                policy: ros_launch_manifest_model::SyncPolicy::Approximate,
                max_interval_ms: Some(50.0),
                timeout_ms: None,
            });
        }
        model
    };
    let total = |model: &SystemModel| {
        let view = view::ModelView::from_model(model);
        let graph = graph::build_global_graph(&view);
        let sg = graph::subgraph_for_scope_path(
            &graph,
            graph::subtree_scopes(&view, "/p"),
            &[s("/in")],
            &[s("/p/out")],
        );
        let route = view.event_chains[0].route;
        graph::critical_path(&sg, route).expect("a route")
    };

    let latest = total(&build(None, false));
    assert_eq!(latest.total_ms, 50.0, "absent is latest");
    assert_eq!(
        total(&build(Some(ChainRoute::Latest), false)).total_ms,
        50.0
    );

    let model = build(Some(ChainRoute::Earliest), false);
    let earliest = total(&model);
    assert_eq!(earliest.total_ms, 15.0);
    assert_eq!(
        earliest.vertices,
        vec![
            (s("/p/fast"), Some(s("main"))),
            (s("/p/sink"), Some(s("fwd")))
        ]
    );
    let chains = resolve_chains(&model, &DeriveFacts::default());
    assert_eq!(
        chains[0].elements,
        vec![segment(&[("/p/fast", "main"), ("/p/sink", "fwd")])]
    );

    // A `sync:` join waits for its matched set: the slow input counts
    // under either reading.
    let synced = total(&build(Some(ChainRoute::Earliest), true));
    assert_eq!(synced.total_ms, 50.0);
}

/// The one event chain of the model, from topic `input` to `output` in scope
/// `/p` (a loop where they are one), routed as `(total_ms, its paths)`.
fn chain_route(model: &SystemModel, input: &str, output: &str) -> (f64, Vec<String>) {
    let view = view::ModelView::from_model(model);
    let graph = graph::build_global_graph(&view);
    let sg = graph::subgraph_for_scope_path(
        &graph,
        graph::subtree_scopes(&view, "/p"),
        &[s(input)],
        &[s(output)],
    );
    let route = view.event_chains[0].route;
    let found = if input == output {
        graph::loop_path(&sg, route)
    } else {
        graph::critical_path(&sg, route)
    }
    .expect("a route");
    let paths = found
        .vertices
        .into_iter()
        .map(|(n, p)| format!("{n}/{}", p.unwrap_or_else(|| s("?"))))
        .collect();
    (found.total_ms, paths)
}

fn with_route(mut model: SystemModel, chain: &str, route: ChainRoute) -> SystemModel {
    model
        .contracts
        .event_chains
        .get_mut(chain)
        .expect("the chain")
        .route = Some(route);
    model
}

/// A loop on `/p/x`: a timer path (100 Hz, 2 ms) publishes it and reads the
/// cached `/p/m`. `/p/x` triggers a fast branch (5 ms) and a slow one (40 ms).
fn branches_into_a_cache(route: ChainRoute, wire: impl Fn(Model) -> Model) -> SystemModel {
    let model = Model::new(&[("/p", None)])
        .node("/p/fast", "/p", None)
        .node("/p/slow", "/p", None)
        .node("/p/loop", "/p", None)
        .input("/p/fast", "main", &["x"], &["a"], Some(5.0))
        .input("/p/slow", "main", &["x"], &["a"], Some(40.0))
        .timer("/p/loop", "tick", 100.0, &["x"], Some(2.0))
        .state_sub("/p/loop/m")
        .topic("/p/x", &["/p/loop/x"], &["/p/fast/x", "/p/slow/x"]);
    let model = wire(model)
        .scope_path("/p", "around", &["/p/x"], &["/p/x"], Some(100.0))
        .done();
    with_route(model, "/p/around", route)
}

/// rlm #71: on an earliest chain the fastest branch does not bound a value
/// that waits in a cache. The slow branch can overwrite the new value with
/// one made from an older input, and the reader finds that one.
#[test]
fn an_earliest_chain_takes_the_slowest_branch_into_a_cache() {
    let direct = branches_into_a_cache(ChainRoute::Earliest, |m| {
        m.topic("/p/m", &["/p/fast/a", "/p/slow/a"], &["/p/loop/m"])
    });
    let (ms, paths) = chain_route(&direct, "/p/x", "/p/x");
    assert_eq!(ms, 52.0, "40 + a period of 10 + 2");
    assert_eq!(paths, ["/p/loop/tick", "/p/slow/main", "/p/loop/tick"]);
}

/// The branches may meet before the cache: a relay (1 ms) without `sync:`
/// runs on both, so its late run overwrites its early one.
#[test]
fn an_earliest_chain_takes_the_slowest_branch_that_met_before_a_cache() {
    let relayed = branches_into_a_cache(ChainRoute::Earliest, |m| {
        m.node("/p/relay", "/p", None)
            .input("/p/relay", "fwd", &["a"], &["m"], Some(1.0))
            .topic("/p/a", &["/p/fast/a", "/p/slow/a"], &["/p/relay/a"])
            .topic("/p/m", &["/p/relay/m"], &["/p/loop/m"])
    });
    let (ms, paths) = chain_route(&relayed, "/p/x", "/p/x");
    assert_eq!(ms, 53.0);
    assert_eq!(
        paths,
        [
            "/p/loop/tick",
            "/p/slow/main",
            "/p/relay/fwd",
            "/p/loop/tick"
        ]
    );
}

/// Two caches do not overwrite each other: a tick uses both values, so the
/// first branch is enough on an earliest chain, and the last counts on a
/// latest one.
#[test]
fn an_earliest_chain_takes_the_fastest_of_two_caches() {
    let two = |route| {
        branches_into_a_cache(route, |m| {
            m.state_sub("/p/loop/m2")
                .topic("/p/m", &["/p/fast/a"], &["/p/loop/m"])
                .topic("/p/m2", &["/p/slow/a"], &["/p/loop/m2"])
        })
    };
    let ms = |route| chain_route(&two(route), "/p/x", "/p/x").0;
    assert_eq!(ms(ChainRoute::Earliest), 17.0);
    assert_eq!(ms(ChainRoute::Latest), 52.0);
}

/// A hop no declared path accounts for may be a read through a cache, so an
/// earliest chain takes the slowest branch there too.
#[test]
fn an_earliest_chain_takes_the_slowest_branch_into_an_unattributed_hop() {
    let model = Model::new(&[("/p", None)])
        .node("/p/fast", "/p", None)
        .node("/p/slow", "/p", None)
        .node("/p/sink", "/p", None)
        .input("/p/fast", "main", &["in"], &["a"], Some(5.0))
        .input("/p/slow", "main", &["in"], &["a"], Some(40.0))
        .timer("/p/sink", "tick", 100.0, &["out"], Some(1.0))
        .topic("/in", &[], &["/p/fast/in", "/p/slow/in"])
        .topic("/p/a", &["/p/fast/a", "/p/slow/a"], &["/p/sink/a"])
        .topic("/p/out", &["/p/sink/out"], &[])
        .scope_path("/p", "c", &["/in"], &["/p/out"], Some(20.0))
        .done();
    let (_, paths) = chain_route(
        &with_route(model, "/p/c", ChainRoute::Earliest),
        "/in",
        "/p/out",
    );
    assert_eq!(paths, ["/p/slow/main", "/p/sink/?"]);
}

/// play_launch issue 0140: an input published inside the scope starts the
/// chain at that publication, so its own link (1 ms) is charged on an
/// earliest chain as on a latest one. The subscriber was a second, free
/// start, and the earliest chain took it: 11 ms.
#[test]
fn an_input_published_in_the_scope_is_charged_its_link_on_either_route() {
    for route in [ChainRoute::Latest, ChainRoute::Earliest] {
        let model = Model::new(&[("/p", None)])
            .node("/p/src", "/p", None)
            .node("/p/sink", "/p", None)
            .timer("/p/src", "tick", 100.0, &["in"], Some(3.0))
            .input("/p/sink", "fwd", &["in"], &["out"], Some(11.0))
            .topic("/p/in", &["/p/src/in"], &["/p/sink/in"])
            .topic("/p/out", &["/p/sink/out"], &[])
            .sub_transport("/p/sink/in", 1.0)
            .scope_path("/p", "c", &["/p/in"], &["/p/out"], Some(20.0))
            .done();
        let (ms, paths) = chain_route(&with_route(model, "/p/c", route), "/p/in", "/p/out");
        assert_eq!(ms, 12.0, "{route:?}");
        assert_eq!(paths, ["/p/src/tick", "/p/sink/fwd"], "{route:?}");
    }
}

/// Register K51 (autoware-contract #144): the shape of Autoware's MRM. A
/// fault reaches a handler, which calls the operator's `operate` service; the
/// operator acts on the request and publishes the command. Each variant
/// differs only in how the operator takes the request.
fn mrm_shape(operator: impl FnOnce(Model) -> Model) -> SystemModel {
    let m = Model::new(&[("/", None)])
        .node("/sensor", "/", None)
        .node("/handler", "/", None)
        .node("/operator", "/", None)
        .timer("/sensor", "tick", 10.0, &["fault"], Some(1.0))
        .input("/handler", "decide", &["fault"], &["operate"], Some(40.0))
        .topic("/fault", &["/sensor/fault"], &["/handler/fault"])
        .topic("/cmd", &["/operator/cmd"], &[])
        .service("/operate", &["/operator/operate"], &["/handler/operate"])
        .scope_path("/", "stop", &["/fault"], &["/cmd"], Some(200.0));
    operator(m).done()
}

/// A request that triggers a handler path is a triggering hop: the route is
/// the sensor's stimulus, then one segment through the handler and the
/// operator's handler, and on an earliest route it beats a slower sampled
/// route to the same output.
#[test]
fn an_earliest_route_crosses_a_request_to_its_handler() {
    let model = mrm_shape(|m| {
        m.input("/operator", "serve", &["operate"], &["cmd"], Some(5.0))
            // A slow alternative: a 1 Hz timer that reads a cached fault.
            .timer("/operator", "slow", 1.0, &["cmd"], Some(5.0))
            .state_sub("/operator/fault_cache")
            .topic(
                "/fault",
                &["/sensor/fault"],
                &["/handler/fault", "/operator/fault_cache"],
            )
            .route("//stop", ChainRoute::Earliest)
    });
    let (input, report) = mapper_input_from_model(&model, &DeriveFacts::default());
    assert!(
        report.chains_skipped.is_empty(),
        "{:?}",
        report.chains_skipped
    );
    assert_eq!(
        input.chains[0].elements,
        vec![
            ChainElement::Boundary {
                node: s("/sensor"),
                path: s("tick"),
                period_ms: 100.0,
                exec_ms: None,
                role: Some(ElementRole::Stimulus),
            },
            segment(&[("/handler", "decide"), ("/operator", "serve")]),
        ]
    );
}

/// A latched request (no path of the operator is triggered by it) is read
/// like a sampled subscription: by default the operator's timer path that
/// states no `reads:`, a boundary charged its period; and the same when the
/// path names the server in `reads:`. Both attributions give one route.
#[test]
fn a_latched_request_is_read_by_default_and_by_reads() {
    let expected = vec![
        ChainElement::Boundary {
            node: s("/sensor"),
            path: s("tick"),
            period_ms: 100.0,
            exec_ms: None,
            role: Some(ElementRole::Stimulus),
        },
        segment(&[("/handler", "decide")]),
        ChainElement::Boundary {
            node: s("/operator"),
            path: s("on_timer"),
            period_ms: 1000.0 / 30.0,
            exec_ms: None,
            role: None,
        },
    ];
    let by_default = mrm_shape(|m| m.timer("/operator", "on_timer", 30.0, &["cmd"], Some(5.0)));
    let stated = mrm_shape(|m| {
        m.timer("/operator", "on_timer", 30.0, &["cmd"], Some(5.0))
            .reads("/operator", "on_timer", &["operate"])
    });
    for model in [by_default, stated] {
        let (input, report) = mapper_input_from_model(&model, &DeriveFacts::default());
        assert!(
            report.chains_skipped.is_empty(),
            "{:?}",
            report.chains_skipped
        );
        assert_eq!(input.chains[0].elements, expected);
    }
}

/// A latched request no path reads (the operator's only timer path states
/// `reads: []`) is no hop: the chain has no route, never a guessed one.
#[test]
fn a_latched_request_no_path_reads_is_no_route() {
    let model = mrm_shape(|m| {
        m.timer("/operator", "on_timer", 30.0, &["cmd"], Some(5.0))
            .reads("/operator", "on_timer", &[])
    });
    let (input, report) = mapper_input_from_model(&model, &DeriveFacts::default());
    assert!(input.chains.is_empty());
    assert_eq!(report.chains_skipped.len(), 1);
    assert_eq!(report.chains_skipped[0].reason, ChainSkip::NoRoute);
}

/// The response returns to the client only where a path of the client is
/// triggered by it: with such a callback, a chain to what it publishes
/// routes through the handler and back; without one, it has no route.
#[test]
fn a_response_returns_only_to_a_waiting_callback() {
    let model = |waits: bool| {
        let m = mrm_shape(|m| {
            let m = m
                .input("/operator", "serve", &["operate"], &["cmd"], Some(5.0))
                .topic("/ack", &["/handler/ack"], &[]);
            if waits {
                m.input("/handler", "done", &["operate"], &["ack"], Some(1.0))
            } else {
                m.timer("/handler", "done", 1.0, &["ack"], Some(1.0))
                    .reads("/handler", "done", &[])
            }
        });
        let mut m = m;
        m.contracts.event_chains.insert(
            s("//acked"),
            PathContract {
                input: vec![s("/fault")],
                output: vec![s("/ack")],
                max_latency_ms: Some(200.0),
                ..Default::default()
            },
        );
        m
    };
    let (input, report) = mapper_input_from_model(&model(true), &DeriveFacts::default());
    assert!(
        input.chains.iter().any(|c| c.name.ends_with("acked")),
        "{:?} {:?}",
        input.chains,
        report.chains_skipped
    );
    let (_, report) = mapper_input_from_model(&model(false), &DeriveFacts::default());
    assert!(
        report
            .chains_skipped
            .iter()
            .any(|c| c.scope_path.ends_with("acked") && c.reason == ChainSkip::NoRoute),
        "{:?}",
        report.chains_skipped
    );
}

/// Register K56, Autoware's MRM shape (rlm #130): the handler publishes
/// `mrm_state`, which the gate's `forward_auto` reads (sampled) only to
/// choose between the auto command and its stored `emergency_cmd`; the stop
/// itself comes through the operate request, the operator's timer and the
/// gate's `forward_emergency`, which `emergency_cmd` triggers. Without
/// `selects` the earliest route is the false one through `forward_auto`
/// (a 100 Hz release beats the operator's 30 Hz); with it, that read carries
/// no content, and the route goes through the operator.
#[test]
fn a_selector_read_carries_no_route() {
    let model = |selector: bool| {
        let m = Model::new(&[("/", None)])
            .node("/sensor", "/", None)
            .node("/handler", "/", None)
            .node("/operator", "/", None)
            .node("/planner", "/", None)
            .node("/gate", "/", None)
            .timer("/sensor", "tick", 10.0, &["fault"], Some(1.0))
            .input(
                "/handler",
                "decide",
                &["fault"],
                &["operate", "mrm_state"],
                Some(40.0),
            )
            .timer("/operator", "on_timer", 30.0, &["emergency_cmd"], Some(5.0))
            .timer("/planner", "plan", 100.0, &["auto_cmd"], Some(1.0))
            .input(
                "/gate",
                "forward_auto",
                &["auto_cmd"],
                &["control_cmd"],
                Some(1.0),
            )
            .input(
                "/gate",
                "forward_emergency",
                &["emergency_cmd"],
                &["control_cmd"],
                Some(1.0),
            )
            .state_sub("/gate/mrm_state")
            .topic("/fault", &["/sensor/fault"], &["/handler/fault"])
            .topic("/mrm_state", &["/handler/mrm_state"], &["/gate/mrm_state"])
            .topic("/auto", &["/planner/auto_cmd"], &["/gate/auto_cmd"])
            .topic(
                "/emergency",
                &["/operator/emergency_cmd"],
                &["/gate/emergency_cmd"],
            )
            .topic("/control", &["/gate/control_cmd"], &[])
            .service("/operate", &["/operator/operate"], &["/handler/operate"])
            .scope_path("/", "stop", &["/fault"], &["/control"], Some(300.0))
            .route("//stop", ChainRoute::Earliest);
        let m = if selector {
            m.selector_reads("/gate", "forward_auto", &["mrm_state"])
        } else {
            m.reads("/gate", "forward_auto", &["mrm_state"])
        };
        m.done()
    };
    let route = |selector: bool| {
        let (input, report) = mapper_input_from_model(&model(selector), &DeriveFacts::default());
        assert!(
            report.chains_skipped.is_empty(),
            "{:?}",
            report.chains_skipped
        );
        format!("{:?}", input.chains[0].elements)
    };
    let false_route = route(false);
    assert!(false_route.contains("forward_auto"), "{false_route}");
    assert!(!false_route.contains("on_timer"), "{false_route}");
    let true_route = route(true);
    assert!(true_route.contains("on_timer"), "{true_route}");
    assert!(true_route.contains("forward_emergency"), "{true_route}");
    assert!(!true_route.contains("forward_auto"), "{true_route}");
}
