//! The conformance suite of contract-semantics.md section 5.2, as data.
//!
//! Each case is a directory under `conformance/` holding `contract.yaml` and
//! `case.json`. The case names the register entry it holds, the rules it
//! judges, and the findings those rules must produce (rule id and contract
//! path), or the parse error the contract must fail with. Findings of other
//! rules are ignored, so a case states one meaning and nothing else.
//!
//! rlm runs every case in its own tests. A consumer runs them at the tag it
//! pins (`run_all`), so a semantic change reaching it fails loudly instead of
//! compiling and meaning something else:
//!
//! ```ignore
//! #[test]
//! fn rlm_conformance() {
//!     ros_launch_manifest_check::conformance::run_all().unwrap();
//! }
//! ```

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::{judge_links_on_target, judge_measured_on_target, run_checks};
use ros_launch_manifest_types::{OptBound, measured::Measured, parse::parse_manifest_str};

/// The suite's directory, in whatever checkout cargo produced.
pub fn conformance_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../conformance")
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    /// The register entry (or decision) the case holds, for the report.
    register: String,
    /// The rules whose findings are compared.
    #[serde(default)]
    rules: Vec<String>,
    /// The findings expected from those rules, as (rule, path).
    #[serde(default)]
    expect: Vec<Expected>,
    /// The contract paths whose spelling must read with a deprecation
    /// (`Manifest::deprecated_spellings`), every one and no other.
    #[serde(default)]
    deprecated: Option<Vec<String>>,
    /// The contract must fail to parse with an error containing this.
    #[serde(default)]
    parse_error_contains: Option<String>,
    /// Judge links on this target (`judge_links_on_target`), and fold its
    /// measured timers into the contract before a trace is judged.
    #[serde(default)]
    target: Option<Target>,
    /// A run-time case: a trace the declared bound is judged on.
    #[serde(default)]
    trace: Option<TraceSpec>,
    /// The verdict the trace must get (`holds`, `violated`, `unverified`).
    #[serde(default)]
    verdict: Option<Verdict>,
    /// A violated trace: the breach instant, ms, on the judging monitor's
    /// clock (since v0.3.66, play_launch #32): the earliest instant at which
    /// the trace up to then decides the violation. Only the first breach,
    /// since a realizer reports each (rule, endpoint) once.
    #[serde(default)]
    breach_ms: Option<f64>,
    /// A launch tree (since v0.3.57): the launch configurations its launch
    /// files set, by name. The contract's values are evaluated against it
    /// before the rules run: a `$(var)` it does not name is unset, a
    /// `$(param)` is `param-unset`. The evaluation's errors are findings
    /// too, by their code and path.
    #[serde(default)]
    configurations: Option<std::collections::BTreeMap<String, f64>>,
}

/// The launch tree of a case's `configurations`.
struct Configurations<'a>(&'a std::collections::BTreeMap<String, f64>);

impl ros_launch_manifest_types::values::Lookup for Configurations<'_> {
    fn param(
        &self,
        at: &ros_launch_manifest_types::values::RefAt,
        _: &ros_launch_manifest_types::values::ParamNode,
        name: &str,
    ) -> ros_launch_manifest_types::values::Read {
        ros_launch_manifest_types::values::Read::Error {
            code: "param-unset",
            message: format!("`{}`: no launch source sets `{name}`", at.written),
        }
    }
    fn var(
        &self,
        at: &ros_launch_manifest_types::values::RefAt,
        name: &str,
        _: Option<&str>,
    ) -> ros_launch_manifest_types::values::Read {
        use ros_launch_manifest_types::values::Read;
        match self.0.get(name) {
            Some(v) => Read::Value {
                raw: *v,
                at: "case.json".into(),
                node: None,
            },
            None => Read::Error {
                code: "var-unset",
                message: format!(
                    "`{}`: no launch file sets the configuration `{name}`",
                    at.written
                ),
            },
        }
    }
}

#[derive(Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord, Clone)]
#[serde(deny_unknown_fields)]
struct Expected {
    rule: String,
    path: String,
    /// `error`, `warning` or `info`: compared only where the case states
    /// it, so a case that names none still holds a finding by rule and path.
    #[serde(default)]
    severity: Option<String>,
    /// For a run-based finding, the proof plan's word for it (C2, C3):
    /// `infeasible`, `design misfit` or `unverified`. Compared only where
    /// the case states it.
    #[serde(default)]
    kind: Option<String>,
}

/// The kind a diagnostic's message names in its first words, if any.
fn kind_of(message: &str) -> Option<String> {
    ["infeasible", "design misfit", "unverified"]
        .into_iter()
        .find(|k| {
            message
                .strip_prefix(k)
                .is_some_and(|rest| rest.starts_with(':'))
        })
        .map(str::to_string)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    name: String,
    #[serde(default)]
    measured: Measured,
    /// The platform file's `discovery: { allowance }` (since v0.3.48).
    #[serde(default)]
    discovery: Option<Discovery>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Discovery {
    allowance: ros_launch_manifest_types::duration::Duration,
}

/// Run one case directory. `Err` names what differed.
pub fn run_case(dir: &Path) -> Result<(), String> {
    let read = |f: &str| {
        std::fs::read_to_string(dir.join(f)).map_err(|e| format!("{}: {e}", dir.join(f).display()))
    };
    let case: Case =
        serde_json::from_str(&read("case.json")?).map_err(|e| format!("case.json: {e}"))?;
    let text = read("contract.yaml")?;
    let (parsed, value_errors) = match &case.configurations {
        Some(c) => {
            match ros_launch_manifest_types::values::resolve_manifest_str(&text, &Configurations(c))
            {
                Ok((p, res)) => (Ok(p.manifest), res.errors),
                Err(e) => (Err(e), Vec::new()),
            }
        }
        None => (parse_manifest_str(&text), Vec::new()),
    };
    if let Some(want) = &case.parse_error_contains {
        return match parsed {
            Err(e) if e.to_string().contains(want.as_str()) => Ok(()),
            Err(e) => Err(format!(
                "[{}] parse error did not contain {want:?}: {e}",
                case.register
            )),
            Ok(_) => Err(format!(
                "[{}] parsed, expected an error containing {want:?}",
                case.register
            )),
        };
    }
    let manifest = parsed.map_err(|e| format!("[{}] does not parse: {e}", case.register))?;
    if case.trace.is_some() {
        let t = trace_case_from(dir, case, manifest)?;
        let got = judge_trace(&t.check);
        if got == t.verdict
            && let Some(want) = t.breach_ms
        {
            return match breach(&t.check) {
                Some(b) if (b.at_ms - want).abs() < 1e-6 => Ok(()),
                other => Err(format!(
                    "[{}] {}: expected the breach at {want} ms, the reference judge gives {:?}",
                    t.register,
                    dir.display(),
                    other.map(|b| b.at_ms)
                )),
            };
        }
        return if got == t.verdict {
            Ok(())
        } else {
            Err(format!(
                "[{}] {}: expected {:?}, the reference judge gives {got:?}",
                t.register,
                dir.display(),
                t.verdict
            ))
        };
    }
    if let Some(want) = &case.deprecated {
        let mut want = want.clone();
        want.sort();
        let mut got: Vec<String> = manifest
            .deprecated_spellings
            .iter()
            .map(|d| d.at.clone())
            .collect();
        got.sort();
        if got != want {
            return Err(format!(
                "[{}] {}: expected deprecations at {want:?}, found {got:?}",
                case.register,
                dir.display()
            ));
        }
    }
    let value_findings = value_errors.into_iter().map(|e| Expected {
        rule: e.code.to_string(),
        path: e.path,
        severity: Some("error".to_string()),
        kind: None,
    });
    let mut found: Vec<Expected> = run_checks(&manifest)
        .diagnostics
        .into_iter()
        .chain(
            case.target
                .as_ref()
                .map(|t| {
                    let mut d = judge_links_on_target(&manifest, &t.name, &t.measured);
                    d.extend(judge_measured_on_target(
                        &manifest,
                        &t.name,
                        &t.measured,
                        "",
                    ));
                    d
                })
                .unwrap_or_default(),
        )
        .map(|d| Expected {
            kind: kind_of(&d.message),
            severity: Some(d.severity.to_string()),
            rule: d.rule_id,
            path: d.path,
        })
        .chain(value_findings)
        .filter(|d| case.rules.contains(&d.rule))
        .collect();
    // A severity or kind the case does not state for that finding is not
    // compared.
    for f in &mut found {
        let stated = |pick: fn(&Expected) -> bool| {
            case.expect
                .iter()
                .any(|w| w.rule == f.rule && w.path == f.path && pick(w))
        };
        let (severity, kind) = (
            stated(|w| w.severity.is_some()),
            stated(|w| w.kind.is_some()),
        );
        if !severity {
            f.severity = None;
        }
        if !kind {
            f.kind = None;
        }
    }
    found.sort();
    found.dedup();
    let mut want = case.expect.clone();
    want.sort();
    if found != want {
        return Err(format!(
            "[{}] {}: expected {want:?}, found {found:?}",
            case.register,
            dir.display()
        ));
    }
    Ok(())
}

fn case_dirs() -> Result<Vec<PathBuf>, String> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(conformance_dir())
        .map_err(|e| format!("{}: {e}", conformance_dir().display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join("case.json").exists())
        .collect();
    dirs.sort();
    Ok(dirs)
}

/// Run every case; `Err` lists every case that failed.
pub fn run_all() -> Result<usize, String> {
    let dirs = case_dirs()?;
    let failures: Vec<String> = dirs.iter().filter_map(|d| run_case(d).err()).collect();
    if failures.is_empty() {
        Ok(dirs.len())
    } else {
        Err(failures.join("\n"))
    }
}

// ---------------------------------------------------------------------------
// Run-time cases (contract-semantics.md 4.3, dynamic.md)
// ---------------------------------------------------------------------------
//
// A static case compares findings; a run-time case gives a trace and the
// verdict the key's definition gives on it. rlm judges it with the reference
// judge below, which is the definition written as code and nothing more; a
// realizer feeds the same trace to its own monitor (`trace_cases`) and maps
// what the monitor reports onto the same three verdicts. The case resolves
// the bound and its tolerance from the contract and the target, so the
// realizer tests its monitor, not a second reading of the contract.

/// The verdict a key's definition gives on a trace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    /// The trace satisfies the bound.
    Holds,
    /// The trace breaks the bound.
    Violated,
    /// A fact the bound needs is not stated for the target, so it is not
    /// judged (contract-semantics.md 2.3 rule 3); never a violation.
    Unverified,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TraceSpec {
    /// Judge the `max_outage` of this subscriber, `<node>/<endpoint>`, on
    /// its takes (since v0.3.48).
    #[serde(default)]
    max_outage: Option<String>,
    /// Judge the `availability` of this subscriber (since v0.3.48).
    #[serde(default)]
    availability: Option<String>,
    /// Judge the `outages` of this subscriber (since v0.3.55, rlm #38).
    #[serde(default)]
    outages: Option<String>,
    /// Judge the `lossless` of this topic on its one subscriber (since
    /// v0.3.48).
    #[serde(default)]
    lossless: Option<String>,
    /// `max_outage` / `availability` / `lossless`: whether the link's ends
    /// share a clock (default true). When not, only arrivals can be timed:
    /// every take counts as on time.
    #[serde(default)]
    synced: Option<bool>,
    /// `max_outage` / `availability`: the intervals `[from, to]`, ms, in
    /// which the current mode has a path publishing the topic, so the
    /// publisher is expected to send. Default: the whole trace.
    #[serde(default)]
    active_ms: Option<Vec<(u64, u64)>>,
    /// Judge the `min_rate` of this publisher, `<node>/<endpoint>`.
    #[serde(default)]
    min_rate: Option<String>,
    /// Judge the `min_rate` of this subscriber, `<node>/<endpoint>`, on
    /// its takes (`take_at_ms`).
    #[serde(default)]
    sub_min_rate: Option<String>,
    /// Publish times. Publish i (from 1) carries stamp i.
    #[serde(default)]
    publish_at_ms: Vec<u64>,
    /// Judge the `miss` of this event chain on its activations.
    #[serde(default)]
    miss: Option<String>,
    /// `miss`: each activation's latency to the output carrying its stamp,
    /// ms, or `null` for an activation no output answers. Activation i
    /// (from 1) is at `i * 100` ms. `max_outage` / `availability` /
    /// `lossless`: publish i's latency to the subscriber's take, or `null`
    /// for a sample never taken.
    #[serde(default)]
    latency_ms: Vec<Option<u64>>,
    /// `sub_min_rate`: the subscriber's take times.
    #[serde(default)]
    take_at_ms: Vec<u64>,
    /// When the trace ends; silence up to it is judged (`min_rate`,
    /// `max_outage`, `availability`).
    #[serde(default)]
    end_ms: Option<u64>,
    /// Judge the `count` and `created` of this endpoint, `<node>/<endpoint>`
    /// (a publisher or a subscriber), on its creations (since v0.3.66,
    /// register K36).
    #[serde(default)]
    creations: Option<String>,
    /// `creations`: when the node created each instance, ms.
    #[serde(default)]
    created_at_ms: Vec<u64>,
    /// `creations`: the node's first spin, ms; absent when it never spins.
    #[serde(default)]
    first_spin_ms: Option<u64>,
    /// Judge the `source_latency` of the external producer of the topic this
    /// subscriber, `<node>/<endpoint>`, takes (since v0.3.66, rlm #108,
    /// `source-latency-external`).
    #[serde(default)]
    source_latency_external: Option<String>,
    /// `source_latency_external`: each take's `take - stamp`, ms, read
    /// across the two clocks, or `null` for a sample with no stamp.
    #[serde(default)]
    stamp_age_ms: Vec<Option<u64>>,
    /// Judge the `timeout` / `on_timeout` of this client,
    /// `<node>/<endpoint>`, on one call (register K52).
    #[serde(default)]
    call_timeout: Option<String>,
    /// `call_timeout`: each attempt's request send, ms.
    #[serde(default)]
    sends_ms: Vec<u64>,
    /// `call_timeout`: the client's response takes, ms.
    #[serde(default)]
    responses_ms: Vec<u64>,
    /// `call_timeout`: each attempt's observed timeout (a `CallTimeout`
    /// event), ms, in attempt order.
    #[serde(default)]
    timeouts_ms: Vec<u64>,
    /// `call_timeout`: publishes of the reaction chain's output, ms.
    #[serde(default)]
    reaction_outputs_ms: Vec<u64>,
    /// `call_timeout`: those of them the trace links back to the last
    /// attempt's `CallTimeout` through the reaction's route, ms.
    #[serde(default)]
    reaction_traced_ms: Vec<u64>,
    /// `call_timeout`: R, the route the static walk charged the reaction,
    /// ms, as the consumer resolves it.
    #[serde(default)]
    reaction_route_ms: Option<f64>,
    /// `call_timeout`: ε, the client path's stated release jitter, ms;
    /// absent when none is stated.
    #[serde(default)]
    release_jitter_ms: Option<f64>,
}

/// A subscriber's trace, with its bounds resolved: publish i (from 1) is at
/// `publish_at_ms[i - 1]`, taken `latency_ms[i - 1]` later or never
/// (`None`). The subscription is created at 0.
#[derive(Debug, Clone)]
pub struct SubTrace {
    /// `<node>/<endpoint>` as the contract names it.
    pub endpoint: String,
    /// `max_latency`, when stated: a later take counts as lost.
    pub max_latency_ms: Option<f64>,
    /// `max_outage`; `None` for a `lossless` case that states none.
    pub max_outage_ms: Option<f64>,
    /// The target's discovery allowance, added to the first interval only.
    pub allowance_ms: Option<f64>,
    /// The link's ends share a clock; when not, every take is on time.
    pub synced: bool,
    /// ε, ms (since v0.3.66, rlm #108): the target's stated bound on the
    /// offset between the subscriber's clock and the far end of the link it
    /// names (`measured.<target>.clock_offset.<link>`). With it a take is
    /// surely on time within `max_latency - ε`, surely late past
    /// `max_latency + ε`, and undecided between; `None`: no bound stated.
    pub clock_offset_ms: Option<f64>,
    /// When the publisher is expected to send, `[from, to]` ms.
    pub active_ms: Vec<(u64, u64)>,
    pub publish_at_ms: Vec<u64>,
    pub latency_ms: Vec<Option<u64>>,
    pub end_ms: u64,
}

/// One run-time case, resolved: the bound and its facts in numbers.
#[derive(Debug, Clone)]
pub struct TraceCase {
    pub dir: PathBuf,
    pub register: String,
    pub check: TraceCheck,
    pub verdict: Verdict,
    /// The first breach instant the case states, ms ([`breach`] must give
    /// it); a realizer checks that its monitor decides the violation then.
    pub breach_ms: Option<f64>,
}

/// What a run-time case judges, with the trace.
#[derive(Debug, Clone)]
pub enum TraceCheck {
    /// `sub.<e>.max_outage` (since v0.3.48, contract-semantics.md 4.3): no
    /// interval with no on-time take accrues more than `max_outage`, the
    /// first (from the subscription's creation at 0) more than `max_outage +
    /// allowance`.
    Outage(SubTrace),
    /// `sub.<e>.availability`: in every window of `over_ms` from creation,
    /// the down-time (the time each gap spends past its `max_outage`) is at
    /// most `(1 - min) * over_ms`.
    Availability {
        trace: SubTrace,
        min: f64,
        over_ms: f64,
    },
    /// `sub.<e>.outages` (since v0.3.55): at most `max` outage episodes start
    /// in any window `[s, s + in_ms)`. An episode starts in a gap between
    /// on-time takes (the first from creation at 0, the last to `end_ms`)
    /// once the gap has accrued more than the nominal gap
    /// (`consequence::outage_nominal_gap_ms`; plus the
    /// allowance, in the first gap), accruing only while the publisher is
    /// expected to send, as `max_outage` does.
    Outages {
        trace: SubTrace,
        max: u32,
        in_ms: f64,
        /// The topic's nominal gap, ms
        /// (`consequence::outage_nominal_gap_ms`): the fastest producing
        /// timer's period plus its jitter, plus the subscriber's
        /// `max_latency`. `None` when a fact it needs is unstated: the bound
        /// is not judged (`outages-unverified`).
        nominal_gap_ms: Option<f64>,
    },
    /// `topics.<t>.lossless` on its subscriber: no sample is lost, never
    /// taken or taken later than `max_latency`.
    Lossless(SubTrace),
    /// `pub.<e>.min_rate`: every gap between publishes, and the silence from
    /// the last publish to `end_ms`, is at most `1 / min_rate + tolerance`.
    MinRate {
        /// `<node>/<endpoint>` as the contract names it.
        endpoint: String,
        min_rate_hz: f64,
        /// The producing timer's release jitter on this target, after the
        /// target's `measured.timers` are folded in; `None` when no fact
        /// states one.
        tolerance_ms: Option<f64>,
        publish_at_ms: Vec<u64>,
        end_ms: u64,
    },
    /// `sub.<e>.min_rate`: every gap between the subscription's takes, and
    /// the silence from the last to `end_ms`, is at most `1 / min_rate +
    /// tolerance`, the tolerance being `consequence::sub_rate_tolerance_ms`
    /// of the producing timers' jitter and the link's measured transport.
    SubMinRate {
        endpoint: String,
        min_rate_hz: f64,
        tolerance_ms: Option<f64>,
        take_at_ms: Vec<u64>,
        end_ms: u64,
    },
    /// `count` / `created` on an endpoint (since v0.3.48, register K36): the
    /// node's code creates it `count` times. `created: init` (the default):
    /// exactly `count` exist at the node's first spin, an instance created at
    /// the spin's own instant counting as before it; `created: deferred`: at
    /// most `count` in all. A node that never spins leaves an `init` count
    /// unverified. More than `count` is a violation either way.
    Creations {
        endpoint: String,
        count: u32,
        deferred: bool,
        created_at_ms: Vec<u64>,
        first_spin_ms: Option<u64>,
    },
    /// `topics.<t>.external.source_latency` at the take (since v0.3.66, rlm
    /// #108, `source-latency-external`): every take of the external topic by
    /// the subscriber has `take - stamp <= source_latency + max_latency +
    /// ε`, ε the target's `clock_offset` for the link the subscriber names.
    /// Unverified with no `max_latency`, no link, no stated ε, or a sample
    /// with no stamp (where no stamped sample breaches); a breach cannot be
    /// attributed to either span.
    SourceLatencyExternal {
        endpoint: String,
        source_latency_ms: f64,
        max_latency_ms: Option<f64>,
        clock_offset_ms: Option<f64>,
        stamp_age_ms: Vec<Option<u64>>,
    },
    /// `cli.<e>.timeout` / `on_timeout` on one call (register K52; the
    /// definition is contract-semantics.md 4.3). Attempt k's timeout is
    /// the observed `CallTimeout` at `send_k + timeout`; a response taken
    /// within it ends the call. A retry is the next send within `[T_k +
    /// backoff, T_k + backoff + ε]`; earlier or later is violated, and with
    /// no ε stated the retry is unverified. After the last attempt times
    /// out with no response since the first send, the reaction is due:
    /// `{ reaction: <chain> }` holds when an output of the chain in `[T_last,
    /// T_last + R]` is linked back to that timeout, is violated when no
    /// output comes in the window, and is unverified when outputs come
    /// with no such link; `{ enters: <mode> }` is unverified. A response
    /// taken after its attempt's timeout is counted, not judged.
    CallTimeout {
        endpoint: String,
        timeout_ms: f64,
        attempts: u32,
        backoff_ms: f64,
        reaction: CallReaction,
        sends_ms: Vec<u64>,
        responses_ms: Vec<u64>,
        timeouts_ms: Vec<u64>,
        outputs_ms: Vec<u64>,
        traced_ms: Vec<u64>,
        route_ms: Option<f64>,
        epsilon_ms: Option<f64>,
        end_ms: u64,
    },
    /// `event_chains.<c>.miss`: the weakly-hard window definition over the chain's
    /// activations, an activation missing when no output carrying its stamp
    /// comes within `max_latency`. Activation i (from 1) is an input publish
    /// at `i * 100` ms with stamp i; `latency_ms[i - 1]` is when its output
    /// follows, `None` for never.
    Miss {
        chain: String,
        max_latency_ms: f64,
        window: Option<(u32, u32)>,
        max_consecutive: Option<u32>,
        latency_ms: Vec<Option<u64>>,
    },
}

/// What a client does once its last attempt times out (`on_timeout`, or
/// its `then:` after the retries).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallReaction {
    /// No `on_timeout`: nothing is required.
    None,
    /// `{ reaction: <event chain> }`.
    Chain(String),
    /// `{ enters: <mode> }`.
    Mode(String),
}

/// The static bound a route through the call is charged on its failure
/// branch: `timeout x attempts + backoff x (attempts - 1) + R`. Reported
/// beside a K52 verdict; the judged window runs from the last attempt's
/// observed timeout instead, so a late retry cannot eat the reaction's
/// budget unnoticed.
pub fn call_static_bound_ms(timeout_ms: f64, attempts: u32, backoff_ms: f64, route_ms: f64) -> f64 {
    timeout_ms * attempts as f64 + backoff_ms * attempts.saturating_sub(1) as f64 + route_ms
}

/// K52's verdict on one call, with the first breach instant when violated.
/// The one definition: a realizer's monitor judging real calls calls this,
/// as it does `types::services::service_hops`, rather than a copy.
#[allow(clippy::too_many_arguments)]
pub fn call_timeout_verdict(
    timeout_ms: f64,
    attempts: u32,
    backoff_ms: f64,
    reaction: &CallReaction,
    sends_ms: &[u64],
    responses_ms: &[u64],
    timeouts_ms: &[u64],
    outputs_ms: &[u64],
    traced_ms: &[u64],
    route_ms: Option<f64>,
    epsilon_ms: Option<f64>,
    end_ms: u64,
) -> (Verdict, Option<f64>) {
    let mut unverified = false;
    let Some(&first) = sends_ms.first() else {
        return (Verdict::Unverified, None);
    };
    for k in 0..attempts as usize {
        let Some(&s) = sends_ms.get(k) else {
            // Judged as a missed retry on the attempt before.
            return (Verdict::Unverified, None);
        };
        let deadline = s as f64 + timeout_ms;
        // A response within the attempt's timeout ends the call.
        if responses_ms.iter().any(|&r| r > s && r as f64 <= deadline) {
            let v = if unverified {
                Verdict::Unverified
            } else {
                Verdict::Holds
            };
            return (v, None);
        }
        let Some(&t) = timeouts_ms.get(k) else {
            return (Verdict::Unverified, None);
        };
        let t = t as f64;
        // A correct client cannot time out before its timeout passed: such
        // a record is a clock or trace fault, not to be trusted.
        if t < deadline {
            return (Verdict::Unverified, None);
        }
        if k + 1 < attempts as usize {
            let lo = t + backoff_ms;
            match (sends_ms.get(k + 1), epsilon_ms) {
                (Some(&n), _) if (n as f64) < lo => return (Verdict::Violated, Some(n as f64)),
                (Some(&n), Some(e)) if n as f64 > lo + e => {
                    return (Verdict::Violated, Some(lo + e));
                }
                (Some(_), Some(_)) => {}
                (None, Some(e)) if end_ms as f64 >= lo + e => {
                    return (Verdict::Violated, Some(lo + e));
                }
                // No ε: when a retry is late is not stated.
                (_, None) => unverified = true,
                (None, Some(_)) => return (Verdict::Unverified, None),
            }
            continue;
        }
        // The last attempt timed out. A response taken since the first send
        // (after its own attempt's timeout) means no reaction is expected.
        if responses_ms.iter().any(|&r| r > first && (r as f64) < t) {
            break;
        }
        match reaction {
            CallReaction::None => {}
            CallReaction::Mode(_) => unverified = true,
            CallReaction::Chain(_) => {
                let Some(r) = route_ms else {
                    return (Verdict::Unverified, None);
                };
                let within = |o: &&u64| (**o as f64) >= t && (**o as f64) <= t + r;
                if !outputs_ms.iter().any(|o| within(&o)) {
                    if (end_ms as f64) < t + r {
                        return (Verdict::Unverified, None);
                    }
                    return (Verdict::Violated, Some(t + r));
                }
                if !traced_ms.iter().any(|o| within(&o)) {
                    unverified = true;
                }
            }
        }
    }
    let v = if unverified {
        Verdict::Unverified
    } else {
        Verdict::Holds
    };
    (v, None)
}

fn trace_case_from(
    dir: &Path,
    case: Case,
    mut manifest: ros_launch_manifest_types::Manifest,
) -> Result<TraceCase, String> {
    let reg = case.register.clone();
    let breach_ms = case.breach_ms;
    let spec = case.trace.expect("a trace case");
    let verdict = case
        .verdict
        .ok_or_else(|| format!("[{reg}] a trace case states its `verdict`"))?;
    if let Some(t) = &case.target {
        t.measured.fold_timers(&mut manifest, "/");
    }
    let allowance_ms = case
        .target
        .as_ref()
        .and_then(|t| t.discovery.as_ref())
        .map(|d| d.allowance.as_millis_f64());
    // ε of a link on the case's target (rlm #108).
    let clock_offset = |link: Option<&str>| -> Option<f64> {
        let t = case.target.as_ref()?;
        t.measured.targets.get(&t.name)?.clock_offset_ms(link?)
    };
    let sub_trace = |ep_ref: &str| -> Result<SubTrace, String> {
        let (node, ep) = ep_ref
            .rsplit_once('/')
            .ok_or_else(|| format!("[{reg}] a subscriber is named <node>/<endpoint>"))?;
        let props = manifest
            .nodes
            .get(node)
            .and_then(|n| n.subscribers.get(ep))
            .ok_or_else(|| format!("[{reg}] no subscriber {ep_ref}"))?;
        let end_ms = spec
            .end_ms
            .or_else(|| {
                spec.publish_at_ms
                    .iter()
                    .zip(&spec.latency_ms)
                    .filter_map(|(p, l)| l.map(|l| p + l))
                    .max()
            })
            .unwrap_or(0);
        Ok(SubTrace {
            endpoint: ep_ref.to_string(),
            max_latency_ms: props.max_latency.ms(),
            max_outage_ms: props.max_outage.ms(),
            allowance_ms,
            synced: spec.synced.unwrap_or(true),
            clock_offset_ms: clock_offset(props.link.as_deref()),
            active_ms: spec.active_ms.clone().unwrap_or(vec![(0, end_ms)]),
            publish_at_ms: spec.publish_at_ms.clone(),
            latency_ms: spec.latency_ms.clone(),
            end_ms,
        })
    };
    let check = match (&spec.max_outage, &spec.min_rate) {
        (Some(ep_ref), None) => {
            let t = sub_trace(ep_ref)?;
            if t.max_outage_ms.is_none() {
                return Err(format!("[{reg}] {ep_ref} declares no `max_outage`"));
            }
            TraceCheck::Outage(t)
        }
        (None, None) if spec.availability.is_some() => {
            let ep_ref = spec.availability.clone().unwrap();
            let t = sub_trace(&ep_ref)?;
            let (node, ep) = ep_ref.rsplit_once('/').unwrap();
            let a = manifest.nodes[node].subscribers[ep]
                .availability
                .ok_or_else(|| format!("[{reg}] {ep_ref} declares no `availability`"))?;
            TraceCheck::Availability {
                trace: t,
                min: a.min,
                over_ms: a.over.as_millis_f64(),
            }
        }
        (None, None) if spec.outages.is_some() => {
            let ep_ref = spec.outages.clone().unwrap();
            let t = sub_trace(&ep_ref)?;
            let (node, ep) = ep_ref.rsplit_once('/').unwrap();
            let o = manifest.nodes[node].subscribers[ep]
                .outages
                .ok_or_else(|| format!("[{reg}] {ep_ref} declares no `outages`"))?;
            let topic = manifest
                .topics
                .values()
                .find(|t| t.subscribers.iter().any(|s| s == &ep_ref))
                .ok_or_else(|| format!("[{reg}] no topic lists {ep_ref}"))?;
            // The definition's own function, over the same producing paths
            // (the target's measured timers are folded in above).
            use ros_launch_manifest_types::consequence::{
                outage_nominal_gap_ms, topic_timer_producers,
            };
            let measured = case.target.as_ref().map(|t| (&t.measured, "/"));
            let nominal_gap_ms = outage_nominal_gap_ms(
                &topic_timer_producers(&manifest, topic, measured),
                t.max_latency_ms,
            );
            TraceCheck::Outages {
                trace: t,
                max: o.max,
                in_ms: o.within.as_millis_f64(),
                nominal_gap_ms,
            }
        }
        (None, None) if spec.lossless.is_some() => {
            let topic = spec.lossless.clone().unwrap();
            let decl = manifest
                .topics
                .get(&topic)
                .filter(|t| t.lossless == Some(true))
                .ok_or_else(|| format!("[{reg}] topic {topic} is not `lossless`"))?;
            let [sub] = decl.subscribers.as_slice() else {
                return Err(format!("[{reg}] a `lossless` case names one subscriber"));
            };
            TraceCheck::Lossless(sub_trace(sub)?)
        }
        (None, Some(ep_ref)) => {
            let (node, ep) = ep_ref
                .rsplit_once('/')
                .ok_or_else(|| format!("[{reg}] `min_rate` names <node>/<endpoint>"))?;
            let decl = manifest
                .nodes
                .get(node)
                .ok_or_else(|| format!("[{reg}] no node {node}"))?;
            let min_rate_hz = decl
                .publishers
                .get(ep)
                .and_then(|p| p.min_rate_hz.hz())
                .ok_or_else(|| format!("[{reg}] {ep_ref} declares no `min_rate`"))?;
            // The producing timers' publish slack (register K53): the largest,
            // over the timer paths that output this endpoint, of the release
            // jitter plus the path's response spread. Unverified when a timer
            // path lacks either, or none produces it.
            let measured = case.target.as_ref().map(|t| (&t.measured, "/"));
            let tolerance_ms = ros_launch_manifest_types::consequence::max_publish_slack_ms(
                &ros_launch_manifest_types::consequence::publisher_timer_producers(
                    &manifest, ep_ref, measured,
                ),
            );
            let end_ms = spec
                .end_ms
                .or(spec.publish_at_ms.last().copied())
                .unwrap_or(0);
            TraceCheck::MinRate {
                endpoint: ep_ref.clone(),
                min_rate_hz,
                tolerance_ms,
                publish_at_ms: spec.publish_at_ms,
                end_ms,
            }
        }
        (None, None) if spec.miss.is_some() => {
            let chain = spec.miss.clone().unwrap();
            let decl = manifest
                .paths
                .get(&chain)
                .ok_or_else(|| format!("[{reg}] no event chain {chain}"))?;
            let m = decl
                .miss
                .as_ref()
                .ok_or_else(|| format!("[{reg}] event chain {chain} declares no `miss`"))?;
            TraceCheck::Miss {
                max_latency_ms: decl
                    .max_latency
                    .ms()
                    .ok_or_else(|| format!("[{reg}] {chain}: `miss` needs `max_latency`"))?,
                window: m.tolerate.count_per().map(|c| (c.n, c.w)),
                max_consecutive: m.consecutive.count(),
                latency_ms: spec.latency_ms,
                chain,
            }
        }
        (None, None) if spec.sub_min_rate.is_some() => {
            let ep_ref = spec.sub_min_rate.clone().unwrap();
            let (node, ep) = ep_ref
                .rsplit_once('/')
                .ok_or_else(|| format!("[{reg}] `sub_min_rate` names <node>/<endpoint>"))?;
            let props = manifest
                .nodes
                .get(node)
                .and_then(|n| n.subscribers.get(ep))
                .ok_or_else(|| format!("[{reg}] no subscriber {ep_ref}"))?;
            let min_rate_hz = props
                .min_rate_hz
                .hz()
                .ok_or_else(|| format!("[{reg}] {ep_ref} declares no `min_rate`"))?;
            let topic = manifest
                .topics
                .values()
                .find(|t| t.subscribers.iter().any(|s| s == &ep_ref))
                .ok_or_else(|| format!("[{reg}] no topic lists {ep_ref}"))?;
            // Each publisher's slack (register K53): its timer paths' release
            // jitter plus response spread, the largest; unknown when any
            // timer path lacks either.
            let measured = case.target.as_ref().map(|t| (&t.measured, "/"));
            let jitters: Vec<Option<f64>> = topic
                .publishers
                .iter()
                .map(|p| {
                    ros_launch_manifest_types::consequence::max_publish_slack_ms(
                        &ros_launch_manifest_types::consequence::publisher_timer_producers(
                            &manifest, p, measured,
                        ),
                    )
                })
                .collect();
            let link_ms = props
                .link
                .as_deref()
                .and_then(|l| case.target.as_ref().and_then(|t| t.measured.link_max_ms(l)));
            let end_ms = spec.end_ms.or(spec.take_at_ms.last().copied()).unwrap_or(0);
            TraceCheck::SubMinRate {
                endpoint: ep_ref.clone(),
                min_rate_hz,
                tolerance_ms: ros_launch_manifest_types::consequence::sub_rate_tolerance_ms(
                    &jitters, link_ms,
                ),
                take_at_ms: spec.take_at_ms,
                end_ms,
            }
        }
        (None, None) if spec.creations.is_some() => {
            let ep_ref = spec.creations.clone().unwrap();
            let (node, ep) = ep_ref
                .rsplit_once('/')
                .ok_or_else(|| format!("[{reg}] `creations` names <node>/<endpoint>"))?;
            let decl = manifest
                .nodes
                .get(node)
                .ok_or_else(|| format!("[{reg}] no node {node}"))?;
            let (count, created) = decl
                .publishers
                .get(ep)
                .or_else(|| decl.subscribers.get(ep))
                .map(|p| (p.count, p.created))
                .ok_or_else(|| format!("[{reg}] no publisher or subscriber {ep_ref}"))?;
            TraceCheck::Creations {
                endpoint: ep_ref.clone(),
                count: count.unwrap_or(1),
                deferred: created == Some(ros_launch_manifest_types::Created::Deferred),
                created_at_ms: spec.created_at_ms,
                first_spin_ms: spec.first_spin_ms,
            }
        }
        (None, None) if spec.source_latency_external.is_some() => {
            let ep_ref = spec.source_latency_external.clone().unwrap();
            let (node, ep) = ep_ref.rsplit_once('/').ok_or_else(|| {
                format!("[{reg}] `source_latency_external` names <node>/<endpoint>")
            })?;
            let props = manifest
                .nodes
                .get(node)
                .and_then(|n| n.subscribers.get(ep))
                .ok_or_else(|| format!("[{reg}] no subscriber {ep_ref}"))?;
            let topic = manifest
                .topics
                .values()
                .find(|t| t.subscribers.iter().any(|s| s == &ep_ref))
                .ok_or_else(|| format!("[{reg}] no topic lists {ep_ref}"))?;
            let source_latency_ms = topic
                .source_latency
                .ms()
                .filter(|_| {
                    matches!(
                        topic.external,
                        Some(
                            ros_launch_manifest_types::ExternalSide::Pub
                                | ros_launch_manifest_types::ExternalSide::Both
                        )
                    )
                })
                .ok_or_else(|| {
                    format!("[{reg}] {ep_ref}'s topic has no external producer's `source_latency`")
                })?;
            TraceCheck::SourceLatencyExternal {
                endpoint: ep_ref.clone(),
                source_latency_ms,
                max_latency_ms: props.max_latency.ms(),
                clock_offset_ms: clock_offset(props.link.as_deref()),
                stamp_age_ms: spec.stamp_age_ms,
            }
        }
        (None, None) if spec.call_timeout.is_some() => {
            let ep_ref = spec.call_timeout.clone().unwrap();
            let (node, ep) = ep_ref
                .rsplit_once('/')
                .ok_or_else(|| format!("[{reg}] `call_timeout` names <node>/<endpoint>"))?;
            let props = manifest
                .nodes
                .get(node)
                .and_then(|n| n.cli.get(ep))
                .ok_or_else(|| format!("[{reg}] no client {ep_ref}"))?;
            let timeout_ms = props
                .timeout
                .as_ref()
                .and_then(|t| t.ms())
                .ok_or_else(|| format!("[{reg}] {ep_ref} states no `timeout`"))?;
            let (attempts, backoff_ms, reaction) = match &props.on_timeout {
                None => (1, 0.0, CallReaction::None),
                Some(o) => {
                    let attempts = o
                        .attempts()
                        .ok_or_else(|| format!("[{reg}] {ep_ref}'s retry states no `attempts`"))?;
                    let reaction = match (&o.reaction, o.enters) {
                        (Some(m), true) => CallReaction::Mode(m.clone()),
                        (Some(c), false) => CallReaction::Chain(c.clone()),
                        (None, _) => CallReaction::None,
                    };
                    (attempts, o.backoff_ms(), reaction)
                }
            };
            let end_ms = spec.end_ms.unwrap_or_else(|| {
                [
                    &spec.sends_ms,
                    &spec.responses_ms,
                    &spec.timeouts_ms,
                    &spec.reaction_outputs_ms,
                ]
                .iter()
                .flat_map(|v| v.iter().copied())
                .max()
                .unwrap_or(0)
            });
            TraceCheck::CallTimeout {
                endpoint: ep_ref.clone(),
                timeout_ms,
                attempts,
                backoff_ms,
                reaction,
                sends_ms: spec.sends_ms,
                responses_ms: spec.responses_ms,
                timeouts_ms: spec.timeouts_ms,
                outputs_ms: spec.reaction_outputs_ms,
                traced_ms: spec.reaction_traced_ms,
                route_ms: spec.reaction_route_ms,
                epsilon_ms: spec.release_jitter_ms,
                end_ms,
            }
        }
        _ => {
            return Err(format!(
                "[{reg}] a trace names exactly one of `max_outage`, `availability`, `outages`, \
                 `lossless`, \
                 `min_rate`, `sub_min_rate`, `miss`, `creations`, `source_latency_external`, \
                 `call_timeout`"
            ));
        }
    };
    Ok(TraceCase {
        dir: dir.to_path_buf(),
        register: reg,
        check,
        verdict,
        breach_ms,
    })
}

/// Every run-time case, resolved, for a realizer to feed to its monitor.
pub fn trace_cases() -> Result<Vec<TraceCase>, String> {
    let mut out = Vec::new();
    for dir in case_dirs()? {
        let text = std::fs::read_to_string(dir.join("case.json"))
            .map_err(|e| format!("{}: {e}", dir.display()))?;
        let case: Case =
            serde_json::from_str(&text).map_err(|e| format!("{}/case.json: {e}", dir.display()))?;
        if case.trace.is_none() {
            continue;
        }
        let contract = std::fs::read_to_string(dir.join("contract.yaml"))
            .map_err(|e| format!("{}: {e}", dir.display()))?;
        let manifest = parse_manifest_str(&contract)
            .map_err(|e| format!("[{}] does not parse: {e}", case.register))?;
        out.push(trace_case_from(&dir, case, manifest)?);
    }
    Ok(out)
}

/// The reference judge: each key's definition (dynamic.md) over the trace.
pub fn judge_trace(check: &TraceCheck) -> Verdict {
    match check {
        TraceCheck::Outage(t) => undecided(|assume| {
            if down_intervals(t, assume).is_empty() {
                Verdict::Holds
            } else {
                Verdict::Violated
            }
        }),
        TraceCheck::Availability {
            trace,
            min,
            over_ms,
        } => undecided(|assume| {
            let budget = (1.0 - min) * over_ms;
            if worst_window_down_ms(
                &down_intervals(trace, assume),
                *over_ms,
                trace.end_ms as f64,
            ) > budget + 1e-9
            {
                Verdict::Violated
            } else {
                Verdict::Holds
            }
        }),
        TraceCheck::Outages {
            trace,
            max,
            in_ms,
            nominal_gap_ms,
        } => {
            let Some(nominal_gap_ms) = nominal_gap_ms else {
                return Verdict::Unverified;
            };
            undecided(|assume| {
                let starts = episode_starts(trace, *nominal_gap_ms, assume);
                let m = *max as usize;
                if starts.windows(m + 1).any(|w| w[m] - w[0] < *in_ms) {
                    Verdict::Violated
                } else {
                    Verdict::Holds
                }
            })
        }
        // A subscriber with no `max_latency` has no instant at which a sample
        // is settled, so it is not judged (`lossless-unverified`, 4.3).
        TraceCheck::Lossless(t) if t.max_latency_ms.is_none() => Verdict::Unverified,
        TraceCheck::Lossless(t) => {
            // A sample published inside the discovery allowance (from the
            // subscription's creation at 0) may precede the match, so it is
            // not charged: the allowance covers loss as it covers silence.
            let allowance = t.allowance_ms.unwrap_or(0.0);
            undecided(|assume| {
                if t.publish_at_ms
                    .iter()
                    .zip(&t.latency_ms)
                    .any(|(at, l)| (*at as f64) >= allowance && !on_time(t, *l).unwrap_or(assume))
                {
                    Verdict::Violated
                } else {
                    Verdict::Holds
                }
            })
        }
        TraceCheck::CallTimeout {
            timeout_ms,
            attempts,
            backoff_ms,
            reaction,
            sends_ms,
            responses_ms,
            timeouts_ms,
            outputs_ms,
            traced_ms,
            route_ms,
            epsilon_ms,
            end_ms,
            ..
        } => {
            call_timeout_verdict(
                *timeout_ms,
                *attempts,
                *backoff_ms,
                reaction,
                sends_ms,
                responses_ms,
                timeouts_ms,
                outputs_ms,
                traced_ms,
                *route_ms,
                *epsilon_ms,
                *end_ms,
            )
            .0
        }
        TraceCheck::SourceLatencyExternal {
            source_latency_ms,
            max_latency_ms,
            clock_offset_ms,
            stamp_age_ms,
            ..
        } => {
            let (Some(max), Some(eps)) = (max_latency_ms, clock_offset_ms) else {
                return Verdict::Unverified;
            };
            let bound = source_latency_ms + max + eps;
            if stamp_age_ms
                .iter()
                .flatten()
                .any(|&a| a as f64 > bound + 1e-9)
            {
                Verdict::Violated
            } else if stamp_age_ms.iter().any(Option::is_none) {
                Verdict::Unverified
            } else {
                Verdict::Holds
            }
        }
        TraceCheck::Miss {
            max_latency_ms,
            window,
            max_consecutive,
            latency_ms,
            ..
        } => {
            let outcome: Vec<bool> = latency_ms
                .iter()
                .map(|l| l.is_none_or(|l| l as f64 > *max_latency_ms))
                .collect();
            judge_window(&outcome, *window, *max_consecutive)
        }
        TraceCheck::MinRate {
            min_rate_hz,
            tolerance_ms,
            publish_at_ms: at,
            end_ms,
            ..
        }
        | TraceCheck::SubMinRate {
            min_rate_hz,
            tolerance_ms,
            take_at_ms: at,
            end_ms,
            ..
        } => {
            // Once the first event is seen, every gap, and the silence to
            // the end, is at most 1 / min_rate + tolerance.
            let Some(tol) = tolerance_ms else {
                return Verdict::Unverified;
            };
            let bound = 1000.0 / min_rate_hz + tol;
            let mut times = at.clone();
            if let Some(&last) = times.last()
                && *end_ms > last
            {
                times.push(*end_ms);
            }
            if times.windows(2).any(|g| (g[1] - g[0]) as f64 > bound) {
                Verdict::Violated
            } else {
                Verdict::Holds
            }
        }
        TraceCheck::Creations {
            count,
            deferred,
            created_at_ms,
            first_spin_ms,
            ..
        } => {
            if created_at_ms.len() as u32 > *count {
                return Verdict::Violated;
            }
            if *deferred {
                return Verdict::Holds;
            }
            let Some(spin) = first_spin_ms else {
                return Verdict::Unverified;
            };
            let by_spin = created_at_ms.iter().filter(|&&t| t <= *spin).count() as u32;
            if by_spin < *count || created_at_ms.iter().any(|&t| t > *spin) {
                Verdict::Violated
            } else {
                Verdict::Holds
            }
        }
    }
}

/// When a violation is decided (since v0.3.66, play_launch #32).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Breach {
    /// The first breach instant, ms, on the judging monitor's clock: the
    /// earliest instant at which the trace up to then decides the violation.
    pub at_ms: f64,
    /// Where the instant depends on the far end of a link (a loss is decided
    /// at the far end's publish plus `max_latency`), the clock offset ε of
    /// that link: the instant is `at_ms ± within_ms`. 0 elsewhere.
    pub within_ms: f64,
}

/// The first breach instant of a violated trace (play_launch #32), `None`
/// when [`judge_trace`] does not give `Violated`, or when the instant is on
/// a far end's clock with an unknown offset (a loss across a link with
/// neither shared clocks nor a stated ε): then no realizer's instant can be
/// compared with it. A take whose being on time
/// cannot be decided (rlm #108) is counted as on time, so the instant is one
/// the trace decides whatever the undecided takes were.
pub fn breach(check: &TraceCheck) -> Option<Breach> {
    if judge_trace(check) != Verdict::Violated {
        return None;
    }
    let at = |at_ms: f64| {
        Some(Breach {
            at_ms,
            within_ms: 0.0,
        })
    };
    match check {
        TraceCheck::Outage(t) => at(down_intervals(t, true).first()?.0),
        TraceCheck::Availability {
            trace,
            min,
            over_ms,
        } => at(availability_breach(
            &down_intervals(trace, true),
            (1.0 - min) * over_ms,
            *over_ms,
        )?),
        TraceCheck::Outages {
            trace,
            max,
            in_ms,
            nominal_gap_ms,
        } => {
            let starts = episode_starts(trace, (*nominal_gap_ms)?, true);
            let m = *max as usize;
            at(starts.windows(m + 1).find(|w| w[m] - w[0] < *in_ms)?[m])
        }
        TraceCheck::Lossless(t) => {
            let max = t.max_latency_ms?;
            // The instant is the far end's publish plus `max_latency`, on the
            // far end's clock. Across a link whose ends share no clock and
            // whose target states no ε, its offset is unknown: there is no
            // instant a realizer could be compared with.
            let within_ms = match (t.clock_offset_ms, t.synced) {
                (Some(e), _) => e,
                (None, true) => 0.0,
                (None, false) => return None,
            };
            let allowance = t.allowance_ms.unwrap_or(0.0);
            let first = t
                .publish_at_ms
                .iter()
                .zip(&t.latency_ms)
                .filter(|(p, l)| (**p as f64) >= allowance && !on_time(t, **l).unwrap_or(true))
                .map(|(p, _)| *p as f64 + max)
                .fold(f64::INFINITY, f64::min);
            first.is_finite().then_some(Breach {
                at_ms: first,
                within_ms,
            })
        }
        TraceCheck::Miss {
            max_latency_ms,
            window,
            max_consecutive,
            latency_ms,
            ..
        } => {
            let outcome: Vec<bool> = latency_ms
                .iter()
                .map(|l| l.is_none_or(|l| l as f64 > *max_latency_ms))
                .collect();
            // The first activation after which the prefix is violated, decided
            // at its own deadline: activation i (from 1) is at i * 100 ms.
            let k = (1..=outcome.len()).find(|&n| {
                judge_window(&outcome[..n], *window, *max_consecutive) == Verdict::Violated
            })?;
            at(k as f64 * 100.0 + max_latency_ms)
        }
        TraceCheck::MinRate {
            min_rate_hz,
            tolerance_ms,
            publish_at_ms: times,
            end_ms,
            ..
        }
        | TraceCheck::SubMinRate {
            min_rate_hz,
            tolerance_ms,
            take_at_ms: times,
            end_ms,
            ..
        } => {
            let bound = 1000.0 / min_rate_hz + (*tolerance_ms)?;
            let mut times = times.clone();
            if let Some(&last) = times.last()
                && *end_ms > last
            {
                times.push(*end_ms);
            }
            let g = times.windows(2).find(|g| (g[1] - g[0]) as f64 > bound)?;
            at(g[0] as f64 + bound)
        }
        TraceCheck::Creations {
            count,
            deferred,
            created_at_ms,
            first_spin_ms,
            ..
        } => {
            let mut sorted = created_at_ms.clone();
            sorted.sort();
            let mut first = sorted.get(*count as usize).map(|&t| t as f64);
            if !*deferred && let Some(spin) = first_spin_ms {
                let by_spin = sorted.iter().filter(|&&t| t <= *spin).count() as u32;
                let under = (by_spin < *count).then_some(*spin as f64);
                let late = sorted.iter().find(|&&t| t > *spin).map(|&t| t as f64);
                for c in [under, late].into_iter().flatten() {
                    first = Some(first.map_or(c, |f| f.min(c)));
                }
            }
            at(first?)
        }
        // Its trace carries no publish instants, only ages.
        TraceCheck::SourceLatencyExternal { .. } => None,
        TraceCheck::CallTimeout {
            timeout_ms,
            attempts,
            backoff_ms,
            reaction,
            sends_ms,
            responses_ms,
            timeouts_ms,
            outputs_ms,
            traced_ms,
            route_ms,
            epsilon_ms,
            end_ms,
            ..
        } => at(call_timeout_verdict(
            *timeout_ms,
            *attempts,
            *backoff_ms,
            reaction,
            sends_ms,
            responses_ms,
            timeouts_ms,
            outputs_ms,
            traced_ms,
            *route_ms,
            *epsilon_ms,
            *end_ms,
        )
        .1?),
    }
}

/// The first instant at which some window of `over` holds more than `budget`
/// of down-time: a window ending at that instant starts at 0 or at a
/// down-interval's start, clamped, and its down-time grows only inside down
/// intervals.
fn availability_breach(down: &[(f64, f64)], budget: f64, over: f64) -> Option<f64> {
    let mut best: Option<f64> = None;
    let starts = std::iter::once(0.0).chain(down.iter().map(|d| d.0));
    for s in starts {
        let mut acc = 0.0;
        for &(a, b) in down {
            let (a, b) = (a.max(s), b.min(s + over));
            if a >= b {
                continue;
            }
            if acc + (b - a) > budget + 1e-9 {
                let t = a + (budget - acc).max(0.0);
                best = Some(best.map_or(t, |x: f64| x.min(t)));
                break;
            }
            acc += b - a;
        }
    }
    best
}

/// Whether a take is on time: within the subscriber's `max_latency` of its
/// publish. With no `max_latency`, or across a link whose ends share no
/// clock and whose target states no ε (only arrivals can be timed), every
/// take is. With ε (rlm #108) a take within `max_latency - ε` is surely on
/// time, one past `max_latency + ε` surely late, and one between is
/// undecided (`None`): a verdict that depends on it is unverified.
fn on_time(t: &SubTrace, latency: Option<u64>) -> Option<bool> {
    let Some(l) = latency else {
        return Some(false);
    };
    let Some(max) = t.max_latency_ms else {
        return Some(true);
    };
    let eps = match (t.clock_offset_ms, t.synced) {
        (Some(e), _) => e,
        (None, true) => 0.0,
        (None, false) => return Some(true),
    };
    let l = l as f64;
    if l <= max - eps {
        Some(true)
    } else if l > max + eps {
        Some(false)
    } else {
        None
    }
}

/// A verdict over undecided takes (rlm #108): judged once with every
/// undecided take late and once with every one on time. Holds when it holds
/// even with them late, violated when violated even with them on time, and
/// otherwise it depends on what cannot be decided: unverified.
fn undecided(judge: impl Fn(bool) -> Verdict) -> Verdict {
    match (judge(false), judge(true)) {
        (Verdict::Unverified, _) | (_, Verdict::Unverified) => Verdict::Unverified,
        (Verdict::Holds, _) => Verdict::Holds,
        (_, Verdict::Violated) => Verdict::Violated,
        _ => Verdict::Unverified,
    }
}

/// The intervals, ms, during which `max_outage` is exceeded (contract-
/// semantics.md 4.3): in each gap between on-time takes (the first from the
/// subscription's creation at 0, the last to `end_ms`), the silence accrues
/// only while the publisher is expected to send (`active_ms`), and every
/// instant after it passed `max_outage` (plus the allowance, in the first
/// gap) is down until the next on-time take.
fn down_intervals(t: &SubTrace, assume: bool) -> Vec<(f64, f64)> {
    let Some(outage) = t.max_outage_ms else {
        return Vec::new();
    };
    let mut takes: Vec<f64> = t
        .publish_at_ms
        .iter()
        .zip(&t.latency_ms)
        .filter(|(_, l)| on_time(t, **l).unwrap_or(assume))
        .map(|(p, l)| (p + l.unwrap()) as f64)
        .filter(|at| *at <= t.end_ms as f64)
        .collect();
    takes.sort_by(f64::total_cmp);
    let mut bounds = vec![0.0];
    bounds.extend(takes);
    bounds.push(t.end_ms as f64);
    let mut active: Vec<(f64, f64)> = t
        .active_ms
        .iter()
        .map(|&(a, b)| (a as f64, b as f64))
        .collect();
    active.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut down = Vec::new();
    for (i, gap) in bounds.windows(2).enumerate() {
        let (from, to) = (gap[0], gap[1]);
        let threshold = outage
            + if i == 0 {
                t.allowance_ms.unwrap_or(0.0)
            } else {
                0.0
            };
        let mut accrued = 0.0;
        for &(a, b) in &active {
            let (a, b) = (a.max(from), b.min(to));
            if a >= b {
                continue;
            }
            let len = b - a;
            if accrued + len > threshold {
                let start = a + (threshold - accrued).max(0.0);
                down.push((start, b));
            }
            accrued += len;
        }
    }
    down
}

/// When each outage episode starts (`outages`, since v0.3.55): in each gap
/// between on-time takes, the instant the silence, accrued only while the
/// publisher is expected to send, passes the nominal gap (plus the
/// allowance, in the first gap). One start per gap at most, in order.
fn episode_starts(t: &SubTrace, nominal_gap_ms: f64, assume: bool) -> Vec<f64> {
    let mut takes: Vec<f64> = t
        .publish_at_ms
        .iter()
        .zip(&t.latency_ms)
        .filter(|(_, l)| on_time(t, **l).unwrap_or(assume))
        .map(|(p, l)| (p + l.unwrap()) as f64)
        .filter(|at| *at <= t.end_ms as f64)
        .collect();
    takes.sort_by(f64::total_cmp);
    let mut bounds = vec![0.0];
    bounds.extend(takes);
    bounds.push(t.end_ms as f64);
    let mut active: Vec<(f64, f64)> = t
        .active_ms
        .iter()
        .map(|&(a, b)| (a as f64, b as f64))
        .collect();
    active.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut starts = Vec::new();
    for (i, gap) in bounds.windows(2).enumerate() {
        let (from, to) = (gap[0], gap[1]);
        let threshold = nominal_gap_ms
            + if i == 0 {
                t.allowance_ms.unwrap_or(0.0)
            } else {
                0.0
            };
        let mut accrued = 0.0;
        for &(a, b) in &active {
            let (a, b) = (a.max(from), b.min(to));
            if a >= b {
                continue;
            }
            let len = b - a;
            if accrued + len > threshold {
                starts.push(a + (threshold - accrued).max(0.0));
                break;
            }
            accrued += len;
        }
    }
    starts
}

/// The most down-time any window of `over` ms holds, windows sliding over
/// `[0, end]` (one window, `[0, end]`, when the trace is shorter).
fn worst_window_down_ms(down: &[(f64, f64)], over: f64, end: f64) -> f64 {
    let last_start = (end - over).max(0.0);
    let mut starts = vec![0.0, last_start];
    for &(a, b) in down {
        starts.push(a);
        starts.push(b - over);
    }
    starts
        .into_iter()
        .map(|s| s.clamp(0.0, last_start))
        .map(|s| {
            down.iter()
                .map(|&(a, b)| (b.min(s + over) - a.max(s)).max(0.0))
                .sum::<f64>()
        })
        .fold(0.0, f64::max)
}

/// The weakly-hard definition over a sequence of outcomes (true: a missed
/// deadline): every W consecutive hold at most N, and no run is longer
/// than K. A window is the last W outcomes at each one, fewer at the
/// start.
fn judge_window(
    outcome: &[bool],
    window: Option<(u32, u32)>,
    max_consecutive: Option<u32>,
) -> Verdict {
    if let Some((max, w)) = window
        && w > 0
    {
        for end in 0..outcome.len() {
            let start = (end + 1).saturating_sub(w as usize);
            let n = outcome[start..=end].iter().filter(|l| **l).count();
            if n > max as usize {
                return Verdict::Violated;
            }
        }
    }
    if let Some(k) = max_consecutive {
        let mut run = 0u32;
        for &l in outcome {
            run = if l { run + 1 } else { 0 };
            if run > k {
                return Verdict::Violated;
            }
        }
    }
    Verdict::Holds
}
