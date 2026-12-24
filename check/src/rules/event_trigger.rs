//! Rules on a path released by a QoS event (`trigger: { event }`, since
//! v0.3.68, register K54).
//!
//! - `event-trigger-unknown` (error): an event trigger names an endpoint
//!   that is not a subscriber of the same node. Only a subscription has a
//!   requested deadline or a matched writer's liveliness to lose.
//! - `event-trigger-qos-unstated` (error): the subscriber states no matching
//!   QoS key, on itself or on its topic: `qos.deadline` for
//!   `deadline_missed`, `qos.lease_duration` for `liveliness_lost`. Without
//!   it the event never fires, so the path never runs.

use super::{ValidationRule, endpoint_topic::topic_for_sub};
use crate::{CheckContext, graph::DataflowGraph};
use ros_launch_manifest_types::{EffectiveTrigger, Manifest, QosDecl};

pub struct EventTriggerUnknownRule;

impl ValidationRule for EventTriggerUnknownRule {
    fn id(&self) -> &str {
        "event-trigger-unknown"
    }

    fn check(&self, manifest: &Manifest, _graph: &DataflowGraph, ctx: &mut CheckContext) {
        for (nname, node) in &manifest.nodes {
            for (pname, path) in &node.paths {
                let EffectiveTrigger::Event { kind, endpoints } = path.effective_trigger() else {
                    continue;
                };
                for ep in &endpoints {
                    if node.subscribers.contains_key(ep) {
                        continue;
                    }
                    ctx.error(
                        self.id(),
                        &format!("nodes.{nname}.paths.{pname}.trigger.event.{}", kind.key()),
                        format!(
                            "path '{pname}' of node '{nname}' is released by `{}` of '{ep}', \
                             which is no subscriber of the node: only a subscription has a \
                             requested deadline or a matched writer's liveliness to lose",
                            kind.key()
                        ),
                    );
                }
            }
        }
    }
}

pub struct EventTriggerQosUnstatedRule;

impl ValidationRule for EventTriggerQosUnstatedRule {
    fn id(&self) -> &str {
        "event-trigger-qos-unstated"
    }

    fn check(&self, manifest: &Manifest, _graph: &DataflowGraph, ctx: &mut CheckContext) {
        for (nname, node) in &manifest.nodes {
            for (pname, path) in &node.paths {
                let EffectiveTrigger::Event { kind, endpoints } = path.effective_trigger() else {
                    continue;
                };
                for ep in &endpoints {
                    let Some(props) = node.subscribers.get(ep) else {
                        continue; // `event-trigger-unknown`'s
                    };
                    let topic_qos =
                        topic_for_sub(manifest, nname, ep).and_then(|(_, t)| t.qos.as_ref());
                    let qos = QosDecl::effective(topic_qos, props.qos.as_ref());
                    if kind.detection_ms(&qos).is_some() {
                        continue;
                    }
                    ctx.error(
                        self.id(),
                        &format!("nodes.{nname}.paths.{pname}.trigger.event.{}", kind.key()),
                        format!(
                            "path '{pname}' of node '{nname}' is released by `{}` of '{ep}', but \
                             '{ep}' states no `qos.{}` (on itself or on its topic): without it the \
                             event never fires and the path never runs. State the {}",
                            kind.key(),
                            kind.qos_key(),
                            match kind {
                                ros_launch_manifest_types::QosEvent::DeadlineMissed =>
                                    "requested deadline, the detection time",
                                ros_launch_manifest_types::QosEvent::LivelinessLost =>
                                    "liveliness lease, the detection time",
                            }
                        ),
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::run_checks;
    use ros_launch_manifest_types::parse_manifest_str;

    fn rules(yaml: &str) -> Vec<(String, String)> {
        let m = parse_manifest_str(yaml).unwrap();
        let mut out: Vec<(String, String)> = run_checks(&m)
            .diagnostics
            .iter()
            .filter(|d| d.rule_id.starts_with("event-trigger"))
            .map(|d| (d.rule_id.clone(), d.path.clone()))
            .collect();
        out.sort();
        out
    }

    fn gate(qos: &str, event: &str) -> String {
        format!(
            "nodes:\n  gate:\n    sub:\n      cmd: {{ {qos} }}\n    pub:\n      stop: {{}}\n    \
             paths:\n      watchdog:\n        trigger: {{ event: {{ {event} }} }}\n        \
             output: [stop]\n        max_latency: 2ms\n"
        )
    }

    #[test]
    fn an_event_trigger_needs_a_subscriber_with_the_matching_qos_key() {
        assert!(rules(&gate("qos: { deadline: 100ms }", "deadline_missed: [cmd]")).is_empty());
        assert!(
            rules(&gate(
                "qos: { lease_duration: 1s }",
                "liveliness_lost: [cmd]"
            ))
            .is_empty()
        );
        let at = "nodes.gate.paths.watchdog.trigger.event.deadline_missed".to_string();
        assert_eq!(
            rules(&gate(
                "qos: { lease_duration: 1s }",
                "deadline_missed: [cmd]"
            )),
            [("event-trigger-qos-unstated".to_string(), at.clone())]
        );
        assert_eq!(
            rules(&gate(
                "qos: { deadline: 100ms }",
                "deadline_missed: [cmd, nope]"
            )),
            [("event-trigger-unknown".to_string(), at)]
        );
    }

    /// The topic's QoS counts: the subscriber inherits it field by field.
    #[test]
    fn a_deadline_on_the_topic_is_the_subscribers() {
        let yaml = format!(
            "{}topics:\n  /cmd: {{ type: T, sub: [gate/cmd], qos: {{ deadline: 100ms }} }}\n",
            gate("", "deadline_missed: [cmd]")
        );
        assert!(rules(&yaml).is_empty());
    }
}
