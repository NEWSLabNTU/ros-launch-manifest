//! The checker's relational rules as Datalog clauses (contract-semantics.md
//! 4.2, stage F2; the clauses are written out in `docs/design/static.md`).
//!
//! This is the oracle of section 5.2: a second implementation of each rule,
//! in a different formalism, that a differential test runs beside the
//! checker. It answers which `(rule, path)` findings a contract has; the
//! checker keeps its messages and spans.
//!
//! Extraction (`Facts::of`) turns a parsed manifest into the base relations
//! of 2.1, doing only what normalisation needs: splitting endpoint
//! references, merging a topic's and an endpoint's QoS, reading a path's
//! effective trigger. Every decision a rule makes is a clause below.

use std::collections::BTreeSet;

use ascent::ascent;
use ros_launch_manifest_types::{EffectiveTrigger, ExternalSide, Manifest, QosDecl};

/// The rules this oracle covers: the pure relational class of 4.2.
pub const COVERED: &[&str] = &[
    "wiring",
    "endpoint-unique",
    "service-wiring",
    "service-type",
    "dangling-entity",
    "causal-dag",
    "explicit-trigger",
    "once-durability",
    "state-consistency",
];

type S = String;

ascent! {
    struct Program;

    // ── Base relations (2.1), filled by extraction ──────────────────────
    relation node(S);
    relation include(S);
    relation ep(S, S, S);                // (node, endpoint, kind: pub|sub|srv|cli)
    relation sampled(S, S);              // a subscriber tagged `sampled: true`
    relation topic(S);
    relation topic_pub(S, S);            // (topic, ref)
    relation topic_sub(S, S);
    relation topic_ext(S, S);            // (topic, pub|sub|both)
    relation service(S);
    relation service_untyped(S);
    relation service_server(S, S);
    relation service_client(S, S);
    relation service_server_external(S);
    relation action(S);
    relation action_server(S, S);
    relation action_client(S, S);
    relation action_server_external(S);
    relation path(S, S);
    relation path_input(S, S, S);        // effective trigger input endpoints
    relation path_output(S, S, S);
    relation path_untriggered(S, S);     // no `trigger:` (and no unread timer rate)
    relation path_once(S, S);
    relation chain_untriggered(S);
    relation ref_split(S, S, S);         // ref -> (before first '/', after it)
    relation pub_durability(S, S, S);    // (node, pub endpoint, effective durability or "")
    relation sub_state_ref(S);           // a subscriber ref whose endpoint is sampled

    // ── wiring: every path input/output endpoint is wired ───────────────
    relation wired(S);
    wired(r) <-- topic_pub(_, r);
    wired(r) <-- topic_sub(_, r);
    wired(r) <-- service_client(_, r);
    wired(r) <-- service_server(_, r);
    relation finding(S, S);
    finding("wiring".to_string(), format!("nodes.{n}.paths.{p}")) <--
        path_input(n, p, e), let r = format!("{n}/{e}"), !wired(r);
    finding("wiring".to_string(), format!("nodes.{n}.paths.{p}")) <--
        path_output(n, p, e), let r = format!("{n}/{e}"), !wired(r);

    // ── endpoint-unique: one name per endpoint across pub/sub/srv/cli ───
    finding("endpoint-unique".to_string(), format!("nodes.{n}")) <--
        ep(n, e, k1), ep(n, e, k2), if k1 < k2;

    // ── service-wiring: every client has a server ───────────────────────
    relation has_server(S);
    has_server(s) <-- service_server(s, _);
    has_server(s) <-- service_server_external(s);
    relation client_served(S, S);
    client_served(n, c) <--
        ep(n, c, k), if k == "cli", service_client(s, r), if *r == format!("{n}/{c}"), has_server(s);
    client_served(n, c) <-- ep(n, c, k), if k == "cli", has_server(c);
    finding("service-wiring".to_string(), format!("nodes.{n}.cli.{c}")) <--
        ep(n, c, k), if k == "cli", !client_served(n, c);

    // ── service-type: typed, and its ends exist on their nodes ──────────
    finding("service-type".to_string(), format!("services.{s}")) <-- service_untyped(s);
    finding("service-type".to_string(), format!("services.{s}")) <--
        service_server(s, r), !service_untyped(s), ref_split(r, n, e), node(n), !ep(n, e, "srv".to_string());
    finding("service-type".to_string(), format!("services.{s}")) <--
        service_client(s, r), !service_untyped(s), ref_split(r, n, e), node(n), !ep(n, e, "cli".to_string());

    // ── dangling-entity ─────────────────────────────────────────────────
    relation topic_has_pub(S);
    topic_has_pub(t) <-- topic_pub(t, _);
    relation topic_has_sub(S);
    topic_has_sub(t) <-- topic_sub(t, _);
    relation topic_pub_external(S);
    topic_pub_external(t) <-- topic_ext(t, side), if side == "pub" || side == "both";
    relation topic_sub_external(S);
    topic_sub_external(t) <-- topic_ext(t, side), if side == "sub" || side == "both";
    finding("dangling-entity".to_string(), format!("topics.{t}")) <--
        topic(t), !topic_has_pub(t), topic_has_sub(t), !topic_pub_external(t);
    finding("dangling-entity".to_string(), format!("topics.{t}")) <--
        topic(t), topic_has_pub(t), !topic_has_sub(t), !topic_sub_external(t);
    relation service_has_client(S);
    service_has_client(s) <-- service_client(s, _);
    finding("dangling-entity".to_string(), format!("services.{s}")) <--
        service(s), !has_server(s), service_has_client(s);
    relation action_has_server(S);
    action_has_server(a) <-- action_server(a, _);
    action_has_server(a) <-- action_server_external(a);
    relation action_has_client(S);
    action_has_client(a) <-- action_client(a, _);
    finding("dangling-entity".to_string(), format!("actions.{a}")) <--
        action(a), !action_has_server(a), action_has_client(a);

    // ── causal-dag: the causal graph without sampled edges is acyclic ───
    relation vertex(S, S);               // ref -> vertex
    vertex(r, n) <-- ep(n, e, k), if k == "pub" || k == "sub", let r = format!("{n}/{e}");
    relation direct(S);
    direct(r) <-- ep(n, e, k), if k == "pub" || k == "sub", let r = format!("{n}/{e}");
    vertex(r.clone(), v.clone()) <--
        topic_pub(_, r), !direct(r), ref_split(r, v, _), node(v);
    vertex(r.clone(), v.clone()) <--
        topic_sub(_, r), !direct(r), ref_split(r, v, _), node(v);
    vertex(r.clone(), v.clone()) <--
        topic_pub(_, r), !direct(r), ref_split(r, v, _), include(v);
    vertex(r.clone(), v.clone()) <--
        topic_sub(_, r), !direct(r), ref_split(r, v, _), include(v);
    relation edge(S, S);
    edge(a, b) <-- topic_pub(t, rp), topic_sub(t, rs), !sub_state_ref(rs), vertex(rp, a), vertex(rs, b);
    relation reach(S, S);
    reach(a, b) <-- edge(a, b);
    reach(a, c) <-- reach(a, b), edge(b, c);
    finding("causal-dag".to_string(), "graph".to_string()) <-- reach(x, y), if x == y;

    // ── explicit-trigger ────────────────────────────────────────────────
    finding("explicit-trigger".to_string(), format!("nodes.{n}.paths.{p}")) <-- path_untriggered(n, p);
    finding("explicit-trigger".to_string(), format!("event_chains.{p}")) <-- chain_untriggered(p);

    // ── once-durability: a `once` output is transient_local ─────────────
    finding("once-durability".to_string(), format!("nodes.{n}.paths.{p}")) <--
        path_once(n, p), path_output(n, p, e), pub_durability(n, e, d), if d != "transient_local";

    // ── state-consistency: a lone subscriber neither sampled nor a trigger ─
    relation triggers(S, S);
    triggers(n, e) <-- path_input(n, _, e);
    relation unaccounted(S, S);
    unaccounted(n, e) <-- ep(n, e, k), if k == "sub", !sampled(n, e), !triggers(n, e);
    relation unaccounted_count(S, usize);
    unaccounted_count(n, c) <-- node(n), agg c = ascent::aggregators::count() in unaccounted(n, _);
    relation sampled_count(S, usize);
    sampled_count(n, c) <-- node(n), agg c = ascent::aggregators::count() in sampled(n, _);
    relation has_paths(S);
    has_paths(n) <-- path(n, _);
    finding("state-consistency".to_string(), format!("nodes.{n}.sub.{e}")) <--
        unaccounted(n, e), unaccounted_count(n, 1), has_paths(n);
    finding("state-consistency".to_string(), format!("nodes.{n}.sub.{e}")) <--
        unaccounted(n, e), unaccounted_count(n, 1), !has_paths(n), sampled_count(n, c), if *c >= 2;
}

fn split_first(r: &str) -> Option<(String, String)> {
    r.split_once('/')
        .map(|(a, b)| (a.to_string(), b.to_string()))
}

/// Run the oracle on a parsed manifest: the `(rule, path)` findings of every
/// covered rule.
pub fn findings(m: &Manifest) -> BTreeSet<(String, String)> {
    let mut p = Program::default();
    let mut refs: BTreeSet<String> = BTreeSet::new();
    for (n, decl) in &m.nodes {
        p.node.push((n.clone(),));
        for (kind, names) in [
            ("pub", decl.publishers.keys().collect::<Vec<_>>()),
            ("sub", decl.subscribers.keys().collect()),
            ("srv", decl.srv.keys().collect()),
            ("cli", decl.cli.keys().collect()),
        ] {
            for e in names {
                p.ep.push((n.clone(), e.clone(), kind.to_string()));
            }
        }
        for (e, props) in &decl.subscribers {
            if props.state.unwrap_or(false) {
                p.sampled.push((n.clone(), e.clone()));
            }
        }
        for (pn, path) in &decl.paths {
            p.path.push((n.clone(), pn.clone()));
            match path.effective_trigger() {
                // A QoS event's subscriptions count as the path's inputs for
                // `wiring` and `state-consistency`, as in the checker (K54).
                EffectiveTrigger::Input(eps) | EffectiveTrigger::Event { endpoints: eps, .. } => {
                    for e in eps {
                        p.path_input.push((n.clone(), pn.clone(), e));
                    }
                }
                EffectiveTrigger::Once => p.path_once.push((n.clone(), pn.clone())),
                _ => {}
            }
            for e in &path.output {
                p.path_output.push((n.clone(), pn.clone(), e.clone()));
            }
            if path.trigger.is_none() && path.timer_rate_unread.is_none() {
                p.path_untriggered.push((n.clone(), pn.clone()));
            }
        }
    }
    for name in m.includes.keys() {
        p.include.push((name.clone(),));
    }
    for (t, decl) in &m.topics {
        p.topic.push((t.clone(),));
        for r in &decl.publishers {
            p.topic_pub.push((t.clone(), r.clone()));
            refs.insert(r.clone());
        }
        for r in &decl.subscribers {
            p.topic_sub.push((t.clone(), r.clone()));
            refs.insert(r.clone());
        }
        if let Some(side) = decl.external {
            let s = match side {
                ExternalSide::Pub => "pub",
                ExternalSide::Sub => "sub",
                ExternalSide::Both => "both",
            };
            p.topic_ext.push((t.clone(), s.to_string()));
        }
    }
    for (s, decl) in &m.services {
        p.service.push((s.clone(),));
        if decl.srv_type.is_empty() {
            p.service_untyped.push((s.clone(),));
        }
        for r in &decl.server {
            p.service_server.push((s.clone(), r.clone()));
            refs.insert(r.clone());
        }
        for r in &decl.client {
            p.service_client.push((s.clone(), r.clone()));
            refs.insert(r.clone());
        }
        if matches!(
            decl.external,
            Some(
                ros_launch_manifest_types::ExternalEndpointSide::Server
                    | ros_launch_manifest_types::ExternalEndpointSide::Both
            )
        ) {
            p.service_server_external.push((s.clone(),));
        }
    }
    for (a, decl) in &m.actions {
        p.action.push((a.clone(),));
        for r in &decl.server {
            p.action_server.push((a.clone(), r.clone()));
        }
        for r in &decl.client {
            p.action_client.push((a.clone(), r.clone()));
        }
        if matches!(
            decl.external,
            Some(
                ros_launch_manifest_types::ExternalEndpointSide::Server
                    | ros_launch_manifest_types::ExternalEndpointSide::Both
            )
        ) {
            p.action_server_external.push((a.clone(),));
        }
    }
    for r in &refs {
        if let Some((a, b)) = split_first(r) {
            p.ref_split.push((r.clone(), a.clone(), b.clone()));
            if m.nodes
                .get(&a)
                .and_then(|n| n.subscribers.get(&b))
                .is_some_and(|props| props.state.unwrap_or(false))
            {
                p.sub_state_ref.push((r.clone(),));
            }
        }
    }
    for (pn, path) in &m.paths {
        if path.trigger.is_none() && path.timer_rate_unread.is_none() {
            p.chain_untriggered.push((pn.clone(),));
        }
    }
    // A `once` path's output publisher, on the first topic that lists it:
    // the effective durability, endpoint over topic.
    for (n, decl) in &m.nodes {
        for (e, props) in &decl.publishers {
            let r = format!("{n}/{e}");
            if let Some(t) = m.topics.values().find(|t| t.publishers.contains(&r)) {
                let d = QosDecl::effective(t.qos.as_ref(), props.qos.as_ref())
                    .durability
                    .unwrap_or_default();
                p.pub_durability.push((n.clone(), e.clone(), d));
            }
        }
    }
    p.run();
    p.finding.into_iter().collect()
}
