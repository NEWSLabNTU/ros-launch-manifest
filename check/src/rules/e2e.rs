//! E2E protection (since v0.3.63, nano-ros #7325).
//!
//! - `e2e-data-id-duplicate` (error): two topics of one contract share a
//!   Data ID, so a receiver could take a frame of one as the other's.
//! - `e2e-required-undeclared` (error): a subscriber states
//!   `e2e: required` and a topic it takes declares no `e2e: { data_id }`.
//!
//! Both see ONE manifest. A topic or subscriber another contract of the tree
//! declares is outside that view, so a consumer that merges the tree
//! re-judges them on its merged index (as it does `dangling-entity`).
//! Whether a topic's carrier is stated is the realization's
//! (`RealizationNote::CarrierUnstated`), and whether a target can realize it
//! is the realizer's.

use super::ValidationRule;
use crate::{check::CheckContext, graph::DataflowGraph};
use ros_launch_manifest_types::{E2eRequirement, Manifest};
use std::collections::BTreeMap;

pub struct E2eDataIdDuplicateRule;

impl ValidationRule for E2eDataIdDuplicateRule {
    fn id(&self) -> &str {
        "e2e-data-id-duplicate"
    }

    fn check(&self, manifest: &Manifest, _graph: &DataflowGraph, ctx: &mut CheckContext) {
        let mut first: BTreeMap<u16, &str> = BTreeMap::new();
        for (tname, topic) in &manifest.topics {
            let Some(e) = topic.e2e else { continue };
            match first.get(&e.data_id) {
                None => {
                    first.insert(e.data_id, tname);
                }
                Some(other) => ctx.error(
                    self.id(),
                    &format!("topics.{tname}.e2e.data_id"),
                    format!(
                        "topic '{tname}' takes Data ID {:#06x}, which '{other}' already has: a \
                         receiver checks a frame's Data ID to tell the topics apart, so each \
                         protected topic needs its own",
                        e.data_id
                    ),
                ),
            }
        }
    }
}

pub struct E2eRequiredUndeclaredRule;

impl ValidationRule for E2eRequiredUndeclaredRule {
    fn id(&self) -> &str {
        "e2e-required-undeclared"
    }

    fn check(&self, manifest: &Manifest, _graph: &DataflowGraph, ctx: &mut CheckContext) {
        for (tname, topic) in &manifest.topics {
            if topic.e2e.is_some() {
                continue;
            }
            for sref in &topic.subscribers {
                let Some((n, e)) = sref.split_once('/') else {
                    continue;
                };
                let Some(props) = manifest.nodes.get(n).and_then(|d| d.subscribers.get(e)) else {
                    continue; // declared in another manifest: judged there
                };
                if props.e2e != Some(E2eRequirement::Required) {
                    continue;
                }
                ctx.error(
                    self.id(),
                    &format!("nodes.{n}.sub.{e}.e2e"),
                    format!(
                        "subscriber '{sref}' takes only E2E protected samples, and its topic \
                         '{tname}' declares no protection: state `topics.{tname}.e2e: {{ \
                         data_id: <0..=0xFFFF> }}`"
                    ),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::check::run_checks;
    use ros_launch_manifest_types::parse::parse_manifest_str;

    fn errors(yaml: &str) -> Vec<(String, String)> {
        let m = parse_manifest_str(yaml).expect("parse");
        run_checks(&m)
            .diagnostics
            .into_iter()
            .filter(|d| d.rule_id.starts_with("e2e-"))
            .map(|d| (d.rule_id, d.path))
            .collect()
    }

    #[test]
    fn a_data_id_belongs_to_one_topic() {
        let yaml = "nodes:\n  p: { pub: { a: {}, b: {} } }\ntopics:\n  /a: { type: T, pub: [p/a], e2e: { data_id: 0x0101 } }\n  /b: { type: T, pub: [p/b], e2e: { data_id: 257 } }\n";
        assert_eq!(
            errors(yaml),
            vec![(
                "e2e-data-id-duplicate".into(),
                "topics./b.e2e.data_id".into()
            )]
        );
        let ok = yaml.replace("data_id: 257", "data_id: 0x0102");
        assert!(errors(&ok).is_empty());
    }

    #[test]
    fn a_required_subscriber_needs_a_protected_topic() {
        let yaml = "nodes:\n  s: { sub: { a: { e2e: required } } }\ntopics:\n  /a: { type: T, sub: [s/a] }\n";
        assert_eq!(
            errors(yaml),
            vec![("e2e-required-undeclared".into(), "nodes.s.sub.a.e2e".into())]
        );
        let ok = yaml.replace(
            "{ type: T, sub: [s/a] }",
            "{ type: T, sub: [s/a], e2e: { data_id: 1 } }",
        );
        assert!(errors(&ok).is_empty());
    }
}
