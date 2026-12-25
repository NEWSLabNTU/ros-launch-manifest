//! A subscriber's publish age over the whole launch tree (since v0.3.55,
//! rlm #23).
//!
//! `sub.<e>.max_publish_age` names no source. An EKF states it on its IMU
//! input, and which driver publishes that input is decided by a remap in a
//! vehicle's launch tree, often in another manifest, so the bound can only be
//! judged once the tree is resolved. A `SystemModel` is that tree: this
//! module fills the one publish-age walk
//! (`ros_launch_manifest_types::publish_age`) from it. `check` fills the
//! same walk from a single manifest; neither reimplements it, and a consumer
//! calls [`publish_ages`] rather than writing a third.

use ros_launch_manifest_model::{ExternalSide, SystemModel};
use ros_launch_manifest_sched::EffectiveTrigger;
use ros_launch_manifest_types::publish_age::{
    Graph, Input, Missing, Producer, Producing, PublishAge, Publisher, Topic,
};

use crate::view::{endpoint_matches, split_endpoint_ref};

/// One subscriber stating `max_publish_age`, judged on the model.
#[derive(Clone, Debug, PartialEq)]
pub struct SubscriberPublishAge {
    /// The subscriber, `"<node FQN>/<endpoint>"`.
    pub subscriber: String,
    /// The topic the launch tree binds it to (FQN).
    pub topic: String,
    /// Its `max_publish_age`, ms.
    pub required_ms: f64,
    /// The composed publish age of the topic's samples.
    pub age: PublishAge,
}

impl SubscriberPublishAge {
    /// The finding, when there is one: `publish-age-exceeds` or
    /// `publish-age-unbounded` with its message, the same rule ids and
    /// clause the per-manifest checker uses. `None` when the bound meets the
    /// requirement or the model cannot tell.
    pub fn finding(&self) -> Option<(&'static str, String)> {
        let (sub, topic, req) = (&self.subscriber, &self.topic, self.required_ms);
        match &self.age {
            PublishAge::Bounded(b) => {
                ros_launch_manifest_types::publish_age::judge(req, *b).map(|tail| {
                    (
                        "publish-age-exceeds",
                        format!("subscriber '{sub}' takes topic '{topic}', whose samples {tail}"),
                    )
                })
            }
            PublishAge::Unbounded(facts) => {
                let named: Vec<String> = facts.iter().map(describe_missing).collect();
                Some((
                    "publish-age-unbounded",
                    format!(
                        "subscriber '{sub}' requires samples of topic '{topic}' to be at most \
                         {req}ms old when published (`max_publish_age`), but their age has no \
                         bound until these are stated: {}",
                        named.join(", ")
                    ),
                ))
            }
            PublishAge::Unknown => None,
        }
    }
}

/// A missing fact, named by the model's entity.
pub fn describe_missing(m: &Missing) -> String {
    match m {
        Missing::SourceLatency(p) => format!("`source_latency` of publisher '{p}'"),
        Missing::PathLatency(p) => format!("`max_latency` of path '{p}'"),
        Missing::Trigger(p) => format!("the trigger of path '{p}'"),
        Missing::HopLatency(s) => format!("`max_latency` of subscriber '{s}'"),
        Missing::ExternalSourceLatency(t) => {
            format!("`external.source_latency` of topic '{t}'")
        }
        Missing::ExternalSourceLatencyUnset(t, names) => format!(
            "`external.source_latency` of topic '{t}' (it reads {}, which no launch file sets)",
            ros_launch_manifest_types::publish_age::unset_configurations(names)
        ),
        Missing::Cycle(t) => format!(
            "an origin on the cycle through topic '{t}' (every path on it copies its input's \
             stamp)"
        ),
    }
}

/// The topic a subscriber ref is wired to.
fn topic_of_sub<'m>(model: &'m SystemModel, sub: &str) -> Option<&'m str> {
    model
        .structure
        .topics
        .iter()
        .find(|(_, w)| w.subscribers.iter().any(|s| s == sub))
        .map(|(t, _)| t.as_str())
}

/// The walk's graph over the whole launch tree. Publishers are keyed by
/// their endpoint ref; one whose node the model does not hold is left out,
/// so the walk reads it as unknown.
pub fn publish_age_graph(model: &SystemModel) -> Graph {
    let mut g = Graph::default();
    let pub_refs = model
        .structure
        .topics
        .values()
        .flat_map(|w| w.publishers.iter())
        .chain(model.contracts.pub_endpoints.keys());
    for pref in pub_refs {
        if g.publishers.contains_key(pref) {
            continue;
        }
        let Some((fqn, _)) = split_endpoint_ref(pref) else {
            continue;
        };
        if !model.structure.nodes.contains_key(fqn) {
            continue;
        }
        let producers = model
            .contracts
            .node_paths
            .iter()
            .filter_map(|(key, pc)| {
                let (owner, _) = key.rsplit_once('/')?;
                (owner == fqn && pc.output.iter().any(|o| endpoint_matches(o, fqn, pref)))
                    .then_some((key, pc))
            })
            .map(|(key, pc)| Producer {
                path: key.clone(),
                producing: match pc.trigger.clone().unwrap_or(EffectiveTrigger::Unclassified) {
                    EffectiveTrigger::Timer { .. } => Producing::Timer,
                    EffectiveTrigger::Once => Producing::Once,
                    // A QoS event or E2E verdict path stamps its own output
                    // (register K54; e2e_verdict since v0.3.70).
                    EffectiveTrigger::Aperiodic
                    | EffectiveTrigger::Event { .. }
                    | EffectiveTrigger::E2eVerdict(_) => Producing::Aperiodic,
                    EffectiveTrigger::Unclassified => Producing::Unclassified,
                    EffectiveTrigger::Input(eps) => Producing::Input(
                        eps.iter()
                            .map(|e| {
                                let sref = if e.contains('/') {
                                    e.clone()
                                } else {
                                    format!("{fqn}/{e}")
                                };
                                let sc = model.contracts.sub_endpoints.get(&sref);
                                Input {
                                    topic: topic_of_sub(model, &sref).map(str::to_string),
                                    hop_ms: sc
                                        .and_then(|c| c.max_latency_ms.or(c.max_transport_ms)),
                                    sampled: sc.is_some_and(|c| c.state),
                                    sub: sref,
                                }
                            })
                            .collect(),
                    ),
                },
                max_latency_ms: pc.max_latency_ms,
            })
            .collect();
        g.publishers.insert(
            pref.clone(),
            Publisher {
                name: pref.clone(),
                source_latency_ms: model
                    .contracts
                    .pub_endpoints
                    .get(pref)
                    .and_then(|c| c.source_latency_ms),
                source_latency_unknown: model
                    .contracts
                    .pub_endpoints
                    .get(pref)
                    .is_some_and(|c| c.source_latency_unknown),
                producers,
            },
        );
    }
    for (t, w) in &model.structure.topics {
        g.topics.insert(
            t.clone(),
            Topic {
                publishers: w.publishers.clone(),
                external_pub: matches!(
                    model.contracts.externals.get(t),
                    Some(ExternalSide::Pub | ExternalSide::Both)
                ),
                external_source_latency_ms: model
                    .contracts
                    .topics
                    .get(t)
                    .and_then(|c| c.source_latency_ms),
                external_source_latency_unknown: model
                    .contracts
                    .topics
                    .get(t)
                    .is_some_and(|c| c.source_latency_unknown),
                external_source_latency_unset: model
                    .contracts
                    .topics
                    .get(t)
                    .map(|c| c.source_latency_unset.clone())
                    .unwrap_or_default(),
            },
        );
    }
    g
}

/// Every subscriber of the model stating `max_publish_age` and wired to a
/// topic, with the composed publish age of that topic, in subscriber order.
pub fn publish_ages(model: &SystemModel) -> Vec<SubscriberPublishAge> {
    let graph = publish_age_graph(model);
    let mut walk = graph.walker();
    model
        .contracts
        .sub_endpoints
        .iter()
        .filter_map(|(sub, sc)| {
            let required_ms = sc.max_publish_age_ms?;
            let topic = topic_of_sub(model, sub)?;
            Some(SubscriberPublishAge {
                subscriber: sub.clone(),
                topic: topic.to_string(),
                required_ms,
                age: walk.publish_age(topic),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ros_launch_manifest_model::{
        NodeInstance, PathContract, PubContract, ScopeInfo, SubContract, TopicContract, TopicWiring,
    };
    use ros_launch_manifest_types::publish_age::Missing;
    use std::collections::BTreeSet;

    fn s(v: &str) -> String {
        v.to_string()
    }

    /// A vehicle's launch tree, resolved: the sensing launch file starts an
    /// IMU driver, the localization launch file an EKF whose contract names
    /// no source for `imu`. The vehicle's remap binds the EKF's `imu` to
    /// the driver's `/sensing/imu/imu_raw`, so in the model the topic wires
    /// the driver's publisher to the EKF's subscriber across the two
    /// scopes. `sl` is the driver's `source_latency`.
    fn vehicle(sl: Option<f64>, required: f64) -> SystemModel {
        let mut m = SystemModel::default();
        for (id, parent) in [
            ("vehicle/vehicle.launch.xml", None),
            ("sensing/imu.launch.xml", Some("vehicle/vehicle.launch.xml")),
            (
                "localization/ekf.launch.xml",
                Some("vehicle/vehicle.launch.xml"),
            ),
        ] {
            m.structure.scopes.insert(
                s(id),
                ScopeInfo {
                    parent: parent.map(s),
                    ..Default::default()
                },
            );
        }
        for (fqn, scope) in [
            ("/sensing/imu/imu_driver", "sensing/imu.launch.xml"),
            ("/localization/ekf", "localization/ekf.launch.xml"),
        ] {
            m.structure.nodes.insert(
                s(fqn),
                NodeInstance {
                    scope: s(scope),
                    ..Default::default()
                },
            );
        }
        m.contracts.node_paths.insert(
            s("/sensing/imu/imu_driver/read"),
            PathContract {
                output: vec![s("/sensing/imu/imu_driver/data")],
                trigger: Some(EffectiveTrigger::Aperiodic),
                ..Default::default()
            },
        );
        m.contracts.pub_endpoints.insert(
            s("/sensing/imu/imu_driver/data"),
            PubContract {
                aperiodic: true,
                source_latency_ms: sl,
                ..Default::default()
            },
        );
        m.contracts.sub_endpoints.insert(
            s("/localization/ekf/imu"),
            SubContract {
                max_publish_age_ms: Some(required),
                max_latency_ms: Some(5.0),
                max_outage_ms: Some(15.0),
                ..Default::default()
            },
        );
        m.structure.topics.insert(
            s("/sensing/imu/imu_raw"),
            TopicWiring {
                msg_type: s("sensor_msgs/msg/Imu"),
                publishers: vec![s("/sensing/imu/imu_driver/data")],
                subscribers: vec![s("/localization/ekf/imu")],
                ..Default::default()
            },
        );
        m
    }

    /// The EKF case the key exists for: judged on the launch tree, across
    /// the scope boundary the remap crosses. 2ms meets a 2ms requirement and
    /// is past a 1ms one.
    #[test]
    fn an_ekf_bound_to_a_driver_by_a_remap_is_judged_on_the_launch_tree() {
        let ages = publish_ages(&vehicle(Some(2.0), 2.0));
        assert_eq!(ages.len(), 1);
        assert_eq!(ages[0].subscriber, "/localization/ekf/imu");
        assert_eq!(ages[0].topic, "/sensing/imu/imu_raw");
        assert_eq!(ages[0].age, PublishAge::Bounded(2.0));
        assert_eq!(ages[0].finding(), None);
        let (rule, msg) = publish_ages(&vehicle(Some(2.0), 1.0))[0]
            .finding()
            .expect("past the requirement");
        assert_eq!(rule, "publish-age-exceeds");
        assert!(msg.contains("2ms") && msg.contains("1ms"), "{msg}");
    }

    /// v0.3.56: a driver whose `source_latency` is read from the launch
    /// tree and has no value there is unknown, never 0: not judged.
    #[test]
    fn a_source_latency_with_no_value_in_the_tree_is_unknown() {
        let mut m = vehicle(None, 2.0);
        m.contracts
            .pub_endpoints
            .get_mut("/sensing/imu/imu_driver/data")
            .unwrap()
            .source_latency_unknown = true;
        let ages = publish_ages(&m);
        assert_eq!(ages[0].age, PublishAge::Unknown);
        assert_eq!(ages[0].finding(), None);
    }

    /// v0.3.56: an external producer's `source_latency`, read from the
    /// launch tree: its value where a scope gave one, unknown where none did.
    #[test]
    fn an_external_producers_source_latency_read_from_the_tree() {
        let mut m = vehicle(Some(2.0), 5.0);
        m.structure
            .topics
            .get_mut("/sensing/imu/imu_raw")
            .unwrap()
            .publishers
            .clear();
        m.contracts
            .externals
            .insert(s("/sensing/imu/imu_raw"), ExternalSide::Pub);
        m.contracts.topics.insert(
            s("/sensing/imu/imu_raw"),
            TopicContract {
                source_latency_ms: Some(6.0),
                ..Default::default()
            },
        );
        let ages = publish_ages(&m);
        assert_eq!(ages[0].age, PublishAge::Bounded(6.0));
        assert_eq!(ages[0].finding().map(|f| f.0), Some("publish-age-exceeds"));
        m.contracts.topics.insert(
            s("/sensing/imu/imu_raw"),
            TopicContract {
                source_latency_unknown: true,
                ..Default::default()
            },
        );
        assert_eq!(publish_ages(&m)[0].age, PublishAge::Unknown);
        // v0.3.57: unknown because the deployment sets no configuration
        // for it: unbounded, the finding naming the configuration.
        m.contracts.topics.insert(
            s("/sensing/imu/imu_raw"),
            TopicContract {
                source_latency_unknown: true,
                source_latency_unset: vec![s("imu_latency")],
                ..Default::default()
            },
        );
        let (rule, msg) = publish_ages(&m)[0].finding().unwrap();
        assert_eq!(rule, "publish-age-unbounded");
        assert!(
            msg.contains(
                "`external.source_latency` of topic '/sensing/imu/imu_raw' (it reads the launch \
                 configuration `imu_latency`, which no launch file sets)"
            ),
            "{msg}"
        );
    }

    /// The same tree with a driver that states no `source_latency`:
    /// unbounded, naming the driver's publisher.
    #[test]
    fn a_driver_without_its_source_latency_is_named() {
        let ages = publish_ages(&vehicle(None, 2.0));
        assert_eq!(
            ages[0].age,
            PublishAge::Unbounded(BTreeSet::from([Missing::SourceLatency(s(
                "/sensing/imu/imu_driver/data"
            ))]))
        );
        let (rule, msg) = ages[0].finding().expect("unbounded");
        assert_eq!(rule, "publish-age-unbounded");
        assert!(
            msg.contains("`source_latency` of publisher '/sensing/imu/imu_driver/data'"),
            "{msg}"
        );
    }

    /// A relay in a third launch file forwards the driver's stamp: its hop
    /// and its path add to the driver's age.
    #[test]
    fn a_relay_between_them_adds_its_hop_and_its_path() {
        let mut m = vehicle(Some(2.0), 7.0);
        m.structure.nodes.insert(
            s("/sensing/imu/relay"),
            NodeInstance {
                scope: s("sensing/imu.launch.xml"),
                ..Default::default()
            },
        );
        m.contracts.node_paths.insert(
            s("/sensing/imu/relay/fwd"),
            PathContract {
                input: vec![s("/sensing/imu/relay/in")],
                output: vec![s("/sensing/imu/relay/out")],
                max_latency_ms: Some(3.0),
                trigger: Some(EffectiveTrigger::Input(vec![s("/sensing/imu/relay/in")])),
                ..Default::default()
            },
        );
        m.contracts.sub_endpoints.insert(
            s("/sensing/imu/relay/in"),
            SubContract {
                max_latency_ms: Some(2.0),
                ..Default::default()
            },
        );
        let raw = m.structure.topics.get_mut("/sensing/imu/imu_raw").unwrap();
        raw.subscribers = vec![s("/sensing/imu/relay/in")];
        m.structure.topics.insert(
            s("/sensing/imu/data"),
            TopicWiring {
                msg_type: s("sensor_msgs/msg/Imu"),
                publishers: vec![s("/sensing/imu/relay/out")],
                subscribers: vec![s("/localization/ekf/imu")],
                ..Default::default()
            },
        );
        let ages = publish_ages(&m);
        assert_eq!(ages[0].topic, "/sensing/imu/data");
        assert_eq!(ages[0].age, PublishAge::Bounded(7.0));
        assert_eq!(ages[0].finding(), None);
    }
}
