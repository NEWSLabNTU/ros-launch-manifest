//! A target's realization of a contract (play_launch phase 107 C, v0.3.34).
//!
//! A contract states what the code does and what it must achieve. Which
//! mechanism detects a fault, how a run-time monitor is tuned and what an
//! executor does on a deadline miss are how a realizer runs the system, so
//! they belong to the target's platform file, beside `supervision: { tick,
//! switch }` (moved there in v0.3.22):
//!
//! ```yaml
//! realization:
//!   nodes:
//!     <node>:                       # the node's FQN or its contract key
//!       fault_reaction:
//!         <subscriber>: { mechanism: qos | diagnostics | application }
//!       supervise:
//!         <bound path below the node>:   # paths.<p>.max_latency, paths.<p>.safe_state.settle
//!           mechanism: executor | timer
//!           early: { within, decrease }  # a settle's only
//!           resume: { after }
//!       deadline_policy:
//!         <path>: continue | skip_next | abort
//!       reservations:               # since v0.3.35
//!         <sub|srv>.<endpoint>: { budget: <duration>, period: <duration> }
//!       arrival_ceiling:            # since v0.3.72
//!         <sub|srv>.<endpoint>: monitor | { enforce: defer | drop }
//!   event_chains:
//!     <chain>:
//!       supervise: { <bound path below the chain>: { ... } }
//!       deadline_policy: continue | skip_next | abort
//!   topics:                         # since v0.3.63
//!     <topic>:
//!       e2e: { carrier: companion | native }
//!   e2e: { carrier: companion | native }   # since v0.3.70: every other protected topic
//! ```
//!
//! [`crate::Manifest::apply_realization`] folds one into a parsed manifest:
//! the platform file's value wins, a contract's value (the old place, read
//! with a `deprecated-spelling` warning) is used only where the platform file
//! states none, and a supervision whose mechanism neither states is reported.
//! The model is unchanged: its fields are filled from whichever source.
//!
//! `arrival_ceiling` (since v0.3.72) is how the node holds an input to its
//! declared `arrival_curve` (a token bucket, or a `min_interarrival`):
//!
//! - `monitor`: the node counts arrivals per window against the curve and
//!   reports and reacts. Its releases are not proved by this: it is a
//!   monitored rate.
//! - `{ enforce: defer }`: a message beyond the curve waits, and is counted,
//!   so the callback's releases keep the curve, with the enforcing mechanism
//!   as the premise. A deferred message waits at most q/ρ behind a token
//!   bucket of rate ρ, or q·m behind a `min_interarrival` m, where q is the
//!   deferral queue's depth (the subscription's QoS depth); the wait adds to
//!   the input's latency. An arrival that finds the queue full is dropped and
//!   counted: that is loss, against `max_outage`. So `defer` is lossless only
//!   where the input's own arrival curve is known to fit.
//! - `{ enforce: drop }`: beyond the curve, the arrival is dropped and
//!   counted (loss, against `max_outage`), so the callback's releases keep
//!   the curve.
//!
//! It is folded into the endpoint's `arrival_ceiling`. An entry is unusable
//! for an endpoint with no arrival curve (nothing to check against), and an
//! enforced one for a subscriber of a `lossless: true` topic of the same
//! manifest, since both `defer` and `drop` may lose a sample.

use crate::{
    duration::Duration,
    types::{
        ArrivalCeiling, DetectMechanism, E2eCarrier, EarlyCheck, Manifest, MissAction, MissSpec,
        PathDecl, Realized, Resume, SuperviseMechanism, Supervision,
    },
};
use std::collections::{BTreeMap, BTreeSet};

/// The `realization:` section of a platform file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Realization {
    /// Keyed by node selector: the node's FQN or its contract key, the same
    /// vocabulary as `overrides:`.
    pub nodes: BTreeMap<String, NodeRealization>,
    /// Keyed by event chain name.
    pub event_chains: BTreeMap<String, ChainRealization>,
    /// Keyed by topic name (since v0.3.63).
    pub topics: BTreeMap<String, TopicRealization>,
    /// `realization.e2e.carrier` (since v0.3.70): the carrier of every
    /// E2E-protected topic that has no `topics.<t>.e2e` of its own, so a
    /// target that carries every protected topic one way states it once. A
    /// topic's own entry wins. Not an entry of [`Self::entries`]: a default
    /// that a launch tree with no protected topic does not use is not an
    /// error.
    pub e2e_carrier: Option<E2eCarrier>,
}

/// `realization.topics.<t>` (since v0.3.63).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TopicRealization {
    /// How this target carries the topic's E2E protection.
    pub e2e_carrier: Option<E2eCarrier>,
}

/// `realization.nodes.<node>`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NodeRealization {
    /// Subscriber endpoint name -> how its fault reaction detects.
    pub fault_reaction: BTreeMap<String, FaultReactionRealization>,
    /// A supervised bound's path below the node (`paths.<p>.max_latency`,
    /// `paths.<p>.safe_state.settle`) -> how it is supervised.
    pub supervise: BTreeMap<String, SuperviseRealization>,
    /// Path name -> what the executor does on a miss.
    pub deadline_policy: BTreeMap<String, MissAction>,
    /// `sub.<endpoint>` or `srv.<endpoint>` -> the server that runs that one
    /// input's callback (since v0.3.35). Not `overrides.<node>.budget`,
    /// which reserves the whole node and has no period.
    pub reservations: BTreeMap<String, ReservationRealization>,
    /// `sub.<endpoint>` or `srv.<endpoint>` -> how the node holds that
    /// input to its declared `arrival_curve` (since v0.3.72): monitored, or
    /// enforced by deferring or dropping what arrives beyond it. Folded into
    /// the endpoint's `arrival_ceiling`.
    pub arrival_ceiling: BTreeMap<String, ArrivalCeiling>,
}

/// `realization.nodes.<node>.reservations.<kind>.<endpoint>`: a budget Q
/// per server period P for one input's callback (a sporadic, deferrable or
/// constant-bandwidth server). Folded into the contract's `budget` +
/// `budget_period`, so the model's `budget_ms`/`budget_period_ms` carry it.
#[derive(Debug, Clone, PartialEq)]
pub struct ReservationRealization {
    pub budget: Duration,
    pub period: Duration,
}

/// `realization.event_chains.<chain>`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChainRealization {
    /// A supervised bound's path below the chain (`max_latency`,
    /// `safe_state.settle`) -> how it is supervised.
    pub supervise: BTreeMap<String, SuperviseRealization>,
    pub deadline_policy: Option<MissAction>,
}

/// `realization.nodes.<node>.fault_reaction.<subscriber>`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FaultReactionRealization {
    pub mechanism: Option<DetectMechanism>,
}

/// One supervised bound's realization.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SuperviseRealization {
    pub mechanism: Option<SuperviseMechanism>,
    pub early: Option<EarlyCheck>,
    pub resume: Option<Resume>,
}

/// What [`Manifest::apply_realization`] found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RealizationReport {
    /// The entries of the realization this manifest used, keyed as
    /// [`Realization::entries`] keys them.
    pub matched: BTreeSet<String>,
    pub notes: Vec<RealizationNote>,
}

/// A finding of [`Manifest::apply_realization`], for the consumer to print.
#[derive(Debug, Clone, PartialEq)]
pub enum RealizationNote {
    /// The contract and the platform file both state `key` at `at` (a
    /// contract path); the platform file's value is used.
    Overridden { at: String, key: &'static str },
    /// A supervision at `at` whose mechanism neither the contract nor the
    /// platform file states: there is nothing to judge its detection by.
    Unstated { at: String },
    /// A platform-file entry (`entry`, as [`Realization::entries`] keys it)
    /// that names something this manifest has but cannot take it.
    Unusable { entry: String, reason: String },
    /// A topic at `at` (`topics.<t>.e2e`) is E2E protected and the platform
    /// file states no carrier for it (since v0.3.63): the target cannot know
    /// how to send or check the protection.
    CarrierUnstated { at: String },
}

impl Realization {
    /// Every entry, keyed `realization.nodes.<n>.fault_reaction.<e>`,
    /// `realization.nodes.<n>.supervise.<path>`,
    /// `realization.nodes.<n>.deadline_policy.<p>`,
    /// `realization.nodes.<n>.reservations.<kind>.<e>`,
    /// `realization.nodes.<n>.arrival_ceiling.<kind>.<e>`,
    /// `realization.event_chains.<c>.supervise.<path>` and
    /// `realization.event_chains.<c>.deadline_policy`. An entry no
    /// manifest of the launch tree matched is the consumer's to report.
    pub fn entries(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (n, r) in &self.nodes {
            for e in r.fault_reaction.keys() {
                out.push(format!("realization.nodes.{n}.fault_reaction.{e}"));
            }
            for p in r.supervise.keys() {
                out.push(format!("realization.nodes.{n}.supervise.{p}"));
            }
            for p in r.deadline_policy.keys() {
                out.push(format!("realization.nodes.{n}.deadline_policy.{p}"));
            }
            for e in r.reservations.keys() {
                out.push(format!("realization.nodes.{n}.reservations.{e}"));
            }
            for e in r.arrival_ceiling.keys() {
                out.push(format!("realization.nodes.{n}.arrival_ceiling.{e}"));
            }
        }
        for (c, r) in &self.event_chains {
            for p in r.supervise.keys() {
                out.push(format!("realization.event_chains.{c}.supervise.{p}"));
            }
            if r.deadline_policy.is_some() {
                out.push(format!("realization.event_chains.{c}.deadline_policy"));
            }
        }
        for (t, r) in &self.topics {
            if r.e2e_carrier.is_some() {
                out.push(format!("realization.topics.{t}.e2e"));
            }
        }
        out
    }

    /// The entries in none of `matched` (the union of every manifest's
    /// [`RealizationReport::matched`]).
    pub fn unmatched(&self, matched: &BTreeSet<String>) -> Vec<String> {
        self.entries()
            .into_iter()
            .filter(|e| !matched.contains(e))
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty() && self.event_chains.is_empty() && self.topics.is_empty()
    }
}

/// Apply one supervise entry to one supervision.
fn apply_supervise(
    sv: &mut Supervision,
    r: &SuperviseRealization,
    settle: bool,
    at: &str,
    entry: &str,
    report: &mut RealizationReport,
) {
    if let Some(m) = r.mechanism {
        if sv.mechanism_from == Realized::Contract {
            report.notes.push(RealizationNote::Overridden {
                at: format!("{at}.supervise.mechanism"),
                key: "mechanism",
            });
        }
        sv.mechanism = m;
        sv.mechanism_from = Realized::Platform;
    }
    if let Some(e) = &r.early {
        if !settle {
            report.notes.push(RealizationNote::Unusable {
                entry: entry.to_string(),
                reason: format!("`early` is a settle's response check, and `{at}` is not a settle"),
            });
        } else {
            if sv.early.is_some() {
                report.notes.push(RealizationNote::Overridden {
                    at: format!("{at}.supervise.early"),
                    key: "early",
                });
            }
            sv.early = Some(e.clone());
        }
    }
    if let Some(res) = r.resume {
        if sv.resume.is_some() {
            report.notes.push(RealizationNote::Overridden {
                at: format!("{at}.supervise.resume"),
                key: "resume",
            });
        }
        sv.resume = Some(res);
    }
}

/// The supervision at `rel` below a path (`max_latency`, `min_latency`,
/// `max_jitter`, `safe_state.settle`), and whether it is a settle's.
fn path_supervision<'a>(pd: &'a mut PathDecl, rel: &str) -> Option<(&'a mut Supervision, bool)> {
    match rel {
        "safe_state.settle" => pd
            .safe_state
            .as_mut()
            .and_then(|ss| ss.settle_supervise.as_mut())
            .map(|sv| (sv, true)),
        "max_latency" => pd
            .max_latency
            .as_mut()
            .and_then(|b| b.supervise.as_mut())
            .map(|s| (s, false)),
        "min_latency" => pd
            .min_latency
            .as_mut()
            .and_then(|b| b.supervise.as_mut())
            .map(|s| (s, false)),
        "max_jitter" => pd
            .max_jitter
            .as_mut()
            .and_then(|b| b.supervise.as_mut())
            .map(|s| (s, false)),
        _ => None,
    }
}

fn apply_policy(pd: &mut PathDecl, policy: MissAction, at: &str, report: &mut RealizationReport) {
    let miss = pd.miss.get_or_insert_with(MissSpec::default);
    if miss.action_from == Realized::Contract {
        report.notes.push(RealizationNote::Overridden {
            at: format!("{at}.miss.action"),
            key: "action",
        });
    }
    miss.action = Some(policy);
    miss.action_from = Realized::Platform;
}

impl Manifest {
    /// Fold a target's realization into this manifest (play_launch phase
    /// 107 C). `fqn_of` gives a node key's FQN where the consumer knows it;
    /// an entry keyed by a node's FQN is applied after one keyed by its bare
    /// key, so the FQN's wins. The platform file's values replace the
    /// contract's; afterwards every supervision whose mechanism neither
    /// states is reported [`RealizationNote::Unstated`]. Call it once per
    /// manifest (an inline include is its own manifest), before any rule
    /// reads a mechanism, an `early`, a `resume` or a miss's action.
    pub fn apply_realization(
        &mut self,
        realization: &Realization,
        fqn_of: &dyn Fn(&str) -> Option<String>,
    ) -> RealizationReport {
        let mut report = RealizationReport::default();
        let node_keys: Vec<String> = self.nodes.keys().cloned().collect();
        for n in &node_keys {
            let fqn = fqn_of(n);
            let mut selectors: Vec<&str> = Vec::new();
            if realization.nodes.contains_key(n.as_str()) {
                selectors.push(n.as_str());
            }
            if let Some(f) = fqn.as_deref()
                && f != n
                && realization.nodes.contains_key(f)
            {
                selectors.push(f);
            }
            for sel in selectors {
                let r = &realization.nodes[sel];
                let nd = self.nodes.get_mut(n).expect("key listed above");
                for (ep, fr) in &r.fault_reaction {
                    let entry = format!("realization.nodes.{sel}.fault_reaction.{ep}");
                    let at = format!("nodes.{n}.sub.{ep}");
                    let Some(props) = nd.subscribers.get_mut(ep) else {
                        continue;
                    };
                    report.matched.insert(entry.clone());
                    let Some(ov) = props.on_violation.as_mut() else {
                        report.notes.push(RealizationNote::Unusable {
                            entry,
                            reason: format!("`{at}` states no `fault_reaction:`"),
                        });
                        continue;
                    };
                    if let Some(m) = fr.mechanism {
                        if ov.mechanism_from == Realized::Contract {
                            report.notes.push(RealizationNote::Overridden {
                                at: format!("{at}.fault_reaction.mechanism"),
                                key: "mechanism",
                            });
                        }
                        ov.mechanism = m;
                        ov.mechanism_from = Realized::Platform;
                    }
                }
                for (rel, sr) in &r.supervise {
                    let entry = format!("realization.nodes.{sel}.supervise.{rel}");
                    let Some(rest) = rel.strip_prefix("paths.") else {
                        report.matched.insert(entry.clone());
                        report.notes.push(RealizationNote::Unusable {
                            entry,
                            reason: format!(
                                "`{rel}` is not a supervised bound's path below a node \
                                 (`paths.<p>.max_latency`, `paths.<p>.safe_state.settle`)"
                            ),
                        });
                        continue;
                    };
                    let Some((p, b)) = rest.split_once('.') else {
                        continue;
                    };
                    let Some(pd) = nd.paths.get_mut(p) else {
                        continue;
                    };
                    report.matched.insert(entry.clone());
                    let at = format!("nodes.{n}.paths.{p}.{b}");
                    match path_supervision(pd, b) {
                        Some((sv, settle)) => {
                            apply_supervise(sv, sr, settle, &at, &entry, &mut report)
                        }
                        None => report.notes.push(RealizationNote::Unusable {
                            entry,
                            reason: format!(
                                "`{at}` is not supervised: a supervision's reaction is the \
                                 contract's (`supervise: {{ reaction | enters }}`), so the \
                                 platform file can only realize one the contract states"
                            ),
                        }),
                    }
                }
                for (p, policy) in &r.deadline_policy {
                    let entry = format!("realization.nodes.{sel}.deadline_policy.{p}");
                    let Some(pd) = nd.paths.get_mut(p) else {
                        continue;
                    };
                    report.matched.insert(entry);
                    apply_policy(pd, *policy, &format!("nodes.{n}.paths.{p}"), &mut report);
                }
                for (key, rr) in &r.reservations {
                    let entry = format!("realization.nodes.{sel}.reservations.{key}");
                    report.matched.insert(entry.clone());
                    let Some((kind, ep)) = key.split_once('.') else {
                        continue;
                    };
                    let at = format!("nodes.{n}.{kind}.{ep}");
                    let slot = match kind {
                        "sub" => nd
                            .subscribers
                            .get_mut(ep)
                            .map(|p| (&mut p.budget, &mut p.budget_period)),
                        "srv" => nd
                            .srv
                            .get_mut(ep)
                            .map(|p| (&mut p.budget, &mut p.budget_period)),
                        _ => {
                            report.notes.push(RealizationNote::Unusable {
                                entry,
                                reason: format!(
                                    "`{kind}` is not an input: a reservation serves a \
                                     subscriber's (`sub.<endpoint>`) or a service server's \
                                     (`srv.<endpoint>`) callback"
                                ),
                            });
                            continue;
                        }
                    };
                    let Some((budget, period)) = slot else {
                        report.notes.push(RealizationNote::Unusable {
                            entry,
                            reason: format!("`{at}` is not declared in the contract"),
                        });
                        continue;
                    };
                    if budget.is_some() || period.is_some() {
                        report.notes.push(RealizationNote::Overridden {
                            at: format!("{at}.budget"),
                            key: "budget",
                        });
                    }
                    *budget = Some(rr.budget);
                    *period = Some(rr.period);
                }
                for (key, ceiling) in &r.arrival_ceiling {
                    let entry = format!("realization.nodes.{sel}.arrival_ceiling.{key}");
                    report.matched.insert(entry.clone());
                    let Some((kind, ep)) = key.split_once('.') else {
                        continue;
                    };
                    let at = format!("nodes.{n}.{kind}.{ep}");
                    // (the slot, whether a curve is declared)
                    let slot = match kind {
                        "sub" => nd.subscribers.get_mut(ep).map(|p| {
                            let curved = p.arrival_curve.is_some() || p.min_interarrival.is_some();
                            (&mut p.arrival_ceiling, curved)
                        }),
                        "srv" => nd.srv.get_mut(ep).map(|p| {
                            let curved = p.min_interarrival.is_some();
                            (&mut p.arrival_ceiling, curved)
                        }),
                        _ => {
                            report.notes.push(RealizationNote::Unusable {
                                entry,
                                reason: format!(
                                    "`{kind}` is not an input: an arrival ceiling holds a \
                                     subscriber's (`sub.<endpoint>`) or a service server's \
                                     (`srv.<endpoint>`) arrivals to their curve"
                                ),
                            });
                            continue;
                        }
                    };
                    let Some((slot, curved)) = slot else {
                        report.notes.push(RealizationNote::Unusable {
                            entry,
                            reason: format!("`{at}` is not declared in the contract"),
                        });
                        continue;
                    };
                    if !curved {
                        report.notes.push(RealizationNote::Unusable {
                            entry,
                            reason: format!(
                                "`{at}` states no `arrival_curve:`, so there is nothing to \
                                 monitor or enforce its arrivals against"
                            ),
                        });
                        continue;
                    }
                    if let ArrivalCeiling::Enforce(beyond) = ceiling
                        && kind == "sub"
                    {
                        let sref = format!("{n}/{ep}");
                        let lossless = self.topics.iter().find(|(_, td)| {
                            td.lossless == Some(true) && td.subscribers.contains(&sref)
                        });
                        if let Some((t, _)) = lossless {
                            report.notes.push(RealizationNote::Unusable {
                                entry,
                                reason: format!(
                                    "`{at}` subscribes `topics.{t}`, which is `lossless: true`, \
                                     and `enforce: {}` may drop a sample: `drop` beyond the \
                                     curve, `defer` when the deferral queue is full",
                                    match beyond {
                                        crate::types::BeyondCurve::Defer => "defer",
                                        crate::types::BeyondCurve::Drop => "drop",
                                    }
                                ),
                            });
                            continue;
                        }
                    }
                    *slot = Some(*ceiling);
                }
            }
        }
        for (c, r) in &realization.event_chains {
            let Some(pd) = self.paths.get_mut(c) else {
                continue;
            };
            for (rel, sr) in &r.supervise {
                let entry = format!("realization.event_chains.{c}.supervise.{rel}");
                report.matched.insert(entry.clone());
                let at = format!("event_chains.{c}.{rel}");
                match path_supervision(pd, rel) {
                    Some((sv, settle)) => apply_supervise(sv, sr, settle, &at, &entry, &mut report),
                    None => report.notes.push(RealizationNote::Unusable {
                        entry,
                        reason: format!("`{at}` is not supervised"),
                    }),
                }
            }
            if let Some(policy) = r.deadline_policy {
                report
                    .matched
                    .insert(format!("realization.event_chains.{c}.deadline_policy"));
                apply_policy(pd, policy, &format!("event_chains.{c}"), &mut report);
            }
        }
        for (t, r) in &realization.topics {
            let Some(carrier) = r.e2e_carrier else {
                continue;
            };
            let Some(td) = self.topics.get_mut(t) else {
                continue;
            };
            // A topic is declared in every contract that touches it, and only
            // one need state its protection: a declaration without `e2e` does
            // not match, and an entry no manifest matches is the consumer's to
            // report (`Realization::unmatched`).
            if let Some(e) = td.e2e.as_mut() {
                e.carrier = Some(carrier);
                report.matched.insert(format!("realization.topics.{t}.e2e"));
            }
        }
        if let Some(carrier) = realization.e2e_carrier {
            for td in self.topics.values_mut() {
                if let Some(e) = td.e2e.as_mut().filter(|e| e.carrier.is_none()) {
                    e.carrier = Some(carrier);
                }
            }
        }
        for (t, td) in &self.topics {
            if td.e2e.is_some_and(|e| e.carrier.is_none()) {
                report.notes.push(RealizationNote::CarrierUnstated {
                    at: format!("topics.{t}.e2e"),
                });
            }
        }
        for (at, sv) in self
            .supervised()
            .into_iter()
            .map(|(k, _, sv)| (k, sv))
            .chain(
                self.supervised_settles()
                    .into_iter()
                    .map(|(k, _, sv)| (k, sv)),
            )
        {
            if sv.mechanism_from == Realized::Unstated {
                report.notes.push(RealizationNote::Unstated { at });
            }
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::{parse_manifest_str, parse_realization_str};
    use crate::types::BeyondCurve;

    const CONTRACT: &str = "version: 1\nnodes:\n  h:\n    sub:\n      scan: { fault_reaction: { on: omission, reaction: stop } }\n    paths:\n      stop:\n        trigger: { input: [scan] }\n        output: [cmd]\n        max_latency: { duration: 5ms, supervise: { reaction: stop } }\n        miss: { max: 1, in: 10 }\n";

    fn realize(contract: &str, platform: &str) -> (Manifest, RealizationReport) {
        let mut m = parse_manifest_str(contract).expect("contract");
        let r = parse_realization_str(platform).expect("realization");
        let rep = m.apply_realization(&r, &|n| Some(format!("/ns/{n}")));
        (m, rep)
    }

    /// `realization.e2e` (v0.3.70): a target-wide carrier for every protected
    /// topic that states none of its own; a topic's own entry wins.
    #[test]
    fn a_target_wide_carrier_fills_every_unstated_topic() {
        let contract = "nodes:\n  p: { pub: { a: {}, b: {}, c: {} } }\ntopics:\n  /a: { type: T, pub: [p/a], e2e: { data_id: 1 } }\n  /b: { type: T, pub: [p/b], e2e: { data_id: 2 } }\n  /c: { type: T, pub: [p/c] }\n";
        let (m, rep) = realize(
            contract,
            "e2e: { carrier: companion }\ntopics:\n  /b: { e2e: { carrier: native } }\n",
        );
        assert_eq!(
            m.topics["/a"].e2e.unwrap().carrier,
            Some(E2eCarrier::Companion)
        );
        assert_eq!(
            m.topics["/b"].e2e.unwrap().carrier,
            Some(E2eCarrier::Native)
        );
        assert!(m.topics["/c"].e2e.is_none());
        assert!(rep.notes.is_empty(), "{:?}", rep.notes);
        // A default is no entry: unused, it is not reported.
        let r = parse_realization_str("e2e: { carrier: native }\n").unwrap();
        assert!(r.entries().is_empty());
        for (bad, needle) in [
            ("e2e: { carrier: udp }\n", "not a carrier"),
            ("e2e: {}\n", "required"),
            ("e2e: companion\n", "carrier"),
        ] {
            let e = parse_realization_str(bad).unwrap_err().to_string();
            assert!(e.contains(needle), "{bad}: {e}");
        }
    }

    /// `realization.topics.<t>.e2e` (v0.3.63): the carrier is folded into
    /// the contract's `e2e`; a protected topic with none is reported, and
    /// an entry for a topic this contract does not protect does not match.
    #[test]
    fn a_topics_carrier_comes_from_the_platform_file() {
        let contract = "nodes:\n  p: { pub: { a: {}, b: {} } }\ntopics:\n  /a: { type: T, pub: [p/a], e2e: { data_id: 0x0101 } }\n  /b: { type: T, pub: [p/b] }\n";
        let (m, rep) = realize(contract, "topics:\n  /a: { e2e: { carrier: companion } }\n");
        let e = m.topics["/a"].e2e.unwrap();
        assert_eq!(
            (e.data_id, e.carrier),
            (0x0101, Some(E2eCarrier::Companion))
        );
        assert!(rep.matched.contains("realization.topics./a.e2e"));
        assert!(rep.notes.is_empty(), "{:?}", rep.notes);
        let (_, rep) = realize(contract, "topics:\n  /b: { e2e: { carrier: native } }\n");
        // /b is not protected here: the entry does not match (another
        // contract of the tree may protect it), and /a is left unstated.
        assert!(!rep.matched.contains("realization.topics./b.e2e"));
        assert!(
            rep.notes.contains(&RealizationNote::CarrierUnstated {
                at: "topics./a.e2e".into()
            }),
            "{:?}",
            rep.notes
        );
        for (bad, needle) in [
            (
                "topics:\n  /a: { e2e: { carrier: udp } }\n",
                "not a carrier",
            ),
            ("topics:\n  /a: { e2e: {} }\n", "required"),
            (
                "topics:\n  /a: { e2e: { carrier: native, data_id: 1 } }\n",
                "unknown key",
            ),
        ] {
            let e = parse_realization_str(bad).unwrap_err().to_string();
            assert!(e.contains(needle), "{bad}: {e}");
        }
    }

    /// The platform file states what the contract left out; afterwards
    /// nothing is unstated, and every entry matched.
    #[test]
    fn the_platform_file_realizes_the_contract() {
        let platform = "nodes:\n  /ns/h:\n    fault_reaction: { scan: { mechanism: diagnostics } }\n    supervise:\n      paths.stop.max_latency: { mechanism: timer, resume: { after: 3 periods } }\n    deadline_policy: { stop: skip_next }\n";
        let (m, rep) = realize(CONTRACT, platform);
        let h = &m.nodes["h"];
        let ov = h.subscribers["scan"].on_violation.as_ref().unwrap();
        assert_eq!(ov.mechanism, DetectMechanism::Diagnostics);
        assert_eq!(ov.mechanism_from, Realized::Platform);
        let sv = h.paths["stop"]
            .max_latency
            .as_ref()
            .unwrap()
            .supervise
            .as_ref()
            .unwrap();
        assert_eq!(sv.mechanism, SuperviseMechanism::Timer);
        assert_eq!(sv.mechanism_from, Realized::Platform);
        assert!(sv.resume.is_some());
        let miss = h.paths["stop"].miss.as_ref().unwrap();
        assert_eq!(miss.action, Some(MissAction::SkipNext));
        assert!(rep.notes.is_empty(), "{:?}", rep.notes);
        let r = parse_realization_str(platform).unwrap();
        assert!(r.unmatched(&rep.matched).is_empty(), "{:?}", rep.matched);
    }

    /// A supervision no one states the mechanism of is reported; the
    /// platform file's value fills it (a contract states none since
    /// v0.3.36).
    #[test]
    fn unstated_and_overridden_are_reported() {
        let (_, rep) = realize(CONTRACT, "nodes: {}\n");
        assert_eq!(
            rep.notes,
            vec![RealizationNote::Unstated {
                at: "nodes.h.paths.stop.max_latency".into()
            }]
        );
        // Since v0.3.36 a contract states no mechanism (a refused row), so
        // nothing is overridden: the platform file's is the only value.
        let contract = CONTRACT;
        let (m, rep) = realize(
            contract,
            "nodes:\n  h:\n    supervise: { paths.stop.max_latency: { mechanism: timer } }\n",
        );
        let sv = m.nodes["h"].paths["stop"]
            .max_latency
            .as_ref()
            .unwrap()
            .supervise
            .clone()
            .unwrap();
        assert_eq!(sv.mechanism, SuperviseMechanism::Timer);
        assert_eq!(sv.mechanism_from, Realized::Platform);
        assert!(rep.notes.is_empty(), "{:?}", rep.notes);
    }

    /// A per-input reservation (v0.3.35) fills the input's `budget` +
    /// `budget_period` (the contract's own spelling is refused since
    /// v0.3.36); an entry naming an undeclared input or a non-input is
    /// unusable.
    #[test]
    fn a_reservation_serves_one_input() {
        let contract = "version: 1\nnodes:\n  h:\n    sub:\n      scan: {}\n      cfg: {}\n    srv:\n      mode: {}\n";
        let platform = "nodes:\n  /ns/h:\n    reservations:\n      sub.scan: { budget: 2ms, period: 100ms }\n      sub.cfg: { budget: 3ms, period: 30ms }\n      srv.mode: { budget: 1ms, period: 10ms }\n      sub.gone: { budget: 1ms, period: 10ms }\n      pub.out: { budget: 1ms, period: 10ms }\n";
        let (m, rep) = realize(contract, platform);
        let ms = |d: Option<Duration>| d.map(|d| d.as_nanos() as f64 / 1e6);
        let h = &m.nodes["h"];
        assert_eq!(ms(h.subscribers["scan"].budget), Some(2.0));
        assert_eq!(ms(h.subscribers["scan"].budget_period), Some(100.0));
        assert_eq!(ms(h.subscribers["cfg"].budget), Some(3.0));
        assert_eq!(ms(h.subscribers["cfg"].budget_period), Some(30.0));
        assert_eq!(ms(h.srv["mode"].budget_period), Some(10.0));
        let unusable: Vec<&String> = rep
            .notes
            .iter()
            .filter_map(|n| match n {
                RealizationNote::Unusable { entry, .. } => Some(entry),
                _ => None,
            })
            .collect();
        assert_eq!(
            unusable,
            vec![
                "realization.nodes./ns/h.reservations.pub.out",
                "realization.nodes./ns/h.reservations.sub.gone",
            ],
            "{:?}",
            rep.notes
        );
        assert_eq!(rep.notes.len(), 2, "{:?}", rep.notes);
        let r = parse_realization_str(platform).unwrap();
        assert!(r.unmatched(&rep.matched).is_empty());
    }

    /// The reservation's shape: both durations, positive, Q <= P, keyed by
    /// `<kind>.<endpoint>`.
    #[test]
    fn a_reservation_is_checked_when_read() {
        for (bad, want) in [
            ("{ budget: 2ms }", "required"),
            ("{ budget: 0ms, period: 10ms }", "> 0"),
            ("{ budget: 20ms, period: 10ms }", "exceeds"),
            ("{ budget: 2ms, period: 10ms, cpu: 1 }", "unknown key"),
        ] {
            let e = parse_realization_str(&format!(
                "nodes: {{ h: {{ reservations: {{ sub.scan: {bad} }} }} }}\n"
            ))
            .expect_err(bad)
            .to_string();
            assert!(e.contains(want), "{bad}: {e}");
        }
        let e = parse_realization_str(
            "nodes: { h: { reservations: { scan: { budget: 1ms, period: 2ms } } } }\n",
        )
        .expect_err("no kind")
        .to_string();
        assert!(e.contains("sub.<endpoint>"), "{e}");
    }

    /// `arrival_ceiling` (v0.3.72): each of the three values is folded into
    /// its endpoint; an endpoint with no curve, an undeclared one, a kind
    /// that is not an input, and an enforced ceiling on a lossless topic's
    /// subscriber are unusable.
    #[test]
    fn an_arrival_ceiling_holds_an_input_to_its_curve() {
        let contract = "version: 1\nnodes:\n  h:\n    sub:\n      scan: { arrival_curve: { rate: 10Hz, burst: 2 } }\n      odom: { arrival_curve: { min_interarrival: 5ms } }\n      cfg: { arrival_curve: { rate: 1Hz, burst: 1 } }\n      bare: {}\n      safe: { arrival_curve: { rate: 10Hz, burst: 1 } }\n      calm: { arrival_curve: { rate: 10Hz, burst: 1 } }\n    srv:\n      mode: { arrival_curve: { min_interarrival: 10ms } }\n  p: { pub: { s: {}, c: {} } }\ntopics:\n  /safe: { type: T, pub: [p/s], sub: [h/safe], lossless: true }\n  /calm: { type: T, pub: [p/c], sub: [h/calm], lossless: true }\n";
        let platform = "nodes:\n  /ns/h:\n    arrival_ceiling:\n      sub.scan: monitor\n      sub.odom: { enforce: defer }\n      sub.cfg: { enforce: drop }\n      srv.mode: monitor\n      sub.bare: monitor\n      sub.gone: monitor\n      pub.out: monitor\n      sub.safe: { enforce: drop }\n      sub.calm: { enforce: defer }\n";
        let (m, rep) = realize(contract, platform);
        let h = &m.nodes["h"];
        assert_eq!(
            h.subscribers["scan"].arrival_ceiling,
            Some(ArrivalCeiling::Monitor)
        );
        assert_eq!(
            h.subscribers["odom"].arrival_ceiling,
            Some(ArrivalCeiling::Enforce(BeyondCurve::Defer))
        );
        assert_eq!(
            h.subscribers["cfg"].arrival_ceiling,
            Some(ArrivalCeiling::Enforce(BeyondCurve::Drop))
        );
        assert_eq!(h.srv["mode"].arrival_ceiling, Some(ArrivalCeiling::Monitor));
        for ep in ["bare", "safe", "calm"] {
            assert_eq!(h.subscribers[ep].arrival_ceiling, None, "{ep}");
        }
        let unusable: Vec<(&String, &String)> = rep
            .notes
            .iter()
            .filter_map(|n| match n {
                RealizationNote::Unusable { entry, reason } => Some((entry, reason)),
                _ => None,
            })
            .collect();
        let entries: Vec<&str> = unusable.iter().map(|(e, _)| e.as_str()).collect();
        let pre = "realization.nodes./ns/h.arrival_ceiling.";
        assert_eq!(
            entries,
            ["pub.out", "sub.bare", "sub.calm", "sub.gone", "sub.safe"]
                .map(|e| format!("{pre}{e}"))
                .to_vec(),
            "{:?}",
            rep.notes
        );
        let why = |e: &str| unusable.iter().find(|(k, _)| k.ends_with(e)).unwrap().1;
        assert!(why("pub.out").contains("not an input"));
        assert!(why("sub.bare").contains("no `arrival_curve:`"));
        assert!(why("sub.gone").contains("not declared"));
        assert!(why("sub.safe").contains("lossless"));
        assert!(why("sub.calm").contains("enforce: defer"));
        assert_eq!(rep.notes.len(), 5, "{:?}", rep.notes);
        let r = parse_realization_str(platform).unwrap();
        assert!(r.unmatched(&rep.matched).is_empty());
        // A monitor on a lossless topic's subscriber loses nothing.
        let (m, rep) = realize(
            contract,
            "nodes: { h: { arrival_ceiling: { sub.safe: monitor } } }\n",
        );
        assert_eq!(
            m.nodes["h"].subscribers["safe"].arrival_ceiling,
            Some(ArrivalCeiling::Monitor)
        );
        assert!(rep.notes.is_empty(), "{:?}", rep.notes);
    }

    /// `arrival_ceiling`'s keys and values are checked when read, and its
    /// entries are keyed `realization.nodes.<n>.arrival_ceiling.<kind>.<e>`.
    #[test]
    fn an_arrival_ceiling_is_checked_when_read() {
        let r = parse_realization_str(
            "nodes:\n  h:\n    arrival_ceiling:\n      sub.a: monitor\n      sub.b: { enforce: defer }\n      srv.c: { enforce: drop }\n",
        )
        .unwrap();
        let ac = &r.nodes["h"].arrival_ceiling;
        assert_eq!(ac["sub.a"], ArrivalCeiling::Monitor);
        assert_eq!(ac["sub.b"], ArrivalCeiling::Enforce(BeyondCurve::Defer));
        assert_eq!(ac["srv.c"], ArrivalCeiling::Enforce(BeyondCurve::Drop));
        assert_eq!(
            r.entries(),
            vec![
                "realization.nodes.h.arrival_ceiling.srv.c",
                "realization.nodes.h.arrival_ceiling.sub.a",
                "realization.nodes.h.arrival_ceiling.sub.b",
            ]
        );
        for (bad, want) in [
            ("enforce", "not an arrival ceiling"),
            ("{ enforce: queue }", "accepted: defer, drop"),
            ("{}", "required"),
            ("{ enforce: drop, depth: 3 }", "unknown key"),
            ("[monitor]", "expected"),
        ] {
            let e = parse_realization_str(&format!(
                "nodes: {{ h: {{ arrival_ceiling: {{ sub.scan: {bad} }} }} }}\n"
            ))
            .expect_err(bad)
            .to_string();
            assert!(e.contains(want), "{bad}: {e}");
        }
        let e = parse_realization_str("nodes: { h: { arrival_ceiling: { scan: monitor } } }\n")
            .expect_err("no kind")
            .to_string();
        assert!(e.contains("sub.<endpoint>"), "{e}");
        // A contract does not state it: the key is refused there, pointing
        // at the platform file.
        for c in [
            "nodes: { h: { sub: { a: { arrival_ceiling: monitor } } } }\n",
            "nodes: { h: { srv: { a: { arrival_ceiling: monitor } } } }\n",
        ] {
            let e = parse_manifest_str(c).expect_err(c).to_string();
            assert!(e.contains("realization:"), "{c}: {e}");
        }
    }

    /// An entry for a bound the contract does not supervise, or an `early`
    /// on a bound that is not a settle, is unusable; an entry naming
    /// nothing this manifest has is left unmatched.
    #[test]
    fn unusable_and_unmatched_entries() {
        let platform = "nodes:\n  h:\n    supervise:\n      paths.stop.max_latency: { mechanism: timer, early: { within: 1s, decrease: 1 m/s } }\n  other:\n    deadline_policy: { p: abort }\n";
        let (_, rep) = realize(CONTRACT, platform);
        assert!(
            rep.notes.iter().any(|n| matches!(n, RealizationNote::Unusable { reason, .. } if reason.contains("not a settle"))),
            "{:?}",
            rep.notes
        );
        let r = parse_realization_str(platform).unwrap();
        assert_eq!(
            r.unmatched(&rep.matched),
            vec!["realization.nodes.other.deadline_policy.p".to_string()]
        );
    }
}
