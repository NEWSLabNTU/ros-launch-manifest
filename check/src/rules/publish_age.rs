//! Rules of a subscriber's publish age (since v0.3.55, rlm #23), over one
//! manifest.
//!
//! The walk is `ros_launch_manifest_types::publish_age`, written once: this
//! module fills its [`Graph`] from a manifest, and
//! `ros_launch_manifest_derive::publish_ages` fills one from a resolved
//! `SystemModel`, the whole launch tree, where a subscriber whose topic a
//! remap binds (an EKF's IMU, to a driver in another manifest) is judged.
//! See that module for how the age is composed.
//!
//! The rules:
//!
//! - `publish-age-unbounded` (warning): a fact the bound needs is not
//!   stated; each is named, by its contract path.
//! - `publish-age-exceeds` (warning): the composed bound is past the
//!   requirement. Exactly equal meets it.
//! - `source-latency-forwarder` (error): `source_latency` on a publisher
//!   whose producing paths all copy an input's stamp, where no age starts.
//!
//! A publisher declared in another manifest makes the bound unknown here:
//! no `publish-age-exceeds` is reported, since the launch tree's model is
//! where the bound is judged. A missing fact this manifest could state is
//! still reported, even beside such a publisher.

use super::{ValidationRule, endpoint_topic::topic_for_sub};
use crate::{CheckContext, graph::DataflowGraph};
use ros_launch_manifest_types::{
    EffectiveTrigger, ExternalSide, Manifest, NodeDecl, OptBound,
    publish_age::{
        Graph, Input, Missing, Producer, Producing, PublishAge, Publisher, Topic,
        unset_configurations,
    },
};

pub use ros_launch_manifest_types::publish_age::judge;

/// How a path of `node` fires, for the walk.
fn producing(
    manifest: &Manifest,
    n: &str,
    node: &NodeDecl,
    trigger: EffectiveTrigger,
) -> Producing {
    match trigger {
        EffectiveTrigger::Timer { .. } => Producing::Timer,
        EffectiveTrigger::Once => Producing::Once,
        // A QoS event or E2E verdict path stamps its own output, at times
        // nothing bounds (register K54; e2e_verdict since v0.3.70).
        EffectiveTrigger::Aperiodic
        | EffectiveTrigger::Event { .. }
        | EffectiveTrigger::E2eVerdict(_) => Producing::Aperiodic,
        EffectiveTrigger::Unclassified => Producing::Unclassified,
        EffectiveTrigger::Input(eps) => Producing::Input(
            eps.iter()
                .map(|s| {
                    let props = node.subscribers.get(s.as_str());
                    Input {
                        sub: format!("nodes.{n}.sub.{s}"),
                        topic: topic_for_sub(manifest, n, s).map(|(t, _)| t.to_string()),
                        hop_ms: props
                            .and_then(|p| p.max_latency.ms().or_else(|| p.max_transport.ms())),
                        sampled: props.is_some_and(|p| p.state == Some(true)),
                    }
                })
                .collect(),
        ),
    }
}

/// The walk's graph over one manifest. Publishers are keyed by their
/// `node/endpoint` reference; one the manifest does not declare is left
/// out, so the walk reads it as unknown.
pub fn graph_of(manifest: &Manifest) -> Graph {
    let mut g = Graph::default();
    // A value read from the launch tree (since v0.3.56) that has none here:
    // unknown, not a missing fact.
    let read = |path: &str| {
        manifest
            .value_refs
            .iter()
            .any(|r| r.path == path || r.path.strip_suffix(".duration") == Some(path))
    };
    // Since v0.3.57: the configurations no launch file sets that left it so.
    let unset = |path: &str| {
        manifest
            .value_refs
            .iter()
            .filter(|r| r.path == path || r.path.strip_suffix(".duration") == Some(path))
            .flat_map(|r| r.unset.iter().cloned())
            .collect::<Vec<_>>()
    };
    for (n, node) in &manifest.nodes {
        for (e, props) in &node.publishers {
            let producers = node
                .paths
                .iter()
                .filter(|(_, p)| p.output.iter().any(|o| o == e))
                .map(|(pname, p)| Producer {
                    path: format!("nodes.{n}.paths.{pname}"),
                    producing: producing(manifest, n, node, p.effective_trigger()),
                    max_latency_ms: p.max_latency.ms(),
                })
                .collect();
            g.publishers.insert(
                format!("{n}/{e}"),
                Publisher {
                    name: format!("nodes.{n}.pub.{e}"),
                    source_latency_ms: props.source_latency.ms(),
                    source_latency_unknown: read(&format!("nodes.{n}.pub.{e}.source_latency")),
                    producers,
                },
            );
        }
    }
    for (t, topic) in &manifest.topics {
        g.topics.insert(
            t.clone(),
            Topic {
                publishers: topic.publishers.clone(),
                external_pub: matches!(
                    topic.external,
                    Some(ExternalSide::Pub | ExternalSide::Both)
                ),
                external_source_latency_ms: topic.source_latency.ms(),
                external_source_latency_unknown: read(&format!(
                    "topics.{t}.external.source_latency"
                )),
                external_source_latency_unset: unset(&format!(
                    "topics.{t}.external.source_latency"
                )),
            },
        );
    }
    g
}

/// A missing fact, as the contract path that would state it.
fn contract_path(m: &Missing) -> String {
    match m {
        Missing::SourceLatency(p) => format!("`{p}.source_latency`"),
        Missing::PathLatency(p) | Missing::HopLatency(p) => format!("`{p}.max_latency`"),
        Missing::Trigger(p) => format!("`{p}.trigger`"),
        Missing::ExternalSourceLatency(t) => format!("`topics.{t}.external.source_latency`"),
        Missing::ExternalSourceLatencyUnset(t, names) => format!(
            "`topics.{t}.external.source_latency` (it reads {}, which no launch file sets)",
            unset_configurations(names)
        ),
        Missing::Cycle(t) => format!(
            "an origin on the cycle through topic '{t}' (every path on it copies its input's \
             stamp)"
        ),
    }
}

/// Every subscriber stating `max_publish_age` and bound to a topic here,
/// with its requirement and the composed publish age of its topic.
fn judged(manifest: &Manifest) -> Vec<(String, String, String, f64, PublishAge)> {
    let graph = graph_of(manifest);
    let mut walk = graph.walker();
    let mut out = Vec::new();
    for (n, node) in &manifest.nodes {
        for (e, props) in &node.subscribers {
            let Some(required) = props.max_publish_age.ms() else {
                continue;
            };
            let Some((tname, _)) = topic_for_sub(manifest, n, e) else {
                continue; // bound to no topic here: the launch tree binds it
            };
            let age = walk.publish_age(tname);
            out.push((n.clone(), e.clone(), tname.to_string(), required, age));
        }
    }
    out
}

pub struct PublishAgeExceedsRule;

impl ValidationRule for PublishAgeExceedsRule {
    fn id(&self) -> &str {
        "publish-age-exceeds"
    }

    fn check(&self, manifest: &Manifest, _graph: &DataflowGraph, ctx: &mut CheckContext) {
        for (n, e, tname, required, age) in judged(manifest) {
            let PublishAge::Bounded(bound) = age else {
                continue;
            };
            if let Some(tail) = judge(required, bound) {
                ctx.warning(
                    self.id(),
                    &format!("nodes.{n}.sub.{e}.max_publish_age"),
                    format!(
                        "subscriber '{n}/{e}' takes topic '{tname}', whose samples {tail}. The \
                         bound is composed from the stated budgets upstream, from where each \
                         sample's stamp starts. Tighten a source's `source_latency` or a hop's \
                         budget, or relax the requirement"
                    ),
                );
            }
        }
    }
}

pub struct PublishAgeUnboundedRule;

impl ValidationRule for PublishAgeUnboundedRule {
    fn id(&self) -> &str {
        "publish-age-unbounded"
    }

    fn check(&self, manifest: &Manifest, _graph: &DataflowGraph, ctx: &mut CheckContext) {
        for (n, e, tname, required, age) in judged(manifest) {
            let PublishAge::Unbounded(facts) = age else {
                continue;
            };
            let named: Vec<String> = facts.iter().map(contract_path).collect();
            ctx.warning(
                self.id(),
                &format!("nodes.{n}.sub.{e}.max_publish_age"),
                format!(
                    "subscriber '{n}/{e}' requires samples of topic '{tname}' to be at most \
                     {required}ms old when published (`max_publish_age`), but their age has no \
                     bound until these are stated: {}",
                    named.join(", ")
                ),
            );
        }
    }
}

pub struct SourceLatencyForwarderRule;

impl ValidationRule for SourceLatencyForwarderRule {
    fn id(&self) -> &str {
        "source-latency-forwarder"
    }

    fn check(&self, manifest: &Manifest, _graph: &DataflowGraph, ctx: &mut CheckContext) {
        let graph = graph_of(manifest);
        for (n, node) in &manifest.nodes {
            for e in node.publishers.keys() {
                let Some(p) = graph.publishers.get(&format!("{n}/{e}")) else {
                    continue;
                };
                if p.source_latency_ms.is_none() && !p.source_latency_unknown {
                    continue;
                }
                if !p.producers.is_empty() && p.producers.iter().all(|x| x.producing.forwards()) {
                    ctx.error(
                        self.id(),
                        &format!("nodes.{n}.pub.{e}.source_latency"),
                        format!(
                            "publisher '{n}/{e}' states `source_latency`, but every path \
                             producing it is triggered by an input and copies that input's \
                             stamp: the age of its samples starts upstream, not here. State \
                             the fact on the publisher where the stamp starts, and this \
                             path's take-to-publish time as its `max_latency`"
                        ),
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run_checks;
    use ros_launch_manifest_types::parse_manifest_str;

    /// An EKF whose IMU input is bound to a driver's topic: the driver
    /// states SL, the EKF requires REQ. A relay sits between them.
    const EKF: &str = "nodes:\n  imu_driver:\n    pub: { data: { SL } }\n    paths: { read: { trigger: aperiodic, output: [data] } }\n  relay:\n    sub: { in: { max_latency: 2ms } }\n    pub: { out: {} }\n    paths: { fwd: { trigger: { input: [in] }, output: [out], max_latency: 3ms } }\n  ekf:\n    sub: { imu: { max_publish_age: REQ, max_latency: 5ms, max_outage: 15ms } }\ntopics:\n  /sensing/imu/data: { type: sensor_msgs/msg/Imu, pub: [imu_driver/data], sub: [relay/in] }\n  /sensing/imu/relayed: { type: sensor_msgs/msg/Imu, pub: [relay/out], sub: [ekf/imu] }\n";

    fn findings(sl: &str, req: &str) -> Vec<(String, String)> {
        let m = parse_manifest_str(&EKF.replace("SL", sl).replace("REQ", req)).unwrap();
        run_checks(&m)
            .diagnostics
            .into_iter()
            .filter(|d| d.rule_id.starts_with("publish-age") || d.rule_id.starts_with("source-"))
            .map(|d| (d.rule_id, d.message))
            .collect()
    }

    /// 2 (source) + 2 (hop) + 3 (relay) = 7 ms; exactly equal meets it.
    #[test]
    fn a_publish_age_composes_from_the_source_through_a_forwarder() {
        assert!(findings("source_latency: 2ms", "7ms").is_empty());
        let f = findings("source_latency: 2ms", "6ms");
        assert_eq!(f.len(), 1, "{f:?}");
        assert_eq!(f[0].0, "publish-age-exceeds");
        assert!(f[0].1.contains("7ms") && f[0].1.contains("6ms"), "{f:?}");
        assert_eq!(judge(7.0, 7.0), None);
        assert!(judge(6.0, 7.0).is_some());
    }

    /// An aperiodic driver with no `source_latency`: unbounded, naming it.
    #[test]
    fn an_origin_without_its_source_latency_is_named() {
        let f = findings("aperiodic: true", "7ms");
        assert_eq!(f.len(), 1, "{f:?}");
        assert_eq!(f[0].0, "publish-age-unbounded");
        assert!(
            f[0].1
                .contains("`nodes.imu_driver.pub.data.source_latency`"),
            "{f:?}"
        );
    }

    /// v0.3.57: an external source latency left unknown by an unset launch
    /// configuration is a missing fact, and the finding names the
    /// configuration.
    #[test]
    fn an_unset_external_source_latency_names_its_configuration() {
        struct Unset;
        impl ros_launch_manifest_types::values::Lookup for Unset {
            fn param(
                &self,
                _: &ros_launch_manifest_types::values::RefAt,
                _: &ros_launch_manifest_types::values::ParamNode,
                _: &str,
            ) -> ros_launch_manifest_types::values::Read {
                ros_launch_manifest_types::values::Read::Unknown
            }
            fn var(
                &self,
                _: &ros_launch_manifest_types::values::RefAt,
                name: &str,
                _: Option<&str>,
            ) -> ros_launch_manifest_types::values::Read {
                ros_launch_manifest_types::values::Read::Error {
                    code: "var-unset",
                    message: name.to_string(),
                }
            }
        }
        let src = "nodes:\n  dec:\n    sub: { img: { max_publish_age: 50ms, max_latency: 5ms } }\n\
                   topics:\n  /img:\n    type: sensor_msgs/msg/Image\n    sub: [dec/img]\n\
                   \x20   external: { side: pub, source_latency: $(var camera_source_latency) ms }\n";
        let (pr, res) =
            ros_launch_manifest_types::values::resolve_manifest_str(src, &Unset).unwrap();
        assert!(res.errors.is_empty(), "{:?}", res.errors);
        let f: Vec<_> = run_checks(&pr.manifest)
            .diagnostics
            .into_iter()
            .filter(|d| d.rule_id.starts_with("publish-age"))
            .collect();
        assert_eq!(f.len(), 1, "{f:?}");
        assert_eq!(f[0].rule_id, "publish-age-unbounded");
        assert!(
            f[0].message.contains(
                "`topics./img.external.source_latency` (it reads the launch configuration \
                 `camera_source_latency`, which no launch file sets)"
            ),
            "{}",
            f[0].message
        );
        // Read alone, with no launch tree, it stays unknown: no finding.
        let m = parse_manifest_str(src).unwrap();
        assert!(
            !run_checks(&m)
                .diagnostics
                .iter()
                .any(|d| d.rule_id.starts_with("publish-age"))
        );
    }

    /// A forwarding path with no budget and a hop with none are both named.
    #[test]
    fn each_missing_hop_term_is_named() {
        let m = parse_manifest_str(
            &EKF.replace("SL", "source_latency: 2ms")
                .replace("REQ", "7ms")
                .replace("in: { max_latency: 2ms }", "in: {}")
                .replace(", max_latency: 3ms } }", " } }"),
        )
        .unwrap();
        let f: Vec<_> = run_checks(&m)
            .diagnostics
            .into_iter()
            .filter(|d| d.rule_id == "publish-age-unbounded")
            .map(|d| d.message)
            .collect();
        assert_eq!(f.len(), 1, "{f:?}");
        assert!(f[0].contains("`nodes.relay.sub.in.max_latency`"), "{f:?}");
        assert!(
            f[0].contains("`nodes.relay.paths.fwd.max_latency`"),
            "{f:?}"
        );
    }

    /// A timer origin with no `source_latency` is bounded by its own
    /// path's latency.
    #[test]
    fn a_timer_origin_falls_back_to_its_path_latency() {
        let m = parse_manifest_str(
            "nodes:\n  fuse:\n    pub: { pose: {} }\n    paths: { tick: { trigger: { timer: { rate: 10Hz } }, output: [pose], max_latency: 4ms } }\n  ctl:\n    sub: { pose: { max_publish_age: 4ms } }\ntopics:\n  /pose: { type: geometry_msgs/msg/Pose, pub: [fuse/pose], sub: [ctl/pose] }\n",
        )
        .unwrap();
        let r = run_checks(&m);
        assert!(
            !r.diagnostics
                .iter()
                .any(|d| d.rule_id.starts_with("publish-age")),
            "{:?}",
            r.diagnostics
        );
    }

    /// An external producer states its own source latency on the topic.
    #[test]
    fn an_external_producer_is_an_origin() {
        let t = |ext: &str| {
            format!(
                "nodes:\n  ekf:\n    sub: {{ imu: {{ max_publish_age: 10ms, max_latency: 2ms }} }}\ntopics:\n  /imu: {{ type: sensor_msgs/msg/Imu, sub: [ekf/imu], external: {ext} }}\n"
            )
        };
        let rules = |y: &str| -> Vec<String> {
            run_checks(&parse_manifest_str(y).unwrap())
                .diagnostics
                .into_iter()
                .filter(|d| d.rule_id.starts_with("publish-age"))
                .map(|d| format!("{}: {}", d.rule_id, d.message))
                .collect()
        };
        assert!(rules(&t("{ side: pub, source_latency: 10ms }")).is_empty());
        let f = rules(&t("{ side: pub, source_latency: 11ms }"));
        assert!(f[0].starts_with("publish-age-exceeds"), "{f:?}");
        let f = rules(&t("pub"));
        assert!(
            f[0].starts_with("publish-age-unbounded")
                && f[0].contains("`topics./imu.external.source_latency`"),
            "{f:?}"
        );
        // v0.3.56: read from the launch tree, with none here: unknown, so
        // neither judged against 0 nor named as missing.
        assert!(rules(&t("{ side: pub, source_latency: 60 s / $(var rpm) + 5ms }")).is_empty());
        assert!(
            rules(&t(
                "{ side: pub, source_latency: { duration: $(var sl) ms } }"
            ))
            .is_empty()
        );
    }

    /// `source_latency` where the stamp is copied, not started.
    #[test]
    fn a_forwarder_states_no_source_latency() {
        let m = parse_manifest_str(
            &EKF.replace("SL", "source_latency: 2ms")
                .replace("REQ", "7ms")
                .replace("pub: { out: {} }", "pub: { out: { source_latency: 1ms } }"),
        )
        .unwrap();
        let f: Vec<_> = run_checks(&m)
            .diagnostics
            .into_iter()
            .filter(|d| d.rule_id == "source-latency-forwarder")
            .map(|d| d.path)
            .collect();
        assert_eq!(f, ["nodes.relay.pub.out.source_latency"]);
    }

    /// A publisher declared in another manifest: not judged here.
    #[test]
    fn a_publisher_declared_elsewhere_is_not_judged() {
        let m = parse_manifest_str(
            "nodes:\n  ekf:\n    sub: { imu: { max_publish_age: 1ms } }\ntopics:\n  /imu: { type: sensor_msgs/msg/Imu, pub: [driver/data], sub: [ekf/imu] }\n",
        )
        .unwrap();
        assert!(
            !run_checks(&m)
                .diagnostics
                .iter()
                .any(|d| d.rule_id.starts_with("publish-age"))
        );
    }
}
