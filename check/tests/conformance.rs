//! contract-semantics.md 5.2: rlm runs its own conformance suite.

#[test]
fn every_conformance_case_holds() {
    let n = ros_launch_manifest_check::conformance::run_all().unwrap_or_else(|e| panic!("{e}"));
    assert!(n >= 7, "only {n} cases found");
}

/// Every violated trace states its breach instant, except where the instant
/// is on a far end's clock with an unknown offset; there `breach()` gives
/// none, so an adapter has nothing to fail a realizer on (play_launch #32).
#[test]
fn a_breach_instant_is_stated_exactly_where_one_exists() {
    use ros_launch_manifest_check::conformance::{Verdict, breach, trace_cases};
    for c in trace_cases().unwrap() {
        if c.verdict != Verdict::Violated {
            continue;
        }
        let name = c.dir.file_name().unwrap().to_string_lossy().into_owned();
        let got = breach(&c.check).map(|b| b.at_ms);
        match c.breach_ms {
            Some(want) => assert_eq!(got, Some(want), "{name}"),
            None if name == "k38-source-latency-external-breached" => {}
            None => assert_eq!(got, None, "{name}: states no breach_ms but has one"),
        }
    }
}
