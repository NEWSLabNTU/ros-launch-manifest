//! One manifest described as a [`RateGraph`], so the per-manifest rules
//! read the same derived rates the resolver computes over the merged graph
//! (contract-semantics.md register K10).

use std::collections::BTreeMap;

use ros_launch_manifest_types::{
    EffectiveTrigger, Manifest,
    consequence::{DerivedRate, RateGraph, derive_topic_rates, effective_topic_rate},
};

struct ManifestRates<'m>(&'m Manifest);

fn split(ep_ref: &str) -> Option<(String, String)> {
    let (n, e) = ep_ref.rsplit_once('/')?;
    Some((n.to_string(), e.to_string()))
}

impl RateGraph for ManifestRates<'_> {
    fn topics(&self) -> Vec<String> {
        self.0.topics.keys().cloned().collect()
    }
    fn publishers(&self, topic: &str) -> Option<Vec<(String, String)>> {
        let t = self.0.topics.get(topic)?;
        Some(t.publishers.iter().filter_map(|p| split(p)).collect())
    }
    fn paths_producing(&self, node: &str, endpoint: &str) -> Option<Vec<String>> {
        let n = self.0.nodes.get(node)?;
        Some(
            n.paths
                .iter()
                .filter(|(_, p)| p.output.iter().any(|o| o == endpoint))
                .map(|(name, _)| name.clone())
                .collect(),
        )
    }
    fn path(&self, node: &str, path: &str) -> Option<(EffectiveTrigger, bool)> {
        let p = self.0.nodes.get(node)?.paths.get(path)?;
        Some((p.effective_trigger(), p.sync.is_some()))
    }
    fn sub_topic(&self, node: &str, endpoint: &str) -> Option<String> {
        let r = format!("{node}/{endpoint}");
        self.0
            .topics
            .iter()
            .find(|(_, t)| t.subscribers.iter().any(|s| s == &r))
            .map(|(name, _)| name.clone())
    }
}

/// Every topic's derived rate within this manifest.
pub fn derived_rates(manifest: &Manifest) -> BTreeMap<String, DerivedRate> {
    derive_topic_rates(&ManifestRates(manifest))
}

/// The rate a rule reads for each topic: derived where the manifest
/// determines it, else the written rate (an assumption about a source the
/// manifest does not describe).
pub fn topic_rates(manifest: &Manifest) -> BTreeMap<String, Option<f64>> {
    let derived = derived_rates(manifest);
    manifest
        .topics
        .iter()
        .map(|(name, t)| {
            (
                name.clone(),
                effective_topic_rate(derived.get(name), t.rate_hz),
            )
        })
        .collect()
}

/// The written `rate` of each topic the manifest does NOT derive a rate for:
/// the author's assumption about a source the manifest does not describe
/// (an external publisher, an aperiodic source). Where the manifest derives
/// the rate, the written one is an assertion (`derivable-rate` /
/// `rate-mismatch` in a consumer), never an input, and the topic is absent
/// here.
pub fn assumed_rates(manifest: &Manifest) -> BTreeMap<String, f64> {
    let derived = derived_rates(manifest);
    manifest
        .topics
        .iter()
        .filter(|(name, _)| !matches!(derived.get(*name), Some(DerivedRate::Hz(_))))
        .filter_map(|(name, t)| t.rate_hz.map(|r| (name.clone(), r)))
        .collect()
}
