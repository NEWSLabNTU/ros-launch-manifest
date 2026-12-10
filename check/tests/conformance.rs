//! contract-semantics.md 5.2: rlm runs its own conformance suite.

#[test]
fn every_conformance_case_holds() {
    let n = ros_launch_manifest_check::conformance::run_all().unwrap_or_else(|e| panic!("{e}"));
    assert!(n >= 7, "only {n} cases found");
}
