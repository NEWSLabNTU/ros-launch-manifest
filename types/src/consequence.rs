//! Consequences computed once (contract-semantics.md 4.1, register K4 and
//! K10).
//!
//! A consequence is a value derived from the requirements, the design and
//! the facts; a contract may write one only as an assertion, which is
//! compared with the derivation and never read as an input. Two checkers
//! need these numbers: rlm's per-manifest rules and play_launch's resolver
//! over the merged graph. Each used to carry its own copy (two sampling-cost
//! formulas that disagreed on a timer's jitter; a rate derivation in the
//! resolver only, while rlm's rules read the written rate). Both now call
//! this module, each describing its graph through [`RateGraph`].

use std::collections::{BTreeMap, HashSet};

use crate::EffectiveTrigger;

/// A topic's publication rate as the graph determines it.
#[derive(Debug, Clone, PartialEq)]
pub enum DerivedRate {
    Hz(f64),
    /// The graph does not determine the rate; the reason is shown to the
    /// user. Never read as zero.
    Unknown(&'static str),
}

impl DerivedRate {
    pub fn hz(&self) -> Option<f64> {
        match self {
            DerivedRate::Hz(hz) => Some(*hz),
            DerivedRate::Unknown(_) => None,
        }
    }
}

/// The dataflow facts a rate derivation reads. Endpoints are `(node,
/// endpoint)` pairs; the node key is whatever the implementer uses (a
/// manifest-local name or a fully qualified name), consistently.
pub trait RateGraph {
    /// Every topic the derivation should cover.
    fn topics(&self) -> Vec<String>;
    /// The publishers of `topic`; `None` when there is no such topic.
    fn publishers(&self, topic: &str) -> Option<Vec<(String, String)>>;
    /// The paths of `node` whose output names `endpoint`; `None` when the
    /// node has no declaration.
    fn paths_producing(&self, node: &str, endpoint: &str) -> Option<Vec<String>>;
    /// A path's trigger and whether it declares `sync:`.
    fn path(&self, node: &str, path: &str) -> Option<(EffectiveTrigger, bool)>;
    /// The topic a subscriber endpoint reads.
    fn sub_topic(&self, node: &str, endpoint: &str) -> Option<String>;
}

/// Every topic's publication rate, propagated from the timer paths that
/// start each chain.
///
/// - A timer path publishes at its own rate; nothing else creates messages.
/// - An input-triggered path without `sync:` fires once per message on each
///   of its inputs, so their rates ADD; with `sync:` it emits one output per
///   matched set and takes the MIN.
/// - Several paths or publishers on one topic add: they publish
///   independently.
/// - `once`, `aperiodic`, an unclassified path, an undeclared publisher or a
///   cycle make the rate unknown, and any unknown contributor makes the sum
///   unknown: a partial sum would be a lower bound presented as a rate.
pub fn derive_topic_rates(graph: &impl RateGraph) -> BTreeMap<String, DerivedRate> {
    let mut memo: BTreeMap<String, DerivedRate> = BTreeMap::new();
    let mut in_progress: HashSet<String> = HashSet::new();
    for topic in graph.topics() {
        let r = topic_rate(&topic, graph, &mut memo, &mut in_progress);
        memo.insert(topic, r);
    }
    memo
}

fn topic_rate(
    topic: &str,
    graph: &impl RateGraph,
    memo: &mut BTreeMap<String, DerivedRate>,
    in_progress: &mut HashSet<String>,
) -> DerivedRate {
    if let Some(cached) = memo.get(topic) {
        return cached.clone();
    }
    if !in_progress.insert(topic.to_string()) {
        return DerivedRate::Unknown("a cycle in the dataflow graph");
    }
    let result = (|| {
        let Some(publishers) = graph.publishers(topic) else {
            return DerivedRate::Unknown("no such topic");
        };
        if publishers.is_empty() {
            return DerivedRate::Unknown("no declared publisher");
        }
        let mut total = 0.0;
        for (node, endpoint) in &publishers {
            let Some(producing) = graph.paths_producing(node, endpoint) else {
                return DerivedRate::Unknown("a publisher with no node declaration");
            };
            if producing.is_empty() {
                return DerivedRate::Unknown("a publisher endpoint no declared path produces");
            }
            for path in producing {
                match path_rate(node, &path, graph, memo, in_progress) {
                    DerivedRate::Hz(hz) => total += hz,
                    unknown => return unknown,
                }
            }
        }
        DerivedRate::Hz(total)
    })();
    in_progress.remove(topic);
    // Every topic is derived once (play_launch, autoware-contract #78): kept
    // only by the caller's loop, an intermediate topic was derived again for
    // each route reaching it, so a ladder of K fan-in diamonds cost 2^K. A
    // result that met a cycle is `Unknown` from any entry into that cycle,
    // so caching it changes no verdict.
    memo.insert(topic.to_string(), result.clone());
    result
}

fn path_rate(
    node: &str,
    path: &str,
    graph: &impl RateGraph,
    memo: &mut BTreeMap<String, DerivedRate>,
    in_progress: &mut HashSet<String>,
) -> DerivedRate {
    let Some((trigger, synchronized)) = graph.path(node, path) else {
        return DerivedRate::Unknown("a path that is not declared");
    };
    match trigger {
        EffectiveTrigger::Timer { rate_hz } if rate_hz > 0.0 => DerivedRate::Hz(rate_hz),
        EffectiveTrigger::Timer { .. } => {
            DerivedRate::Unknown("a timer declaring a non-positive rate")
        }
        EffectiveTrigger::Input(endpoints) => {
            let mut acc: Option<f64> = None;
            for ep in &endpoints {
                let Some(t) = graph.sub_topic(node, ep) else {
                    return DerivedRate::Unknown("a trigger endpoint bound to no topic");
                };
                match topic_rate(&t, graph, memo, in_progress) {
                    DerivedRate::Hz(hz) => {
                        acc = Some(match acc {
                            None => hz,
                            Some(a) if synchronized => a.min(hz),
                            Some(a) => a + hz,
                        })
                    }
                    unknown => return unknown,
                }
            }
            match acc {
                Some(hz) => DerivedRate::Hz(hz),
                None => DerivedRate::Unknown("an input trigger with no endpoints"),
            }
        }
        EffectiveTrigger::Once => DerivedRate::Unknown("a `once` trigger — it fires exactly once"),
        EffectiveTrigger::Aperiodic => {
            DerivedRate::Unknown("an `aperiodic` trigger — the contract says nothing about when")
        }
        EffectiveTrigger::Event { .. } => DerivedRate::Unknown(
            "an `event` trigger — it fires on a QoS event, which a healthy run never raises",
        ),
        EffectiveTrigger::E2eVerdict(_) => DerivedRate::Unknown(
            "an `e2e_verdict` trigger — it fires on a refused or reported frame, which a \
             healthy run never raises",
        ),
        EffectiveTrigger::Unclassified => DerivedRate::Unknown("a path with no declared trigger"),
    }
}

/// The rate a rule reads for a topic. The derived rate wins; a written
/// `rate` is an input only where the graph cannot derive one (an external
/// publisher, an aperiodic source), and there it is the author's assumption
/// about something outside the contract. Where both exist the written one
/// is an assertion, judged by `derivable-rate` / `rate-mismatch`, never read.
pub fn effective_topic_rate(derived: Option<&DerivedRate>, written: Option<f64>) -> Option<f64> {
    match derived {
        Some(DerivedRate::Hz(hz)) => Some(*hz),
        _ => written,
    }
}

/// The sampling cost of a timer boundary: the wait for the next tick, one
/// period plus the timer's release jitter where a fact states one. Both are
/// waits on a clock that no priority assignment removes.
pub fn sampling_cost_ms(rate_hz: f64, jitter_ms: Option<f64>) -> f64 {
    if rate_hz <= 0.0 {
        return 0.0;
    }
    1000.0 / rate_hz + jitter_ms.unwrap_or(0.0)
}

/// How the path that reads a sampled input is released, for
/// [`read_wait_ms`] (design issue 65).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ReaderRelease {
    /// A timer path: its rate and the release jitter its trigger states.
    Timer {
        rate_hz: f64,
        jitter_ms: Option<f64>,
    },
    /// An input-triggered path: the worst gap between its releases, read
    /// from the triggering subscription. `max_outage_ms` is that
    /// subscription's `max_outage` where stated; `period_ms` the triggering
    /// topic's derived period, and `jitter_ms` the producing timer's release
    /// jitter, where known.
    Input {
        max_outage_ms: Option<f64>,
        period_ms: Option<f64>,
        jitter_ms: Option<f64>,
    },
}

/// The wait a sampled read adds to a route (design issue 65): the cache is
/// read at the reader's next release, so a message that just missed one
/// waits for the next. For a timer reader that is [`sampling_cost_ms`]; for
/// an input-triggered reader it is the trigger's worst gap: its
/// subscription's `max_outage` where stated (no gap may be longer, or the
/// subscription is out of contract), else the triggering topic's period
/// plus the producer's jitter. `None` when neither is known: an absent wait
/// is unknown, never zero.
pub fn read_wait_ms(reader: ReaderRelease) -> Option<f64> {
    match reader {
        ReaderRelease::Timer { rate_hz, jitter_ms } => {
            (rate_hz > 0.0).then(|| sampling_cost_ms(rate_hz, jitter_ms))
        }
        ReaderRelease::Input {
            max_outage_ms,
            period_ms,
            jitter_ms,
        } => max_outage_ms.or_else(|| period_ms.map(|p| p + jitter_ms.unwrap_or(0.0))),
    }
}

/// How much a path's time from its callback's start to its publish varies
/// (register K53), over the callbacks that publish: its largest minus its
/// smallest (`measured.paths`, which is defined that way). `max_ms` is the target's measured maximum
/// where measured, else the path's `max_latency` (a healthy run meets it);
/// `min_ms` the measured minimum, else the contract's `min_latency`, else 0,
/// which a response is never below. `None` when no maximum is known: an
/// unknown spread is unverified, never 0 (2.3 rule 3). A spread measured from
/// the nominal release instead also holds the start delay that the release
/// jitter already charges; counting it twice is loose, never unsound. One
/// measured over the callback's whole run time is NOT a bound: it can stay 0
/// while the publish instant moves by the run time.
pub fn response_spread_ms(max_ms: Option<f64>, min_ms: Option<f64>) -> Option<f64> {
    let max = max_ms?;
    Some((max - min_ms.unwrap_or(0.0)).max(0.0))
}

/// [`response_spread_ms`] of one path of node `node_fqn`, from the target's
/// measured `paths` entry where there is one, else from the contract.
pub fn path_response_spread_ms(
    path: &crate::PathDecl,
    measured: Option<(&crate::measured::Measured, &str)>,
    path_name: &str,
) -> Option<f64> {
    let obs =
        measured.and_then(|(m, fqn)| crate::measured::Measured::lookup(&m.paths, fqn, path_name));
    let max = obs
        .map(|o| o.max.as_millis_f64())
        .or_else(|| crate::bound::OptBound::ms(&path.max_latency));
    let min = obs
        .and_then(|o| o.min.map(|d| d.as_millis_f64()))
        .or_else(|| crate::bound::OptBound::ms(&path.min_latency));
    response_spread_ms(max, min)
}

/// The tolerance a subscriber's `min_rate` is judged with at the take
/// (contract-semantics.md 4.3, dynamic.md, registers K13 and K53): the
/// producing timers' publish slack ([`TimerProducer::publish_slack_ms`]: the
/// release jitter plus the publishing path's response spread), the largest
/// over the topic's publishers, plus the link's transport variation. A target states transport only as its
/// measured maximum, and transport is never negative, so that maximum bounds
/// the variation: the bound is sound, and looser than the true one by the
/// link's minimum transport. Any missing fact leaves the bound unverified
/// (`None`), never filled with a default (2.3 rule 3).
pub fn sub_rate_tolerance_ms(
    publisher_slack_ms: &[Option<f64>],
    link_measured_max_ms: Option<f64>,
) -> Option<f64> {
    if publisher_slack_ms.is_empty() {
        return None;
    }
    let mut jitter = 0.0_f64;
    for j in publisher_slack_ms {
        jitter = jitter.max((*j)?);
    }
    Some(jitter + link_measured_max_ms?)
}

/// One producing timer of a topic, as [`outage_nominal_gap_ms`] reads it:
/// its rate, its release jitter on the target and the publishing path's
/// response spread ([`response_spread_ms`], register K53), `None` where no
/// fact states one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimerProducer {
    pub rate_hz: f64,
    pub jitter_ms: Option<f64>,
    pub spread_ms: Option<f64>,
}

impl TimerProducer {
    /// How much later than one period after the last publish a healthy
    /// timer may publish next (register K53): the next release may start up
    /// to its jitter late, and the time from release to publish may differ
    /// between the two by the response spread. So two publishes are at most
    /// `T + J + spread` apart. `None` when either is unknown.
    pub fn publish_slack_ms(&self) -> Option<f64> {
        Some(self.jitter_ms? + self.spread_ms?)
    }
}

/// The timers producing `topic` in `manifest`: every timer path, on a node
/// of this manifest, whose output names a publisher the topic lists, with
/// the path's release jitter (a target's `measured.timers` are folded in
/// first, register K12). Input-triggered and aperiodic producers are not
/// listed: they only add publishes, so they never lengthen a healthy gap.
/// `measured` is the target's `measured:` with the namespace the contract's
/// nodes are qualified in, for the paths' measured response spread.
pub fn topic_timer_producers(
    manifest: &crate::Manifest,
    topic: &crate::TopicDecl,
    measured: Option<(&crate::measured::Measured, &str)>,
) -> Vec<TimerProducer> {
    topic
        .publishers
        .iter()
        .flat_map(|p| publisher_timer_producers(manifest, p, measured))
        .collect()
}

/// The timer paths producing one publisher, `<node>/<endpoint>`, as
/// [`topic_timer_producers`] lists them.
pub fn publisher_timer_producers(
    manifest: &crate::Manifest,
    publisher: &str,
    measured: Option<(&crate::measured::Measured, &str)>,
) -> Vec<TimerProducer> {
    let mut out = Vec::new();
    let Some((node, ep)) = publisher.rsplit_once('/') else {
        return out;
    };
    let Some(decl) = manifest.nodes.get(node) else {
        return out;
    };
    let fqn = crate::measured::qualify(measured.map_or("/", |(_, ns)| ns), node);
    for (path_name, path) in &decl.paths {
        if !path.output.iter().any(|o| o == ep) {
            continue;
        }
        if let Some(crate::Trigger::Timer { rate_hz, .. }) = &path.trigger {
            out.push(TimerProducer {
                rate_hz: *rate_hz,
                jitter_ms: path.timer_jitter().and_then(|b| b.ms()),
                spread_ms: path_response_spread_ms(
                    path,
                    measured.map(|(m, _)| (m, fqn.as_str())),
                    path_name,
                ),
            });
        }
    }
    out
}

/// The largest publish slack ([`TimerProducer::publish_slack_ms`]) over
/// `producers`: `None` when there is none, or when any one's is unknown.
pub fn max_publish_slack_ms(producers: &[TimerProducer]) -> Option<f64> {
    if producers.is_empty() {
        return None;
    }
    producers
        .iter()
        .try_fold(0.0_f64, |acc, p| p.publish_slack_ms().map(|s| acc.max(s)))
}

/// The nominal gap of a subscriber's topic (`sub.outages`, since v0.3.55,
/// register K39): the longest gap between on-time takes a HEALTHY topic can
/// show at the receiver. The fastest single timer guarantees a publish
/// every `T + J + spread` (its period, its release jitter and its publishing
/// path's response spread, register K53), and an on-time take lands within
/// `max_latency` of its publish, so two consecutive on-time takes are at
/// most `min_i (T_i + J_i + spread_i) + max_latency` apart. Not the
/// inverse of the summed rates: two timers in phase publish together, and
/// their healthy gap is one period. `None` when no producing timer is known,
/// when any producing timer's jitter or spread is unknown, or when the subscriber
/// states no `max_latency`: a missing fact leaves the bound unverified, never
/// filled with a constant (2.3 rule 3, register K12).
pub fn outage_nominal_gap_ms(
    producers: &[TimerProducer],
    max_latency_ms: Option<f64>,
) -> Option<f64> {
    let max_latency = max_latency_ms?;
    let mut gap: Option<f64> = None;
    for p in producers {
        if p.rate_hz <= 0.0 {
            return None;
        }
        let g = 1000.0 / p.rate_hz + p.publish_slack_ms()?;
        gap = Some(gap.map_or(g, |cur: f64| cur.min(g)));
    }
    Some(gap? + max_latency)
}

/// How a subscriber's fault reaction path starts (contract-semantics.md
/// 4.3 `fault_reaction.reaction`, register K34, v0.3.44).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ReactionStart {
    /// The path's trigger includes the subscription: the detection starts
    /// it, and the hop costs its `max_latency`. Not when the node itself has
    /// to notice that the subscription went silent ([`silence_is_noticed_by_the_node`]):
    /// nothing arrives then, so nothing releases the path.
    Triggered,
    /// A timer path that polls the subscription ([`timer_polls`]): the node
    /// evaluates it on the path's tick (a watchdog), so detection waits for the next release. The hop costs
    /// `sampling_ms` (one period plus the timer's release jitter, as
    /// [`sampling_cost_ms`]) on top of its `max_latency`.
    Polled { sampling_ms: f64 },
    /// An input-triggered path that reads the subscription (`reads:`,
    /// since v0.3.61, autoware-contract #123): the node checks the sampled
    /// input when another input releases the path (Autoware's distortion
    /// corrector drains its twist and IMU queues in the cloud callback), so
    /// detection waits for the reader's next release, the read wait of
    /// design issue 65 ([`read_wait_ms`] of an
    /// [`ReaderRelease::Input`]: the triggering input's `max_outage`, else
    /// its period plus jitter). That wait is the consumer's to compute, from
    /// the topics' rates, and goes to [`reaction_hop_reading_ms`].
    Read,
    /// A path released by a QoS event of the subscription (`trigger: {
    /// event }`, since v0.3.68, register K54): the event fires when the
    /// subscription has been silent for its detection time, the requested
    /// `qos.deadline` (`deadline_missed`, for `late` and `omission`) or the
    /// writer's `qos.lease_duration` (`liveliness_lost`, for `omission`).
    /// `detection_ms` is when the event fires; `wait_ms` is how much of it
    /// falls after the subscriber has already detected the fault, the part
    /// the reaction hop is charged on top of the path's `max_latency` (rlm
    /// #135): 0 when the event is the subscriber's fastest detector, because
    /// the hazard's detection interval already holds that time.
    Event { detection_ms: f64, wait_ms: f64 },
    /// None of these: the violation would never start it
    /// (`reaction-unreachable`). A path with no trigger in effect
    /// (`Unclassified`) is one, as are `once` and `aperiodic` paths, a timer
    /// path that does not read the sampled subscription, a path released only
    /// by messages that have stopped, and
    /// an input-triggered path that neither is triggered by the subscription
    /// nor reads it.
    Unreachable,
}

/// Whether the timer path `path_name` can evaluate a subscription of its node
/// on its tick, as far as the contract says.
///
/// - A `sampled: true` subscription: only the paths that read it do
///   (`readers`, from [`crate::NodeDecl::paths_reading`]). A path that writes
///   `reads:` without it does not, nor does one that writes none while
///   another path names the subscription.
/// - Any other subscription: `reads:` cannot name it (`reads-unknown`), so
///   the contract cannot say that a timer path does not look at it, and the
///   named path is taken at its word. That is a watchdog whose input's own
///   callback stores the arrival time.
pub fn timer_polls(path_name: &str, sampled: bool, readers: &[&str]) -> bool {
    !sampled || readers.contains(&path_name)
}

/// Whether the reaction has to cover a silence that only the node's own clock
/// notices (register K46): the mechanism is `application`, and the reaction
/// covers `omission` or `loss`, both judged by `max_outage`. A message that
/// never comes cannot release a path, and under `application` nothing else
/// does: `qos` has the event callback, `diagnostics` the updater's. An
/// omitted `on:` claims what the subscriber's detectors can see, so it covers
/// the silence where `max_outage` is stated. The other classes are noticed on
/// a message that arrives.
///
/// The mechanism is the target's (the platform file), so call this after
/// that is applied: before it, the default `qos` answers `false`.
pub fn silence_is_noticed_by_the_node(
    on: &[crate::FaultKind],
    mechanism: crate::DetectMechanism,
    max_outage_stated: bool,
) -> bool {
    use crate::FaultKind::{Loss, Omission};
    mechanism == crate::DetectMechanism::Application
        && if on.is_empty() {
            max_outage_stated
        } else {
            on.iter().any(|k| matches!(k, Omission | Loss))
        }
}

/// What a `reaction-unreachable` finding tells the author when
/// [`silence_is_noticed_by_the_node`] is why.
pub const SILENT_INPUT_HELP: &str = "the path is released by the input it reacts to, and an input \
     that went silent releases nothing: name the path that evaluates the timeout, a timer path or \
     one that `reads:` the input";

/// What [`reaction_start`] needs to know beside the path.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ReactionFacts {
    /// [`timer_polls`] for the path and the subscription. Decides nothing for
    /// a path that is not a timer's.
    pub polls: bool,
    /// [`silence_is_noticed_by_the_node`] for the subscription. Decides
    /// nothing for a path the subscription does not trigger.
    pub silent: bool,
    /// The subscription's requested `qos.deadline` in ms, where stated: the
    /// detection time of a `deadline_missed` event (register K54).
    pub deadline_ms: Option<f64>,
    /// The subscription's `qos.lease_duration` in ms, where stated: the
    /// detection time of a `liveliness_lost` event.
    pub lease_ms: Option<f64>,
    /// The reaction covers `late` (its `on:` names it, or is omitted).
    pub covers_late: bool,
    /// The reaction covers `omission` (its `on:` names it, or is omitted).
    pub covers_omission: bool,
    /// When the subscriber itself detects a silence, in ms after the last
    /// sample: [`detection_ms`] for `omission`. `None` when nothing it
    /// declares counts for the class.
    pub omission_detection_ms: Option<f64>,
    /// When the subscriber itself detects a late sample, in ms:
    /// [`detection_ms`] for `late`.
    pub late_detection_ms: Option<f64>,
}

/// The detectors a subscriber declares, as [`detection_ms`] reads them.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Detectors {
    /// The effective requested `qos.deadline`, in ms.
    pub deadline_ms: Option<f64>,
    /// The effective `qos.lease_duration`, in ms.
    pub lease_ms: Option<f64>,
    /// The subscriber's `max_outage`, in ms.
    pub max_outage_ms: Option<f64>,
    /// The subscriber's `max_latency`, in ms.
    pub max_latency_ms: Option<f64>,
    /// The reaction's `fault_reaction.mechanism`.
    pub mechanism: crate::DetectMechanism,
}

/// The fault detection time of one subscriber for one fault class, in ms:
/// the fastest of its detectors that counts for the class (the FDTI table of
/// contract-theory.md). `omission`: the deadline, the lease, and
/// `max_outage` only under `diagnostics` or `application` (under `qos` only
/// middleware events fire). `late`: the deadline and `max_latency`. `loss`:
/// `max_outage`, gated on the mechanism like `omission`'s (since v0.3.70:
/// under `qos` nothing in the node times the gap since its last on-time
/// take, so a stated `max_outage` is a requirement, not a detector). `None` for any other class (`reported` is timed by the
/// publishing path; the others have no subscriber detector here),
/// and where nothing counts. One function, so the hazard's FDTI and the
/// event hop of [`reaction_hop_reading_ms`] read the same detectors.
pub fn detection_ms(kind: crate::FaultKind, d: &Detectors) -> Option<f64> {
    use crate::FaultKind as F;
    let outage = match d.mechanism {
        crate::DetectMechanism::Qos => None,
        _ => d.max_outage_ms,
    };
    let cands: [Option<f64>; 3] = match kind {
        F::Omission => [d.deadline_ms, d.lease_ms, outage],
        F::Late => [d.deadline_ms, d.max_latency_ms, None],
        F::Loss => [outage, None, None],
        _ => [None, None, None],
    };
    cands.into_iter().flatten().reduce(f64::min)
}

/// Whether a reaction covering these classes is started by `event`
/// (register K54): a missed deadline reports both a late sample and a
/// silence; a lost liveliness only a silence.
pub fn event_serves(event: crate::QosEvent, facts: &ReactionFacts) -> bool {
    match event {
        crate::QosEvent::DeadlineMissed => facts.covers_late || facts.covers_omission,
        crate::QosEvent::LivelinessLost => facts.covers_omission,
    }
}

/// The part of an event's detection time that falls after the subscriber
/// has detected the fault (rlm #135): for each class the reaction covers and
/// the event reports, `event − the subscriber's own detection` when that is
/// positive, and the worst over those classes, since the hop must hold for
/// whichever fault occurs. A class the subscriber has no other detector for
/// is detected by the event itself, so it adds nothing.
pub fn event_wait_ms(event: crate::QosEvent, event_ms: f64, facts: &ReactionFacts) -> f64 {
    let wait = |d: Option<f64>| (event_ms - d.unwrap_or(event_ms)).max(0.0);
    let omission = if facts.covers_omission {
        wait(facts.omission_detection_ms)
    } else {
        0.0
    };
    let late = match event {
        crate::QosEvent::DeadlineMissed if facts.covers_late => wait(facts.late_detection_ms),
        _ => 0.0,
    };
    omission.max(late)
}

/// How `path`, named by `subscriber`'s `fault_reaction.reaction`, starts.
/// Both consumers call this: the per-subscriber `reaction-unreachable`
/// check, the reaction walk's first hop, and `reaction-within`.
pub fn reaction_start(
    path: &crate::PathDecl,
    subscriber: &str,
    facts: ReactionFacts,
) -> ReactionStart {
    match path.effective_trigger() {
        EffectiveTrigger::Input(eps) if eps.iter().any(|e| e == subscriber) => {
            if facts.silent {
                ReactionStart::Unreachable
            } else {
                ReactionStart::Triggered
            }
        }
        EffectiveTrigger::Timer { rate_hz } if rate_hz > 0.0 && facts.polls => {
            ReactionStart::Polled {
                sampling_ms: sampling_cost_ms(
                    rate_hz,
                    path.timer_jitter()
                        .and_then(crate::bound::Bound::ms)
                        .filter(|j| *j > 0.0),
                ),
            }
        }
        EffectiveTrigger::Input(_) if path.reads.iter().any(|r| r == subscriber) => {
            ReactionStart::Read
        }
        EffectiveTrigger::Event { kind, endpoints }
            if endpoints.iter().any(|e| e == subscriber) && event_serves(kind, &facts) =>
        {
            let detection = match kind {
                crate::QosEvent::DeadlineMissed => facts.deadline_ms,
                crate::QosEvent::LivelinessLost => facts.lease_ms,
            };
            match detection {
                Some(detection_ms) => ReactionStart::Event {
                    detection_ms,
                    wait_ms: event_wait_ms(kind, detection_ms, &facts),
                },
                // No detection time: the event never fires
                // (`event-trigger-qos-unstated`).
                None => ReactionStart::Unreachable,
            }
        }
        // Which fault classes an E2E verdict serves (only `reported`, or more)
        // is UNDECIDED (nano-ros #7776): until it is, a verdict path starts no
        // fault reaction, rather than one for a guessed class.
        EffectiveTrigger::E2eVerdict(_) => ReactionStart::Unreachable,
        _ => ReactionStart::Unreachable,
    }
}

/// The reaction hop a subscriber's `fault_reaction` starts, in ms: the
/// path's `max_latency` plus, for a timer path, its sampling cost. This is
/// the quantity `fault_reaction.within` bounds (`reaction-within`) and the
/// first term of the reaction walk. `None` when the path is unreachable or
/// states no `max_latency`, and for a reading path ([`ReactionStart::Read`]),
/// whose wait needs the topics' rates: [`reaction_hop_reading_ms`].
pub fn reaction_hop_ms(
    path: &crate::PathDecl,
    subscriber: &str,
    facts: ReactionFacts,
) -> Option<f64> {
    reaction_hop_reading_ms(path, subscriber, facts, None)
}

/// [`reaction_hop_ms`] with the read wait of a reading path
/// ([`ReactionStart::Read`], since v0.3.61): its `max_latency` plus
/// `read_wait_ms`, the reader's next release as [`read_wait_ms`] computes
/// it from the consumer's rates. `None` for a reading path whose wait is
/// unknown: a missing fact leaves the hop unverified, never zero.
pub fn reaction_hop_reading_ms(
    path: &crate::PathDecl,
    subscriber: &str,
    facts: ReactionFacts,
    read_wait_ms: Option<f64>,
) -> Option<f64> {
    let latency = path
        .max_latency
        .as_ref()
        .and_then(crate::bound::Bound::ms)?;
    match reaction_start(path, subscriber, facts) {
        ReactionStart::Triggered => Some(latency),
        ReactionStart::Polled { sampling_ms } => Some(latency + sampling_ms),
        ReactionStart::Read => read_wait_ms.map(|w| latency + w),
        ReactionStart::Event { wait_ms, .. } => Some(latency + wait_ms),
        ReactionStart::Unreachable => None,
    }
}

/// One topic an [`crate::E2eVerdictTrigger`] listens to, as
/// [`e2e_verdict_arrival`] reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VerdictTopicArrival {
    /// The topic's rate in Hz, as [`effective_topic_rate`] gives it (the
    /// derived rate, else the written `rate`). `None` when neither is known.
    pub rate_hz: Option<f64>,
    /// The subscriptions in the unit that check this topic's frames.
    pub checking_subscriptions: u32,
}

/// The arrival bound of an E2E verdict path (`trigger: { event: {
/// e2e_verdict } }`, since v0.3.70, nano-ros #7776), in verdicts per second:
/// the sum over its topics of the topic's rate times the number of
/// subscriptions in the unit that check it. Each checking subscription
/// verifies every frame itself, so two subscriptions on one protected topic
/// give two verdicts per frame, and nothing is deduplicated. A verdict is
/// raised only for a refused or reported frame, so this is an upper bound,
/// reached when every frame is one.
///
/// The representation is the topic's RATE in Hz ([`DerivedRate`] /
/// [`effective_topic_rate`]), the topic-level arrival the rest of this module
/// propagates; a subscriber's `arrival_curve` is a per-endpoint admission
/// bound and is not read here. `None` when any topic's rate is unknown (or
/// not a finite, non-negative number): an unknown arrival is unbounded,
/// never zero.
pub fn e2e_verdict_arrival(topics: impl IntoIterator<Item = VerdictTopicArrival>) -> Option<f64> {
    let mut total = 0.0;
    for t in topics {
        let hz = t.rate_hz.filter(|hz| hz.is_finite() && *hz >= 0.0)?;
        total += hz * f64::from(t.checking_subscriptions);
    }
    Some(total)
}

/// The rule id of [`resolve_e2e_verdict_topics`]'s refusal.
pub const E2E_VERDICT_EMPTY: &str = "e2e-verdict-empty";

/// Why [`resolve_e2e_verdict_topics`] refused (`e2e-verdict-empty`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerdictTopicsError {
    /// `topics: all` named no protected topic a subscriber receives in the
    /// unit: the path could never be released.
    Empty,
}

impl std::fmt::Display for VerdictTopicsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VerdictTopicsError::Empty => f.write_str(
                "`e2e_verdict: { topics: all }` names no E2E-protected topic a subscriber of \
                 this unit receives, so no verdict can ever release the path",
            ),
        }
    }
}

/// The E2E-protected topics that a subscriber receives, over the
/// manifests of one unit (process or image): each topic that declares
/// `e2e: { data_id }` and names a subscriber. The input
/// [`resolve_e2e_verdict_topics`] resolves `all` against.
pub fn unit_protected_topics<'a>(
    manifests: impl IntoIterator<Item = &'a crate::Manifest>,
) -> std::collections::BTreeSet<String> {
    manifests
        .into_iter()
        .flat_map(|m| m.topics.iter())
        .filter(|(_, t)| t.e2e.is_some() && !t.subscribers.is_empty())
        .map(|(name, _)| name.clone())
        .collect()
}

/// The topics an E2E verdict path listens to in its unit (since v0.3.70,
/// nano-ros #7776). A list is returned as written (whether each is
/// protected is the per-manifest `e2e-verdict-unprotected`); `all` is every
/// topic of `unit_protected`, the protected topics a subscriber receives in
/// the node's unit ([`unit_protected_topics`]), which only the consumer that
/// assembles the unit knows. `all` resolving to none is
/// [`VerdictTopicsError::Empty`] ([`E2E_VERDICT_EMPTY`]).
pub fn resolve_e2e_verdict_topics(
    topics: &crate::VerdictTopics,
    unit_protected: &std::collections::BTreeSet<String>,
) -> Result<Vec<String>, VerdictTopicsError> {
    match topics {
        crate::VerdictTopics::Listed(list) => Ok(list.clone()),
        crate::VerdictTopics::All if unit_protected.is_empty() => Err(VerdictTopicsError::Empty),
        crate::VerdictTopics::All => Ok(unit_protected.iter().cloned().collect()),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_nominal_gap_is_the_fastest_timer_plus_its_jitter_plus_the_latency() {
        let t = |rate_hz, jitter_ms| TimerProducer {
            rate_hz,
            jitter_ms,
            spread_ms: Some(0.0),
        };
        // Two 10 Hz timers in phase: 100 ms apart when healthy, not 50.
        assert_eq!(
            outage_nominal_gap_ms(&[t(10.0, Some(0.0)), t(10.0, Some(0.0))], Some(10.0)),
            Some(110.0)
        );
        // The faster one alone sets it.
        assert_eq!(
            outage_nominal_gap_ms(&[t(10.0, Some(5.0)), t(4.0, Some(0.0))], Some(10.0)),
            Some(115.0)
        );
        // A missing fact: unverified, never a default.
        assert_eq!(outage_nominal_gap_ms(&[t(10.0, None)], Some(10.0)), None);
        assert_eq!(outage_nominal_gap_ms(&[t(10.0, Some(0.0))], None), None);
        assert_eq!(outage_nominal_gap_ms(&[], Some(10.0)), None);
        // K53: the publishing path's response spread widens the gap, and an
        // unknown spread leaves it unverified.
        let spread = |s| TimerProducer {
            rate_hz: 10.0,
            jitter_ms: Some(5.0),
            spread_ms: s,
        };
        assert_eq!(
            outage_nominal_gap_ms(&[spread(Some(3.0))], Some(10.0)),
            Some(118.0)
        );
        assert_eq!(outage_nominal_gap_ms(&[spread(None)], Some(10.0)), None);
    }

    #[test]
    fn a_response_spread_is_max_minus_min_and_unknown_without_a_max() {
        assert_eq!(response_spread_ms(Some(8.0), Some(3.0)), Some(5.0));
        // No floor known: a response is never below 0.
        assert_eq!(response_spread_ms(Some(8.0), None), Some(8.0));
        assert_eq!(response_spread_ms(None, Some(3.0)), None);
    }

    use super::*;

    /// A timer path that polls the input, and no silence only the node sees.
    const POLLS: ReactionFacts = ReactionFacts {
        polls: true,
        silent: false,
        deadline_ms: None,
        lease_ms: None,
        covers_late: false,
        covers_omission: true,
        omission_detection_ms: None,
        late_detection_ms: None,
    };

    /// K34: a timer path is a reaction a subscription starts by being
    /// polled, charged one period and the timer's jitter; an input path
    /// only when its trigger includes the subscription.
    #[test]
    fn k34_a_timer_path_is_a_polled_reaction() {
        let m = crate::parse_manifest_str(
            "nodes:\n  gate:\n    sub:\n      hb:\n        max_outage: 1s\n        \
             fault_reaction: { on: omission, reaction: tick, within: 200ms }\n      \
             cmd: {}\n    pub:\n      out: {}\n    paths:\n      tick:\n        \
             trigger: { timer: { rate: 10Hz, jitter: 2ms } }\n        output: [out]\n        \
             max_latency: 5ms\n      fwd:\n        trigger: { input: [cmd] }\n        \
             output: [out]\n        max_latency: 3ms\n      on_hb:\n        \
             trigger: { input: [hb] }\n        output: [out]\n        max_latency: 1ms\n",
        )
        .unwrap();
        let p = &m.nodes["gate"].paths;
        assert_eq!(
            reaction_start(&p["tick"], "hb", POLLS),
            ReactionStart::Polled { sampling_ms: 102.0 }
        );
        assert_eq!(reaction_hop_ms(&p["tick"], "hb", POLLS), Some(107.0));
        assert_eq!(
            reaction_start(&p["on_hb"], "hb", POLLS),
            ReactionStart::Triggered
        );
        assert_eq!(reaction_hop_ms(&p["on_hb"], "hb", POLLS), Some(1.0));
        assert_eq!(
            reaction_start(&p["fwd"], "hb", POLLS),
            ReactionStart::Unreachable
        );
        assert_eq!(reaction_hop_ms(&p["fwd"], "hb", POLLS), None);
    }

    /// Register K54 (v0.3.68): a path released by a QoS event of the
    /// subscription is a reaction to it; only for the classes the event
    /// reports, and never without the QoS key. Since rlm #135 the hop is
    /// charged only the part of the event's detection time that falls after
    /// the subscriber's fastest detector, which the hazard's detection
    /// interval already holds.
    #[test]
    fn a_qos_event_path_is_charged_only_the_wait_after_detection() {
        let m = crate::parse_manifest_str(
            "nodes:\n  gate:\n    sub:\n      cmd:\n        qos: { deadline: 100ms, lease_duration: 1s }\n        \
             fault_reaction: { on: late, reaction: stop, within: 200ms }\n    \
             pub:\n      out: {}\n    paths:\n      stop:\n        \
             trigger: { event: { deadline_missed: [cmd] } }\n        output: [out]\n        \
             max_latency: 2ms\n      lost:\n        \
             trigger: { event: { liveliness_lost: [cmd] } }\n        output: [out]\n        \
             max_latency: 3ms\n",
        )
        .unwrap();
        let node = &m.nodes["gate"];
        let late = node.reaction_facts("cmd").unwrap();
        assert_eq!(
            reaction_start(&node.paths["stop"], "cmd", late),
            ReactionStart::Event {
                detection_ms: 100.0,
                wait_ms: 0.0
            }
        );
        // The missed deadline is the detection: the hop is the path alone.
        assert_eq!(reaction_hop_ms(&node.paths["stop"], "cmd", late), Some(2.0));
        // A lost liveliness reports no late sample.
        assert_eq!(
            reaction_start(&node.paths["lost"], "cmd", late),
            ReactionStart::Unreachable
        );
        let omission = ReactionFacts {
            covers_late: false,
            covers_omission: true,
            ..late
        };
        // The deadline notices the silence at 100 ms; the lease fires 900 ms
        // after that, and only those 900 ms are the hop's.
        assert_eq!(
            reaction_hop_ms(&node.paths["lost"], "cmd", omission),
            Some(903.0)
        );
        assert_eq!(
            reaction_hop_ms(&node.paths["stop"], "cmd", omission),
            Some(2.0)
        );
        // No QoS key: the event never fires.
        let unstated = ReactionFacts {
            deadline_ms: None,
            ..late
        };
        assert_eq!(
            reaction_start(&node.paths["stop"], "cmd", unstated),
            ReactionStart::Unreachable
        );
        // Another subscription's event is no reaction to this one.
        assert_eq!(
            reaction_start(&node.paths["stop"], "other", late),
            ReactionStart::Unreachable
        );
    }

    /// nano-ros #7776 (v0.3.70): which classes an E2E verdict serves is
    /// undecided, so a verdict path starts no fault reaction.
    #[test]
    fn an_e2e_verdict_path_starts_no_fault_reaction_yet() {
        let m = crate::parse_manifest_str(
            "nodes:\n  gate:\n    sub:\n      cmd:\n        qos: { deadline: 100ms }\n        \
             fault_reaction: { reaction: report, within: 200ms }\n    \
             pub:\n      out: {}\n    paths:\n      report:\n        \
             trigger: { event: { e2e_verdict: { topics: [/cmd], depth: 2 } } }\n        \
             output: [out]\n        max_latency: 2ms\n",
        )
        .unwrap();
        let node = &m.nodes["gate"];
        let facts = node.reaction_facts("cmd").unwrap();
        assert_eq!(
            reaction_start(&node.paths["report"], "cmd", facts),
            ReactionStart::Unreachable
        );
        assert_eq!(reaction_hop_ms(&node.paths["report"], "cmd", facts), None);
    }

    /// nano-ros #7776: each checking subscription verifies every frame, so
    /// verdicts add per subscription; an unknown rate is an unknown arrival.
    #[test]
    fn a_verdict_arrives_once_per_checking_subscription_per_frame() {
        let t = |rate_hz, checking_subscriptions| VerdictTopicArrival {
            rate_hz,
            checking_subscriptions,
        };
        assert_eq!(e2e_verdict_arrival([t(Some(10.0), 1)]), Some(10.0));
        // Two subscriptions on one topic: two verdicts per frame.
        assert_eq!(e2e_verdict_arrival([t(Some(10.0), 2)]), Some(20.0));
        assert_eq!(
            e2e_verdict_arrival([t(Some(10.0), 2), t(Some(5.0), 1)]),
            Some(25.0)
        );
        // A topic with no rate: unknown, never zero.
        assert_eq!(e2e_verdict_arrival([t(Some(10.0), 1), t(None, 1)]), None);
        assert_eq!(e2e_verdict_arrival([t(Some(f64::NAN), 1)]), None);
        assert_eq!(e2e_verdict_arrival([]), Some(0.0));
    }

    /// nano-ros #7776: `all` is resolved per unit; resolving to none is
    /// `e2e-verdict-empty`, a list is returned as written.
    #[test]
    fn all_resolves_against_the_units_protected_topics() {
        let protected =
            |yaml: &str| unit_protected_topics([&crate::parse_manifest_str(yaml).unwrap()]);
        let unit = protected(
            "nodes:\n  g: { sub: { a: {}, b: {} } }\ntopics:\n  \
             /a: { type: T, sub: [g/a], e2e: { data_id: 1 } }\n  \
             /b: { type: T, sub: [g/b] }\n  /c: { type: T, e2e: { data_id: 3 } }\n",
        );
        // `/b` is unprotected, `/c` has no subscriber.
        assert_eq!(unit, ["/a".to_string()].into_iter().collect());
        assert_eq!(
            resolve_e2e_verdict_topics(&crate::VerdictTopics::All, &unit),
            Ok(vec!["/a".to_string()])
        );
        let listed = crate::VerdictTopics::Listed(vec!["/x".to_string()]);
        assert_eq!(
            resolve_e2e_verdict_topics(&listed, &unit),
            Ok(vec!["/x".to_string()])
        );
        let none = protected("nodes:\n  g: { sub: { a: {} } }\n");
        let err = resolve_e2e_verdict_topics(&crate::VerdictTopics::All, &none).unwrap_err();
        assert_eq!(err, VerdictTopicsError::Empty);
        assert!(err.to_string().contains("topics: all"));
        assert_eq!(E2E_VERDICT_EMPTY, "e2e-verdict-empty");
    }

    /// rlm #135: a subscriber that detects by its own clock before the QoS
    /// event fires has the event's remaining wait charged to the hop.
    #[test]
    fn an_event_after_an_earlier_detector_charges_the_rest() {
        let m = crate::parse_manifest_str(
            "nodes:\n  gate:\n    sub:\n      cmd:\n        qos: { deadline: 990ms }\n        \
             max_outage: 200ms\n        \
             fault_reaction: { on: omission, reaction: stop, within: 100ms }\n    \
             pub:\n      out: {}\n    paths:\n      stop:\n        \
             trigger: { event: { deadline_missed: [cmd] } }\n        output: [out]\n        \
             max_latency: 2ms\n",
        )
        .unwrap();
        let node = &m.nodes["gate"];
        // Under `qos`, the default, the outage is not a detector, so the
        // missed deadline is the detection and the hop is the path alone.
        let qos = node.reaction_facts("cmd").unwrap();
        assert_eq!(qos.omission_detection_ms, Some(990.0));
        assert_eq!(reaction_hop_ms(&node.paths["stop"], "cmd", qos), Some(2.0));
        // Under `application` (a platform file's realization) the node
        // notices the silence at 200 ms, and the event comes 790 ms later.
        let app = ReactionFacts {
            omission_detection_ms: detection_ms(
                crate::FaultKind::Omission,
                &Detectors {
                    deadline_ms: Some(990.0),
                    max_outage_ms: Some(200.0),
                    mechanism: crate::DetectMechanism::Application,
                    ..Detectors::default()
                },
            ),
            ..qos
        };
        assert_eq!(
            reaction_hop_ms(&node.paths["stop"], "cmd", app),
            Some(792.0)
        );
    }

    #[test]
    fn detection_reads_the_fdti_table() {
        use crate::FaultKind as F;
        let d = Detectors {
            deadline_ms: Some(30.0),
            lease_ms: Some(100.0),
            max_outage_ms: Some(10.0),
            max_latency_ms: Some(20.0),
            mechanism: crate::DetectMechanism::Qos,
        };
        assert_eq!(detection_ms(F::Omission, &d), Some(30.0));
        assert_eq!(detection_ms(F::Late, &d), Some(20.0));
        // Under `qos` nothing evaluates `max_outage` (play_launch #233's gate).
        assert_eq!(detection_ms(F::Loss, &d), None);
        assert_eq!(detection_ms(F::Reported, &d), None);
        let app = Detectors {
            mechanism: crate::DetectMechanism::Application,
            ..d
        };
        assert_eq!(detection_ms(F::Omission, &app), Some(10.0));
        assert_eq!(detection_ms(F::Loss, &app), Some(10.0));
        let diag = Detectors {
            mechanism: crate::DetectMechanism::Diagnostics,
            ..d
        };
        assert_eq!(detection_ms(F::Loss, &diag), Some(10.0));
        assert_eq!(detection_ms(F::Omission, &Detectors::default()), None);
    }

    /// autoware-contract #123 (v0.3.61): an input-triggered path that reads
    /// the subscription is a reaction released by its own trigger; its hop is
    /// the read wait the consumer computes plus its `max_latency`, and
    /// unverified (`None`) while that wait is unknown.
    #[test]
    fn a_path_that_reads_the_input_is_a_reaction_at_its_next_release() {
        let m = crate::parse_manifest_str(
            "nodes:\n  dc:\n    sub:\n      cloud: {}\n      twist:\n        sampled: true\n        \
             buffer: queue\n        max_outage: 90ms\n        \
             fault_reaction: { on: omission, reaction: correct, within: 110ms }\n    \
             pub:\n      out: {}\n    paths:\n      correct:\n        \
             trigger: { input: [cloud] }\n        reads: [twist]\n        output: [out]\n        \
             max_latency: 10ms\n",
        )
        .unwrap();
        let p = &m.nodes["dc"].paths;
        assert_eq!(
            reaction_start(&p["correct"], "twist", POLLS),
            ReactionStart::Read
        );
        assert_eq!(reaction_hop_ms(&p["correct"], "twist", POLLS), None);
        assert_eq!(
            reaction_hop_reading_ms(&p["correct"], "twist", POLLS, Some(100.0)),
            Some(110.0)
        );
        // Triggered by the cloud, not reading it: still triggered.
        assert_eq!(
            reaction_start(&p["correct"], "cloud", POLLS),
            ReactionStart::Triggered
        );
    }

    /// A timer path is a reaction only when it polls the input: every shape a
    /// node can give the watched subscription.
    #[test]
    fn a_timer_path_that_does_not_read_a_sampled_input_is_no_reaction() {
        let start = |sampled: bool, tick_reads: &str, other: &str| {
            let sampled_key = if sampled { "sampled: true, " } else { "" };
            let m = crate::parse_manifest_str(&format!(
                "nodes:\n  mrm:\n    sub:\n      availability: {{ {sampled_key}max_outage: 1s, \
                 fault_reaction: {{ on: omission, reaction: tick, within: 200ms }} }}\n      \
                 odom: {{ sampled: true }}\n    pub:\n      out: {{}}\n    paths:\n      tick:\n        \
                 trigger: {{ timer: {{ rate: 10Hz, jitter: 0ms }} }}\n        output: [out]\n        \
                 max_latency: 5ms\n{tick_reads}{other}"
            ))
            .unwrap();
            let node = &m.nodes["mrm"];
            let facts = node.reaction_facts("availability").unwrap();
            reaction_start(&node.paths["tick"], "availability", facts)
        };
        let polled = ReactionStart::Polled { sampling_ms: 100.0 };
        let other = "      other:\n        trigger: { timer: { rate: 5Hz } }\n        \
                     reads: [availability]\n        output: [out]\n";
        // Sampled: it reads the input by naming it, or by default.
        assert_eq!(start(true, "        reads: [availability]\n", ""), polled);
        assert_eq!(start(true, "", ""), polled);
        // It says what it reads, and this is not in it.
        assert_eq!(
            start(true, "        reads: [odom]\n", ""),
            ReactionStart::Unreachable
        );
        assert_eq!(
            start(true, "        reads: []\n", ""),
            ReactionStart::Unreachable
        );
        // It says nothing, and another path is the reader.
        assert_eq!(start(true, "", other), ReactionStart::Unreachable);
        // Not sampled: `reads:` cannot name it, so what the path does read
        // says nothing about it.
        assert_eq!(start(false, "        reads: [odom]\n", ""), polled);
        assert_eq!(start(false, "", ""), polled);
    }

    /// Register K46: under `application` nothing but the node's own clock
    /// notices a silence, so a path the silent input triggers is no reaction
    /// to one. Every other combination keeps its start.
    #[test]
    fn a_path_released_by_the_silent_input_is_no_reaction_to_the_silence() {
        use crate::{DetectMechanism as M, FaultKind as F};
        let m = crate::parse_manifest_str(
            "nodes:\n  mrm:\n    sub:\n      hb: { sampled: true, max_outage: 30ms, \
             fault_reaction: { on: omission, reaction: on_hb, within: 200ms } }\n      \
             cloud: {}\n    pub:\n      out: {}\n    paths:\n      on_hb:\n        \
             trigger: { input: [hb] }\n        output: [out]\n        max_latency: 40ms\n      \
             either:\n        trigger: { input: [hb, cloud] }\n        output: [out]\n      \
             tick:\n        trigger: { timer: { rate: 100Hz, jitter: 0ms } }\n        \
             output: [out]\n        max_latency: 40ms\n",
        )
        .unwrap();
        let mut node = m.nodes["mrm"].clone();
        let mut start = |path: &str, on: &[F], mechanism: M| {
            let ov = node
                .subscribers
                .get_mut("hb")
                .unwrap()
                .on_violation
                .as_mut();
            let ov = ov.unwrap();
            ov.reaction = path.into();
            ov.on = on.to_vec();
            ov.mechanism = mechanism;
            let facts = node.reaction_facts("hb").unwrap();
            let p = &node.paths[path];
            (
                reaction_start(p, "hb", facts),
                reaction_hop_ms(p, "hb", facts),
            )
        };
        let refused = (ReactionStart::Unreachable, None);
        let triggered = (ReactionStart::Triggered, Some(40.0));
        for on in [&[F::Omission][..], &[F::Loss], &[F::Late, F::Omission], &[]] {
            assert_eq!(start("on_hb", on, M::Application), refused, "{on:?}");
            // An event callback or the updater can start it.
            assert_eq!(start("on_hb", on, M::Qos), triggered, "{on:?}");
            assert_eq!(start("on_hb", on, M::Diagnostics), triggered, "{on:?}");
            // The path that evaluates the timeout, its period counted.
            assert_eq!(
                start("tick", on, M::Application),
                (ReactionStart::Polled { sampling_ms: 10.0 }, Some(50.0)),
                "{on:?}"
            );
        }
        // Another input may release it, but the contract does not say that
        // it then checks this one, nor is that wait counted.
        assert_eq!(start("either", &[F::Omission], M::Application), refused);
        // Noticed on a message that arrives.
        for k in [
            F::Late,
            F::Reported,
            F::Repetition,
            F::Resequencing,
            F::Insertion,
        ] {
            assert_eq!(start("on_hb", &[k], M::Application), triggered, "{k:?}");
        }
        // No `on:` and no `max_outage`: no silence is claimed.
        assert!(!silence_is_noticed_by_the_node(&[], M::Application, false));
    }

    #[derive(Default)]
    struct G {
        topics: BTreeMap<String, Vec<(String, String)>>,
        produces: BTreeMap<(String, String), Vec<String>>,
        paths: BTreeMap<(String, String), (EffectiveTrigger, bool)>,
        subs: BTreeMap<(String, String), String>,
    }
    impl RateGraph for G {
        fn topics(&self) -> Vec<String> {
            self.topics.keys().cloned().collect()
        }
        fn publishers(&self, t: &str) -> Option<Vec<(String, String)>> {
            self.topics.get(t).cloned()
        }
        fn paths_producing(&self, n: &str, e: &str) -> Option<Vec<String>> {
            Some(
                self.produces
                    .get(&(n.into(), e.into()))
                    .cloned()
                    .unwrap_or_default(),
            )
        }
        fn path(&self, n: &str, p: &str) -> Option<(EffectiveTrigger, bool)> {
            self.paths.get(&(n.into(), p.into())).cloned()
        }
        fn sub_topic(&self, n: &str, e: &str) -> Option<String> {
            self.subs.get(&(n.into(), e.into())).cloned()
        }
    }

    fn fan_in(sync: bool) -> G {
        let mut g = G::default();
        for (src, hz) in [("a", 10.0), ("b", 20.0)] {
            g.topics
                .insert(format!("/{src}"), vec![(src.into(), "out".into())]);
            g.produces
                .insert((src.into(), "out".into()), vec!["tick".into()]);
            g.paths.insert(
                (src.into(), "tick".into()),
                (EffectiveTrigger::Timer { rate_hz: hz }, false),
            );
            g.subs.insert(("f".into(), src.into()), format!("/{src}"));
        }
        g.topics
            .insert("/f".into(), vec![("f".into(), "out".into())]);
        g.produces
            .insert(("f".into(), "out".into()), vec!["p".into()]);
        g.paths.insert(
            ("f".into(), "p".into()),
            (EffectiveTrigger::Input(vec!["a".into(), "b".into()]), sync),
        );
        g
    }

    #[test]
    fn fan_in_adds_without_sync_and_takes_min_with_it() {
        assert_eq!(
            derive_topic_rates(&fan_in(false))["/f"],
            DerivedRate::Hz(30.0)
        );
        assert_eq!(
            derive_topic_rates(&fan_in(true))["/f"],
            DerivedRate::Hz(10.0)
        );
    }

    /// Every topic is derived once: a ladder of `k` diamonds (`t_i` read by
    /// `a_i` and `b_i`, both publishing `x_i`, which `m_i` forwards to
    /// `t_{i+1}`) asks for each topic's publishers a bounded number of
    /// times, where re-deriving shared topics asked 2^k times.
    #[test]
    fn a_diamond_ladder_is_derived_in_linear_time() {
        struct Counted(G, std::cell::Cell<usize>);
        impl RateGraph for Counted {
            fn topics(&self) -> Vec<String> {
                self.0.topics()
            }
            fn publishers(&self, t: &str) -> Option<Vec<(String, String)>> {
                self.1.set(self.1.get() + 1);
                self.0.publishers(t)
            }
            fn paths_producing(&self, n: &str, e: &str) -> Option<Vec<String>> {
                self.0.paths_producing(n, e)
            }
            fn path(&self, n: &str, p: &str) -> Option<(EffectiveTrigger, bool)> {
                self.0.path(n, p)
            }
            fn sub_topic(&self, n: &str, e: &str) -> Option<String> {
                self.0.sub_topic(n, e)
            }
        }
        let k = 40;
        let mut g = G::default();
        g.topics
            .insert("/t0".into(), vec![("src".into(), "out".into())]);
        g.produces
            .insert(("src".into(), "out".into()), vec!["tick".into()]);
        g.paths.insert(
            ("src".into(), "tick".into()),
            (EffectiveTrigger::Timer { rate_hz: 1.0 }, false),
        );
        for i in 0..k {
            let x = format!("/x{i}");
            let mut pubs = Vec::new();
            for n in [format!("a{i}"), format!("b{i}")] {
                g.subs.insert((n.clone(), "in".into()), format!("/t{i}"));
                g.produces
                    .insert((n.clone(), "out".into()), vec!["p".into()]);
                g.paths.insert(
                    (n.clone(), "p".into()),
                    (EffectiveTrigger::Input(vec!["in".into()]), false),
                );
                pubs.push((n, "out".to_string()));
            }
            g.topics.insert(x.clone(), pubs);
            let m = format!("m{i}");
            g.subs.insert((m.clone(), "in".into()), x);
            g.produces
                .insert((m.clone(), "out".into()), vec!["p".into()]);
            g.paths.insert(
                (m.clone(), "p".into()),
                (EffectiveTrigger::Input(vec!["in".into()]), false),
            );
            g.topics
                .insert(format!("/t{}", i + 1), vec![(m, "out".into())]);
        }
        let c = Counted(g, std::cell::Cell::new(0));
        let rates = derive_topic_rates(&c);
        assert_eq!(rates[&format!("/t{k}")], DerivedRate::Hz(2f64.powi(k)));
        assert!(
            c.1.get() <= 2 * (2 * k as usize + 1),
            "{} lookups",
            c.1.get()
        );
    }

    #[test]
    fn unknown_contributor_makes_the_sum_unknown() {
        let mut g = fan_in(false);
        g.paths.insert(
            ("b".into(), "tick".into()),
            (EffectiveTrigger::Aperiodic, false),
        );
        assert!(matches!(
            derive_topic_rates(&g)["/f"],
            DerivedRate::Unknown(_)
        ));
    }

    #[test]
    fn written_rate_is_read_only_where_nothing_is_derived() {
        assert_eq!(
            effective_topic_rate(Some(&DerivedRate::Hz(10.0)), Some(99.0)),
            Some(10.0)
        );
        assert_eq!(
            effective_topic_rate(Some(&DerivedRate::Unknown("x")), Some(5.0)),
            Some(5.0)
        );
        assert_eq!(effective_topic_rate(None, None), None);
    }

    #[test]
    fn a_read_waits_for_the_readers_next_release() {
        let timer = ReaderRelease::Timer {
            rate_hz: 10.0,
            jitter_ms: Some(6.0),
        };
        assert_eq!(read_wait_ms(timer), Some(106.0));
        let input = |o, p, j| ReaderRelease::Input {
            max_outage_ms: o,
            period_ms: p,
            jitter_ms: j,
        };
        // The stated outage bounds the gap, so it wins over a period.
        assert_eq!(
            read_wait_ms(input(Some(150.0), Some(100.0), None)),
            Some(150.0)
        );
        assert_eq!(
            read_wait_ms(input(None, Some(100.0), Some(4.0))),
            Some(104.0)
        );
        // Unknown, never zero.
        assert_eq!(read_wait_ms(input(None, None, Some(4.0))), None);
    }

    #[test]
    fn sampling_cost_is_period_plus_jitter() {
        assert_eq!(sampling_cost_ms(20.0, None), 50.0);
        assert_eq!(sampling_cost_ms(20.0, Some(2.0)), 52.0);
        assert_eq!(sampling_cost_ms(0.0, Some(2.0)), 0.0);
    }
}
