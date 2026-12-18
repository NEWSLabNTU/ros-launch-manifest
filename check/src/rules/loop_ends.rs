//! Rule `loop-ends`: an event chain whose input and output topics overlap
//! states a feedback loop only in one form, one input topic that is its one
//! output (docs/design/feedback-loops.md). Any other overlap has no defined
//! meaning, and `derive` skips the chain as `ChainSkip::LoopEnds`.

use super::ValidationRule;
use crate::{CheckContext, graph::DataflowGraph};
use ros_launch_manifest_types::{EffectiveTrigger, Manifest};

pub struct LoopEndsRule;

impl ValidationRule for LoopEndsRule {
    fn id(&self) -> &str {
        "loop-ends"
    }

    fn check(&self, manifest: &Manifest, _graph: &DataflowGraph, ctx: &mut CheckContext) {
        for (name, chain) in &manifest.paths {
            let EffectiveTrigger::Input(inputs) = chain.effective_trigger() else {
                continue;
            };
            let outputs = &chain.output;
            let is_loop = inputs.len() == 1 && &inputs == outputs;
            if is_loop || !inputs.iter().any(|t| outputs.contains(t)) {
                continue;
            }
            ctx.error(
                self.id(),
                &format!("event_chains.{name}"),
                format!(
                    "event chain '{name}' has input and output topics that overlap: a feedback \
                     loop is stated with one input topic that is also its one output, and the \
                     loop's latency bounds the time from a publication of that topic to the \
                     first later one that depends on it or on a newer one. Split the chain, or \
                     state the loop on one topic"
                ),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::rules::ValidationRule;
    use crate::run_checks;
    use ros_launch_manifest_types::parse_manifest_str;

    fn run(yaml: &str) -> Vec<(String, String)> {
        let m = parse_manifest_str(yaml).expect("parses");
        run_checks(&m)
            .diagnostics
            .into_iter()
            .filter(|d| d.rule_id == super::LoopEndsRule.id())
            .map(|d| (d.rule_id, d.path))
            .collect()
    }

    fn chain(input: &str, output: &str) -> String {
        format!(
            "event_chains:\n  l: {{ trigger: {{ input: [{input}] }}, output: [{output}], \
             max_latency: 10ms }}\n"
        )
    }

    #[test]
    fn a_loop_is_one_topic_at_both_ends() {
        assert!(run(&chain("x", "x")).is_empty());
        assert!(run(&chain("x", "y")).is_empty());
        assert_eq!(
            run(&chain("x, y", "x")),
            [("loop-ends".into(), "event_chains.l".into())]
        );
        assert_eq!(run(&chain("x", "x, y")).len(), 1);
    }
}
