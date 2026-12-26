//! Validation rules for manifest checking.

mod causal_dag;
mod dangling_entity;
mod e2e;
mod endpoint_topic;
mod endpoint_unique;
mod event_trigger;
mod explicit_trigger;
mod jitter_range;
pub mod links;
mod loop_ends;
pub mod measured;
mod once_durability;
pub mod outage_tightness;
pub mod publish_age;
mod qos_compat;
mod qos_match;
mod queue_drain_rate;
mod rate_hierarchy;
#[cfg(feature = "smt")]
mod satisfiability;
// Built without `smt`: register a STUB under the same rule id that says the
// analysis was not run. A missing rule would be silent under-checking — a
// resolve that reports less than it used to, with nothing marking the gap
// (the same failure shape as a dropped [patch] entry: wrong by omission).
#[cfg(not(feature = "smt"))]
mod satisfiability {
    use super::ValidationRule;
    use crate::{
        check::{CheckContext, Severity},
        graph::DataflowGraph,
    };
    use ros_launch_manifest_types::Manifest;

    pub struct SatisfiabilityRule;

    impl ValidationRule for SatisfiabilityRule {
        fn id(&self) -> &str {
            "satisfiability"
        }
        fn check(&self, _manifest: &Manifest, _graph: &DataflowGraph, ctx: &mut CheckContext) {
            ctx.emit(
                self.id(),
                Severity::Info,
                "",
                "satisfiability analysis not run: this checker was built without the \
                 `smt` feature (z3), so conditional-arg dangling-entity/unreachable-node \
                 checks are unavailable"
                    .to_string(),
            );
        }
    }
}
mod reads;
mod scope_budget;
mod service_type;
mod service_wiring;
mod ceiling_callers;
mod state_consistency;
mod sync_feasibility;
mod transmission;
mod visibility;
mod wiring;

use crate::{check::CheckContext, graph::DataflowGraph};
use ros_launch_manifest_types::Manifest;

/// A validation rule that checks one aspect of the manifest.
pub trait ValidationRule: Send + Sync {
    fn id(&self) -> &str;
    fn check(&self, manifest: &Manifest, graph: &DataflowGraph, ctx: &mut CheckContext);
}

/// Default set of validation rules.
pub fn default_rules() -> Vec<Box<dyn ValidationRule>> {
    vec![
        Box::new(endpoint_unique::EndpointUniqueRule),
        Box::new(wiring::WiringRule),
        Box::new(qos_compat::QosCompatRule),
        Box::new(qos_match::QosMatchRule),
        Box::new(rate_hierarchy::RateHierarchyRule),
        Box::new(scope_budget::ScopeBudgetRule),
        Box::new(causal_dag::CausalDagRule),
        Box::new(loop_ends::LoopEndsRule),
        Box::new(service_wiring::ServiceWiringRule),
        Box::new(ceiling_callers::CeilingCallersRule),
        Box::new(service_type::ServiceTypeRule),
        Box::new(dangling_entity::DanglingEntityRule),
        Box::new(satisfiability::SatisfiabilityRule),
        // NOT registered: `consistency`. The id is live — it is the CROSS-SCOPE
        // rule a consumer's cross-scope manifest loader emits under, and
        // `--rule consistency` filters those diagnostics. What lived here was a
        // no-op body reserving the name for "phase 34.5", counted in the
        // documented rule registry, so a reader of the registry or of a
        // `--rule consistency` run was told a rule ran that did nothing. A
        // reserved id belongs in the docs, not in `default_rules()`.
        Box::new(state_consistency::StateConsistencyRule),
        // Vocabulary v2 rules (Phase 44.2).
        Box::new(explicit_trigger::ExplicitTriggerRule),
        Box::new(once_durability::OnceDurabilityRule),
        Box::new(sync_feasibility::SyncFeasibilityRule),
        Box::new(queue_drain_rate::QueueDrainRateRule),
        // Phase 70: the rules the consumer census found missing.
        Box::new(jitter_range::JitterRangeRule),
        // v0.3.48 (nano-ros #6880): the transmission keys. An event chain's
        // outage over its hops (`drop-tightness` over loss counts before).
        Box::new(outage_tightness::OutageTightnessRule),
        Box::new(transmission::LinkExceedsLatencyRule),
        Box::new(transmission::OutageAperiodicRule),
        Box::new(transmission::OutageZeroRule),
        Box::new(transmission::OutageBelowTakePeriodRule),
        Box::new(transmission::LosslessUnboundedLinkRule),
        Box::new(transmission::DependsOnUnknownRule),
        Box::new(transmission::DependsOnCycleRule),
        Box::new(transmission::AvailabilityUnprovenRule),
        // v0.3.55 (rlm #38): how often outage episodes begin.
        Box::new(transmission::OutagesUnprovenRule),
        Box::new(reads::ReadsUnknownRule),
        Box::new(reads::ReadsQueueSharedRule),
        Box::new(reads::ReadsSelectsUnknownRule),
        Box::new(reads::SampledTriggeringRule),
        Box::new(reads::SampledUnreadRule),
        // v0.3.68 (rlm #128, K54): a path released by a QoS event.
        Box::new(event_trigger::EventTriggerUnknownRule),
        Box::new(event_trigger::EventTriggerQosUnstatedRule),
        Box::new(event_trigger::E2eVerdictUnprotectedRule),
        // v0.3.55 (rlm #23): a subscriber's publish age, composed upstream
        // from where each sample's stamp starts.
        Box::new(publish_age::PublishAgeUnboundedRule),
        Box::new(publish_age::PublishAgeExceedsRule),
        Box::new(publish_age::SourceLatencyForwarderRule),
        // v0.3.63 (nano-ros #7325): E2E protection.
        Box::new(e2e::E2eDataIdDuplicateRule),
        Box::new(e2e::E2eRequiredUndeclaredRule),
        // v0.3.68 (K55): which consumers a topic may have.
        Box::new(visibility::ExportViolatedRule),
        Box::new(visibility::ExternalNotExportedRule),
        Box::new(visibility::VisibilityAndExportsRule),
        Box::new(visibility::ClosureUnknownRule),
        Box::new(visibility::ExportUnusedRule),
    ]
}
