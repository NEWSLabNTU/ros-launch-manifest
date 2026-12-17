//! Rule: an event chain's end-to-end outage holds over its hops (since
//! v0.3.48, nano-ros #6880; `drop-tightness` before, over loss counts).
//!
//! An event chain's loss is stated in time, as the `max_outage` of its last
//! subscribers (the subscribers of its outputs). A hop subscriber on the
//! chain's route that states its own `max_outage` may stay silent that long,
//! and its silence reaches the chain's end after the latency from the hop's
//! take to the end's take: the node paths' `max_latency` and each topic
//! hop's transport along the route, the same terms `chain-latency` charges.
//! So each such hop must satisfy
//! `hop.max_outage + latency(hop -> end) <= end.max_outage`; a hop that does
//! not is a part looser than its whole.
//!
//! This is the per-manifest check: the route is the topics of this manifest
//! between the chain's inputs and outputs. A consumer that merges a launch
//! tree checks the same thing on the global graph with [`judge_hop`].

use super::ValidationRule;
use crate::{CheckContext, graph::DataflowGraph};
use petgraph::{Direction, graph::NodeIndex, visit::EdgeRef};
use ros_launch_manifest_types::{Manifest, OptBound};
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

pub struct OutageTightnessRule;

impl ValidationRule for OutageTightnessRule {
    fn id(&self) -> &str {
        "outage-tightness"
    }

    fn check(&self, manifest: &Manifest, graph: &DataflowGraph, ctx: &mut CheckContext) {
        for (chain, path) in &manifest.paths {
            let inputs = match path.effective_trigger() {
                ros_launch_manifest_types::EffectiveTrigger::Input(eps) => eps,
                _ => Vec::new(),
            };
            let outs: BTreeSet<String> = path
                .output
                .iter()
                .filter_map(|t| topic_key(manifest, t))
                .collect();
            let ends = outage_subscribers(manifest, outs.iter());
            if ends.is_empty() {
                continue;
            }
            let route = route_topics(manifest, graph, &inputs, &path.output);
            let hops: Vec<_> = outage_subscribers(manifest, route.iter())
                .into_iter()
                .filter(|h| !ends.iter().any(|e| e.0 == h.0))
                .collect();
            for (end_ref, end_ms) in &ends {
                let Some(end_v) = vertex(graph, end_ref) else {
                    continue;
                };
                for (hop_ref, hop_ms) in &hops {
                    let Some(hop_v) = vertex(graph, hop_ref) else {
                        continue;
                    };
                    let Some(lat) = latency_between(manifest, graph, hop_v, end_v) else {
                        continue; // the hop does not lead to this end
                    };
                    if let Some(finding) = judge_hop(*end_ms, *hop_ms, lat) {
                        ctx.warning(
                            self.id(),
                            &format!("event_chains.{chain}"),
                            format!(
                                "event chain '{chain}': its end '{end_ref}' {finding} at hop '{hop_ref}'. Tighten the hop's `max_outage` or relax the end's"
                            ),
                        );
                    }
                }
            }
        }
    }
}

/// The one clause of `outage-tightness`, which rlm's per-manifest rule and
/// a consumer's merged-graph rule both call: a hop that may stay silent
/// `hop_ms` reaches the end `latency_ms` later, so the end sees a silence of
/// up to their sum. `None` when that fits in `end_ms`; otherwise the message
/// tail.
pub fn judge_hop(end_ms: f64, hop_ms: f64, latency_ms: f64) -> Option<String> {
    let reach = hop_ms + latency_ms;
    (reach > end_ms).then(|| {
        format!(
            "tolerates an outage of {end_ms}ms, but a hop may be silent {hop_ms}ms and its \
             silence arrives {latency_ms}ms later: {reach}ms, past the end's bound,"
        )
    })
}

/// The subscribers of `topics` declared in this manifest that state a
/// `max_outage`, as (`node/endpoint`, ms).
fn outage_subscribers<'a>(
    manifest: &Manifest,
    topics: impl Iterator<Item = &'a String>,
) -> Vec<(String, f64)> {
    let mut out = Vec::new();
    for t in topics {
        for sref in &manifest.topics[t].subscribers {
            let Some((n, e)) = sref.split_once('/') else {
                continue;
            };
            if let Some(ms) = manifest
                .nodes
                .get(n)
                .and_then(|d| d.subscribers.get(e))
                .and_then(|p| p.max_outage.ms())
            {
                out.push((sref.clone(), ms));
            }
        }
    }
    out
}

/// A node's processing on the route: the largest `max_latency` of its paths.
fn node_latency_ms(manifest: &Manifest, graph: &DataflowGraph, v: NodeIndex) -> f64 {
    manifest
        .nodes
        .get(graph.graph[v].name())
        .map(|d| {
            d.paths
                .values()
                .filter_map(|p| p.max_latency.ms())
                .fold(0.0, f64::max)
        })
        .unwrap_or(0.0)
}

/// The longest latency from a take at `from` to a take at `to`: each node
/// left adds its processing and each topic crossed its transport. `None`
/// when `to` is not reachable from `from`. A cycle is walked once.
fn latency_between(
    manifest: &Manifest,
    graph: &DataflowGraph,
    from: NodeIndex,
    to: NodeIndex,
) -> Option<f64> {
    fn walk(
        manifest: &Manifest,
        graph: &DataflowGraph,
        v: NodeIndex,
        to: NodeIndex,
        on_path: &mut HashSet<NodeIndex>,
        memo: &mut HashMap<NodeIndex, Option<f64>>,
    ) -> Option<f64> {
        if v == to {
            return Some(0.0);
        }
        if let Some(m) = memo.get(&v) {
            return *m;
        }
        if !on_path.insert(v) {
            return None;
        }
        let here = node_latency_ms(manifest, graph, v);
        let best = graph
            .graph
            .edges_directed(v, Direction::Outgoing)
            .filter_map(|e| {
                let rest = walk(manifest, graph, e.target(), to, on_path, memo)?;
                let t = manifest
                    .topic_transport_ms(&e.weight().topic)
                    .unwrap_or(0.0);
                Some(here + t + rest)
            })
            .reduce(f64::max);
        on_path.remove(&v);
        memo.insert(v, best);
        best
    }
    walk(
        manifest,
        graph,
        from,
        to,
        &mut HashSet::new(),
        &mut HashMap::new(),
    )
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
    use crate::run_checks;
    use ros_launch_manifest_types::parse_manifest_str;

    const CHAIN: &str = "nodes:\n  filter:\n    sub: { raw: { max_outage: HOP } }\n    pub: { filtered: {} }\n    paths: { main: { trigger: { input: [raw] }, output: [filtered], max_latency: 10ms } }\n  tracker:\n    sub: { filtered: { link: l, max_outage: END } }\nlinks:\n  l: { max_transport: 5ms }\ntopics:\n  /sensor/raw: { type: T, sub: [filter/raw] }\n  filtered: { type: T, pub: [filter/filtered], sub: [tracker/filtered] }\nevent_chains:\n  e2e:\n    trigger: { input: [/sensor/raw] }\n    output: [filtered]\n    max_latency: 100ms\n";

    fn findings(hop: &str, end: &str) -> Vec<String> {
        let m = parse_manifest_str(&CHAIN.replace("HOP", hop).replace("END", end)).unwrap();
        run_checks(&m)
            .diagnostics
            .into_iter()
            .filter(|d| d.rule_id == "outage-tightness")
            .map(|d| d.message)
            .collect()
    }

    /// The hop's 100 ms reaches the end 10 + 5 ms later: 115 ms.
    #[test]
    fn a_hop_outage_plus_its_latency_must_fit_the_ends() {
        assert!(findings("100ms", "115ms").is_empty());
        let f = findings("100ms", "110ms");
        assert_eq!(f.len(), 1, "{f:?}");
        assert!(f[0].contains("115ms"), "{f:?}");
        assert_eq!(judge_hop(10.0, 5.0, 5.0), None);
        assert!(judge_hop(10.0, 6.0, 5.0).is_some());
    }
}
