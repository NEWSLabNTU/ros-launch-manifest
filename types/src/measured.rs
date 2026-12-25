//! What runs measured on one target (contract-semantics.md 2.3 rule 6,
//! section 7 decision 4, register K11 and K12).
//!
//! A measurement holds for the target it was taken on, while one contract is
//! built for every target, so measurements live in the target's platform
//! file under `measured:`, never in the contract. Each entry is the raw
//! observation: no margin, since a margin is a design choice and belongs to
//! the designed bound in the contract.
//!
//! ```yaml
//! measured:
//!   links:  { host_serial:    { max: 46.42ms, n: 4800, run: play_log/2026-12-10_10-00 },
//!             tsn:            { max: 2ms, configured: "TSN schedule, 1 ms cycle" } }
//!   timers: { /ctrl/loop/tick: { jitter: 1.8ms, n: 9000, run: ... } }
//!   paths:  { /ctrl/loop/tick: { max: 3.1ms, min: 0.4ms, n: 9000, run: ... } }
//!   ages:   { /ctrl/loop/cmd:  { max: 12ms, n: 9000, run: ... } }
//! ```
//!
//! `timers`, `paths` and `ages` are keyed by `<node>/<path>` or
//! `<node>/<endpoint>`: the node as a fully qualified name or a bare name,
//! the same selectors `overrides:` takes; the part after the last `/` is the
//! path or endpoint.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::duration::Duration;

/// The largest value observed over `n` samples in the named runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Observed {
    pub max: Duration,
    /// The smallest value observed (a path's best-case response, register
    /// K19); read where a rule needs a floor, as `jitter-range` does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<Duration>,
    /// What guarantees `max` on this target, when it is configured rather
    /// than observed: a TSN schedule, a serial line's fixed rate
    /// (contract-semantics.md section 7 decision 4, register K32). Such a
    /// link is not unverified, and its `n` and `run` are absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub configured: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub n: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// `measured` or `stated` (host-facts.md section 4). Optional here, for
    /// the files written before it; a host term ([`crate::host_facts::Term`])
    /// requires it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<crate::host_facts::Source>,
    /// Where it was measured (host-facts.md section 4): premises a probe can
    /// contradict.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conditions: Option<crate::host_facts::Conditions>,
}

/// A timer's release jitter observed over `n` ticks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservedJitter {
    pub jitter: Duration,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub n: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
}

/// A platform file's `measured:` section.
///
/// Its five reserved keys (`links`, `timers`, `paths`, `ages`, `discovery`)
/// hold what runs observed of the contract's entities; any other key is a target section
/// (`measured.<target>`, host-facts.md section 3), the host terms an analysis
/// charges on that target. rlm never adds another direct child of
/// `measured:`, so a target's name can never collide with a future key
/// ([`crate::host_facts::RESERVED`]). `discovery` (v0.3.70) is the one
/// exception so far: a target named `discovery` is refused from then on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Measured {
    /// Link name -> publish-to-take time across it.
    pub links: BTreeMap<String, Observed>,
    /// `<node>/<path>` -> the timer path's release jitter.
    pub timers: BTreeMap<String, ObservedJitter>,
    /// `<node>/<path>` -> take-to-publish response time (register K53): from
    /// the callback's start (a timer path's: the tick's callback starting,
    /// not its nominal release) to its publish, over the callbacks that
    /// publish. With several outputs, `max` is the latest publish and `min`
    /// the earliest, so `max - min` bounds every output's spread. Not the
    /// callback's whole run time: that is a CPU budget's figure.
    pub paths: BTreeMap<String, Observed>,
    /// `<node>/<subscriber>` -> data age at the take.
    pub ages: BTreeMap<String, Observed>,
    /// `<node>/<subscriber>` -> how long the subscription took to match its
    /// publishers, as an upper bound (v0.3.70, play_launch #264): from when
    /// both ends existed to the publish of the first sample it took (a
    /// volatile sample is delivered only once matched). Raw, with no margin;
    /// judged against the platform file's `discovery.allowance`
    /// (`discovery-measured-exceeds`).
    pub discovery: BTreeMap<String, Observed>,
    /// `<target>` -> the host terms measured or stated on it.
    pub targets: BTreeMap<String, crate::host_facts::HostTerms>,
}

impl Serialize for Measured {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut m = s.serialize_map(None)?;
        if !self.links.is_empty() {
            m.serialize_entry("links", &self.links)?;
        }
        if !self.timers.is_empty() {
            m.serialize_entry("timers", &self.timers)?;
        }
        if !self.paths.is_empty() {
            m.serialize_entry("paths", &self.paths)?;
        }
        if !self.ages.is_empty() {
            m.serialize_entry("ages", &self.ages)?;
        }
        if !self.discovery.is_empty() {
            m.serialize_entry("discovery", &self.discovery)?;
        }
        crate::host_facts::serialize_targets(&mut m, &self.targets)?;
        m.end()
    }
}

impl<'de> Deserialize<'de> for Measured {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = Measured;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(
                    "`measured:` with `links`, `timers`, `paths`, `ages`, `discovery` and target \
                     sections",
                )
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut m: A,
            ) -> Result<Measured, A::Error> {
                use serde::de::Error;
                let mut out = Measured::default();
                let mut seen = std::collections::BTreeSet::new();
                while let Some(key) = m.next_key::<String>()? {
                    if !seen.insert(key.clone()) {
                        return Err(A::Error::custom(format!(
                            "`measured.{key}` is stated twice"
                        )));
                    }
                    match key.as_str() {
                        "links" => out.links = m.next_value()?,
                        "timers" => out.timers = m.next_value()?,
                        "paths" => out.paths = m.next_value()?,
                        "ages" => out.ages = m.next_value()?,
                        "discovery" => out.discovery = m.next_value()?,
                        target => {
                            let terms = crate::host_facts::next_target(&mut m, target)?;
                            out.targets.insert(key, terms);
                        }
                    }
                }
                Ok(out)
            }
        }
        d.deserialize_map(V)
    }
}

impl Measured {
    pub fn is_empty(&self) -> bool {
        self.links.is_empty()
            && self.timers.is_empty()
            && self.paths.is_empty()
            && self.ages.is_empty()
            && self.discovery.is_empty()
            && self.targets.is_empty()
    }

    /// Find a `<node>/<leaf>` entry by node FQN, accepting a key written with
    /// the FQN or with the node's bare name (its last segment).
    pub fn lookup<'a, T>(
        map: &'a BTreeMap<String, T>,
        node_fqn: &str,
        leaf: &str,
    ) -> Option<&'a T> {
        if let Some(v) = map.get(&format!("{node_fqn}/{leaf}")) {
            return Some(v);
        }
        let bare = node_fqn.rsplit('/').next().unwrap_or(node_fqn);
        map.get(&format!("{bare}/{leaf}"))
    }

    pub fn timer_jitter_ms(&self, node_fqn: &str, path: &str) -> Option<f64> {
        Self::lookup(&self.timers, node_fqn, path).map(|o| o.jitter.as_millis_f64())
    }

    pub fn link_max_ms(&self, link: &str) -> Option<f64> {
        self.links.get(link).map(|o| o.max.as_millis_f64())
    }

    /// Fold this target's measured best-case responses over a contract's
    /// paths (register K19): where the target measured a path's `min`, it
    /// is the `min_latency` every rule reads (`jitter-range`); where it did
    /// not, the contract's own (deprecated) `min_latency` stays.
    pub fn fold_paths(&self, manifest: &mut crate::Manifest, ns: &str) {
        use crate::{field_table::Context, spelled};
        for (node_name, node) in manifest.nodes.iter_mut() {
            let fqn = qualify(ns, node_name);
            for (path_name, path) in node.paths.iter_mut() {
                if let Some(min) = Self::lookup(&self.paths, &fqn, path_name).and_then(|o| o.min) {
                    path.min_latency = Some(spelled(Context::Path, "min_latency", min));
                }
            }
        }
    }

    /// Fold this target's measured timer jitter over a contract's timer
    /// paths (register K12): where the target measured a timer, its jitter
    /// is the one every rule and monitor reads; where it did not, the
    /// contract's own (deprecated) `jitter` stays. `ns` is the namespace the
    /// contract's nodes are qualified in, so an entry keyed by FQN or by
    /// bare name both match.
    ///
    /// The one implementation: play_launch's loader and the conformance
    /// suite's trace cases both call it.
    pub fn fold_timers(&self, manifest: &mut crate::Manifest, ns: &str) {
        use crate::{Trigger, field_table::Context, spelled};
        for (node_name, node) in manifest.nodes.iter_mut() {
            let fqn = qualify(ns, node_name);
            for (path_name, path) in node.paths.iter_mut() {
                let Some(Trigger::Timer { jitter, .. }) = &mut path.trigger else {
                    continue;
                };
                if let Some(obs) = Self::lookup(&self.timers, &fqn, path_name) {
                    *jitter = Some(spelled(Context::TriggerTimer, "jitter", obs.jitter));
                }
            }
        }
    }
}

/// A node's fully qualified name in namespace `ns`.
pub(crate) fn qualify(ns: &str, name: &str) -> String {
    if name.starts_with('/') {
        return name.to_string();
    }
    let ns = ns.trim_end_matches('/');
    if ns.is_empty() {
        format!("/{name}")
    } else {
        format!("{ns}/{name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_looks_up_by_fqn_or_bare_name() {
        let m: Measured = serde_yaml_ng_free_parse(
            "links: { host_serial: { max: 46.42ms, n: 12, run: r1 } }\n\
             timers: { loop/tick: { jitter: 2ms } }\n",
        );
        assert_eq!(m.link_max_ms("host_serial"), Some(46.42));
        assert_eq!(m.timer_jitter_ms("/ctrl/loop", "tick"), Some(2.0));
        assert_eq!(m.timer_jitter_ms("/ctrl/other", "tick"), None);
    }

    /// v0.3.70: `measured.discovery` is a reserved section of subscriber
    /// entries, written back as read, and no longer a target's name.
    #[test]
    fn discovery_is_a_reserved_section_of_subscriber_entries() {
        let m: Measured = serde_json::from_str(
            r#"{"discovery": {"/ctrl/odom": {"max": "180ms", "n": 3, "run": "r1"}}}"#,
        )
        .unwrap();
        let o = Measured::lookup(&m.discovery, "/ctrl", "odom").unwrap();
        assert_eq!((o.max.as_millis_f64(), o.n), (180.0, Some(3)));
        assert!(m.targets.is_empty() && !m.is_empty());
        let back: Measured = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert_eq!(back, m);
        assert!(crate::host_facts::RESERVED.contains(&"discovery"));
    }

    // The types crate has no YAML-to-serde bridge of its own; go through
    // JSON, which the crate already depends on, by hand-converting.
    fn serde_yaml_ng_free_parse(yaml: &str) -> Measured {
        let doc = &yaml_rust2::YamlLoader::load_from_str(yaml).unwrap()[0];
        serde_json::from_value(to_json(doc)).unwrap()
    }

    fn to_json(y: &yaml_rust2::Yaml) -> serde_json::Value {
        use yaml_rust2::Yaml;
        match y {
            Yaml::Hash(h) => serde_json::Value::Object(
                h.iter()
                    .map(|(k, v)| (k.as_str().unwrap().to_string(), to_json(v)))
                    .collect(),
            ),
            Yaml::Integer(i) => serde_json::json!(i),
            Yaml::Real(r) => serde_json::json!(r.parse::<f64>().unwrap()),
            Yaml::String(s) => serde_json::json!(s),
            _ => serde_json::Value::Null,
        }
    }
}
