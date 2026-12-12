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
}

#[derive(Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord, Clone)]
#[serde(deny_unknown_fields)]
struct Expected {
    rule: String,
    path: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    name: String,
    #[serde(default)]
    measured: Measured,
}

/// Run one case directory. `Err` names what differed.
pub fn run_case(dir: &Path) -> Result<(), String> {
    let read = |f: &str| {
        std::fs::read_to_string(dir.join(f)).map_err(|e| format!("{}: {e}", dir.join(f).display()))
    };
    let case: Case =
        serde_json::from_str(&read("case.json")?).map_err(|e| format!("case.json: {e}"))?;
    let text = read("contract.yaml")?;
    let parsed = parse_manifest_str(&text);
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
        .filter(|d| case.rules.contains(&d.rule_id))
        .map(|d| Expected {
            rule: d.rule_id,
            path: d.path,
        })
        .collect();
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
    /// Judge the `drop` declared on this topic.
    #[serde(default)]
    drop: Option<String>,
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
    /// (from 1) is at `i * 100` ms.
    #[serde(default)]
    latency_ms: Vec<Option<u64>>,
    /// `sub_min_rate`: the subscriber's take times.
    #[serde(default)]
    take_at_ms: Vec<u64>,
    /// `drop`: the stamps the subscriber does not take; every other publish
    /// is taken 1 ms after it.
    #[serde(default)]
    lost: Vec<u32>,
    /// `min_rate`: when the trace ends; silence up to it is judged.
    #[serde(default)]
    end_ms: Option<u64>,
}

/// One run-time case, resolved: the bound and its facts in numbers.
#[derive(Debug, Clone)]
pub struct TraceCase {
    pub dir: PathBuf,
    pub register: String,
    pub check: TraceCheck,
    pub verdict: Verdict,
}

/// What a run-time case judges, with the trace.
#[derive(Debug, Clone)]
pub enum TraceCheck {
    /// `topics.<t>.drop` over one publisher and one subscriber. Publish i
    /// (from 1) at `publish_at_ms[i - 1]` carries stamp i; the subscriber
    /// takes it 1 ms later unless i is in `lost`.
    Drop {
        topic: String,
        /// `drop: { max, in }` as (max, in).
        window: Option<(u32, u32)>,
        max_consecutive: Option<u32>,
        publish_at_ms: Vec<u64>,
        lost: Vec<u32>,
    },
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
    /// `event_chains.<c>.miss`: the `drop` definition over the chain's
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

fn trace_case_from(
    dir: &Path,
    case: Case,
    mut manifest: ros_launch_manifest_types::Manifest,
) -> Result<TraceCase, String> {
    let reg = case.register.clone();
    let spec = case.trace.expect("a trace case");
    let verdict = case
        .verdict
        .ok_or_else(|| format!("[{reg}] a trace case states its `verdict`"))?;
    if let Some(t) = &case.target {
        t.measured.fold_timers(&mut manifest, "/");
    }
    let check = match (&spec.drop, &spec.min_rate) {
        (Some(topic), None) => {
            let d = manifest
                .topics
                .get(topic)
                .and_then(|t| t.drop.as_ref())
                .ok_or_else(|| format!("[{reg}] topic {topic} declares no `drop`"))?;
            TraceCheck::Drop {
                topic: topic.clone(),
                window: d.max_count.count_per().map(|c| (c.n, c.w)),
                max_consecutive: d.max_consecutive.count(),
                publish_at_ms: spec.publish_at_ms,
                lost: spec.lost,
            }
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
            // The producing timer's jitter: the largest over the timer paths
            // that output this endpoint.
            let tolerance_ms = decl
                .paths
                .values()
                .filter(|p| p.output.iter().any(|o| o == ep))
                .filter_map(|p| p.timer_jitter().and_then(|b| b.ms()))
                .reduce(f64::max);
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
            let jitters: Vec<Option<f64>> = topic
                .publishers
                .iter()
                .map(|p| {
                    let (pn, pe) = p.rsplit_once('/')?;
                    manifest
                        .nodes
                        .get(pn)?
                        .paths
                        .values()
                        .filter(|path| path.output.iter().any(|o| o == pe))
                        .filter_map(|path| path.timer_jitter().and_then(|b| b.ms()))
                        .reduce(f64::max)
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
        _ => {
            return Err(format!(
                "[{reg}] a trace names exactly one of `drop`, `min_rate`, `sub_min_rate`, `miss`"
            ));
        }
    };
    Ok(TraceCase {
        dir: dir.to_path_buf(),
        register: reg,
        check,
        verdict,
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
        TraceCheck::Drop {
            window,
            max_consecutive,
            publish_at_ms,
            lost,
            ..
        } => {
            let outcome: Vec<bool> = (1..=publish_at_ms.len() as u32)
                .map(|i| lost.contains(&i))
                .collect();
            judge_window(&outcome, *window, *max_consecutive)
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
    }
}

/// The `drop` definition over a sequence of outcomes (true: lost, or a
/// missed deadline): every W consecutive hold at most N, and no run is
/// longer than K. A window is the last W outcomes at each one, fewer at
/// the start.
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
