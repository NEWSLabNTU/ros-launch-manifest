//! Rule: every node endpoint in a path must be wired by a topic.

use super::ValidationRule;
use crate::{CheckContext, graph::DataflowGraph};
use ros_launch_manifest_types::Manifest;
use std::collections::HashSet;

pub struct WiringRule;

impl ValidationRule for WiringRule {
    fn id(&self) -> &str {
        "wiring"
    }

    fn check(&self, manifest: &Manifest, _graph: &DataflowGraph, ctx: &mut CheckContext) {
        // Collect all endpoint references from topic wiring
        let mut wired_endpoints: HashSet<String> = HashSet::new();
        for topic in manifest.topics.values() {
            for ep in topic.publishers.iter().chain(topic.subscribers.iter()) {
                wired_endpoints.insert(ep.clone());
            }
        }
        // A service endpoint is wired too (v0.1.46). A `cli:` endpoint named in
        // a path's `output` is how a reaction crosses a service call -- the
        // consumer's reaction walk follows exactly that edge -- so warning
        // that it is "not wired by any topic" asked for a topic that must not
        // exist.
        for svc in manifest.services.values() {
            for ep in svc.client.iter().chain(svc.server.iter()) {
                wired_endpoints.insert(ep.clone());
            }
        }

        // Check that every path input/output endpoint is wired
        for (node_name, node) in &manifest.nodes {
            for (path_name, path) in &node.paths {
                // The inputs the path is triggered by, in either spelling:
                // `trigger: { input }` or the legacy `input:` (deprecated in
                // v0.1.59), so `migrate` changes no verdict.
                let inputs = match path.effective_trigger() {
                    ros_launch_manifest_types::EffectiveTrigger::Input(v) => v,
                    // A QoS event's subscription must be wired as well
                    // (register K54).
                    ros_launch_manifest_types::EffectiveTrigger::Event { endpoints, .. } => {
                        endpoints
                    }
                    // An E2E verdict trigger names topics, not subscribers to
                    // wire (`e2e-verdict-unprotected` judges them).
                    ros_launch_manifest_types::EffectiveTrigger::E2eVerdict(_) => Vec::new(),
                    _ => Vec::new(),
                };
                for input_ep in &inputs {
                    let full_ref = format!("{node_name}/{input_ep}");
                    if !wired_endpoints.contains(&full_ref) {
                        ctx.warning(
                            self.id(),
                            &format!("nodes.{node_name}.paths.{path_name}"),
                            format!(
                                "path input '{input_ep}' is not wired by any topic (expected '{full_ref}' in a topic's sub list)"
                            ),
                        );
                    }
                }
                for output_ep in &path.output {
                    let full_ref = format!("{node_name}/{output_ep}");
                    if !wired_endpoints.contains(&full_ref) {
                        ctx.warning(
                            self.id(),
                            &format!("nodes.{node_name}.paths.{path_name}"),
                            format!(
                                "path output '{output_ep}' is not wired by any topic or service (expected '{full_ref}' in a topic's pub list or a service's client list)"
                            ),
                        );
                    }
                }
            }
        }
    }
}
