//! The publish-age walk (since v0.3.55, rlm #23), written once.
//!
//! `sub.<e>.max_publish_age` bounds how old a sample may already be when it
//! is published. The bound is composed by walking upstream from the
//! subscriber's topic to where the sample's stamp starts (launch-manifest.md
//! "Timestamps and Data Flow"):
//!
//! - an input-triggered path copies its causal input's stamp, so it
//!   FORWARDS the age: its output's publish age is, over its causal (not
//!   sampled) inputs, the worst of the upstream publish age plus that hop's
//!   delay plus the path's own `max_latency`;
//! - a timer, once or aperiodic path stamps its own output, an ORIGIN: its
//!   publish age is the publisher's `source_latency`; without it a timer or
//!   once path's own `max_latency`, and an aperiodic origin's is unbounded;
//! - an input-triggered path whose inputs are all sampled copies no stamp,
//!   so it is an origin too, timed like a timer path;
//! - an external producer is an origin whose `source_latency` its topic
//!   states;
//! - a topic's publish age is the worst over its publishers.
//!
//! One walk, two inputs: rlm's checker fills a [`Graph`] from one manifest
//! (`check`'s `publish-age-*` rules), and the derivation fills one from a
//! resolved `SystemModel`, the whole launch tree (`derive::publish_ages`),
//! which is where a consumer whose input a remap binds, an EKF's IMU, is
//! judged. Neither reimplements the walk.

use std::collections::{BTreeMap, BTreeSet};

/// What fires a path that produces a publisher's samples.
#[derive(Debug, Clone, PartialEq)]
pub enum Producing {
    /// A timer: stamps its own output.
    Timer,
    /// Once: stamps its own output.
    Once,
    /// Aperiodic: stamps its own output, at times nothing bounds.
    Aperiodic,
    /// No trigger fact: whether it copies a stamp is unknown.
    Unclassified,
    /// Triggered by these inputs: copies the stamp of the causal ones.
    Input(Vec<Input>),
}

/// One input of an input-triggered path.
#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    /// The subscriber, as the filler names it (reported when its hop is
    /// missing).
    pub sub: String,
    /// The topic it takes; `None` when it is bound to none in the graph.
    pub topic: Option<String>,
    /// The hop's delay, publish to take: the subscriber's `max_latency`,
    /// else the transport of the link it names.
    pub hop_ms: Option<f64>,
    /// `sampled: true`: read-latest, contributes no stamp.
    pub sampled: bool,
}

/// One path producing a publisher's samples.
#[derive(Debug, Clone, PartialEq)]
pub struct Producer {
    /// The path, as the filler names it.
    pub path: String,
    pub producing: Producing,
    /// The path's `max_latency` (take or release to publish), ms.
    pub max_latency_ms: Option<f64>,
}

/// One publisher endpoint.
#[derive(Debug, Clone, PartialEq)]
pub struct Publisher {
    /// The publisher, as the filler names it.
    pub name: String,
    /// Its `source_latency`, ms.
    pub source_latency_ms: Option<f64>,
    /// Its `source_latency` is read from the launch tree (since v0.3.56)
    /// and has no value here: unknown, neither 0 nor missing.
    pub source_latency_unknown: bool,
    /// The paths whose output it is.
    pub producers: Vec<Producer>,
}

/// One topic.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Topic {
    /// Publisher keys into [`Graph::publishers`]. A key with no entry there
    /// is a publisher the graph does not hold (another manifest's).
    pub publishers: Vec<String>,
    /// Its producer side is external.
    pub external_pub: bool,
    /// The external producer's `source_latency`, ms.
    pub external_source_latency_ms: Option<f64>,
    /// The external producer's `source_latency` is read from the launch
    /// tree (since v0.3.56) and has no value here: unknown, neither 0 nor
    /// missing.
    pub external_source_latency_unknown: bool,
    /// The launch configurations, set by no launch file, that the external
    /// producer's `source_latency` reads (since v0.3.57): a deployment
    /// without that producer gives no number, so the age is unbounded until
    /// they are set, and the finding names them.
    pub external_source_latency_unset: Vec<String>,
}

/// The input of the walk.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Graph {
    pub topics: BTreeMap<String, Topic>,
    pub publishers: BTreeMap<String, Publisher>,
}

/// A fact the bound needs and the graph does not state.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Missing {
    /// A publisher's `source_latency` (by its name).
    SourceLatency(String),
    /// A path's `max_latency` (by its name).
    PathLatency(String),
    /// A path's trigger (by its name).
    Trigger(String),
    /// A subscriber's `max_latency` on a forwarding hop (by its name).
    HopLatency(String),
    /// An external producer's `source_latency` (by the topic).
    ExternalSourceLatency(String),
    /// An external producer's `source_latency` read from launch
    /// configurations no launch file sets (since v0.3.57): by the topic,
    /// then the configurations.
    ExternalSourceLatencyUnset(String, Vec<String>),
    /// An origin on a cycle through this topic: every path on it copies
    /// its input's stamp.
    Cycle(String),
}

/// A composed publish age.
#[derive(Debug, Clone, PartialEq)]
pub enum PublishAge {
    /// Bounded, ms.
    Bounded(f64),
    /// Unbounded until these facts are stated.
    Unbounded(BTreeSet<Missing>),
    /// A publisher the graph does not hold, or a topic with no producer:
    /// not judged on this graph.
    Unknown,
}

impl PublishAge {
    fn missing(m: Missing) -> Self {
        PublishAge::Unbounded(BTreeSet::from([m]))
    }

    /// The worse of two candidates: unbounded over unknown over bounded,
    /// missing facts joined. A named missing fact outranks a publisher the
    /// graph does not hold, so a gap the author can fill is never hidden
    /// behind one this graph cannot judge.
    fn worst(self, other: Self) -> Self {
        use PublishAge::*;
        match (self, other) {
            (Unbounded(mut a), Unbounded(b)) => {
                a.extend(b);
                Unbounded(a)
            }
            (m @ Unbounded(_), Bounded(_) | Unknown) | (Bounded(_) | Unknown, m @ Unbounded(_)) => {
                m
            }
            (Unknown, _) | (_, Unknown) => Unknown,
            (Bounded(a), Bounded(b)) => Bounded(a.max(b)),
        }
    }

    fn worst_of(ages: impl IntoIterator<Item = Self>) -> Option<Self> {
        ages.into_iter().reduce(Self::worst)
    }

    /// This age plus a term, or plus a missing term.
    fn plus(self, term: Result<f64, Missing>) -> Self {
        use PublishAge::*;
        match (self, term) {
            (Unknown, Ok(_)) => Unknown,
            (Unknown | Bounded(_), Err(m)) => Self::missing(m),
            (Bounded(a), Ok(t)) => Bounded(a + t),
            (u @ Unbounded(_), Ok(_)) => u,
            (Unbounded(mut s), Err(m)) => {
                s.insert(m);
                Unbounded(s)
            }
        }
    }
}

/// The one clause of `publish-age-exceeds`: `None` when a composed bound of
/// `bound_ms` meets a requirement of `required_ms` (equal meets it);
/// otherwise the message tail.
pub fn judge(required_ms: f64, bound_ms: f64) -> Option<String> {
    (bound_ms > required_ms).then(|| {
        format!(
            "may be published as old as {bound_ms}ms, past its `max_publish_age` of \
             {required_ms}ms"
        )
    })
}

impl Graph {
    /// The publish age of each topic named, composed once over the graph.
    pub fn publish_age(&self, topic: &str) -> PublishAge {
        Walk {
            graph: self,
            memo: BTreeMap::new(),
            on_path: Vec::new(),
        }
        .topic(topic)
    }

    /// A walker that keeps its memo across topics, for many queries.
    pub fn walker(&self) -> Walker<'_> {
        Walker(Walk {
            graph: self,
            memo: BTreeMap::new(),
            on_path: Vec::new(),
        })
    }
}

/// [`Graph::publish_age`] for many topics, sharing one memo.
pub struct Walker<'g>(Walk<'g>);

impl Walker<'_> {
    pub fn publish_age(&mut self, topic: &str) -> PublishAge {
        self.0.topic(topic)
    }
}

struct Walk<'g> {
    graph: &'g Graph,
    memo: BTreeMap<String, PublishAge>,
    /// The topics being walked, in walk order: a cycle is the stack's tail
    /// from where its topic was entered.
    on_path: Vec<String>,
}

impl Walk<'_> {
    fn topic(&mut self, name: &str) -> PublishAge {
        if let Some(a) = self.memo.get(name) {
            return a.clone();
        }
        let Some(topic) = self.graph.topics.get(name) else {
            return PublishAge::Unknown;
        };
        if let Some(at) = self.on_path.iter().position(|t| t == name) {
            // Name the cycle by its least topic, so the report does not
            // depend on which topic the walk queried first.
            let least = self.on_path[at..].iter().min().map_or(name, String::as_str);
            return PublishAge::missing(Missing::Cycle(least.to_string()));
        }
        self.on_path.push(name.to_string());
        let mut ages = Vec::new();
        if topic.external_pub {
            ages.push(
                match (
                    topic.external_source_latency_ms,
                    topic.external_source_latency_unknown,
                ) {
                    (Some(ms), _) => PublishAge::Bounded(ms),
                    (None, _) if !topic.external_source_latency_unset.is_empty() => {
                        PublishAge::missing(Missing::ExternalSourceLatencyUnset(
                            name.to_string(),
                            topic.external_source_latency_unset.clone(),
                        ))
                    }
                    (None, true) => PublishAge::Unknown,
                    (None, false) => {
                        PublishAge::missing(Missing::ExternalSourceLatency(name.to_string()))
                    }
                },
            );
        }
        for p in &topic.publishers {
            ages.push(match self.graph.publishers.get(p) {
                Some(publisher) => self.publisher(publisher),
                None => PublishAge::Unknown,
            });
        }
        self.on_path.pop();
        let age = PublishAge::worst_of(ages).unwrap_or(PublishAge::Unknown);
        self.memo.insert(name.to_string(), age.clone());
        age
    }

    fn publisher(&mut self, p: &Publisher) -> PublishAge {
        let stated = p.source_latency_ms;
        if stated.is_none() && p.source_latency_unknown {
            // Stated by a reference with no value here: not judged.
            return PublishAge::Unknown;
        }
        let no_source = || PublishAge::missing(Missing::SourceLatency(p.name.clone()));
        if p.producers.is_empty() {
            return stated.map_or_else(no_source, PublishAge::Bounded);
        }
        let mut ages = Vec::new();
        for path in &p.producers {
            let own = || {
                path.max_latency_ms
                    .ok_or_else(|| Missing::PathLatency(path.path.clone()))
            };
            let timed_origin = || match (stated, own()) {
                (Some(s), _) | (None, Ok(s)) => PublishAge::Bounded(s),
                (None, Err(_)) => no_source(),
            };
            ages.push(match &path.producing {
                Producing::Timer | Producing::Once => timed_origin(),
                Producing::Aperiodic => stated.map_or_else(no_source, PublishAge::Bounded),
                Producing::Unclassified => PublishAge::missing(Missing::Trigger(path.path.clone())),
                Producing::Input(inputs) => {
                    let causal: Vec<&Input> = inputs.iter().filter(|i| !i.sampled).collect();
                    if causal.is_empty() {
                        timed_origin()
                    } else {
                        let per_input: Vec<PublishAge> = causal
                            .into_iter()
                            .map(|i| {
                                let up = match &i.topic {
                                    Some(t) => self.topic(t),
                                    None => PublishAge::Unknown,
                                };
                                up.plus(i.hop_ms.ok_or_else(|| Missing::HopLatency(i.sub.clone())))
                                    .plus(own())
                            })
                            .collect();
                        PublishAge::worst_of(per_input).expect("a causal input")
                    }
                }
            });
        }
        PublishAge::worst_of(ages).expect("a producing path")
    }
}

/// The configurations of [`Missing::ExternalSourceLatencyUnset`] for a
/// message: `the launch configuration \`a\``, `the launch configurations
/// \`a\`, \`b\``.
pub fn unset_configurations(names: &[String]) -> String {
    let quoted: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
    format!(
        "the launch configuration{} {}",
        if names.len() == 1 { "" } else { "s" },
        quoted.join(", ")
    )
}

impl Producing {
    /// Whether every way this path fires copies an input's stamp: input
    /// triggered with at least one causal input.
    pub fn forwards(&self) -> bool {
        matches!(self, Producing::Input(inputs) if inputs.iter().any(|i| !i.sampled))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(sub: &str, topic: &str, hop: Option<f64>) -> Input {
        Input {
            sub: sub.into(),
            topic: Some(topic.into()),
            hop_ms: hop,
            sampled: false,
        }
    }

    /// driver (aperiodic, SL) -> /raw -> relay (2ms hop, 3ms path) -> /out.
    fn chain(sl: Option<f64>) -> Graph {
        let mut g = Graph::default();
        g.publishers.insert(
            "drv".into(),
            Publisher {
                name: "drv".into(),
                source_latency_ms: sl,
                source_latency_unknown: false,
                producers: vec![Producer {
                    path: "drv.read".into(),
                    producing: Producing::Aperiodic,
                    max_latency_ms: None,
                }],
            },
        );
        g.publishers.insert(
            "relay".into(),
            Publisher {
                name: "relay".into(),
                source_latency_ms: None,
                source_latency_unknown: false,
                producers: vec![Producer {
                    path: "relay.fwd".into(),
                    producing: Producing::Input(vec![input("relay.in", "/raw", Some(2.0))]),
                    max_latency_ms: Some(3.0),
                }],
            },
        );
        g.topics.insert(
            "/raw".into(),
            Topic {
                publishers: vec!["drv".into()],
                ..Default::default()
            },
        );
        g.topics.insert(
            "/out".into(),
            Topic {
                publishers: vec!["relay".into()],
                ..Default::default()
            },
        );
        g
    }

    #[test]
    fn a_forwarder_adds_its_hop_and_its_path_to_the_origins_age() {
        assert_eq!(
            chain(Some(2.0)).publish_age("/out"),
            PublishAge::Bounded(7.0)
        );
        assert_eq!(
            chain(None).publish_age("/out"),
            PublishAge::Unbounded(BTreeSet::from([Missing::SourceLatency("drv".into())]))
        );
        assert_eq!(judge(7.0, 7.0), None);
        assert!(judge(6.0, 7.0).is_some());
    }

    /// v0.3.56: a source latency read from the launch tree with no value
    /// here is unknown, never 0 and never a missing fact to state.
    #[test]
    fn a_source_latency_read_with_no_value_is_unknown() {
        let mut g = chain(None);
        g.publishers.get_mut("drv").unwrap().source_latency_unknown = true;
        assert_eq!(g.publish_age("/out"), PublishAge::Unknown);
        let mut g = Graph::default();
        g.topics.insert(
            "/imu".into(),
            Topic {
                external_pub: true,
                external_source_latency_unknown: true,
                ..Default::default()
            },
        );
        assert_eq!(g.publish_age("/imu"), PublishAge::Unknown);
        g.topics.get_mut("/imu").unwrap().external_source_latency_ms = Some(4.0);
        assert_eq!(g.publish_age("/imu"), PublishAge::Bounded(4.0));
        // v0.3.57: unknown because a configuration is unset: unbounded,
        // naming it.
        let t = g.topics.get_mut("/imu").unwrap();
        t.external_source_latency_ms = None;
        t.external_source_latency_unset = vec!["camera_latency".into()];
        assert_eq!(
            g.publish_age("/imu"),
            PublishAge::Unbounded(BTreeSet::from([Missing::ExternalSourceLatencyUnset(
                "/imu".into(),
                vec!["camera_latency".into()]
            )]))
        );
        g.topics
            .get_mut("/imu")
            .unwrap()
            .external_source_latency_unset = Vec::new();
        g.topics.get_mut("/imu").unwrap().external_source_latency_ms = Some(4.0);
        g.topics
            .get_mut("/imu")
            .unwrap()
            .external_source_latency_unknown = false;
        g.topics.get_mut("/imu").unwrap().external_source_latency_ms = None;
        assert_eq!(
            g.publish_age("/imu"),
            PublishAge::Unbounded(BTreeSet::from([Missing::ExternalSourceLatency(
                "/imu".into()
            )]))
        );
    }

    #[test]
    fn a_publisher_the_graph_does_not_hold_is_unknown() {
        let mut g = chain(Some(2.0));
        g.topics
            .get_mut("/raw")
            .unwrap()
            .publishers
            .push("elsewhere".into());
        assert_eq!(g.publish_age("/out"), PublishAge::Unknown);
    }

    #[test]
    fn a_stamp_copied_around_a_cycle_has_no_origin() {
        let mut g = chain(Some(2.0));
        g.topics.get_mut("/raw").unwrap().publishers = vec!["relay".into()];
        g.publishers.get_mut("relay").unwrap().producers[0].producing =
            Producing::Input(vec![input("relay.in", "/out", Some(2.0))]);
        g.topics.get_mut("/out").unwrap().publishers = vec!["relay".into()];
        assert!(matches!(
            g.publish_age("/out"),
            PublishAge::Unbounded(m) if m.contains(&Missing::Cycle("/out".into()))
        ));
    }

    #[test]
    fn a_cycle_is_named_by_its_least_topic_whichever_is_queried_first() {
        let cyclic = || {
            let mut g = chain(Some(2.0));
            g.topics.get_mut("/raw").unwrap().publishers = vec!["relay".into()];
            g.publishers.get_mut("relay").unwrap().producers[0].producing =
                Producing::Input(vec![input("relay.in", "/out", Some(2.0))]);
            g.topics.get_mut("/out").unwrap().publishers = vec!["relay".into()];
            g
        };
        let named = |age: PublishAge| match age {
            PublishAge::Unbounded(m) => m
                .into_iter()
                .filter_map(|m| match m {
                    Missing::Cycle(t) => Some(t),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            other => panic!("{other:?}"),
        };
        let from_out = named(cyclic().publish_age("/out"));
        let from_raw = named(cyclic().publish_age("/raw"));
        assert_eq!(from_out, from_raw);
        assert_eq!(from_out, ["/out".to_string()]);
    }

    #[test]
    fn a_named_gap_is_reported_beside_a_publisher_the_graph_does_not_hold() {
        let mut g = chain(None);
        g.topics
            .get_mut("/raw")
            .unwrap()
            .publishers
            .push("elsewhere".into());
        assert_eq!(
            g.publish_age("/out"),
            PublishAge::Unbounded(BTreeSet::from([Missing::SourceLatency("drv".into())]))
        );
    }
}
