//! Values read from the launch tree (play_launch phase 94): the grammar,
//! every parse-time refusal, and the two passes.

use ros_launch_manifest_types::{
    OptBound, Trigger, parse_manifest_str,
    values::{Lookup, ParamNode, Read, ReadKind, RefAt, resolve_manifest_str},
};

fn err(src: &str) -> String {
    parse_manifest_str(src).unwrap_err().to_string()
}

/// A value with no reference is the literal it always was: same bound, no
/// expression kept.
#[test]
fn a_literal_parses_as_before() {
    let m = parse_manifest_str(
        "nodes:\n  n:\n    sub:\n      a: { max_outage: 500ms, min_rate: 10Hz }\n      \
         b: { max_outage: { duration: 500ms, source: requirement } }\n",
    )
    .unwrap();
    assert!(m.value_refs.is_empty());
    assert!(m.lets.is_empty());
    assert_eq!(m.nodes["n"].subscribers["a"].max_outage.ms(), Some(500.0));
    assert_eq!(m.nodes["n"].subscribers["a"].min_rate_hz.hz(), Some(10.0));
    assert_eq!(m.nodes["n"].subscribers["b"].max_outage.ms(), Some(500.0));
}

/// Without a launch tree a reference is unknown: the key is absent, the
/// expression is kept with its path and node.
#[test]
fn a_reference_alone_is_unknown() {
    let m = parse_manifest_str(
        "nodes:\n  n:\n    pub:\n      o: { min_rate: $(param rate) Hz }\n    \
         sub:\n      i: { max_outage: { duration: $(param t) s, param: t } }\n    \
         paths:\n      p:\n        trigger: { timer: { rate: $(param rate) Hz } }\n        \
         output: [o]\n",
    )
    .unwrap();
    let n = &m.nodes["n"];
    assert!(n.publishers["o"].min_rate_hz.is_none());
    assert!(n.subscribers["i"].max_outage.is_none());
    // An unknown rate is an unknown trigger, never a guessed timer.
    assert!(n.paths["p"].trigger.is_none());
    let paths: Vec<&str> = m.value_refs.iter().map(|r| r.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "nodes.n.pub.o.min_rate",
            "nodes.n.sub.i.max_outage.duration",
            "nodes.n.paths.p.trigger.timer.rate",
        ]
    );
    assert!(m.value_refs.iter().all(|r| r.node.as_deref() == Some("n")));
    assert_eq!(m.value_refs[1].key(), "max_outage");
}

/// A `let:` of literals evaluates without a launch tree, and a value that
/// reads it is put in place, carrying its provenance.
#[test]
fn let_of_literals_evaluates_in_place() {
    let m = parse_manifest_str(
        "let:\n  odd: 8.33 m/s\n  ftti: 500ms\n  twice: $(let ftti) * 2\n\
         hazards:\n  h: { monitors: [/a], ftti: $(let twice), fdti: $(let ftti) / 5 }\n\
         modes:\n  m: { requires: [/a], dwell: { min: $(let ftti), param: n.t } }\n",
    )
    .unwrap();
    assert_eq!(m.lets.len(), 3);
    assert_eq!(m.hazards["h"].ftti.ms(), Some(1000.0));
    assert_eq!(m.hazards["h"].detection.ms(), Some(100.0));
    let w = m.modes["m"].min_dwell.as_ref().unwrap();
    assert_eq!(w.ms(), Some(500.0));
    assert!(w.param.is_some());
    let r = m
        .value_refs
        .iter()
        .find(|r| r.path == "hazards.h.ftti")
        .unwrap();
    let reads = &r.resolved.as_ref().unwrap().reads;
    assert!(matches!(&reads[0].kind, ReadKind::Let { name } if name == "twice"));
}

#[test]
fn every_parse_time_refusal() {
    for (src, needle) in [
        // A reference without a unit.
        (
            "nodes:\n  n:\n    sub:\n      i: { max_outage: $(param t) }\n",
            "`$(param t)` needs a unit",
        ),
        // A unit that is not one.
        (
            "nodes:\n  n:\n    sub:\n      i: { max_outage: $(param t) sec }\n",
            "`sec` is not a unit",
        ),
        // A malformed reference.
        (
            "nodes:\n  n:\n    sub:\n      i: { max_outage: $(param) s }\n",
            "malformed",
        ),
        (
            "nodes:\n  n:\n    sub:\n      i: { max_outage: $(env T) s }\n",
            "`$(env …)` is not read",
        ),
        // A `$(let)` naming nothing.
        (
            "nodes:\n  n:\n    sub:\n      i: { max_outage: $(let nope) }\n",
            "names no earlier entry",
        ),
        // A forward reference, and a cycle.
        ("let:\n  a: $(let b) * 2\n  b: 1 s\n", "declared after it"),
        ("let:\n  a: $(let a)\n", "reads itself"),
        ("let:\n  a: $(let b)\n  b: $(let a)\n", "declared after it"),
        // A `let:` entry reading a parameter without a unit.
        ("let:\n  a: $(param x)\n", "needs a unit"),
        // `let:` belongs to the file.
        (
            "includes:\n  c:\n    let:\n      a: 1 s\n",
            "`let:` is the contract file's",
        ),
        // `source:` beside a reference, in each braces form.
        (
            "nodes:\n  n:\n    sub:\n      i: { max_outage: { duration: $(param t) s, source: requirement } }\n",
            "source-on-reference",
        ),
        (
            "modes:\n  m: { requires: [/a], dwell: { min: $(param n t) s, source: requirement } }\n",
            "source-on-reference",
        ),
        (
            "nodes:\n  n:\n    pub:\n      o: {}\n    paths:\n      p:\n        trigger: { timer: { rate: { value: $(param r) Hz, source: allocated } } }\n        output: [o]\n",
            "source-on-reference",
        ),
        // A default that is not a number for a number type.
        (
            "nodes:\n  n:\n    params:\n      r: { type: double, default: fast }\n",
            "`fast` is not a number",
        ),
    ] {
        let e = err(src);
        assert!(e.contains(needle), "{src}\n-> {e}");
    }
}

/// `params.<p>.default` parses.
#[test]
fn a_parameter_default_parses() {
    let m =
        parse_manifest_str("nodes:\n  n:\n    params:\n      r: { type: double, default: 2.5 }\n")
            .unwrap();
    let p = &m.nodes["n"].params.as_ref().unwrap()["r"];
    assert_eq!(p.default.as_deref(), Some("2.5"));
}

/// A count takes a reference without a unit.
#[test]
fn a_count_takes_a_bare_reference() {
    let m = parse_manifest_str(
        "links:\n  l: { max_transport: 1ms, loss: { max: $(param n k), in: 10 } }\n",
    )
    .unwrap();
    assert_eq!(m.value_refs[0].path, "links.l.loss.max");
}

struct Tree;

impl Lookup for Tree {
    fn param(&self, _: &RefAt, node: &ParamNode, name: &str) -> Read {
        match (node, name) {
            (ParamNode::Here(Some(n)), "rate_hz") if n == "lidar" => Read::Value {
                raw: 100.0,
                at: "bringup.launch.xml".into(),
                node: Some("/safety/lidar".into()),
            },
            (ParamNode::Here(Some(n)), "watchdog_ms") if n == "det" => Read::Value {
                raw: 100.0,
                at: "bringup.launch.xml".into(),
                node: Some("/safety/det".into()),
            },
            _ => Read::Unknown,
        }
    }
    fn var(&self, _: &RefAt, name: &str, _: Option<&str>) -> Read {
        match name {
            "lidar_hz" => Read::Value {
                raw: 100.0,
                at: "command line".into(),
                node: None,
            },
            _ => Read::Unknown,
        }
    }
}

/// The two passes: the values the lookup gives are put in place, a `ms`
/// parameter is read in `ms`, and a timer read from the launch tree is a
/// timer again.
#[test]
fn the_launch_tree_fills_the_values() {
    let src = "let:\n  lidar_rate: $(var lidar_hz) Hz\n\
               nodes:\n  lidar:\n    pub:\n      scan: { min_rate: $(let lidar_rate) }\n    \
               paths:\n      sample:\n        trigger: { timer: { rate: $(param rate_hz) Hz } }\n        \
               output: [scan]\n  \
               det:\n    sub:\n      scan:\n        min_rate: $(let lidar_rate)\n        \
               qos: { liveliness: manual_by_topic, lease_duration: $(param watchdog_ms) ms }\n        \
               max_outage: 3 / $(let lidar_rate)\n";
    let (pr, res) = resolve_manifest_str(src, &Tree).unwrap();
    assert!(res.errors.is_empty(), "{:?}", res.errors);
    let m = pr.manifest;
    assert!(matches!(
        m.nodes["lidar"].paths["sample"].trigger,
        Some(Trigger::Timer { rate_hz, .. }) if rate_hz == 100.0
    ));
    let det = &m.nodes["det"].subscribers["scan"];
    assert_eq!(det.min_rate_hz.hz(), Some(100.0));
    assert_eq!(det.max_outage.ms(), Some(30.0));
    assert_eq!(
        det.qos
            .as_ref()
            .unwrap()
            .lease_duration
            .unwrap()
            .as_millis_f64(),
        100.0
    );
    let lease = m
        .value_refs
        .iter()
        .find(|r| r.path == "nodes.det.sub.scan.qos.lease_duration")
        .unwrap();
    let reads = &lease.resolved.as_ref().unwrap().reads;
    assert_eq!(reads[0].written, "$(param watchdog_ms) ms");
    assert_eq!(reads[0].value, "100 ms");
    assert!(matches!(&reads[0].kind, ReadKind::Param { node, name }
        if node == "/safety/det" && name == "watchdog_ms"));
}

/// A count read without a unit is dimensionless, so a count over a
/// frequency is a duration (Autoware's `extend_state_step /
/// predict_frequency`): accepted, and evaluated in seconds.
#[test]
fn a_dimensionless_reference_forms_a_duration() {
    let src =
        "nodes:\n  n:\n    sub:\n      i: { max_outage: $(param steps) / ($(param freq) Hz) }\n";
    let m = parse_manifest_str(src).unwrap();
    assert_eq!(m.value_refs[0].path, "nodes.n.sub.i.max_outage");
    struct T;
    impl Lookup for T {
        fn param(&self, _: &RefAt, _: &ParamNode, name: &str) -> Read {
            match name {
                "steps" => Read::Value {
                    raw: 50.0,
                    at: "x".into(),
                    node: None,
                },
                "freq" => Read::Value {
                    raw: 50.0,
                    at: "x".into(),
                    node: None,
                },
                _ => Read::Unknown,
            }
        }
        fn var(&self, _: &RefAt, _: &str, _: Option<&str>) -> Read {
            Read::Unknown
        }
    }
    let (pr, res) = resolve_manifest_str(src, &T).unwrap();
    assert!(res.errors.is_empty(), "{:?}", res.errors);
    assert_eq!(
        pr.manifest.nodes["n"].subscribers["i"].max_outage.ms(),
        Some(1000.0)
    );
}

/// A `let:` entry may read a count without a unit where the entry gives
/// the value its dimension; one that stays dimensionless is refused.
#[test]
fn a_let_entry_reads_a_count_where_it_gets_a_dimension() {
    let m = parse_manifest_str(
        "let:\n  horizon: $(param n steps) / ($(param n freq) Hz)\n\
         nodes:\n  n:\n    sub:\n      i: { max_outage: $(let horizon) }\n",
    )
    .unwrap();
    assert_eq!(m.lets.len(), 1);
    for src in ["let:\n  a: $(param x) * 2\n", "let:\n  a: 3 / $(param f)\n"] {
        assert!(err(src).contains("needs a unit"), "{src}");
    }
}

/// `sync.max_interval` and `sync.timeout` read from the launch tree are
/// written: unknown until resolved, never "required".
#[test]
fn a_sync_window_read_from_the_launch_tree_is_written() {
    for src in [
        "nodes:\n  n:\n    sub:\n      a: {}\n      b: {}\n    pub:\n      o: {}\n    paths:\n      p:\n        trigger: { input: [a, b] }\n        output: [o]\n        sync: { policy: approximate, max_interval: $(param w) s }\n",
        "nodes:\n  n:\n    sub:\n      a: {}\n      b: {}\n    pub:\n      o: {}\n    paths:\n      p:\n        trigger: { input: [a, b] }\n        output: [o]\n        sync: { policy: timeout_any, timeout: $(param w) s }\n",
    ] {
        let m = parse_manifest_str(src).unwrap_or_else(|e| panic!("{src}\n-> {e}"));
        assert_eq!(m.value_refs.len(), 1, "{src}");
    }
}

/// A settle's duration read from the launch tree (v0.3.46): the braces
/// form and the bare form parse, unknown until resolved, and a Velocity /
/// Acceleration quotient is a Time put in place by the second pass.
#[test]
fn a_settle_read_from_the_launch_tree_is_written() {
    let head = "let:\n  odd_speed: $(param n max_vel) m/s\n  \
                gate_decel: 0 m/s^2 - $(param n emergency_acceleration) m/s^2\n\
                nodes:\n  n:\n    pub:\n      o: {}\n    paths:\n      p:\n        \
                output: [o]\n        safe_state:\n          emits: o\n          settle: ";
    struct T;
    impl Lookup for T {
        fn param(&self, _: &RefAt, _: &ParamNode, name: &str) -> Read {
            let raw = match name {
                "max_vel" => 10.0,
                "emergency_acceleration" => -2.5,
                _ => return Read::Unknown,
            };
            Read::Value {
                raw,
                at: "x".into(),
                node: None,
            }
        }
        fn var(&self, _: &RefAt, _: &str, _: Option<&str>) -> Read {
            Read::Unknown
        }
    }
    for (settle, path, ms) in [
        (
            "{ duration: $(let odd_speed) / $(let gate_decel), response: 100ms }",
            "nodes.n.paths.p.safe_state.settle.duration",
            4100.0,
        ),
        (
            "$(let odd_speed) / $(let gate_decel)",
            "nodes.n.paths.p.safe_state.settle",
            4000.0,
        ),
    ] {
        let src = format!("{head}{settle}\n");
        let m = parse_manifest_str(&src).unwrap_or_else(|e| panic!("{settle}\n-> {e}"));
        let ss = m.nodes["n"].paths["p"].safe_state.as_ref().unwrap();
        assert!(ss.settle.is_none(), "unknown without a launch tree");
        assert_eq!(m.value_refs.len(), 1, "{settle}");
        assert_eq!(m.value_refs[0].path, path);
        let (pr, res) = resolve_manifest_str(&src, &T).unwrap();
        assert!(res.errors.is_empty(), "{:?}", res.errors);
        let ss = pr.manifest.nodes["n"].paths["p"]
            .safe_state
            .clone()
            .unwrap();
        assert_eq!(ss.written_settle_ms(), Some(ms), "{settle}");
        assert!(pr.manifest.value_refs[0].resolved.is_some());
    }
    // `source:` beside a read duration is the reference refusal.
    let e = err(&format!(
        "{head}{{ duration: $(let odd_speed) / $(let gate_decel), source: measured }}\n"
    ));
    assert!(e.contains("source-on-reference"), "{e}");
    // A settle that reads a Velocity alone is the wrong dimension.
    let (_, res) =
        resolve_manifest_str(&format!("{head}{{ duration: $(let odd_speed) }}\n"), &T).unwrap();
    assert!(
        res.errors.iter().any(|e| e.code == "param-dimension"),
        "{:?}",
        res.errors
    );
}

/// v0.3.53: a link's `max_transport` takes a reference wherever a literal
/// duration goes. Alone it is unknown (the link stands, with no number);
/// the launch tree's value is put in place and reaches the subscriber that
/// names the link. A link with no `max_transport` at all is still refused.
#[test]
fn a_link_bound_reads_the_launch_tree() {
    struct Hop;
    impl Lookup for Hop {
        fn param(&self, _: &RefAt, _: &ParamNode, _: &str) -> Read {
            Read::Unknown
        }
        fn var(&self, _: &RefAt, name: &str, _: Option<&str>) -> Read {
            match name {
                "hop_same_host" => Read::Value {
                    raw: 10.0,
                    at: "command line".into(),
                    node: None,
                },
                _ => Read::Unknown,
            }
        }
    }
    for written in [
        "$(var hop_same_host) ms",
        "{ duration: $(var hop_same_host) ms }",
    ] {
        let src = format!(
            "links:\n  l: {{ max_transport: {written} }}\n\
             nodes:\n  s:\n    sub:\n      a: {{ link: l }}\n"
        );
        let m = parse_manifest_str(&src).unwrap_or_else(|e| panic!("{written}: {e}"));
        assert!(m.links["l"].max_transport.is_none(), "{written}");
        assert!(m.nodes["s"].subscribers["a"].max_transport.is_none());
        let (pr, res) = resolve_manifest_str(&src, &Hop).unwrap();
        assert!(res.errors.is_empty(), "{:?}", res.errors);
        let m = pr.manifest;
        assert_eq!(m.links["l"].max_transport.ms(), Some(10.0), "{written}");
        assert_eq!(m.nodes["s"].subscribers["a"].max_transport.ms(), Some(10.0));
        let r = &m.value_refs[0];
        assert!(r.path.starts_with("links.l.max_transport"), "{}", r.path);
        assert!(matches!(&r.resolved.as_ref().unwrap().reads[0].kind,
            ReadKind::Var { name } if name == "hop_same_host"));
    }
    assert!(err("links:\n  l: { clock: synced }\n").contains("required"));
    // `source:` beside a reference is still refused: the reference is the source.
    assert!(
        err("links:\n  l: { max_transport: { duration: $(var h) ms, source: requirement } }\n")
            .contains("source-on-reference")
    );
}

/// v0.3.53: a `let:` entry is evaluated lazily. One the launch tree cannot
/// answer is an error only where a value reads it, directly or through
/// another entry; `errors_where` keeps it only when such a value is read.
#[test]
fn a_let_is_an_error_only_where_a_value_reads_it() {
    struct NoNode;
    impl Lookup for NoNode {
        fn param(&self, _: &RefAt, _: &ParamNode, _: &str) -> Read {
            Read::Error {
                code: "param-node-unknown",
                message: "the launch tree starts no node /lidar".into(),
            }
        }
        fn var(&self, _: &RefAt, _: &str, _: Option<&str>) -> Read {
            Read::Unknown
        }
    }
    let lets = "let:\n  scan: 60 s / $(param /lidar rotation_speed)\n  age: $(let scan) + 50ms\n";
    // Read by nothing: no error, the entries are unknown.
    let (_, res) = resolve_manifest_str(lets, &NoNode).unwrap();
    assert!(res.errors.is_empty(), "{:?}", res.errors);
    assert!(res.unknown.contains(&"let.scan".to_string()));
    // Read through `age` by one chain: the error is the entry's, and kept
    // only while that chain is read.
    let src = format!(
        "{lets}event_chains:\n  c:\n    trigger: {{ input: [/a] }}\n    output: [/b]\n    \
         max_latency: $(let age)\n"
    );
    let (pr, res) = resolve_manifest_str(&src, &NoNode).unwrap();
    assert_eq!(res.errors.len(), 1, "{:?}", res.errors);
    assert_eq!(res.errors[0].path, "let.scan");
    assert_eq!(res.errors[0].code, "param-node-unknown");
    assert_eq!(
        res.let_readers["let.scan"],
        ["event_chains.c.max_latency".to_string()]
    );
    assert_eq!(res.errors_where(&|_| true).len(), 1);
    assert!(
        res.errors_where(&|p| !p.starts_with("event_chains.c"))
            .is_empty()
    );
    // A value written for a key this crate does not type reads the error
    // of the entry it uses.
    let e = pr
        .manifest
        .evaluate_text(
            "$(let age)",
            "x",
            ros_launch_manifest_types::values::TIME,
            None,
            &NoNode,
        )
        .unwrap_err();
    assert_eq!(e.code, "param-node-unknown");
}
