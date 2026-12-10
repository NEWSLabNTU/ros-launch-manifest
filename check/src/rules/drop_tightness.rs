//! Rule: a scope path's end-to-end drop budget is not tighter than a topic
//! on its route (phase 90 G3; `contract-theory.md`, Drop Budgets).
//!
//! A scope path's `drop.max_count` (`N / W`, the rate `d = N / W`) bounds the
//! loss of the whole route; a topic's bounds the loss of one hop. A hop that
//! may lose more than the whole is a part larger than its whole: one of the
//! two numbers is wrong. Only `max_count` is compared (the design's check);
//! consecutive runs reset at periodic nodes, so `max_consecutive` does not
//! compose this way.
//!
//! This is the per-manifest check: the route is the topics of this manifest
//! between the path's inputs and outputs. A consumer that merges a launch
//! tree checks the same thing on the global graph, across scopes.

use super::ValidationRule;
use crate::{CheckContext, graph::DataflowGraph};
use petgraph::{Direction, graph::NodeIndex};
use ros_launch_manifest_types::{DropCount, Manifest, OptBound};
use std::collections::{BTreeSet, HashSet, VecDeque};

pub struct DropTightnessRule;

impl ValidationRule for DropTightnessRule {
    fn id(&self) -> &str {
        "drop-tightness"
    }

    fn check(&self, manifest: &Manifest, graph: &DataflowGraph, ctx: &mut CheckContext) {
        for (path_name, path) in &manifest.paths {
            let Some(whole) = path.drop.as_ref().and_then(|d| d.max_count.count_per()) else {
                continue;
            };
            let inputs = match path.effective_trigger() {
                ros_launch_manifest_types::EffectiveTrigger::Input(eps) => eps,
                _ => Vec::new(),
            };
            let parts: Vec<(String, DropCount)> =
                route_topics(manifest, graph, &inputs, &path.output)
                    .into_iter()
                    .filter_map(|topic| {
                        let part = manifest.topics[&topic]
                            .drop
                            .as_ref()
                            .and_then(|d| d.max_count.count_per())?
                            .clone();
                        Some((topic, part))
                    })
                    .collect();
            for finding in judge_route(whole, &parts) {
                ctx.warning(
                    self.id(),
                    &format!("event_chains.{path_name}.drop"),
                    format!("event chain '{path_name}' {finding}"),
                );
            }
        }
    }
}

/// The one clause set of `drop-tightness` (register K5), which rlm's
/// per-manifest rule and a consumer's merged-graph rule both call.
/// `whole` is an event chain's end-to-end `drop`, `parts` the `drop` of each
/// topic on its route. Returns one message tail per finding, to follow
/// "event chain '<name>' ".
///
/// Two clauses, from composition-proofs.md theorem 5 (the union bound over a
/// common window, sound for a route that forwards each message once):
/// - a part looser than the whole: one hop alone may lose more than the
///   whole chain permits;
/// - otherwise, parts whose rates sum past the whole: the hops together may.
///   The bound is then not guaranteed by its parts, though a run may still
///   meet it.
pub fn judge_route(whole: &DropCount, parts: &[(String, DropCount)]) -> Vec<String> {
    let mut out = Vec::new();
    for (topic, part) in parts {
        if part.drop_rate() > whole.drop_rate() {
            out.push(format!(
                "permits a loss of {whole} ({:.2}%) end to end, but topic '{topic}' on its \
                 route permits {part} ({:.2}%) on one hop: a part looser than the whole. \
                 Tighten `topics.{topic}.drop` or loosen the event chain's",
                whole.drop_rate() * 100.0,
                part.drop_rate() * 100.0
            ));
        }
    }
    if out.is_empty() && parts.len() > 1 {
        let sum: f64 = parts.iter().map(|(_, p)| p.drop_rate()).sum();
        if sum > whole.drop_rate() + 1e-12 {
            let names: Vec<&str> = parts.iter().map(|(t, _)| t.as_str()).collect();
            out.push(format!(
                "permits a loss of {whole} ({:.2}%) end to end, but the topics on its route \
                 ({}) together permit {:.2}%: a message lost on any hop is lost end to end, \
                 so their bounds do not guarantee the whole. Tighten their `drop:` or loosen \
                 the event chain's",
                whole.drop_rate() * 100.0,
                names.join(", "),
                sum * 100.0
            ));
        }
    }
    out
}

/// The key under `topics:` that `name` (a path's input or output) names:
/// itself, or the same name with or without the root's leading `/`.
fn topic_key(manifest: &Manifest, name: &str) -> Option<String> {
    if manifest.topics.contains_key(name) {
        return Some(name.to_string());
    }
    let other = match name.strip_prefix('/') {
        Some(rel) => rel.to_string(),
        None => format!("/{name}"),
    };
    manifest.topics.contains_key(&other).then_some(other)
}

/// The vertex an endpoint reference (`node/endpoint`, or `scope/...`) sits on.
fn vertex(graph: &DataflowGraph, ep_ref: &str) -> Option<NodeIndex> {
    let (owner, _) = ep_ref.split_once('/')?;
    graph.index_map.get(owner).copied()
}

fn reach(graph: &DataflowGraph, from: &[NodeIndex], dir: Direction) -> HashSet<NodeIndex> {
    let mut seen: HashSet<NodeIndex> = from.iter().copied().collect();
    let mut queue: VecDeque<NodeIndex> = from.iter().copied().collect();
    while let Some(v) = queue.pop_front() {
        for w in graph.graph.neighbors_directed(v, dir) {
            if seen.insert(w) {
                queue.push_back(w);
            }
        }
    }
    seen
}

/// The topics of this manifest on a scope path's route: its input and output
/// topics, and every topic edge between a vertex reachable from the inputs
/// and one that reaches the outputs.
fn route_topics(
    manifest: &Manifest,
    graph: &DataflowGraph,
    inputs: &[String],
    outputs: &[String],
) -> BTreeSet<String> {
    let ins: Vec<String> = inputs
        .iter()
        .filter_map(|t| topic_key(manifest, t))
        .collect();
    let outs: Vec<String> = outputs
        .iter()
        .filter_map(|t| topic_key(manifest, t))
        .collect();
    let mut topics: BTreeSet<String> = ins.iter().chain(outs.iter()).cloned().collect();
    let starts: Vec<NodeIndex> = ins
        .iter()
        .flat_map(|t| manifest.topics[t].subscribers.iter())
        .filter_map(|r| vertex(graph, r))
        .collect();
    let ends: Vec<NodeIndex> = outs
        .iter()
        .flat_map(|t| manifest.topics[t].publishers.iter())
        .filter_map(|r| vertex(graph, r))
        .collect();
    let fwd = reach(graph, &starts, Direction::Outgoing);
    let bwd = reach(graph, &ends, Direction::Incoming);
    for e in graph.graph.edge_indices() {
        let (a, b) = graph.graph.edge_endpoints(e).expect("edge");
        if fwd.contains(&a) && bwd.contains(&a) && fwd.contains(&b) && bwd.contains(&b) {
            topics.insert(graph.graph[e].topic.clone());
        }
    }
    topics
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(n: u32, w: u32) -> DropCount {
        DropCount { n, w }
    }

    #[test]
    fn a_part_looser_than_the_whole_is_reported_alone() {
        let f = judge_route(
            &c(1, 10),
            &[("/a".into(), c(2, 10)), ("/b".into(), c(1, 100))],
        );
        assert_eq!(f.len(), 1, "{f:?}");
        assert!(
            f[0].contains("topic '/a'") && f[0].contains("part looser"),
            "{f:?}"
        );
    }

    /// composition-proofs.md theorem 5: each hop within the whole, but
    /// together past it, is not guaranteed by its parts.
    #[test]
    fn parts_that_sum_past_the_whole_are_reported() {
        let f = judge_route(
            &c(1, 10),
            &[("/a".into(), c(1, 20)), ("/b".into(), c(1, 15))],
        );
        assert_eq!(f.len(), 1, "{f:?}");
        assert!(f[0].contains("together permit 11.67%"), "{f:?}");
    }

    #[test]
    fn parts_within_the_whole_together_are_clean() {
        assert!(
            judge_route(
                &c(1, 10),
                &[("/a".into(), c(1, 20)), ("/b".into(), c(1, 20))]
            )
            .is_empty()
        );
    }
}
