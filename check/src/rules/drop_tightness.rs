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
            let route = route_topics(manifest, graph, &inputs, &path.output);
            // Theorem 5 composes only over 1:1 forwarding: a route through a
            // resampling node is skipped, the chain's drop being then the
            // downstream topic's own (register K18).
            if crosses_resampling(manifest, &inputs, &route) {
                continue;
            }
            let parts: Vec<(String, DropCount)> = route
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
/// composition-proofs.md theorem 5 composes COUNTS over a COMMON window, the
/// whole's `W` (register K18): a hop bounded by `{ max: n, in: w }` may lose
/// at most [`losses_in`]`(W)` of any `W` consecutive messages, and the route
/// at most their sum (the union bound, sound for a route that forwards each
/// message once). Two clauses:
/// - a part looser than the whole: one hop alone may lose more of `W` than
///   the whole permits;
/// - otherwise, parts whose counts sum past the whole: the hops together
///   may. The bound is then not guaranteed by its parts, though a run may
///   still meet it.
///
/// Comparing the RATIOS `n / w` instead, as this did before v0.3.42, read
/// a chain `{ max: 1, in: 10 }` over a hop `{ max: 10, in: 100 }` as tight,
/// though the hop may lose ten consecutive messages.
pub fn judge_route(whole: &DropCount, parts: &[(String, DropCount)]) -> Vec<String> {
    let mut out = Vec::new();
    let w = whole.w;
    for (topic, part) in parts {
        let l = losses_in(part, w);
        if l > whole.n {
            out.push(format!(
                "permits a loss of {whole} end to end, but topic '{topic}' on its route \
                 permits {part}, which may lose {l} of any {w} consecutive messages on one \
                 hop: a part looser than the whole. Tighten `topics.{topic}.drop` or loosen \
                 the event chain's"
            ));
        }
    }
    if out.is_empty() && parts.len() > 1 {
        let sum: u64 = parts.iter().map(|(_, p)| u64::from(losses_in(p, w))).sum();
        if sum > u64::from(whole.n) {
            let names: Vec<&str> = parts.iter().map(|(t, _)| t.as_str()).collect();
            out.push(format!(
                "permits a loss of {whole} end to end, but the topics on its route ({}) \
                 together may lose {sum} of any {w} consecutive messages: a message lost on \
                 any hop is lost end to end, so their bounds do not guarantee the whole. \
                 Tighten their `drop:` or loosen the event chain's",
                names.join(", ")
            ));
        }
    }
    out
}

/// The most a stream bounded by `part` (`{ max: n, in: w }`) may lose in any
/// `window` consecutive messages: those messages lie in at most
/// `ceil(window / w)` consecutive windows of `w`, each losing at most `n`,
/// and no more than `window` can be lost.
pub fn losses_in(part: &DropCount, window: u32) -> u32 {
    if part.w == 0 {
        return window;
    }
    let windows = u64::from(window).div_ceil(u64::from(part.w));
    (windows * u64::from(part.n)).min(u64::from(window)) as u32
}

/// Whether a node publishes a route topic (other than the chain's inputs)
/// from a path that resamples ([`ros_launch_manifest_types::PathDecl::resamples`]).
fn crosses_resampling(manifest: &Manifest, inputs: &[String], route: &BTreeSet<String>) -> bool {
    let ins: HashSet<String> = inputs
        .iter()
        .filter_map(|t| topic_key(manifest, t))
        .collect();
    manifest.nodes.iter().any(|(node, decl)| {
        decl.paths.values().filter(|p| p.resamples()).any(|p| {
            p.output.iter().any(|ep| {
                let r = format!("{node}/{ep}");
                route
                    .iter()
                    .filter(|t| !ins.contains(*t))
                    .any(|t| manifest.topics[t].publishers.contains(&r))
            })
        })
    })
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
        assert!(f[0].contains("together may lose 2 of any 10"), "{f:?}");
    }

    /// Register K18: equal ratios over different windows are not equal
    /// bounds. A hop `{ max: 10, in: 100 }` may lose 10 in a row, past a
    /// chain's `{ max: 1, in: 10 }`.
    #[test]
    fn a_wider_hop_window_is_counted_in_the_chains() {
        let f = judge_route(&c(1, 10), &[("/a".into(), c(10, 100))]);
        assert_eq!(f.len(), 1, "{f:?}");
        assert!(f[0].contains("may lose 10 of any 10"), "{f:?}");
        assert_eq!(losses_in(&c(1, 20), 10), 1);
        assert_eq!(losses_in(&c(1, 15), 10), 1);
        assert_eq!(losses_in(&c(2, 5), 12), 6);
        assert_eq!(losses_in(&c(9, 10), 4), 4);
    }

    #[test]
    fn parts_within_the_whole_together_are_clean() {
        assert!(
            judge_route(
                &c(2, 10),
                &[("/a".into(), c(1, 20)), ("/b".into(), c(1, 20))]
            )
            .is_empty()
        );
        // Two hops of 1 in 20 may each lose one of the same 10 messages:
        // 2 > 1 (the ratio sum, 5% + 5% = 10%, read this as clean).
        assert!(
            !judge_route(
                &c(1, 10),
                &[("/a".into(), c(1, 20)), ("/b".into(), c(1, 20))]
            )
            .is_empty()
        );
    }
}
