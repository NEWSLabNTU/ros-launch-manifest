//! Rules of the transmission keys (since v0.3.48, nano-ros #6880): a
//! subscriber's `max_latency`, `max_outage` and `availability`, a topic's
//! `lossless` and `depends_on`, and a link's `loss`.
//!
//! Errors say which kind they are (proof-plan.md C3, section 3.1).
//!
//! - `link-exceeds-latency` (error, design misfit): the link a subscriber
//!   names is designed slower than the subscriber requires
//!   (`links.<l>.max_transport` above `sub.<e>.max_latency`). The run where
//!   the link takes its full bound misses the requirement.
//! - `outage-aperiodic`: a `max_outage` (or `availability`), or an
//!   `outages` (since v0.3.55, rlm #38), on a topic no publisher is expected
//!   to send, so a silence is no outage, and the topic has no nominal gap
//!   from which an outage episode is counted. An error (design misfit) when
//!   every publisher is declared here as `aperiodic` or `once`: the run in
//!   which none sends is the publishers' own design. *Unverified* (a
//!   warning) when an external publisher states no rate: whether it sends
//!   is a fact this manifest does not state (C2).
//! - `outage-zero` (error, infeasible, since v0.3.65): a `max_outage` of zero on a topic
//!   this contract's publishers promise to send. Two on-time takes are at
//!   least 1 ns apart, so no run can meet it, whatever the discovery
//!   allowance (proofs/RlmProofs/Refusal.lean, `zeroOutage`). A contract
//!   with `modes:` is not judged: a run may stay in a level that does not
//!   expect the topic, where no outage accrues.
//! - `outage-below-take-period` (error): a `max_outage` on a sampled
//!   subscription that is shorter than the shortest longest-gap its reading
//!   paths allow. A polled cache is taken only when a path that reads it
//!   runs, so with timer readers of periods P_i the takes leave a gap of at
//!   least 1 / sum(1/P_i) somewhere: their mean gap, which the longest is
//!   never below. One reader: its period. Judged only where every take is a
//!   reader's (no path is triggered by the subscription) and every reader
//!   has a period; otherwise silent. Release jitter is left out of the
//!   error: it may stretch a gap but need not. With one reader, a
//!   `max_outage` under its period plus its stated jitter is a warning,
//!   `outage-within-take-jitter`. The usual intent behind such a bound is
//!   the data's age at use, which is `max_publish_age`.
//! - `lossless-unbounded-link` (warning, *unverified*): a `lossless`
//!   topic's subscriber on no link, or on a link that states no `loss`. The
//!   missing loss bound is a fact, so the requirement is not judged (C2);
//!   through v0.3.65 this was an error.
//! - `depends-on-unknown`, `depends-on-cycle` (error): a `depends_on` that
//!   names no topic of this manifest, or that leads back to its own topic.
//! - `availability-unproven` (info): an `availability` cannot be proven at
//!   build time without a link loss and outage model, so it is monitored.
//! - `outages-unproven` (info, since v0.3.55): an `outages` likewise. Along
//!   an event chain it is also what lets outages compose (proof-plan.md,
//!   decision 2; rlm #36); until that theorem lands `outage-tightness` stays
//!   a necessary check only.

use super::{ValidationRule, endpoint_topic::topic_for_sub};
use crate::{
    CheckContext,
    check::{Refusal, Severity},
    graph::DataflowGraph,
};
use ros_launch_manifest_types::{
    Created, EffectiveTrigger, EndpointProps, ExternalSide, Manifest, OptBound, TopicDecl,
};
use std::collections::BTreeSet;

/// Every subscriber endpoint of the manifest, as (node, endpoint, props).
fn subscribers(manifest: &Manifest) -> impl Iterator<Item = (&str, &str, &EndpointProps)> {
    manifest.nodes.iter().flat_map(|(n, d)| {
        d.subscribers
            .iter()
            .map(move |(e, p)| (n.as_str(), e.as_str(), p))
    })
}

pub struct LinkExceedsLatencyRule;

impl ValidationRule for LinkExceedsLatencyRule {
    fn id(&self) -> &str {
        "link-exceeds-latency"
    }

    fn check(&self, manifest: &Manifest, _graph: &DataflowGraph, ctx: &mut CheckContext) {
        for (n, e, p) in subscribers(manifest) {
            let (Some(link), Some(t), Some(l)) =
                (p.link.as_deref(), p.max_transport.ms(), p.max_latency.ms())
            else {
                continue;
            };
            if t > l {
                ctx.refuse(
                    self.id(),
                    Refusal::DesignMisfit,
                    &format!("nodes.{n}.sub.{e}.max_latency"),
                    format!(
                        "subscriber '{n}/{e}' requires a sample within {l}ms of its publish \
                         (`max_latency`), but the link '{link}' it names is designed for \
                         {t}ms (`links.{link}.max_transport`): every sample the link takes \
                         its full bound for would count as lost. Use a faster link, or relax \
                         the requirement"
                    ),
                );
            }
        }
    }
}

/// Whether one publisher endpoint, `node/endpoint`, promises no period:
/// `aperiodic: true`, or every path producing it is `once` or `aperiodic`.
/// `None` when the endpoint is not declared in this manifest.
fn publisher_unrated(manifest: &Manifest, pub_ref: &str) -> Option<bool> {
    let (n, e) = pub_ref.split_once('/')?;
    let node = manifest.nodes.get(n)?;
    let props = node.publishers.get(e)?;
    if props.min_rate_hz.is_some() {
        return Some(false);
    }
    if props.aperiodic == Some(true) {
        return Some(true);
    }
    let producers: Vec<EffectiveTrigger> = node
        .paths
        .values()
        .filter(|p| p.output.iter().any(|o| o == e))
        .map(|p| p.effective_trigger())
        .collect();
    Some(
        !producers.is_empty()
            && producers
                .iter()
                // A QoS event path sends only on a fault (register K54), and
                // an E2E verdict path only on a refused or reported frame.
                .all(|t| {
                    matches!(
                        t,
                        EffectiveTrigger::Once
                            | EffectiveTrigger::Aperiodic
                            | EffectiveTrigger::Event { .. }
                            | EffectiveTrigger::E2eVerdict(_)
                    )
                }),
    )
}

/// Whether no publisher of `topic` is expected to send: it states no rate,
/// and every publisher this manifest can see is unrated (an external one
/// with no rate counts as unrated). A publisher declared elsewhere may be
/// periodic, so it never makes the topic unrated.
fn topic_unrated(manifest: &Manifest, topic: &TopicDecl) -> bool {
    if topic.rate_hz.is_some() {
        return false;
    }
    let external = matches!(topic.external, Some(ExternalSide::Pub | ExternalSide::Both));
    if topic.publishers.is_empty() {
        return external;
    }
    topic
        .publishers
        .iter()
        .all(|p| publisher_unrated(manifest, p) == Some(true))
}

pub struct OutageAperiodicRule;

impl ValidationRule for OutageAperiodicRule {
    fn id(&self) -> &str {
        "outage-aperiodic"
    }

    fn check(&self, manifest: &Manifest, _graph: &DataflowGraph, ctx: &mut CheckContext) {
        for (n, e, p) in subscribers(manifest) {
            let keys: Vec<&str> = [
                (p.max_outage.is_some(), "max_outage"),
                (p.outages.is_some(), "outages"),
            ]
            .into_iter()
            .filter_map(|(set, k)| set.then_some(k))
            .collect();
            if keys.is_empty() {
                continue;
            }
            let Some((tname, topic)) = topic_for_sub(manifest, n, e) else {
                continue;
            };
            if !topic_unrated(manifest, topic) {
                continue;
            }
            // Every publisher declared here and unrated: the design itself
            // says none sends. An external publisher with no rate may send;
            // that is a missing fact, not a misfit.
            let external = matches!(topic.external, Some(ExternalSide::Pub | ExternalSide::Both));
            let declared = !topic.publishers.is_empty() && !external;
            for key in keys {
                let path = format!("nodes.{n}.sub.{e}.{key}");
                if declared {
                    ctx.refuse(
                        self.id(),
                        Refusal::DesignMisfit,
                        &path,
                        format!(
                            "subscriber '{n}/{e}' states `{key}`, but no publisher of topic \
                             '{tname}' is expected to send: each is `aperiodic` or `once`. A \
                             silence there is no outage, and the topic has no nominal gap to \
                             count an outage episode from. State the publisher's rate (a \
                             heartbeat), or drop the key"
                        ),
                    );
                } else {
                    ctx.unverified(
                        self.id(),
                        &path,
                        format!(
                            "subscriber '{n}/{e}' states `{key}`, but topic '{tname}' has an \
                             external publisher that states no rate, so this manifest does not \
                             say whether it sends, nor what nominal gap an outage is counted \
                             from. State the topic's rate, or drop the key"
                        ),
                    );
                }
            }
        }
    }
}

/// Whether this manifest itself says the topic is sent: it states a rate, or
/// one of its declared publishers promises one. A publisher declared
/// elsewhere says nothing here.
fn topic_expected(manifest: &Manifest, topic: &TopicDecl) -> bool {
    topic.rate_hz.is_some()
        || topic
            .publishers
            .iter()
            .any(|p| publisher_unrated(manifest, p) == Some(false))
}

pub struct OutageZeroRule;

impl ValidationRule for OutageZeroRule {
    fn id(&self) -> &str {
        "outage-zero"
    }

    fn check(&self, manifest: &Manifest, _graph: &DataflowGraph, ctx: &mut CheckContext) {
        if !manifest.modes.is_empty() {
            return;
        }
        for (n, e, p) in subscribers(manifest) {
            if p.max_outage.ms() != Some(0.0) || p.created == Some(Created::Deferred) {
                continue;
            }
            let Some((tname, topic)) = topic_for_sub(manifest, n, e) else {
                continue;
            };
            if topic_expected(manifest, topic) {
                ctx.refuse(
                    self.id(),
                    Refusal::Infeasible,
                    &format!("nodes.{n}.sub.{e}.max_outage"),
                    format!(
                        "subscriber '{n}/{e}' allows no silence at all on topic '{tname}' \
                         (`max_outage` is zero), which no run can meet: there is always some \
                         time between two samples. State the longest silence the subscriber \
                         tolerates, at least the publisher's period, or drop the key"
                    ),
                );
            }
        }
    }
}

pub struct OutageBelowTakePeriodRule;

/// The timer periods (ms) and release jitters (ms, where stated) of the
/// paths of node `n` that take the sampled subscription `e`, or `None` when
/// the takes are not all a timer reader's: a path triggered by `e` takes it
/// on arrival, and a reader with no period may take it at any time.
fn sampled_takers(
    manifest: &Manifest,
    n: &str,
    e: &str,
) -> Option<Vec<(String, f64, Option<f64>)>> {
    let node = manifest.nodes.get(n)?;
    let triggered = node.paths.values().any(|p| {
        matches!(p.effective_trigger(), EffectiveTrigger::Input(ref ins) if ins.iter().any(|i| i == e))
    });
    if triggered {
        return None;
    }
    let readers = node.paths_reading(e);
    if readers.is_empty() {
        return None;
    }
    readers
        .into_iter()
        .map(|name| {
            let path = node.paths.get(name)?;
            match path.effective_trigger() {
                EffectiveTrigger::Timer { rate_hz } if rate_hz > 0.0 => Some((
                    name.to_string(),
                    1000.0 / rate_hz,
                    path.timer_jitter().and_then(|j| j.ms()),
                )),
                _ => None,
            }
        })
        .collect()
}

impl ValidationRule for OutageBelowTakePeriodRule {
    fn id(&self) -> &str {
        "outage-below-take-period"
    }

    fn check(&self, manifest: &Manifest, _graph: &DataflowGraph, ctx: &mut CheckContext) {
        // As `outage-zero`: a run may stay in a level that does not expect
        // the topic, where no outage accrues.
        if !manifest.modes.is_empty() {
            return;
        }
        for (n, e, p) in subscribers(manifest) {
            let Some(outage) = p.max_outage.ms() else {
                continue;
            };
            if p.state != Some(true) || p.created == Some(Created::Deferred) {
                continue;
            }
            let Some((tname, topic)) = topic_for_sub(manifest, n, e) else {
                continue;
            };
            if !topic_expected(manifest, topic) {
                continue; // `outage-aperiodic`'s, or a publisher declared elsewhere
            }
            let Some(takers) = sampled_takers(manifest, n, e) else {
                continue;
            };
            let rate: f64 = takers.iter().map(|(_, period, _)| 1.0 / period).sum();
            let bound = 1.0 / rate;
            let named = takers
                .iter()
                .map(|(name, period, _)| format!("'{name}' every {period:.2}ms"))
                .collect::<Vec<_>>()
                .join(", ");
            let at = format!("nodes.{n}.sub.{e}.max_outage");
            if outage < bound {
                ctx.refuse(
                    self.id(),
                    Refusal::Infeasible,
                    &at,
                    format!(
                        "subscriber '{n}/{e}' (sampled) allows {outage:.2}ms with no on-time take \
                         on topic '{tname}', but it is taken only when a path that reads it runs \
                         ({named}), so some gap between takes is at least {bound:.2}ms: no run \
                         can meet it. If the requirement is how old the data may be when it is \
                         used, that is `max_publish_age`; otherwise state at least {bound:.2}ms"
                    ),
                );
            } else if let [(name, period, Some(jitter))] = takers.as_slice()
                && outage < period + jitter
            {
                ctx.emit(
                    "outage-within-take-jitter",
                    Severity::Warning,
                    &at,
                    format!(
                        "subscriber '{n}/{e}' (sampled) allows {outage:.2}ms with no on-time take \
                         on topic '{tname}'; its one reader '{name}' runs every {period:.2}ms with \
                         up to {jitter:.2}ms release jitter, so a gap of up to {:.2}ms can miss it",
                        period + jitter
                    ),
                );
            }
        }
    }
}

pub struct LosslessUnboundedLinkRule;

impl ValidationRule for LosslessUnboundedLinkRule {
    fn id(&self) -> &str {
        "lossless-unbounded-link"
    }

    fn check(&self, manifest: &Manifest, _graph: &DataflowGraph, ctx: &mut CheckContext) {
        for (tname, topic) in &manifest.topics {
            if topic.lossless != Some(true) {
                continue;
            }
            for sref in &topic.subscribers {
                let Some((n, e)) = sref.split_once('/') else {
                    continue;
                };
                let Some(props) = manifest.nodes.get(n).and_then(|d| d.subscribers.get(e)) else {
                    continue; // declared in another manifest: judged there
                };
                let why = match (&props.link, &props.link_loss) {
                    (None, _) => "names no link".to_string(),
                    (Some(l), None) => format!("names the link '{l}', which states no `loss`"),
                    (Some(_), Some(_)) => continue,
                };
                ctx.unverified(
                    self.id(),
                    &format!("topics.{tname}.lossless"),
                    format!(
                        "topic '{tname}' is `lossless`, but its subscriber '{sref}' {why}: no \
                         transport can promise delivery within a deadline over a link whose \
                         losses are not bounded, so the requirement is not judged. State `links.<l>.loss: {{ max, in }}` on the \
                         link it crosses"
                    ),
                );
            }
        }
    }
}

/// The key under `topics:` that `name` names: itself, or the same name
/// with or without the root's leading `/`.
fn topic_key<'m>(manifest: &'m Manifest, name: &str) -> Option<&'m str> {
    if let Some((k, _)) = manifest.topics.get_key_value(name) {
        return Some(k);
    }
    let other = match name.strip_prefix('/') {
        Some(rel) => rel.to_string(),
        None => format!("/{name}"),
    };
    manifest
        .topics
        .get_key_value(&other)
        .map(|(k, _)| k.as_str())
}

pub struct DependsOnUnknownRule;

impl ValidationRule for DependsOnUnknownRule {
    fn id(&self) -> &str {
        "depends-on-unknown"
    }

    fn check(&self, manifest: &Manifest, _graph: &DataflowGraph, ctx: &mut CheckContext) {
        for (tname, topic) in &manifest.topics {
            let Some(dep) = &topic.depends_on else {
                continue;
            };
            if topic_key(manifest, dep).is_none() {
                ctx.error(
                    self.id(),
                    &format!("topics.{tname}.depends_on"),
                    format!(
                        "topic '{tname}' depends on '{dep}', which is not a topic of this \
                         manifest: declare it under `topics:`"
                    ),
                );
            }
        }
    }
}

pub struct DependsOnCycleRule;

impl ValidationRule for DependsOnCycleRule {
    fn id(&self) -> &str {
        "depends-on-cycle"
    }

    fn check(&self, manifest: &Manifest, _graph: &DataflowGraph, ctx: &mut CheckContext) {
        for start in manifest.topics.keys() {
            let mut chain: Vec<&str> = vec![start.as_str()];
            let mut seen: BTreeSet<&str> = BTreeSet::from([start.as_str()]);
            let mut at = start.as_str();
            while let Some(next) = manifest.topics[at]
                .depends_on
                .as_deref()
                .and_then(|d| topic_key(manifest, d))
            {
                chain.push(next);
                if next == start.as_str() {
                    ctx.error(
                        self.id(),
                        &format!("topics.{start}.depends_on"),
                        format!(
                            "topic '{start}' depends on itself through {}: no sample of \
                             these topics could ever be usable",
                            chain.join(" -> ")
                        ),
                    );
                    break;
                }
                if !seen.insert(next) {
                    break; // a cycle not through `start`: reported from its own topics
                }
                at = next;
            }
        }
    }
}

pub struct AvailabilityUnprovenRule;

impl ValidationRule for AvailabilityUnprovenRule {
    fn id(&self) -> &str {
        "availability-unproven"
    }

    fn check(&self, manifest: &Manifest, _graph: &DataflowGraph, ctx: &mut CheckContext) {
        for (n, e, p) in subscribers(manifest) {
            let Some(a) = p.availability else { continue };
            ctx.emit(
                self.id(),
                Severity::Info,
                &format!("nodes.{n}.sub.{e}.availability"),
                format!(
                    "subscriber '{n}/{e}' requires {} of every {} available: monitored at \
                     run time, not proven -- a proof needs a model of the link's losses and \
                     outage lengths, which the contract does not state",
                    a.min, a.over
                ),
            );
        }
    }
}

pub struct OutagesUnprovenRule;

impl ValidationRule for OutagesUnprovenRule {
    fn id(&self) -> &str {
        "outages-unproven"
    }

    fn check(&self, manifest: &Manifest, _graph: &DataflowGraph, ctx: &mut CheckContext) {
        for (n, e, p) in subscribers(manifest) {
            let Some(o) = p.outages else { continue };
            ctx.emit(
                self.id(),
                Severity::Info,
                &format!("nodes.{n}.sub.{e}.outages"),
                format!(
                    "subscriber '{n}/{e}' allows at most {} outage episode(s) to start in any \
                     {}: monitored at run time, not proven -- a proof needs a model of the \
                     link's losses and outage frequency, which the contract does not state",
                    o.max, o.within
                ),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::run_checks;
    use ros_launch_manifest_types::parse_manifest_str;

    fn rules(yaml: &str) -> Vec<(String, String)> {
        let m = parse_manifest_str(yaml).unwrap();
        run_checks(&m)
            .diagnostics
            .into_iter()
            .filter(|d| {
                [
                    "link-exceeds-latency",
                    "outage-aperiodic",
                    "outage-zero",
                    "outage-below-take-period",
                    "outage-within-take-jitter",
                    "lossless-unbounded-link",
                    "depends-on-unknown",
                    "depends-on-cycle",
                    "availability-unproven",
                    "outages-unproven",
                ]
                .contains(&d.rule_id.as_str())
            })
            .map(|d| (d.rule_id, d.path))
            .collect()
    }

    /// What each case reports: an error that names its kind, or a warning
    /// that says the requirement is unverified (proof-plan.md C2, C3).
    fn verdicts(yaml: &str) -> Vec<(String, crate::Severity, String)> {
        let m = parse_manifest_str(yaml).unwrap();
        run_checks(&m)
            .diagnostics
            .into_iter()
            .filter(|d| {
                [
                    "link-exceeds-latency",
                    "outage-aperiodic",
                    "outage-zero",
                    "lossless-unbounded-link",
                ]
                .contains(&d.rule_id.as_str())
            })
            .map(|d| {
                let head = d.message.split(':').next().unwrap_or("").to_string();
                (d.rule_id, d.severity, head)
            })
            .collect()
    }

    #[test]
    fn refusals_name_their_kind_and_a_missing_fact_is_unverified() {
        use crate::Severity::{Error, Warning};
        let v = |r: &str, s, h: &str| vec![(r.to_string(), s, h.to_string())];
        assert_eq!(
            verdicts(
                "links:\n  l: { max_transport: 20ms }\nnodes:\n  s:\n    sub:\n      a: { link: l, max_latency: 10ms }\n"
            ),
            v("link-exceeds-latency", Error, "design misfit")
        );
        assert_eq!(
            verdicts(
                "nodes:\n  p:\n    pub:\n      o: { aperiodic: true }\n    paths:\n      w: { trigger: aperiodic, output: [o] }\n  s:\n    sub:\n      a: { max_outage: 1s }\ntopics:\n  /t: { type: T, pub: [p/o], sub: [s/a] }\n"
            ),
            v("outage-aperiodic", Error, "design misfit")
        );
        assert_eq!(
            verdicts(
                "nodes:\n  s:\n    sub:\n      a: { max_outage: 1s }\ntopics:\n  /t: { type: T, external: pub, sub: [s/a] }\n"
            ),
            v("outage-aperiodic", Warning, "unverified")
        );
        assert_eq!(
            verdicts(
                "nodes:\n  p:\n    pub: { o: {} }\n    paths:\n      tick: { trigger: { timer: { rate: 10Hz } }, output: [o] }\n  s:\n    sub:\n      a: { max_outage: 0ms }\ntopics:\n  /t: { type: T, pub: [p/o], sub: [s/a] }\n"
            ),
            v("outage-zero", Error, "infeasible")
        );
        assert_eq!(
            verdicts(
                "nodes:\n  s:\n    sub:\n      a: {}\ntopics:\n  /t: { type: T, lossless: true, sub: [s/a] }\n"
            ),
            v("lossless-unbounded-link", Warning, "unverified")
        );
    }

    #[test]
    fn a_link_slower_than_the_requirement_is_refused() {
        let base = "links:\n  l: { max_transport: 20ms }\nnodes:\n  s:\n    sub:\n      a: { link: l, max_latency: LAT }\n";
        assert_eq!(
            rules(&base.replace("LAT", "10ms")),
            [(
                "link-exceeds-latency".into(),
                "nodes.s.sub.a.max_latency".into()
            )]
        );
        assert!(rules(&base.replace("LAT", "20ms")).is_empty());
    }

    #[test]
    fn an_outage_needs_a_publisher_expected_to_send() {
        let yaml = |pub_props: &str, path: &str| {
            format!(
                "nodes:\n  p:\n    pub:\n      o: {pub_props}\n    paths:\n      w: {path}\n  s:\n    sub:\n      a: {{ max_outage: 1s }}\ntopics:\n  /t: {{ type: T, pub: [p/o], sub: [s/a] }}\n"
            )
        };
        let hit = vec![(
            "outage-aperiodic".to_string(),
            "nodes.s.sub.a.max_outage".to_string(),
        )];
        assert_eq!(
            rules(&yaml(
                "{ aperiodic: true }",
                "{ trigger: aperiodic, output: [o] }"
            )),
            hit
        );
        assert_eq!(rules(&yaml("{}", "{ trigger: once, output: [o] }")), hit);
        assert!(
            rules(&yaml(
                "{}",
                "{ trigger: { timer: { rate: 10Hz } }, output: [o] }"
            ))
            .is_empty()
        );
        // A publisher declared elsewhere may be periodic.
        assert!(
            rules("nodes:\n  s:\n    sub:\n      a: { max_outage: 1s }\ntopics:\n  /t: { type: T, pub: [q/o], sub: [s/a] }\n")
                .is_empty()
        );
        // External with no rate: unverified; with a rate: expected to send.
        let ext = "nodes:\n  s:\n    sub:\n      a: { max_outage: 1s }\ntopics:\n  /t: { type: T, external: pub, sub: [s/a] RATE}\n";
        assert_eq!(rules(&ext.replace("RATE", "")), hit);
        assert!(rules(&ext.replace("RATE", ", rate: 10Hz")).is_empty());
    }

    #[test]
    fn a_zero_max_outage_is_refused_where_the_topic_is_expected() {
        let base = "MODESnodes:\n  p:\n    pub: { o: PUB }\n    paths:\n      tick: { trigger: { timer: { rate: 10Hz } }, output: [o] }\n  s:\n    sub:\n      a: { max_outage: OUTAGECREATED }\ntopics:\n  /t: { type: T, pub: [PUBLISHER], sub: [s/a] }\n";
        let with = |modes: &str, publisher: &str, outage: &str, created: &str| {
            rules(
                &base
                    .replace("MODES", modes)
                    .replace("PUBLISHER", publisher)
                    .replace("PUB", "{}")
                    .replace("OUTAGE", outage)
                    .replace("CREATED", created),
            )
        };
        let hit = [(
            "outage-zero".to_string(),
            "nodes.s.sub.a.max_outage".to_string(),
        )];
        assert_eq!(with("", "p/o", "0ms", ""), hit);
        assert_eq!(with("", "p/o", "0ms", ", created: init"), hit);
        // Any other bound is a matter of the publisher and the link.
        assert!(with("", "p/o", "1ms", "").is_empty());
        // Created after the first spin: possibly never.
        assert!(with("", "p/o", "0ms", ", created: deferred").is_empty());
        // A publisher declared elsewhere may never be expected to send.
        assert!(with("", "q/o", "0ms", "").is_empty());
        // A run may stay in a level that does not expect the topic.
        assert!(with("modes:\n  stop: {}\n", "p/o", "0ms", "").is_empty());
    }

    #[test]
    fn lossless_needs_a_stated_link_loss() {
        let yaml = "links:\n  l: { max_transport: 5ms LOSS }\nnodes:\n  s:\n    sub:\n      a: { link: l }\n      b: {}\ntopics:\n  /t: { type: T, lossless: true, sub: [s/a, s/b] }\n";
        assert_eq!(
            rules(&yaml.replace("LOSS", "")).len(),
            2,
            "no link, and a link with no loss"
        );
        assert_eq!(
            rules(&yaml.replace("LOSS", ", loss: { max: 0, in: 100 }")),
            [(
                "lossless-unbounded-link".into(),
                "topics./t.lossless".into()
            )]
        );
    }

    #[test]
    fn depends_on_names_a_topic_and_no_cycle() {
        assert_eq!(
            rules("topics:\n  /d: { type: T, depends_on: /k }\n"),
            [("depends-on-unknown".into(), "topics./d.depends_on".into())]
        );
        assert!(rules("topics:\n  /d: { type: T, depends_on: k }\n  /k: { type: T }\n").is_empty());
        let cyc = rules(
            "topics:\n  /a: { type: T, depends_on: /b }\n  /b: { type: T, depends_on: /a }\n",
        );
        assert_eq!(cyc.len(), 2, "{cyc:?}");
        assert!(cyc.iter().all(|(r, _)| r == "depends-on-cycle"));
    }

    #[test]
    fn availability_is_reported_as_monitored() {
        assert_eq!(
            rules(
                "nodes:\n  s:\n    sub:\n      a: { max_outage: 1s, availability: { min: 0.99, over: 60s } }\n"
            ),
            [(
                "availability-unproven".into(),
                "nodes.s.sub.a.availability".into()
            )]
        );
    }
    #[test]
    fn outages_is_reported_as_monitored() {
        assert_eq!(
            rules("nodes:\n  s:\n    sub:\n      a: { outages: { max: 3, in: 60s } }\n"),
            [("outages-unproven".into(), "nodes.s.sub.a.outages".into())]
        );
    }

    #[test]
    fn outages_on_a_topic_no_publisher_is_expected_to_send_on_is_refused() {
        let ext = "nodes:\n  s:\n    sub:\n      a: { outages: { max: 3, in: 60s } }\ntopics:\n  /t: { type: T, external: pub, sub: [s/a] RATE}\n";
        let hits = rules(&ext.replace("RATE", ""));
        assert!(
            hits.contains(&("outage-aperiodic".into(), "nodes.s.sub.a.outages".into())),
            "{hits:?}"
        );
        assert!(
            !rules(&ext.replace("RATE", ", rate: 10Hz"))
                .iter()
                .any(|(r, _)| r == "outage-aperiodic")
        );
    }

    /// A polled cache read by timers: one 10 Hz reader takes it every
    /// 100ms, so 90ms is refused and 100ms is not; two offset 10 Hz readers
    /// can take it every 50ms, so 90ms is not refused, and 40ms is.
    #[test]
    fn a_sampled_outage_below_its_readers_take_period_is_refused() {
        let yaml = |readers: &str, outage: &str, extra: &str| {
            format!(
                "nodes:\n  p:\n    pub: {{ o: {{}} }}\n    paths:\n      tick: {{ trigger: {{ timer: {{ rate: 50Hz }} }}, output: [o] }}\n  s:\n    sub:\n      a: {{ sampled: true, max_outage: {outage} }}\n    pub: {{ out: {{}} }}\n    paths:\n{readers}{extra}topics:\n  /t: {{ type: T, pub: [p/o], sub: [s/a] }}\n"
            )
        };
        let one = "      plan: { trigger: { timer: { rate: 10Hz } }, output: [out] }\n";
        let two = "      plan: { trigger: { timer: { rate: 10Hz } }, output: [out] }\n      check: { trigger: { timer: { rate: 10Hz } }, output: [] }\n";
        let hit = [(
            "outage-below-take-period".to_string(),
            "nodes.s.sub.a.max_outage".to_string(),
        )];
        assert_eq!(rules(&yaml(one, "90ms", "")), hit);
        assert!(rules(&yaml(one, "100ms", "")).is_empty());
        // Two readers interleave: the sum of their rates decides.
        assert!(rules(&yaml(two, "90ms", "")).is_empty());
        assert_eq!(rules(&yaml(two, "40ms", "")), hit);
        // A path triggered by the subscription takes it on arrival: silent.
        let triggered = format!("{one}      store: {{ trigger: {{ input: [a] }}, output: [] }}\n");
        assert!(rules(&yaml(&triggered, "90ms", "")).is_empty());
        // A reader with no period (it names the cache in `reads:`): silent.
        let unknown = "      plan: { trigger: { timer: { rate: 10Hz } }, output: [out], reads: [a] }\n      peek: { trigger: aperiodic, output: [], reads: [a] }\n";
        assert!(rules(&yaml(unknown, "90ms", "")).is_empty());
        // Not sampled: taken on arrival, the publisher's matter.
        assert!(rules(&yaml(one, "90ms", "").replace("sampled: true, ", "")).is_empty());
        // Stated jitter: within period + jitter is a warning, not an error.
        let jittery =
            "      plan: { trigger: { timer: { rate: 10Hz, jitter: 5ms } }, output: [out] }\n";
        assert_eq!(
            rules(&yaml(jittery, "102ms", "")),
            [(
                "outage-within-take-jitter".to_string(),
                "nodes.s.sub.a.max_outage".to_string()
            )]
        );
        assert!(rules(&yaml(jittery, "105ms", "")).is_empty());
    }
}
