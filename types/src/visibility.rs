//! Topic visibility over one manifest's scope tree (since v0.3.68, register
//! K55, `docs/design/visibility-and-exports.md`).
//!
//! A scope is a contract file's root or one of its inline includes. A scope
//! with `exports:` is closed: a topic, service or action declared inside it
//! may be used from outside only as exported, by direction. A topic's
//! `visibility: private` is the one-topic form of the same restriction, on
//! its declaring scope.
//!
//! [`findings_merged`] is the one judgment, over a [`MergedView`]: the scope
//! tree with each scope's namespace and `exports:`, and every declaration
//! and endpoint with the scope that holds it. The checker's five rules
//! (`export-violated`, `external-not-exported`, `visibility-and-exports`,
//! `closure-unknown`, `export-unused`) each report their share of it.
//!
//! [`findings`] builds the view from ONE manifest and its inline includes,
//! resolving names against the root namespace `/`. A realizer that merges a
//! launch tree builds the view from the merged tree, where an endpoint in
//! another file can lie inside or outside a closed scope, and calls the same
//! [`findings_merged`] and [`wiring_facts`] (rlm #133): it never
//! re-implements a rule.

use crate::{ExportsDecl, ExternalEndpointSide, ExternalSide, Manifest, Visibility};

/// What kind of interface a name is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Topic,
    Service,
    Action,
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Kind::Topic => "topic",
            Kind::Service => "service",
            Kind::Action => "action",
        }
    }
}

/// The side of an interface an endpoint is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side {
    /// A publisher, or a service or action server.
    Producer,
    /// A subscriber, or a service or action client.
    Consumer,
}

/// One scope of a manifest: its include path from the root (empty for the
/// root) and its manifest.
#[derive(Debug, Clone)]
pub struct Scope<'a> {
    pub path: Vec<String>,
    pub manifest: &'a Manifest,
}

impl Scope<'_> {
    /// The scope's namespace under a root namespace of `/`: an include's
    /// name is its ROS namespace.
    pub fn ns(&self) -> String {
        if self.path.is_empty() {
            "/".to_string()
        } else {
            format!("/{}", self.path.join("/"))
        }
    }

    /// The dotted prefix a diagnostic path inside this scope starts with.
    pub fn at(&self) -> String {
        self.path.iter().map(|p| format!("includes.{p}.")).collect()
    }

    /// The scope's name in a message: `the root scope` or `scope 'a/b'`.
    pub fn label(&self) -> String {
        if self.path.is_empty() {
            "the root scope".to_string()
        } else {
            format!("scope '{}'", self.path.join("/"))
        }
    }

    /// Whether `other` is this scope or lies under it.
    pub fn contains(&self, other: &[String]) -> bool {
        other.starts_with(&self.path)
    }
}

/// Every scope of `m`, the root first, each before its includes.
pub fn scopes(m: &Manifest) -> Vec<Scope<'_>> {
    fn walk<'a>(m: &'a Manifest, path: Vec<String>, out: &mut Vec<Scope<'a>>) {
        out.push(Scope {
            path: path.clone(),
            manifest: m,
        });
        for (name, inc) in &m.includes {
            if let Some(inner) = inc.inline() {
                let mut p = path.clone();
                p.push(name.clone());
                walk(inner, p, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(m, Vec::new(), &mut out);
    out
}

/// A name as seen from namespace `ns`: an absolute name stays, a relative
/// one is joined to the namespace.
pub fn resolve_name(name: &str, ns: &str) -> String {
    if name.starts_with('/') {
        return name.to_string();
    }
    let ns = ns.trim_end_matches('/');
    format!("{ns}/{name}")
}

/// One scope of a [`MergedView`]. `path` is its include path from the root
/// of the tree (empty for the root): one scope contains another when its
/// path is a prefix of the other's, so a realizer names the scopes of a
/// merged tree by their include paths, whatever file each came from.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScopeNode {
    pub path: Vec<String>,
    /// The scope's ROS namespace: names in its `exports:` resolve against it.
    pub namespace: String,
    /// The prefix a diagnostic path inside the scope starts with
    /// (`includes.per.` in a single manifest; whatever locates it for a
    /// realizer).
    pub at: String,
    /// Its `exports:`: `Some` makes the scope closed.
    pub exports: Option<ExportsDecl>,
    /// Names the scope itself cannot resolve statically (`$(...)` left in a
    /// node name or an interface key), as diagnostic paths.
    pub unresolved: Vec<String>,
    /// Nodes of the scope whose endpoints are not fully stated (no contract
    /// and no code probe): which interfaces they use is unknown, so a
    /// non-public name of any scope around them has unknown closure.
    pub unstated_endpoints: Vec<String>,
}

impl ScopeNode {
    /// The scope's name in a message: `the root scope` or `scope 'a/b'`.
    pub fn label(&self) -> String {
        if self.path.is_empty() {
            "the root scope".to_string()
        } else {
            format!("scope '{}'", self.path.join("/"))
        }
    }

    /// Whether `other` is this scope or lies under it.
    pub fn contains(&self, other: &[String]) -> bool {
        other.starts_with(&self.path)
    }
}

/// One endpoint on an interface, with the scope that holds its node.
#[derive(Debug, Clone, PartialEq)]
pub struct NameUse {
    pub kind: Kind,
    /// The interface's resolved name.
    pub fqn: String,
    pub side: Side,
    /// The path of the scope that holds the endpoint's node.
    pub owner: Vec<String>,
    /// The endpoint as written, for messages.
    pub endpoint: String,
    /// Where a finding about this use is reported.
    pub at: String,
}

/// One `topics:`/`services:`/`actions:` entry, with the scope it is in.
#[derive(Debug, Clone, PartialEq)]
pub struct NameDecl {
    pub kind: Kind,
    pub fqn: String,
    /// The path of the scope it is declared in.
    pub scope: Vec<String>,
    pub at: String,
    pub visibility: Option<Visibility>,
    /// The sides its `external:` puts outside every scope.
    pub external: Vec<Side>,
}

/// The input of [`findings_merged`] and [`wiring_facts`]: a scope tree, the
/// root first and each scope before the scopes under it, with every
/// declaration and endpoint.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MergedView {
    pub scopes: Vec<ScopeNode>,
    pub decls: Vec<NameDecl>,
    pub uses: Vec<NameUse>,
}

/// The scope that holds the node an endpoint reference names, from the
/// scope `s` it is written in: `<node>/<ep>` is `s`'s node, and
/// `<include>/.../<node>/<ep>` descends into the named includes. A two-part
/// reference whose first part names an include and no node is the older
/// scope-port form, and is the include's.
fn owner_of(s: &Scope<'_>, reference: &str) -> Vec<String> {
    let parts: Vec<&str> = reference.split('/').filter(|p| !p.is_empty()).collect();
    let mut path = s.path.clone();
    let mut m = s.manifest;
    let mut i = 0;
    while i < parts.len() {
        let rest = parts.len() - i;
        let Some(inner) = m.includes.get(parts[i]).and_then(|inc| inc.inline()) else {
            break;
        };
        if rest > 2 || (rest == 2 && !m.nodes.contains_key(parts[i])) {
            path.push(parts[i].to_string());
            m = inner;
            i += 1;
        } else {
            break;
        }
    }
    path
}

/// The [`MergedView`] of one manifest and its inline includes.
pub fn view_of(m: &Manifest) -> MergedView {
    let scopes = scopes(m);
    let mut uses = Vec::new();
    let mut decls = Vec::new();
    for s in &scopes {
        let ns = s.ns();
        let mut add =
            |kind: Kind, key: &str, at: String, refs: [(&Vec<String>, Side); 2]| -> String {
                let fqn = resolve_name(key, &ns);
                for (list, side) in refs {
                    for r in list {
                        uses.push(NameUse {
                            kind,
                            fqn: fqn.clone(),
                            side,
                            owner: owner_of(s, r),
                            endpoint: r.clone(),
                            at: at.clone(),
                        });
                    }
                }
                fqn
            };
        for (key, t) in &s.manifest.topics {
            let at = format!("{}topics.{key}", s.at());
            let fqn = add(
                Kind::Topic,
                key,
                at.clone(),
                [
                    (&t.publishers, Side::Producer),
                    (&t.subscribers, Side::Consumer),
                ],
            );
            let external = match t.external {
                Some(ExternalSide::Pub) => vec![Side::Producer],
                Some(ExternalSide::Sub) => vec![Side::Consumer],
                Some(ExternalSide::Both) => vec![Side::Producer, Side::Consumer],
                None => vec![],
            };
            decls.push(NameDecl {
                kind: Kind::Topic,
                fqn,
                scope: s.path.clone(),
                at,
                visibility: t.visibility,
                external,
            });
        }
        let side_of = |e: Option<ExternalEndpointSide>| match e {
            Some(ExternalEndpointSide::Server) => vec![Side::Producer],
            Some(ExternalEndpointSide::Client) => vec![Side::Consumer],
            Some(ExternalEndpointSide::Both) => vec![Side::Producer, Side::Consumer],
            None => vec![],
        };
        for (key, d) in &s.manifest.services {
            let at = format!("{}services.{key}", s.at());
            let fqn = add(
                Kind::Service,
                key,
                at.clone(),
                [(&d.server, Side::Producer), (&d.client, Side::Consumer)],
            );
            decls.push(NameDecl {
                kind: Kind::Service,
                fqn,
                scope: s.path.clone(),
                at,
                visibility: None,
                external: side_of(d.external),
            });
        }
        for (key, d) in &s.manifest.actions {
            let at = format!("{}actions.{key}", s.at());
            let fqn = add(
                Kind::Action,
                key,
                at.clone(),
                [(&d.server, Side::Producer), (&d.client, Side::Consumer)],
            );
            decls.push(NameDecl {
                kind: Kind::Action,
                fqn,
                scope: s.path.clone(),
                at,
                visibility: None,
                external: side_of(d.external),
            });
        }
    }
    let scopes = scopes
        .iter()
        .map(|s| ScopeNode {
            path: s.path.clone(),
            namespace: s.ns(),
            at: s.at(),
            exports: s.manifest.exports.clone(),
            unresolved: own_unresolved(s),
            unstated_endpoints: Vec::new(),
        })
        .collect();
    MergedView {
        scopes,
        uses,
        decls,
    }
}

/// The names one scope's own manifest leaves unresolved: `$(...)` in a node
/// name or an interface key.
fn own_unresolved(sc: &Scope<'_>) -> Vec<String> {
    let m = sc.manifest;
    let mut out = Vec::new();
    for n in m.nodes.keys().filter(|n| n.contains("$(")) {
        out.push(format!("{}nodes.{n}", sc.at()));
    }
    let keys = m
        .topics
        .keys()
        .map(|k| ("topics", k))
        .chain(m.services.keys().map(|k| ("services", k)))
        .chain(m.actions.keys().map(|k| ("actions", k)));
    for (sec, k) in keys.filter(|(_, k)| k.contains("$(")) {
        out.push(format!("{}{sec}.{k}", sc.at()));
    }
    out
}

/// The export list of `e` that lets an endpoint OUTSIDE the scope, on
/// `outside`, use an interface of `kind`: a subscriber outside needs `out`,
/// a publisher outside `in`; a client outside needs `server`, a server
/// outside `client`.
fn export_list(e: &ExportsDecl, kind: Kind, outside: Side) -> (&Vec<String>, &'static str) {
    match (kind, outside) {
        (Kind::Topic, Side::Consumer) => (&e.out, "exports.out"),
        (Kind::Topic, Side::Producer) => (&e.inbound, "exports.in"),
        (Kind::Service, Side::Consumer) => (&e.services.server, "exports.services.server"),
        (Kind::Service, Side::Producer) => (&e.services.client, "exports.services.client"),
        (Kind::Action, Side::Consumer) => (&e.actions.server, "exports.actions.server"),
        (Kind::Action, Side::Producer) => (&e.actions.client, "exports.actions.client"),
    }
}

fn exported(s: &ScopeNode, e: &ExportsDecl, kind: Kind, outside: Side, fqn: &str) -> bool {
    export_list(e, kind, outside)
        .0
        .iter()
        .any(|n| resolve_name(n, &s.namespace) == fqn)
}

fn side_word(kind: Kind, side: Side) -> &'static str {
    match (kind, side) {
        (Kind::Topic, Side::Producer) => "publisher",
        (Kind::Topic, Side::Consumer) => "subscriber",
        (_, Side::Producer) => "server",
        (_, Side::Consumer) => "client",
    }
}

/// The names in a scope's subtree that cannot be resolved statically
/// (`$(...)` left in a node name, an endpoint or an interface key), and the
/// nodes there whose endpoints are not fully stated: while one remains, no
/// one can say which endpoints a name has, so a non-public name's closure is
/// unknown.
fn unresolved(v: &MergedView, s: &ScopeNode) -> Vec<String> {
    let mut out = Vec::new();
    for sc in v.scopes.iter().filter(|x| s.contains(&x.path)) {
        out.extend(sc.unresolved.iter().cloned());
        out.extend(
            sc.unstated_endpoints
                .iter()
                .map(|n| format!("{n} (endpoints not stated)")),
        );
    }
    for u in &v.uses {
        if s.contains(&u.owner) && u.endpoint.contains("$(") {
            out.push(u.endpoint.clone());
        }
    }
    out.sort();
    out.dedup();
    out
}

/// One finding of [`findings_merged`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub rule: &'static str,
    pub at: String,
    pub message: String,
}

/// Every visibility finding of `m` (register K55), sorted and without
/// duplicates: [`findings_merged`] over [`view_of`] `m`.
pub fn findings(m: &Manifest) -> Vec<Finding> {
    findings_merged(&view_of(m))
}

/// Every name of the view, sorted and without duplicates.
fn names_of(ix: &MergedView) -> Vec<(Kind, String)> {
    let mut names: Vec<(Kind, String)> = ix
        .decls
        .iter()
        .map(|d| (d.kind, d.fqn.clone()))
        .chain(ix.uses.iter().map(|u| (u.kind, u.fqn.clone())))
        .collect();
    names.sort();
    names.dedup();
    names
}

/// Whether a declaration or an endpoint of the name lies in `s`'s subtree.
fn inside(ix: &MergedView, s: &ScopeNode, kind: Kind, fqn: &str) -> bool {
    ix.decls
        .iter()
        .any(|d| d.kind == kind && d.fqn == fqn && s.contains(&d.scope))
        || ix
            .uses
            .iter()
            .any(|u| u.kind == kind && u.fqn == fqn && s.contains(&u.owner))
}

/// Every visibility finding of a merged view (register K55, rlm #133),
/// sorted and without duplicates. The one judgment: [`findings`] calls it
/// for one manifest, a realizer for its merged launch tree.
pub fn findings_merged(ix: &MergedView) -> Vec<Finding> {
    let mut out = Vec::new();
    let inside = |s: &ScopeNode, kind: Kind, fqn: &str| inside(ix, s, kind, fqn);
    let names = names_of(ix);

    // Closed scopes: every use from outside is exported on its side.
    for s in &ix.scopes {
        let Some(e) = &s.exports else {
            continue;
        };
        for (kind, fqn) in names.iter().filter(|(k, f)| inside(s, *k, f)) {
            for u in ix
                .uses
                .iter()
                .filter(|u| u.kind == *kind && &u.fqn == fqn && !s.contains(&u.owner))
            {
                if !exported(s, e, *kind, u.side, fqn) {
                    let (_, list) = export_list(e, *kind, u.side);
                    out.push(Finding {
                        rule: "export-violated",
                        at: u.at.clone(),
                        message: format!(
                            "{} '{}' outside {} uses {} '{fqn}' declared inside it, which \
                             is closed and does not list it in `{list}`: export it there, or \
                             move the endpoint inside the scope",
                            side_word(*kind, u.side),
                            u.endpoint,
                            s.label(),
                            kind.word(),
                        ),
                    });
                }
            }
        }
    }
    // `visibility: private`: no use from outside the declaring scope.
    for d in ix
        .decls
        .iter()
        .filter(|d| d.visibility == Some(Visibility::Private))
    {
        let s = ix
            .scopes
            .iter()
            .find(|s| s.path == d.scope)
            .expect("its scope");
        for u in ix
            .uses
            .iter()
            .filter(|u| u.kind == d.kind && u.fqn == d.fqn && !s.contains(&u.owner))
        {
            out.push(Finding {
                rule: "export-violated",
                at: u.at.clone(),
                message: format!(
                    "{} '{}' outside {} uses topic '{}', which is `visibility: private` \
                     there: make it public, or move the endpoint inside the scope",
                    side_word(d.kind, u.side),
                    u.endpoint,
                    s.label(),
                    d.fqn,
                ),
            });
        }
    }
    // `external:` must be exported by every closed scope around it, and a
    // private topic has no outside to come from.
    for d in ix.decls.iter().filter(|d| !d.external.is_empty()) {
        if d.visibility == Some(Visibility::Private) {
            out.push(Finding {
                rule: "external-not-exported",
                at: d.at.clone(),
                message: format!(
                    "{} '{}' is `visibility: private` and marked `external:`: an external \
                     side lies outside every scope, so the contract contradicts itself",
                    d.kind.word(),
                    d.fqn
                ),
            });
        }
        for s in ix.scopes.iter().filter(|s| s.contains(&d.scope)) {
            let Some(e) = &s.exports else {
                continue;
            };
            for side in &d.external {
                if !exported(s, e, d.kind, *side, &d.fqn) {
                    let (_, list) = export_list(e, d.kind, *side);
                    out.push(Finding {
                        rule: "external-not-exported",
                        at: d.at.clone(),
                        message: format!(
                            "{} '{}' has an external {}, but {} is closed and does not list \
                             it in `{list}`: an external side lies outside the scope, so the \
                             contract contradicts itself. Export it there",
                            d.kind.word(),
                            d.fqn,
                            side_word(d.kind, *side),
                            s.label(),
                        ),
                    });
                }
            }
        }
    }
    // One form per topic.
    for d in ix.decls.iter().filter(|d| d.visibility.is_some()) {
        let s = ix
            .scopes
            .iter()
            .find(|s| s.path == d.scope)
            .expect("its scope");
        if s.exports.is_some() {
            out.push(Finding {
                rule: "visibility-and-exports",
                at: format!("{}.visibility", d.at),
                message: format!(
                    "topic '{}' states `visibility`, and {} has an `exports:` block that \
                     already governs it: use one form. Delete `visibility` and list the \
                     topic in `exports:` if it is meant to be used from outside",
                    d.fqn,
                    s.label()
                ),
            });
        }
    }
    // A non-public name whose endpoints cannot all be named.
    for s in &ix.scopes {
        let private: Vec<&NameDecl> = ix
            .decls
            .iter()
            .filter(|d| d.scope == s.path && d.visibility == Some(Visibility::Private))
            .collect();
        let closed: Vec<(Kind, String)> = match &s.exports {
            Some(e) => names
                .iter()
                .filter(|(k, f)| {
                    inside(s, *k, f)
                        && !(exported(s, e, *k, Side::Producer, f)
                            && exported(s, e, *k, Side::Consumer, f))
                })
                .cloned()
                .collect(),
            None => Vec::new(),
        };
        if private.is_empty() && closed.is_empty() {
            continue;
        }
        let unknown = unresolved(ix, s);
        if unknown.is_empty() {
            continue;
        }
        let mut hit: Vec<(Kind, String)> =
            private.iter().map(|d| (d.kind, d.fqn.clone())).collect();
        hit.extend(closed);
        hit.sort();
        hit.dedup();
        for (kind, fqn) in hit {
            out.push(Finding {
                rule: "closure-unknown",
                at: format!("{}exports", s.at),
                message: format!(
                    "{} '{fqn}' is not public in {}, but whether every endpoint lies inside \
                     cannot be said while these names are unresolved: {}. It is treated as \
                     open, never as closed",
                    kind.word(),
                    s.label(),
                    unknown.join(", ")
                ),
            });
        }
    }
    // An export nothing outside this manifest uses. The root's outside is
    // other trees, which one manifest cannot see: only an include is judged.
    for s in ix.scopes.iter().filter(|s| !s.path.is_empty()) {
        let Some(e) = &s.exports else {
            continue;
        };
        let ns = &s.namespace;
        for kind in [Kind::Topic, Kind::Service, Kind::Action] {
            for side in [Side::Consumer, Side::Producer] {
                let (list, key) = export_list(e, kind, side);
                for n in list {
                    let fqn = resolve_name(n, ns);
                    let message = if !inside(s, kind, &fqn) {
                        format!(
                            "`{key}` lists '{n}', but no {} '{fqn}' is declared inside {}",
                            kind.word(),
                            s.label()
                        )
                    } else if !ix.uses.iter().any(|u| {
                        u.kind == kind && u.fqn == fqn && u.side == side && !s.contains(&u.owner)
                    }) {
                        format!(
                            "`{key}` lists {} '{fqn}', and no {} outside {} uses it in this \
                             contract",
                            kind.word(),
                            side_word(kind, side),
                            s.label()
                        )
                    } else {
                        continue;
                    };
                    out.push(Finding {
                        rule: "export-unused",
                        at: format!("{}{key}", s.at),
                        message,
                    });
                }
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Whether every endpoint of a non-public name is known to lie inside its
/// scope: what a model's `closed` records (register K55).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClosureFact {
    /// Known: `true` when every endpoint lies inside, `false` when one lies
    /// outside (an `export-violated` finding says which).
    Known(bool),
    /// Unknown, with what makes it so: unresolved names and nodes whose
    /// endpoints are not stated. Never treated as closed.
    Unknown(Vec<String>),
}

/// What a model records for one name (register K55): `visibility`, the path
/// of the widest scope that may hold its endpoints (`None`: public), and
/// `closed`, present exactly when it is not public.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WiringFact {
    pub visibility: Option<Vec<String>>,
    pub closed: Option<ClosureFact>,
}

/// The model's `visibility` and `closed` for every name of the view, from
/// the same reading [`findings_merged`] judges (rlm #133), so a realizer
/// fills its model without deriving either itself.
///
/// A scope restricts a name declared in its subtree when the name is
/// `visibility: private` there, or the scope is closed and exports the name
/// on NEITHER side: an export on either side admits an endpoint outside, so
/// such a name is public as far as the wire is concerned. Every endpoint has
/// to lie in every restricting scope, so the name's scope is the deepest
/// restricting one. Its closure is unknown while anything in that scope's
/// subtree is unresolved or has unstated endpoints, else known: closed
/// exactly when every endpoint lies inside.
pub fn wiring_facts(ix: &MergedView) -> std::collections::BTreeMap<(Kind, String), WiringFact> {
    let mut out = std::collections::BTreeMap::new();
    for (kind, fqn) in names_of(ix) {
        let mut scope: Option<&ScopeNode> = None;
        for s in &ix.scopes {
            let private = ix.decls.iter().any(|d| {
                d.kind == kind
                    && d.fqn == fqn
                    && d.scope == s.path
                    && d.visibility == Some(Visibility::Private)
            });
            let closed = s.exports.as_ref().is_some_and(|e| {
                inside(ix, s, kind, &fqn)
                    && !exported(s, e, kind, Side::Producer, &fqn)
                    && !exported(s, e, kind, Side::Consumer, &fqn)
            });
            if (private || closed) && scope.is_none_or(|cur| s.path.len() > cur.path.len()) {
                scope = Some(s);
            }
        }
        let fact = match scope {
            None => WiringFact {
                visibility: None,
                closed: None,
            },
            Some(s) => {
                let unknown = unresolved(ix, s);
                let closed = if !unknown.is_empty() {
                    ClosureFact::Unknown(unknown)
                } else {
                    let all_in = ix
                        .uses
                        .iter()
                        .filter(|u| u.kind == kind && u.fqn == fqn)
                        .all(|u| s.contains(&u.owner))
                        && ix
                            .decls
                            .iter()
                            .filter(|d| d.kind == kind && d.fqn == fqn)
                            .all(|d| d.external.is_empty());
                    ClosureFact::Known(all_in)
                };
                WiringFact {
                    visibility: Some(s.path.clone()),
                    closed: Some(closed),
                }
            }
        };
        out.insert((kind, fqn), fact);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(yaml: &str) -> Vec<(&'static str, String)> {
        findings(&crate::parse_manifest_str(yaml).unwrap())
            .into_iter()
            .map(|f| (f.rule, f.at))
            .collect()
    }

    const INNER: &str = "includes:\n  per:\n    exports: { out: [objects] }\n    nodes:\n      \
        det: { pub: [objects, debug] }\n    topics:\n      objects: { type: T, pub: [det/objects] }\n      \
        debug: { type: T, pub: [det/debug] }\n";

    #[test]
    fn an_exported_topic_may_be_read_from_outside_and_an_internal_one_may_not() {
        let ok = format!(
            "{INNER}nodes:\n  fuse: {{ sub: [objects] }}\ntopics:\n  per/objects: {{ type: T, sub: [fuse/objects] }}\n"
        );
        assert!(rules(&ok).is_empty(), "{:?}", rules(&ok));
        let bad = format!(
            "{INNER}nodes:\n  fuse: {{ sub: [debug] }}\ntopics:\n  per/debug: {{ type: T, sub: [fuse/debug] }}\n"
        );
        assert_eq!(
            rules(&bad),
            [
                ("export-unused", "includes.per.exports.out".to_string()),
                ("export-violated", "topics.per/debug".to_string())
            ]
        );
        // Direction: `out` does not let the outside publish.
        let into = format!(
            "{INNER}nodes:\n  inj: {{ pub: [objects] }}\ntopics:\n  per/objects: {{ type: T, pub: [inj/objects] }}\n"
        );
        assert!(rules(&into).contains(&("export-violated", "topics.per/objects".to_string())));
    }

    #[test]
    fn a_private_topic_has_no_outside_consumer_and_carries_one_form() {
        let y = "includes:\n  a:\n    nodes:\n      p: { pub: [t] }\n    topics:\n      \
                 t: { type: T, pub: [p/t], visibility: private }\nnodes:\n  s: { sub: [t] }\n\
                 topics:\n  a/t: { type: T, sub: [s/t] }\n";
        assert_eq!(rules(y), [("export-violated", "topics.a/t".to_string())]);
        let both = "exports: {}\ntopics:\n  t: { type: T, visibility: public }\n";
        assert_eq!(
            rules(both),
            [("visibility-and-exports", "topics.t.visibility".to_string())]
        );
    }

    #[test]
    fn an_external_side_must_be_exported() {
        let y = "exports: { out: [t] }\ntopics:\n  t: { type: T, external: pub }\n";
        assert_eq!(
            rules(y),
            [("external-not-exported", "topics.t".to_string())]
        );
        let ok = "exports: { in: [t] }\ntopics:\n  t: { type: T, external: pub }\n";
        assert!(rules(ok).is_empty());
    }

    #[test]
    fn an_unresolved_name_makes_closure_unknown() {
        let y = "exports: {}\nnodes:\n  p: { pub: [t] }\ntopics:\n  t: { type: T, pub: [p/t] }\n  \
                 \"$(var ns)/x\": { type: T }\n";
        assert!(rules(y).iter().any(|(r, _)| *r == "closure-unknown"));
    }

    /// rlm #133: a merged tree. `per` (one file) is closed and exports only
    /// `/per/objects` outward; `per/sub` (another file) and `fus` (a third)
    /// hold endpoints under it and beside it.
    fn merged() -> MergedView {
        let node = |path: &[&str], exports: Option<ExportsDecl>| ScopeNode {
            path: path.iter().map(|p| p.to_string()).collect(),
            namespace: format!("/{}", path.join("/")),
            at: format!("{}:", path.join("/")),
            exports,
            ..Default::default()
        };
        let exports = ExportsDecl {
            out: vec!["objects".into()],
            ..Default::default()
        };
        let use_ = |fqn: &str, side, owner: &[&str], ep: &str| NameUse {
            kind: Kind::Topic,
            fqn: fqn.into(),
            side,
            owner: owner.iter().map(|p| p.to_string()).collect(),
            endpoint: ep.into(),
            at: format!("{}:{ep}", owner.join("/")),
        };
        let decl = |fqn: &str, scope: &[&str]| NameDecl {
            kind: Kind::Topic,
            fqn: fqn.into(),
            scope: scope.iter().map(|p| p.to_string()).collect(),
            at: format!("{}:topics.{fqn}", scope.join("/")),
            visibility: None,
            external: vec![],
        };
        MergedView {
            scopes: vec![
                node(&[], None),
                node(&["per"], Some(exports)),
                node(&["per", "sub"], None),
                node(&["fus"], None),
            ],
            decls: vec![decl("/per/objects", &["per"]), decl("/per/debug", &["per"])],
            uses: vec![
                use_("/per/objects", Side::Producer, &["per"], "det/objects"),
                use_("/per/debug", Side::Producer, &["per"], "det/debug"),
                // Another file, under the closed scope: inside.
                use_("/per/debug", Side::Consumer, &["per", "sub"], "viz/debug"),
                // A sibling file: outside.
                use_("/per/objects", Side::Consumer, &["fus"], "fuse/objects"),
            ],
        }
    }

    #[test]
    fn a_merged_tree_is_judged_by_the_scope_that_holds_each_endpoint() {
        let v = merged();
        // Exported outward and used from a sibling file: no finding; the
        // internal topic used from a nested file: none either.
        assert!(findings_merged(&v).is_empty(), "{:?}", findings_merged(&v));
        let facts = wiring_facts(&v);
        let debug = &facts[&(Kind::Topic, "/per/debug".to_string())];
        assert_eq!(debug.visibility, Some(vec!["per".to_string()]));
        assert_eq!(debug.closed, Some(ClosureFact::Known(true)));
        // Exported on a side: public as far as the wire is concerned.
        assert_eq!(
            facts[&(Kind::Topic, "/per/objects".to_string())],
            WiringFact {
                visibility: None,
                closed: None
            }
        );

        // The sibling file reads the internal topic: export-violated, at the
        // sibling's endpoint, and the name is known not to be closed.
        let mut bad = merged();
        bad.uses.push(NameUse {
            kind: Kind::Topic,
            fqn: "/per/debug".into(),
            side: Side::Consumer,
            owner: vec!["fus".into()],
            endpoint: "fuse/debug".into(),
            at: "fus:fuse/debug".into(),
        });
        let f = findings_merged(&bad);
        assert_eq!(
            f.iter()
                .map(|f| (f.rule, f.at.as_str()))
                .collect::<Vec<_>>(),
            [("export-violated", "fus:fuse/debug")]
        );
        assert_eq!(
            wiring_facts(&bad)[&(Kind::Topic, "/per/debug".to_string())].closed,
            Some(ClosureFact::Known(false))
        );

        // A node under the closed scope with unstated endpoints: closure is
        // unknown, reported and recorded, never closed.
        let mut unstated = merged();
        unstated.scopes[2].unstated_endpoints = vec!["/per/sub/blob".into()];
        assert!(
            findings_merged(&unstated)
                .iter()
                .any(|f| f.rule == "closure-unknown" && f.message.contains("/per/sub/blob"))
        );
        assert_eq!(
            wiring_facts(&unstated)[&(Kind::Topic, "/per/debug".to_string())].closed,
            Some(ClosureFact::Unknown(vec![
                "/per/sub/blob (endpoints not stated)".to_string()
            ]))
        );
    }

    #[test]
    fn one_manifest_and_its_view_give_the_same_findings() {
        let m = crate::parse_manifest_str(&format!(
            "{INNER}nodes:\n  fuse: {{ sub: [debug] }}\ntopics:\n  per/debug: {{ type: T, sub: [fuse/debug] }}\n"
        ))
        .unwrap();
        assert_eq!(findings(&m), findings_merged(&view_of(&m)));
        let facts = wiring_facts(&view_of(&m));
        assert_eq!(
            facts[&(Kind::Topic, "/per/debug".to_string())].closed,
            Some(ClosureFact::Known(false))
        );
    }
}
