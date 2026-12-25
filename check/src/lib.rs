//! Static checker for launch manifest contracts.
//!
//! Builds a dataflow graph from a [`Manifest`] and runs validation rules
//! to detect inconsistencies (wiring, QoS, rate, latency budgets, outages).

pub mod check;
pub mod emit;
pub mod graph;
pub mod rates;
pub mod rules;
pub use rules::{
    links::judge_links_on_target,
    measured::{judge_discovery_on_target, judge_measured_on_target},
    outage_tightness::judge_hop as judge_outage_hop,
    publish_age::judge as judge_publish_age,
};

pub use check::{
    CheckContext, CheckResult, Diagnostic, Refusal, Severity, run_checks, run_checks_with_spans,
};

/// Path to this repository's checker fixtures (`tests/fixtures/<pkg>/manifest.yaml`).
///
/// Feature-gated behind `testdata` and intended for **dependent crates' tests**.
/// A resolver builds real `ManifestIndex`es from these 24 fixture packages;
/// when one consumed this repository as a submodule it reached them with a
/// hard-coded `../third-party/ros-launch-manifest/tests/fixtures`, which
/// stops resolving the moment the dependency becomes a git dependency (cargo
/// checks git deps out under `~/.cargo/git/checkouts/` at a path nothing can
/// predict).
///
/// Exposing the path from inside the repository that owns the fixtures keeps
/// them single-sourced. The alternative — copying 24 fixture packages into
/// each consumer — would silently go stale the first time a rule or schema
/// changed here.
///
/// `CARGO_MANIFEST_DIR` is this crate's directory in whatever checkout cargo
/// produced, so `../tests/fixtures` is correct for a path dependency, a git
/// dependency and a local `cargo test` alike.
/// The conformance suite (contract-semantics.md 5.2), for rlm's tests and
/// for consumers' at the tag they pin.
pub mod conformance;

#[cfg(feature = "testdata")]
pub fn fixture_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures")
}
