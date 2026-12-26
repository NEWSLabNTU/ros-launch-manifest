//! Rule: an enforced arrival ceiling on a server whose callers can wait forever.
//!
//! A server held to its `arrival_curve` by `{ enforce: drop }` or
//! `{ enforce: defer }` (the platform file's
//! `realization.nodes.<n>.arrival_ceiling.srv.<e>`, since v0.3.72) drops a
//! request beyond the curve, or one that finds the deferral queue full. The
//! client gets no reply on the wire, so its call ends only at its own
//! `timeout`. A client that states none waits forever (rclcpp's default):
//! the enforcer turns a rate violation into a hang. Reported per such
//! client, in this contract; a client declared in another contract of the
//! launch tree is not seen here.

use super::ValidationRule;
use crate::{CheckContext, graph::DataflowGraph};
use ros_launch_manifest_types::{ArrivalCeiling, Manifest};

pub struct CeilingCallersRule;

impl ValidationRule for CeilingCallersRule {
    fn id(&self) -> &str {
        "ceiling-caller-untimed"
    }

    fn check(&self, manifest: &Manifest, _graph: &DataflowGraph, ctx: &mut CheckContext) {
        for (svc_name, svc) in &manifest.services {
            let enforced = svc.server.iter().find_map(|sref| {
                let (n, e) = sref.split_once('/')?;
                let props = manifest.nodes.get(n)?.srv.get(e)?;
                matches!(props.arrival_ceiling, Some(ArrivalCeiling::Enforce(_))).then_some(sref)
            });
            let Some(server) = enforced else { continue };
            let mut callers: Vec<(String, String)> = svc
                .client
                .iter()
                .filter_map(|c| c.split_once('/').map(|(n, e)| (n.to_string(), e.to_string())))
                .collect();
            for (n, node) in &manifest.nodes {
                if node.cli.contains_key(svc_name.as_str()) {
                    callers.push((n.clone(), svc_name.clone()));
                }
            }
            callers.sort();
            callers.dedup();
            for (n, e) in callers {
                let Some(cli) = manifest.nodes.get(&n).and_then(|node| node.cli.get(&e)) else {
                    continue;
                };
                if cli.timeout.is_none() {
                    ctx.warning(
                        self.id(),
                        &format!("nodes.{n}.cli.{e}"),
                        format!(
                            "`{server}` drops requests beyond its arrival curve (an enforced \
                             `arrival_ceiling`), and this client states no `timeout`: a dropped \
                             request gets no reply, so the call would wait forever. State the \
                             client's `timeout` (and `on_timeout`)"
                        ),
                    );
                }
            }
        }
    }
}
