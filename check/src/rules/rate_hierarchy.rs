//! Rule: rate hierarchy.
//!
//! Lower bounds: `pub.min_rate_hz >= topic.rate_hz >= max(sub.min_rate_hz)`.
//!
//! Kinds (proof-plan.md C3): a publisher promising less than the topic's
//! rate, and a rate held against aperiodic publishers, are design misfits
//! (the publisher at its stated limit misses the rate); a subscriber's
//! `min_rate` or any `max_rate` against the topic's exact rate is
//! infeasible.
//!
//! Upper bounds (phase 70): `pub.max_rate_hz >= topic.rate_hz` and
//! `topic.rate_hz <= min(sub.max_rate_hz)`. `max_rate_hz` was parsed and
//! lowered for its whole life and read by no rule — which is backwards for
//! queue overrun, since the OVER-fast publisher is the one that overruns a
//! subscriber. A subscriber's `max_rate_hz` is the rate it can drain; a topic
//! faster than that backs up regardless of scheduling.
//!
//! The topic rate is a written one, and only where the manifest derives no
//! rate (register K10): there it is the author's assumption about a source
//! the manifest does not describe, and the hierarchy is the check that it
//! is consistent. Where the timers derive the rate, the written copy is an
//! assertion a consumer judges (`rate-mismatch`), and the derived rate is
//! judged against the endpoints by the consumer's `min-rate-mismatch` and
//! `derived-rate-hierarchy`. A publisher's `min_rate` below the rate its own
//! timer produces is a loose bound, not an error, so this rule must not
//! read a derived rate.

use super::ValidationRule;
use crate::{CheckContext, check::Refusal, graph::DataflowGraph};
use ros_launch_manifest_types::{Manifest, OptBound};

pub struct RateHierarchyRule;

impl ValidationRule for RateHierarchyRule {
    fn id(&self) -> &str {
        "rate-hierarchy"
    }

    fn check(&self, manifest: &Manifest, _graph: &DataflowGraph, ctx: &mut CheckContext) {
        let rates = crate::rates::assumed_rates(manifest);
        let effective = crate::rates::topic_rates(manifest);
        for (topic_name, topic) in &manifest.topics {
            check_on_demand(self.id(), topic_name, topic, manifest, ctx);
            // Upper bounds read the rate the topic carries: derived where
            // the manifest determines it, else the written one (register
            // K26). A derived rate above a declared ceiling is the
            // contradiction itself; unlike a lower bound, no derived rate
            // makes a ceiling loose rather than wrong.
            if let Some(Some(rate)) = effective.get(topic_name) {
                check_upper_bounds(self.id(), topic_name, topic, *rate, manifest, ctx);
            }
            let topic_rate = match rates.get(topic_name).copied() {
                Some(r) => r,
                None => continue,
            };

            // Check publisher min_rate_hz >= topic rate_hz
            for pub_ref in &topic.publishers {
                if let Some(rate) = resolve_pub_min_rate(pub_ref, manifest)
                    && rate < topic_rate
                {
                    ctx.refuse(
                            self.id(),
                            Refusal::DesignMisfit,
                            &format!("topics.{topic_name}"),
                            format!(
                                "publisher '{pub_ref}' min_rate ({rate} Hz) < topic rate ({topic_rate} Hz)"
                            ),
                        );
                }
            }

            // Check topic rate_hz >= max(sub.min_rate_hz)
            let mut max_sub_rate: Option<(f64, String)> = None;
            for sub_ref in &topic.subscribers {
                if let Some(rate) = resolve_sub_min_rate(sub_ref, manifest)
                    && max_sub_rate.as_ref().is_none_or(|(r, _)| rate > *r)
                {
                    max_sub_rate = Some((rate, sub_ref.clone()));
                }
            }
            if let Some((sub_rate, sub_ref)) = max_sub_rate
                && topic_rate < sub_rate
            {
                ctx.refuse(
                        self.id(),
                        Refusal::Infeasible,
                        &format!("topics.{topic_name}"),
                        format!(
                            "topic rate ({topic_rate} Hz) < subscriber '{sub_ref}' min_rate ({sub_rate} Hz)"
                        ),
                    );
            }
        }
    }
}

/// `max_rate` (contract-semantics.md 4.3): a subscriber cannot drain a topic
/// faster than it declares it can consume, and a publisher cannot publish
/// faster than it declares. A publisher's own rate is the topic's only when
/// it is the topic's one publisher (with several, the topic carries their
/// sum), so a publisher's ceiling is judged only there.
fn check_upper_bounds(
    rule_id: &str,
    topic_name: &str,
    topic: &ros_launch_manifest_types::TopicDecl,
    topic_rate: f64,
    manifest: &Manifest,
    ctx: &mut CheckContext,
) {
    for pub_ref in topic
        .publishers
        .iter()
        .filter(|_| topic.publishers.len() == 1)
    {
        if let Some(max) =
            resolve_endpoint(pub_ref, manifest, |n| &n.publishers).and_then(|p| p.max_rate_hz.hz())
            && topic_rate > max
        {
            ctx.refuse(
                rule_id,
                Refusal::Infeasible,
                &format!("topics.{topic_name}"),
                format!("topic rate ({topic_rate} Hz) > publisher '{pub_ref}' max_rate ({max} Hz)"),
            );
        }
    }
    for sub_ref in &topic.subscribers {
        if let Some(max) =
            resolve_endpoint(sub_ref, manifest, |n| &n.subscribers).and_then(|p| p.max_rate_hz.hz())
            && topic_rate > max
        {
            ctx.refuse(
                rule_id,
                Refusal::Infeasible,
                &format!("topics.{topic_name}"),
                format!(
                    "topic rate ({topic_rate} Hz) > subscriber '{sub_ref}' max_rate \
                     ({max} Hz) — it will be overrun regardless of scheduling"
                ),
            );
        }
    }
}

fn resolve_endpoint<'a, F>(
    ep_ref: &str,
    manifest: &'a Manifest,
    select: F,
) -> Option<&'a ros_launch_manifest_types::EndpointProps>
where
    F: Fn(
        &'a ros_launch_manifest_types::NodeDecl,
    ) -> &'a std::collections::BTreeMap<String, ros_launch_manifest_types::EndpointProps>,
{
    let (node_name, ep_name) = ep_ref.split_once('/')?;
    let node = manifest.nodes.get(node_name)?;
    select(node).get(ep_name)
}

/// Resolve "node/endpoint" to the publisher's min_rate_hz.
fn resolve_pub_min_rate(pub_ref: &str, manifest: &Manifest) -> Option<f64> {
    resolve_endpoint(pub_ref, manifest, |n| &n.publishers)?
        .min_rate_hz
        .hz()
}

/// An on-demand publisher (`on_demand: true`, v0.1.49)
/// promises no rate, so nothing may be held to one on its account: a topic
/// `rate_hz` beside it is a claim no publisher makes, and when every
/// publisher of the topic is on demand, a subscriber's `min_rate_hz` is a
/// requirement nothing can meet. A `sampled: true` subscriber reads the latest
/// value and requires no rate, so it is not held to one either.
fn check_on_demand(
    id: &str,
    topic_name: &str,
    topic: &ros_launch_manifest_types::TopicDecl,
    manifest: &Manifest,
    ctx: &mut CheckContext,
) {
    let on_demand: Vec<&String> = topic
        .publishers
        .iter()
        .filter(|p| {
            resolve_endpoint(p, manifest, |n| &n.publishers)
                .is_some_and(|e| e.aperiodic == Some(true))
        })
        .collect();
    let Some(first) = on_demand.first() else {
        return;
    };
    if let Some(rate) = topic.rate_hz {
        ctx.refuse(
            id,
            Refusal::DesignMisfit,
            &format!("topics.{topic_name}"),
            format!(
                "topic rate ({rate} Hz) beside aperiodic publisher '{first}', which promises no \
                 rate (`aperiodic: true`)"
            ),
        );
    }
    if on_demand.len() != topic.publishers.len() {
        return;
    }
    for sub_ref in &topic.subscribers {
        let Some(sub) = resolve_endpoint(sub_ref, manifest, |n| &n.subscribers) else {
            continue;
        };
        if sub.state == Some(true) {
            continue;
        }
        if let Some(rate) = sub.min_rate_hz.hz() {
            ctx.refuse(
                id,
                Refusal::DesignMisfit,
                &format!("topics.{topic_name}"),
                format!(
                    "subscriber '{sub_ref}' requires min_rate ({rate} Hz), but every publisher of \
                     the topic is aperiodic (`aperiodic: true` on '{first}') and promises no rate"
                ),
            );
        }
    }
}

/// Resolve "node/endpoint" to the subscriber's min_rate_hz.
fn resolve_sub_min_rate(sub_ref: &str, manifest: &Manifest) -> Option<f64> {
    resolve_endpoint(sub_ref, manifest, |n| &n.subscribers)?
        .min_rate_hz
        .hz()
}

#[cfg(test)]
mod max_rate_tests {
    use super::*;
    use crate::CheckContext;
    use ros_launch_manifest_types::parse::parse_manifest_str;

    fn errors(yaml: &str) -> Vec<String> {
        let manifest = parse_manifest_str(yaml).unwrap();
        let graph = DataflowGraph::build(&manifest);
        let mut ctx = CheckContext::new();
        RateHierarchyRule.check(&manifest, &graph, &mut ctx);
        ctx.diagnostics
            .into_iter()
            .filter(|d| d.severity == crate::Severity::Error)
            .map(|d| d.message)
            .collect()
    }

    /// The finding that motivated this: a topic faster than its subscriber
    /// can drain was accepted in silence.
    #[test]
    fn a_topic_faster_than_a_subscriber_can_drain_is_an_error() {
        let yaml = "version: 1\nnodes:\n  src:\n    pub:\n      out: {}\n  ekf:\n    sub:\n      in:\n        max_rate: 20Hz\ntopics:\n  data:\n    type: T\n    rate: 50Hz\n    pub: [src/out]\n    sub: [ekf/in]\n";
        let errs = errors(yaml);
        assert_eq!(errs.len(), 1, "{errs:?}");
        assert!(errs[0].contains("max_rate (20 Hz)"), "{errs:?}");
    }

    #[test]
    fn a_topic_faster_than_its_publisher_can_publish_is_an_error() {
        let yaml = "version: 1\nnodes:\n  src:\n    pub:\n      out:\n        max_rate: 10Hz\ntopics:\n  data:\n    type: T\n    rate: 50Hz\n    pub: [src/out]\n";
        let errs = errors(yaml);
        assert_eq!(errs.len(), 1, "{errs:?}");
        assert!(
            errs[0].contains("publisher 'src/out' max_rate (10 Hz)"),
            "{errs:?}"
        );
    }

    /// Phase 85 D3: an on-demand publisher holds nobody to a rate, and
    /// nobody may hold it to one.
    #[test]
    fn an_on_demand_publisher_promises_no_rate() {
        let base = "version: 1\nnodes:\n  op:\n    pub:\n      limit: { aperiodic: true }\n  planner:\n    sub:\n      limit: SUB\ntopics:\n  limit:\n    type: T\n    pub: [op/limit]\n    sub: [planner/limit]\n";
        // Nobody requires a rate: clean.
        assert!(errors(&base.replace("SUB", "{}")).is_empty());
        // A read-latest subscriber requires none either.
        assert!(errors(&base.replace("SUB", "{ min_rate: 10Hz, sampled: true }")).is_empty());
        let errs = errors(&base.replace("SUB", "{ min_rate: 10Hz }"));
        assert_eq!(errs.len(), 1, "{errs:?}");
        assert!(
            errs[0].contains("subscriber 'planner/limit' requires min_rate (10 Hz)"),
            "{errs:?}"
        );
        let errs = errors(&format!("{}    rate: 10Hz\n", base.replace("SUB", "{}")));
        assert_eq!(errs.len(), 1, "{errs:?}");
        assert!(
            errs[0].contains("beside aperiodic publisher 'op/limit'"),
            "{errs:?}"
        );
    }

    #[test]
    fn a_topic_within_both_bounds_is_clean() {
        let yaml = "version: 1\nnodes:\n  src:\n    pub:\n      out:\n        min_rate: 50Hz\n        max_rate: 100Hz\n  ekf:\n    sub:\n      in:\n        min_rate: 10Hz\n        max_rate: 60Hz\ntopics:\n  data:\n    type: T\n    rate: 50Hz\n    pub: [src/out]\n    sub: [ekf/in]\n";
        assert!(errors(yaml).is_empty());
    }
}
