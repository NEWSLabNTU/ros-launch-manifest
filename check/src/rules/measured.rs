//! Rules: a target's measured paths and ages against the design
//! (contract-semantics.md 2.3, the *fact against design* class; register
//! K33).
//!
//! A path's `max_latency` and a subscriber's `max_latency` (since v0.3.48;
//! the data age `max_age` before) are designed bounds,
//! the same on every target. What one target measured lives in its platform
//! file, `measured.paths.<node>/<path>` (take-to-publish response) and
//! `measured.ages.<node>/<subscriber>` (data age at the take: a sample's
//! publish-to-take latency over its one hop, judged against the
//! subscriber's `max_latency`). A measured
//! maximum over the designed bound is reported, as `link-measured-exceeds`
//! reports a link's:
//!
//! - `path-measured-exceeds` (warning);
//! - `age-measured-exceeds` (warning);
//! - `discovery-measured-exceeds` (warning, v0.3.70): a subscriber's measured
//!   time to match, `measured.discovery.<node>/<subscriber>` (an upper bound),
//!   over the target's `discovery.allowance`. With no allowance stated nothing
//!   is reported: a first interval then counts from the subscription's
//!   creation, the strict reading.
//!
//! An absent measurement says nothing: unlike a best-effort link, a path's
//! response and an age can be bounded by analysis, so no `*-unsourced`
//! finding goes with them.

use crate::{Diagnostic, Severity};
use ros_launch_manifest_types::{Manifest, measured::Measured};

/// A node's fully qualified name in namespace `ns`.
fn qualify(ns: &str, name: &str) -> String {
    if name.starts_with('/') {
        return name.to_string();
    }
    let ns = ns.trim_end_matches('/');
    if ns.is_empty() {
        format!("/{name}")
    } else {
        format!("{ns}/{name}")
    }
}

/// Judge `manifest`'s node paths and subscribers against what the target
/// `target` measured. `ns` qualifies the manifest's node names, so an entry
/// keyed by FQN or by bare name both match (`Measured::lookup`).
pub fn judge_measured_on_target(
    manifest: &Manifest,
    target: &str,
    measured: &Measured,
    ns: &str,
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let finding = |rule: &str, path: String, what: String, max: f64, bound: f64| Diagnostic {
        rule_id: rule.to_string(),
        severity: Severity::Warning,
        message: format!(
            "{what}: measured {max}ms on target '{target}', over the designed bound of \
             {bound}ms ({:.2}ms over). Fact against design: make it faster on this target, \
             or raise the bound",
            max - bound
        ),
        path,
        span: None,
    };
    for (node, decl) in &manifest.nodes {
        let fqn = qualify(ns, node);
        for (p, path) in &decl.paths {
            let (Some(bound), Some(obs)) = (
                path.max_latency.as_ref().and_then(|b| b.ms()),
                Measured::lookup(&measured.paths, &fqn, p),
            ) else {
                continue;
            };
            let max = obs.max.as_millis_f64();
            if max > bound {
                out.push(finding(
                    "path-measured-exceeds",
                    format!("nodes.{node}.paths.{p}.max_latency"),
                    format!("path '{node}/{p}' response"),
                    max,
                    bound,
                ));
            }
        }
        for (e, sub) in &decl.subscribers {
            let (Some(bound), Some(obs)) = (
                sub.max_latency.as_ref().and_then(|b| b.ms()),
                Measured::lookup(&measured.ages, &fqn, e),
            ) else {
                continue;
            };
            let max = obs.max.as_millis_f64();
            if max > bound {
                out.push(finding(
                    "age-measured-exceeds",
                    format!("nodes.{node}.sub.{e}.max_latency"),
                    format!("subscriber '{node}/{e}' data age"),
                    max,
                    bound,
                ));
            }
        }
    }
    out
}

/// `discovery-measured-exceeds` (v0.3.70, play_launch #264): each
/// subscriber of `manifest` whose measured time to match on `target` is over
/// the target's discovery allowance (`allowance_ms`, the platform file's
/// `discovery.allowance`). The measurement is an upper bound with no margin.
/// No allowance stated: nothing.
pub fn judge_discovery_on_target(
    manifest: &Manifest,
    target: &str,
    measured: &Measured,
    allowance_ms: Option<f64>,
    ns: &str,
) -> Vec<Diagnostic> {
    let Some(allowance) = allowance_ms else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (node, decl) in &manifest.nodes {
        let fqn = qualify(ns, node);
        for e in decl.subscribers.keys() {
            let Some(obs) = Measured::lookup(&measured.discovery, &fqn, e) else {
                continue;
            };
            let max = obs.max.as_millis_f64();
            if max > allowance {
                out.push(Diagnostic {
                    rule_id: "discovery-measured-exceeds".to_string(),
                    severity: Severity::Warning,
                    message: format!(
                        "subscriber '{node}/{e}' took up to {max}ms to match on target \
                         '{target}'{}, over the discovery allowance of {allowance}ms \
                         ({:.2}ms over): its first interval is not covered. Raise \
                         `discovery.allowance` on this target, or make discovery faster",
                        obs.run
                            .as_deref()
                            .map(|r| format!(" (run {r})"))
                            .unwrap_or_default(),
                        max - allowance
                    ),
                    path: format!("nodes.{node}.sub.{e}"),
                    span: None,
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ros_launch_manifest_types::parse::parse_manifest_str;

    fn judge(measured: &str) -> Vec<Diagnostic> {
        let m = parse_manifest_str(
            "nodes:\n  ctrl:\n    sub: { odom: { max_latency: 20ms } }\n    pub: { cmd: {} }\n    \
             paths: { loop: { trigger: { input: [odom] }, output: [cmd], max_latency: 5ms } }\n",
        )
        .unwrap();
        let measured: Measured = serde_json::from_str(measured).unwrap();
        judge_measured_on_target(&m, "nucleo", &measured, "")
    }

    #[test]
    fn a_path_and_an_age_over_the_design_are_fact_against_design() {
        let d = judge(
            r#"{"paths": {"ctrl/loop": {"max": "7ms"}}, "ages": {"/ctrl/odom": {"max": "25ms"}}}"#,
        );
        let rules: Vec<&str> = d.iter().map(|d| d.rule_id.as_str()).collect();
        assert_eq!(
            rules,
            ["path-measured-exceeds", "age-measured-exceeds"],
            "{d:?}"
        );
        assert!(d[0].message.contains("2.00ms over"), "{}", d[0].message);
    }

    fn judge_discovery(measured: &str, allowance: Option<f64>) -> Vec<Diagnostic> {
        let m = parse_manifest_str("nodes:\n  ctrl:\n    sub: { odom: {} }\n").unwrap();
        let measured: Measured = serde_json::from_str(measured).unwrap();
        judge_discovery_on_target(&m, "orin", &measured, allowance, "")
    }

    #[test]
    fn a_discovery_slower_than_the_allowance_is_named() {
        let slow = r#"{"discovery": {"ctrl/odom": {"max": "180ms", "n": 1, "run": "r1"}}}"#;
        let d = judge_discovery(slow, Some(100.0));
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].rule_id, "discovery-measured-exceeds");
        assert!(d[0].message.contains("(run r1)"), "{}", d[0].message);
        assert!(d[0].message.contains("80.00ms over"), "{}", d[0].message);
        // An allowance that covers it, none stated, or nothing measured.
        assert!(judge_discovery(slow, Some(200.0)).is_empty());
        assert!(judge_discovery(slow, None).is_empty());
        assert!(judge_discovery("{}", Some(1.0)).is_empty());
    }

    #[test]
    fn within_the_design_or_unmeasured_is_clean() {
        assert!(judge(r#"{"paths": {"ctrl/loop": {"max": "4ms"}}}"#).is_empty());
        assert!(judge("{}").is_empty());
    }
}
