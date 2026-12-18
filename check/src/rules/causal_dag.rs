//! Rule: the causal path graph (excluding state edges) must be acyclic.

use super::ValidationRule;
use crate::{CheckContext, graph::DataflowGraph};
use petgraph::algo::tarjan_scc;
use petgraph::visit::EdgeRef;
use ros_launch_manifest_types::Manifest;

pub struct CausalDagRule;

impl ValidationRule for CausalDagRule {
    fn id(&self) -> &str {
        "causal-dag"
    }

    fn check(&self, _manifest: &Manifest, graph: &DataflowGraph, ctx: &mut CheckContext) {
        // The graph builder leaves out sampled edges, so a cycle here is a
        // cycle with no delay element on it: an algebraic loop
        // (docs/design/feedback-loops.md). Name each one.
        let mut loops: Vec<String> = tarjan_scc(&graph.graph)
            .into_iter()
            .filter(|scc| scc.len() > 1 || graph.graph.find_edge(scc[0], scc[0]).is_some())
            .map(|scc| {
                let mut names: Vec<&str> = scc.iter().map(|i| graph.graph[*i].name()).collect();
                names.sort_unstable();
                let mut topics: Vec<&str> = graph
                    .graph
                    .edge_references()
                    .filter(|e| scc.contains(&e.source()) && scc.contains(&e.target()))
                    .map(|e| e.weight().topic.as_str())
                    .collect();
                topics.sort_unstable();
                topics.dedup();
                format!("{} over {}", names.join(", "), topics.join(", "))
            })
            .collect();
        loops.sort();
        if !loops.is_empty() {
            ctx.error(
                self.id(),
                "graph",
                format!(
                    "the causal dataflow graph has an algebraic loop, a cycle with no delay \
                     element on it: {}. Each message would release the cycle again. Mark the \
                     feedback input `sampled: true` and name the path that reads it in `reads:`",
                    loops.join("; ")
                ),
            );
        }
    }
}
