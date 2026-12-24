//! Locality, derived once (since v0.3.68, register K55,
//! `docs/design/visibility-and-exports.md`).
//!
//! Visibility is the author's (which consumers a topic may have, carried in
//! the model); locality is derived (where its endpoints actually run), from
//! placement and from each realizer's own grouping of nodes into processes
//! or images. Every realizer calls [`locality`]: one that computes it on its
//! own is the two-derivations defect this crate exists to prevent.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::{Closure, SystemModel};

/// Where one topic, service or action's endpoints run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Locality {
    /// Every endpoint in one process or image.
    Local,
    /// Every endpoint on one host.
    Host,
    /// Crosses hosts, but no endpoint outside this scope (a scope id of
    /// [`crate::Structure::scopes`]).
    Bounded(String),
    /// Public, or its closure is not known to hold.
    Open,
}

/// [`locality`]'s answer, by FQN.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Localities {
    pub topics: BTreeMap<String, Locality>,
    pub services: BTreeMap<String, Locality>,
    pub actions: BTreeMap<String, Locality>,
}

/// The locality class of every topic, service and action of `model`.
///
/// `placement` maps a node key (as [`crate::Structure::nodes`] keys it) to
/// its host; `grouping` maps a node key to the realizer's process or image.
/// A node missing from either map is not known to share it with anyone.
///
/// A name is `Open` unless the model gives it a visibility scope AND says it
/// is closed: unknown closure is never treated as closed. A closed name is
/// `Local` when all its endpoints are in one group, `Host` when all are on
/// one host, and otherwise `Bounded` by its scope. A closed name with no
/// endpoint is `Local`: nothing crosses anything.
pub fn locality(
    model: &SystemModel,
    placement: &BTreeMap<String, String>,
    grouping: &BTreeMap<String, String>,
) -> Localities {
    let class = |visibility: &Option<String>,
                 closed: &Option<Closure>,
                 endpoints: &mut dyn Iterator<Item = &String>|
     -> Locality {
        let (Some(scope), Some(c)) = (visibility, closed) else {
            return Locality::Open;
        };
        if !c.is_closed() {
            return Locality::Open;
        }
        let nodes: Vec<&str> = endpoints
            .map(|e| e.rsplit_once('/').map_or(e.as_str(), |(n, _)| n))
            .collect();
        let same = |map: &BTreeMap<String, String>| {
            let mut it = nodes.iter().map(|n| map.get(*n));
            match it.next() {
                None => true,
                Some(None) => false,
                Some(Some(first)) => it.all(|g| g == Some(first)),
            }
        };
        if same(grouping) {
            Locality::Local
        } else if same(placement) {
            Locality::Host
        } else {
            Locality::Bounded(scope.clone())
        }
    };
    let s = &model.structure;
    Localities {
        topics: s
            .topics
            .iter()
            .map(|(k, w)| {
                let mut eps = w.publishers.iter().chain(&w.subscribers);
                (k.clone(), class(&w.visibility, &w.closed, &mut eps))
            })
            .collect(),
        services: s
            .services
            .iter()
            .map(|(k, w)| {
                let mut eps = w.server.iter().chain(&w.client);
                (k.clone(), class(&w.visibility, &w.closed, &mut eps))
            })
            .collect(),
        actions: s
            .actions
            .iter()
            .map(|(k, w)| {
                let mut eps = w.server.iter().chain(&w.client);
                (k.clone(), class(&w.visibility, &w.closed, &mut eps))
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TopicWiring;

    fn wiring(eps: &[&str], visibility: Option<&str>, closed: Option<Closure>) -> TopicWiring {
        TopicWiring {
            msg_type: "T".into(),
            publishers: eps.iter().take(1).map(|e| e.to_string()).collect(),
            subscribers: eps.iter().skip(1).map(|e| e.to_string()).collect(),
            visibility: visibility.map(str::to_string),
            closed,
        }
    }

    #[test]
    fn each_class_from_visibility_closure_placement_and_grouping() {
        let mut m = SystemModel::default();
        let t = &mut m.structure.topics;
        let yes = Some(Closure::Known(true));
        t.insert("/public".into(), wiring(&["/a/x", "/b/x"], None, None));
        t.insert(
            "/unknown".into(),
            wiring(
                &["/a/x", "/a/y"],
                Some("s"),
                Some(Closure::Unknown {
                    unknown_endpoints: vec!["/c".into()],
                }),
            ),
        );
        t.insert(
            "/not_closed".into(),
            wiring(&["/a/x"], Some("s"), Some(Closure::Known(false))),
        );
        t.insert(
            "/local".into(),
            wiring(&["/a/x", "/a/y"], Some("s"), yes.clone()),
        );
        t.insert(
            "/host".into(),
            wiring(&["/a/x", "/b/y"], Some("s"), yes.clone()),
        );
        t.insert(
            "/bounded".into(),
            wiring(&["/a/x", "/c/y"], Some("s"), yes.clone()),
        );
        t.insert(
            "/unplaced".into(),
            wiring(&["/a/x", "/d/y"], Some("s"), yes),
        );
        let placement: BTreeMap<String, String> = [("/a", "h1"), ("/b", "h1"), ("/c", "h2")]
            .into_iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        let grouping: BTreeMap<String, String> = [("/a", "p1"), ("/b", "p2"), ("/c", "p3")]
            .into_iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        let l = locality(&m, &placement, &grouping).topics;
        assert_eq!(l["/public"], Locality::Open);
        assert_eq!(l["/unknown"], Locality::Open);
        assert_eq!(l["/not_closed"], Locality::Open);
        assert_eq!(l["/local"], Locality::Local);
        assert_eq!(l["/host"], Locality::Host);
        assert_eq!(l["/bounded"], Locality::Bounded("s".into()));
        // A node no placement names shares nothing.
        assert_eq!(l["/unplaced"], Locality::Bounded("s".into()));
    }

    #[test]
    fn closure_round_trips_and_an_old_wiring_reads_as_public() {
        let w = wiring(&["/a/x"], Some("s"), Some(Closure::Known(true)));
        let y = serde_yaml_ng::to_string(&w).unwrap();
        assert!(y.contains("closed: true"), "{y}");
        assert_eq!(serde_yaml_ng::from_str::<TopicWiring>(&y).unwrap(), w);
        let u = Closure::Unknown {
            unknown_endpoints: vec!["/c".into()],
        };
        let y = serde_yaml_ng::to_string(&u).unwrap();
        assert_eq!(serde_yaml_ng::from_str::<Closure>(&y).unwrap(), u);
        let old: TopicWiring = serde_yaml_ng::from_str("type: T\npub: [/a/x]\n").unwrap();
        assert_eq!((old.visibility, old.closed), (None, None));
    }
}
