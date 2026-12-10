//! Rules: links (play_launch phase 97, `docs/design/links.md`; split by
//! contract-semantics.md section 7 decision 4, register K11).
//!
//! A link's `max_transport` is the designed bound, the same for every
//! target; what the transport does is a fact of one target, measured there
//! and stated in that target's platform file (`measured.links.<name>`).
//! Both rules therefore need a target and are judged by
//! [`judge_links_on_target`], which a consumer calls with the platform
//! file's measurements; the per-manifest checker, which has no target,
//! judges no link.
//!
//! - `link-unsourced` (warning; an error under `--strict`): the target
//!   neither measures the link nor states it, so the bound is *unverified*
//!   there.
//! - `link-measured-exceeds` (warning): the target's measured maximum is
//!   over the designed bound, *fact against design*.

use crate::{Diagnostic, Severity};
use ros_launch_manifest_types::{Manifest, measured::Measured};

/// The measured maximum of a link on this target, ms, and where it was
/// read: the platform file, or (deprecated, one release) the contract's own
/// `source: { measured: ... }`.
fn measured_max_ms(manifest: &Manifest, name: &str, measured: &Measured) -> Option<(f64, bool)> {
    if let Some(ms) = measured.link_max_ms(name) {
        return Some((ms, false));
    }
    let link = manifest.links.get(name)?;
    let m = link.max_transport.source.as_ref()?.measured.as_ref()?;
    m.terms
        .iter()
        .map(|t| t.max.as_millis_f64())
        .reduce(f64::max)
        .map(|ms| (ms, true))
}

/// Judge every link of `manifest` on the target `target`, whose platform
/// file measured `measured` (empty without one).
pub fn judge_links_on_target(
    manifest: &Manifest,
    target: &str,
    measured: &Measured,
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for (name, link) in &manifest.links {
        let path = format!("links.{name}.max_transport");
        let Some(bound) = link.max_transport.ms() else {
            continue;
        };
        match measured_max_ms(manifest, name, measured) {
            None => out.push(Diagnostic {
                rule_id: "link-unsourced".to_string(),
                severity: Severity::Warning,
                message: format!(
                    "link '{name}': unverified on target '{target}'. The designed bound is \
                     {bound}ms, and a best-effort link's transport is platform behaviour no \
                     formula bounds; measure it on this target and state it in the platform \
                     file as `measured: {{ links: {{ {name}: {{ max, n, run }} }} }}` \
                     (`play_launch measure` proposes one)"
                ),
                path,
                span: None,
            }),
            Some((max, from_contract)) if max > bound => out.push(Diagnostic {
                rule_id: "link-measured-exceeds".to_string(),
                severity: Severity::Warning,
                message: format!(
                    "link '{name}': measured {max}ms on target '{target}', over the designed \
                     bound of {bound}ms ({:.2}ms over){}. Fact against design: make the \
                     transport faster on this target, find the time elsewhere in the chains \
                     that cross the link, or raise the bound",
                    max - bound,
                    if from_contract {
                        " -- read from the contract's deprecated `source: { measured }`"
                    } else {
                        ""
                    }
                ),
                path,
                span: None,
            }),
            Some(_) => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ros_launch_manifest_types::parse::parse_manifest_str;

    fn links(yaml_measured: &str) -> Vec<Diagnostic> {
        let m = parse_manifest_str("version: 1\nlinks:\n  ser: { max_transport: 5ms }\n").unwrap();
        let measured: Measured = serde_json::from_str(yaml_measured).unwrap();
        judge_links_on_target(&m, "nucleo", &measured)
    }

    #[test]
    fn unmeasured_link_is_unverified_on_that_target() {
        let d = links("{}");
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].rule_id, "link-unsourced");
        assert!(d[0].message.contains("'nucleo'"));
    }

    #[test]
    fn a_measurement_over_the_design_is_fact_against_design() {
        let d = links(r#"{"links": {"ser": {"max": "12ms"}}}"#);
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].rule_id, "link-measured-exceeds");
        assert!(d[0].message.contains("7.00ms over"), "{}", d[0].message);
    }

    #[test]
    fn a_measurement_within_the_design_is_clean() {
        assert!(links(r#"{"links": {"ser": {"max": "4ms"}}}"#).is_empty());
    }
}
