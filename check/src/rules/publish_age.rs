//! Rules of a subscriber's publish age (since v0.3.55, rlm #23).
//!
//! `sub.<e>.max_publish_age` bounds how old a sample may already be when it
//! is published, from the instant its data describes to its publication. It
//! names no source: the subscriber of an EKF states it on its IMU input
//! whatever topic a deployment binds that input to. The bound is composed
//! here, over the budgets this manifest states, by walking upstream from the
//! subscriber's topic to where the sample's stamp starts (launch-manifest.md
//! "Timestamps and Data Flow"):
//!
//! - An input-triggered path copies its causal input's stamp: it FORWARDS
//!   the age. Its output's publish age is, over its causal (not `sampled`)
//!   inputs, the worst of the upstream publish age plus that hop's
//!   `max_latency` (the link's `max_transport` where the subscriber states
//!   none) plus the path's own `max_latency`. A `sync:` fan-in takes the
//!   worst input.
//! - A timer, once or aperiodic path stamps its own output: an ORIGIN. Its
//!   publish age is the publisher's `source_latency`; without it, a timer or
//!   once path's own `max_latency` (it stamps at its release at the latest),
//!   and an aperiodic origin's is unbounded.
//! - An external producer (`external: { side: pub, source_latency }`) is an
//!   origin whose `source_latency` the topic states.
//! - A topic's publish age is the worst over its publishers.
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
//! A publisher declared in another manifest makes the bound unknown here,
//! and nothing is reported: a consumer that merges the launch tree judges
//! the same composition on the global graph, with [`judge`].

use super::{ValidationRule, endpoint_topic::topic_for_sub};
use crate::{CheckContext, graph::DataflowGraph};
use ros_launch_manifest_types::{
    EffectiveTrigger, EndpointProps, ExternalSide, Manifest, NodeDecl, OptBound,
};
use std::collections::{BTreeSet, HashMap};

/// The one clause of `publish-age-exceeds`, which rlm's per-manifest rule
/// and a consumer's merged-graph rule both call: `None` when a composed
/// publish age of `bound_ms` meets a requirement of `required_ms` (equal
/// meets it); otherwise the message tail.
pub fn judge(required_ms: f64, bound_ms: f64) -> Option<String> {
    (bound_ms > required_ms).then(|| {
        format!(
            "may be published as old as {bound_ms}ms, past its `max_publish_age` of \
             {required_ms}ms"
        )
    })
}

/// A composed publish age.
#[derive(Debug, Clone, PartialEq)]
enum Age {
    /// Bounded, ms.
    Known(f64),
    /// Unbounded until these facts are stated (contract paths, sorted).
    Missing(BTreeSet<String>),
    /// A publisher is declared in another manifest: not judged here.
    Unknown,
}

impl Age {
    fn missing(what: String) -> Age {
        Age::Missing(BTreeSet::from([what]))
    }

    /// The worse of two candidates (a topic's publishers, a path's inputs):
    /// unknown over missing over known, missing facts joined.
    fn worst(self, other: Age) -> Age {
        match (self, other) {
            (Age::Unknown, _) | (_, Age::Unknown) => Age::Unknown,
            (Age::Missing(mut a), Age::Missing(b)) => {
                a.extend(b);
                Age::Missing(a)
            }
            (m @ Age::Missing(_), Age::Known(_)) | (Age::Known(_), m @ Age::Missing(_)) => m,
            (Age::Known(a), Age::Known(b)) => Age::Known(a.max(b)),
        }
    }

    /// This age plus `ms`, or plus a missing term.
    fn plus(self, term: Result<f64, String>) -> Age {
        match (self, term) {
            (Age::Unknown, _) => Age::Unknown,
            (Age::Known(a), Ok(t)) => Age::Known(a + t),
            (Age::Known(_), Err(w)) => Age::missing(w),
            (Age::Missing(m), Ok(_)) => Age::Missing(m),
            (Age::Missing(mut m), Err(w)) => {
                m.insert(w);
                Age::Missing(m)
            }
        }
    }
}

/// The publish age of each topic, composed once per manifest.
struct Walk<'m> {
    manifest: &'m Manifest,
    memo: HashMap<String, Age>,
    on_path: BTreeSet<String>,
}

impl<'m> Walk<'m> {
    fn new(manifest: &'m Manifest) -> Self {
        Walk {
            manifest,
            memo: HashMap::new(),
            on_path: BTreeSet::new(),
        }
    }

    /// The publish age of the samples of topic `name`.
    fn topic(&mut self, name: &str) -> Age {
        if let Some(a) = self.memo.get(name) {
            return a.clone();
        }
        let Some(topic) = self.manifest.topics.get(name) else {
            return Age::Unknown;
        };
        if !self.on_path.insert(name.to_string()) {
            // A stamp copied around a cycle never starts anywhere.
            return Age::missing(format!(
                "an origin on the cycle through topic '{name}' (every path on it copies its \
                 input's stamp)"
            ));
        }
        let external = matches!(topic.external, Some(ExternalSide::Pub | ExternalSide::Both));
        let mut age: Option<Age> = None;
        let mut add = |a: Age| {
            age = Some(match age.take() {
                Some(prev) => prev.worst(a),
                None => a,
            });
        };
        if external {
            add(match topic.source_latency {
                Some(d) => Age::Known(d.as_millis_f64()),
                None => Age::missing(format!("`topics.{name}.external.source_latency`")),
            });
        }
        for pref in topic.publishers.clone() {
            let a = match pref.split_once('/') {
                Some((n, e)) => match self.manifest.nodes.get(n) {
                    Some(node) if node.publishers.contains_key(e) => self.publisher(n, node, e),
                    _ => Age::Unknown,
                },
                None => Age::Unknown,
            };
            add(a);
        }
        self.on_path.remove(name);
        // No publisher and not external: unwired, which `dangling-entity`
        // reports; nothing to judge here.
        let age = age.unwrap_or(Age::Unknown);
        self.memo.insert(name.to_string(), age.clone());
        age
    }

    /// The publish age of publisher `n/e`: the worst over the paths that
    /// produce it.
    fn publisher(&mut self, n: &str, node: &'m NodeDecl, e: &str) -> Age {
        let props = &node.publishers[e];
        let stated = props.source_latency.ms();
        let source_latency = || format!("`nodes.{n}.pub.{e}.source_latency`");
        let producers: Vec<_> = node
            .paths
            .iter()
            .filter(|(_, p)| p.output.iter().any(|o| o == e))
            .collect();
        if producers.is_empty() {
            // No path says how it is produced: only the fact can bound it.
            return stated.map_or_else(|| Age::missing(source_latency()), Age::Known);
        }
        let mut age: Option<Age> = None;
        for (pname, path) in producers {
            let own = || {
                path.max_latency
                    .ms()
                    .ok_or_else(|| format!("`nodes.{n}.paths.{pname}.max_latency`"))
            };
            let origin_timed = || match (stated, own()) {
                (Some(s), _) => Age::Known(s),
                (None, Ok(l)) => Age::Known(l),
                (None, Err(_)) => Age::missing(source_latency()),
            };
            let a = match path.effective_trigger() {
                EffectiveTrigger::Timer { .. } | EffectiveTrigger::Once => origin_timed(),
                EffectiveTrigger::Aperiodic => {
                    stated.map_or_else(|| Age::missing(source_latency()), Age::Known)
                }
                EffectiveTrigger::Unclassified => {
                    Age::missing(format!("`nodes.{n}.paths.{pname}.trigger`"))
                }
                EffectiveTrigger::Input(inputs) => {
                    let causal: Vec<&String> = inputs
                        .iter()
                        .filter(|s| {
                            node.subscribers
                                .get(s.as_str())
                                .is_none_or(|p| p.state != Some(true))
                        })
                        .collect();
                    if causal.is_empty() {
                        // Triggered by sampled inputs only: no stamp is
                        // copied, so the path stamps its own output.
                        origin_timed()
                    } else {
                        let mut worst: Option<Age> = None;
                        for s in causal {
                            let a = self.input(n, node, s).plus(own());
                            worst = Some(match worst {
                                Some(w) => w.worst(a),
                                None => a,
                            });
                        }
                        worst.expect("a causal input")
                    }
                }
            };
            age = Some(match age {
                Some(prev) => prev.worst(a),
                None => a,
            });
        }
        age.expect("a producing path")
    }

    /// The age at the take of subscriber `n/s`: its topic's publish age
    /// plus this hop.
    fn input(&mut self, n: &str, node: &NodeDecl, s: &str) -> Age {
        let Some((tname, _)) = topic_for_sub(self.manifest, n, s) else {
            return Age::Unknown;
        };
        let tname = tname.to_string();
        let up = self.topic(&tname);
        up.plus(hop_ms(n, s, node.subscribers.get(s)))
    }
}

/// One hop's delay, publish to take: the subscriber's `max_latency`, else
/// the transport of the link it names.
fn hop_ms(n: &str, s: &str, props: Option<&EndpointProps>) -> Result<f64, String> {
    props
        .and_then(|p| p.max_latency.ms().or_else(|| p.max_transport.ms()))
        .ok_or_else(|| format!("`nodes.{n}.sub.{s}.max_latency`"))
}

/// Every subscriber stating `max_publish_age` and bound to a topic here,
/// with its requirement and the composed publish age of its topic.
fn judged(manifest: &Manifest) -> Vec<(String, String, String, f64, Age)> {
    let mut walk = Walk::new(manifest);
    let mut out = Vec::new();
    for (n, node) in &manifest.nodes {
        for (e, props) in &node.subscribers {
            let Some(required) = props.max_publish_age.ms() else {
                continue;
            };
            let Some((tname, _)) = topic_for_sub(manifest, n, e) else {
                continue; // bound to no topic here: the launch tree binds it
            };
            let age = walk.topic(tname);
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
            let Age::Known(bound) = age else {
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
            let Age::Missing(facts) = age else {
                continue;
            };
            let named: Vec<&str> = facts.iter().map(String::as_str).collect();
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
        for (n, node) in &manifest.nodes {
            for (e, props) in &node.publishers {
                if props.source_latency.is_none() {
                    continue;
                }
                let producers: Vec<EffectiveTrigger> = node
                    .paths
                    .values()
                    .filter(|p| p.output.iter().any(|o| o == e))
                    .map(|p| p.effective_trigger())
                    .collect();
                let forwards = |t: &EffectiveTrigger| match t {
                    EffectiveTrigger::Input(inputs) => inputs.iter().any(|s| {
                        node.subscribers
                            .get(s.as_str())
                            .is_none_or(|p| p.state != Some(true))
                    }),
                    _ => false,
                };
                if !producers.is_empty() && producers.iter().all(forwards) {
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
