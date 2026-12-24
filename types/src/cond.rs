//! Condition evaluator for `if:` and `unless:` fields.
//!
//! Supports two forms:
//! - **Boolean**: bare string → `"true"` means true, anything else false
//! - **Expression**: `value == value`, `value != value`, `and`, `or`, parentheses
//!
//! All comparisons are string equality. Mirrors ROS 2 launch XML `if=`/`unless=`.

/// A condition that cannot be evaluated: it still holds a substitution.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CondError {
    /// Each `(path, text)` still holds `$(` (since v0.3.66). Evaluating the
    /// text would read `$(var main)` as a bare word, which is not `true`, so
    /// an `if:` would drop its entity in silence. The caller skipped
    /// [`crate::substitute_manifest`], or ran it with too few arguments.
    #[error(
        "{} still hold(s) a substitution, so it cannot be evaluated; substitute the contract's arguments first: {}",
        if conditions.len() == 1 { "a condition" } else { "conditions" },
        conditions.iter().map(|(p, t)| if p.is_empty() { format!("`{t}`") } else { format!("{p}: `{t}`") }).collect::<Vec<_>>().join(", ")
    )]
    Unsubstituted { conditions: Vec<(String, String)> },
}

/// Evaluate a condition expression, after its `$(var …)` were substituted.
///
/// Boolean form: a bare string (no operator) is compared to `"true"`.
/// Expression form: supports `==`, `!=`, `and`, `or`, parentheses. A text
/// outside the expression language is true exactly when it is `true`.
/// The grammar is `docs/design/lexical.md` section 3.6.
///
/// # Errors
///
/// A text that still holds `$(` has no truth value yet
/// ([`CondError::Unsubstituted`]); it is never read as false.
pub fn evaluate(expr: &str) -> Result<bool, CondError> {
    if expr.contains("$(") {
        return Err(CondError::Unsubstituted {
            conditions: vec![(String::new(), expr.to_string())],
        });
    }
    Ok(evaluate_substituted(expr))
}

fn evaluate_substituted(expr: &str) -> bool {
    match parse(expr, false) {
        Parsed::Expr(c) => c.eval(&|_| None).unwrap_or(false),
        Parsed::Fallback(b) => b,
    }
}

/// The names of the launch arguments a condition reads, `$(var <name>)`, in
/// order of appearance.
pub fn read_args(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find("$(var ") {
        let after = &rest[i + 6..];
        let Some(end) = after.find(')') else { break };
        out.push(&after[..end]);
        rest = &after[end + 1..];
    }
    out
}

/// Every `if:` and `unless:` a manifest states, as `(path, text)`: the
/// entities [`filter_manifest`] judges, in the same places, the bodies of its
/// inline includes included.
pub fn conditions(m: &crate::Manifest) -> Vec<(String, String)> {
    let mut out = scope_conditions(m);
    // An inline include is a nested scope (`<group>`): its conditions are
    // judged with the outer ones (see `filter_manifest`).
    for (k, inc) in &m.includes {
        let crate::types::IncludeKind::Inline(inner) = &inc.kind;
        out.extend(
            conditions(inner)
                .into_iter()
                .map(|(p, t)| (format!("includes.{k}.{p}"), t)),
        );
    }
    out
}

/// [`conditions`] of this scope alone: an include's own condition, not its
/// body's.
pub fn scope_conditions(m: &crate::Manifest) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut add = |path: String, i: &Option<String>, u: &Option<String>| {
        if let Some(t) = i {
            out.push((format!("{path}.if"), t.clone()));
        }
        if let Some(t) = u {
            out.push((format!("{path}.unless"), t.clone()));
        }
    };
    for (n, node) in &m.nodes {
        add(
            format!("nodes.{n}"),
            &node.if_condition,
            &node.unless_condition,
        );
        for (kind, eps) in [
            ("pub", &node.publishers),
            ("sub", &node.subscribers),
            ("cli", &node.cli),
        ] {
            for (e, p) in eps {
                add(
                    format!("nodes.{n}.{kind}.{e}"),
                    &p.if_condition,
                    &p.unless_condition,
                );
            }
        }
        for (e, p) in &node.srv {
            add(
                format!("nodes.{n}.srv.{e}"),
                &p.if_condition,
                &p.unless_condition,
            );
        }
        for (k, p) in &node.paths {
            add(
                format!("nodes.{n}.paths.{k}"),
                &p.if_condition,
                &p.unless_condition,
            );
        }
    }
    for (k, t) in &m.topics {
        add(format!("topics.{k}"), &t.if_condition, &t.unless_condition);
    }
    for (k, t) in &m.services {
        add(
            format!("services.{k}"),
            &t.if_condition,
            &t.unless_condition,
        );
    }
    for (k, t) in &m.actions {
        add(format!("actions.{k}"), &t.if_condition, &t.unless_condition);
    }
    for (k, t) in &m.paths {
        add(
            format!("event_chains.{k}"),
            &t.if_condition,
            &t.unless_condition,
        );
    }
    for (k, t) in &m.includes {
        add(
            format!("includes.{k}"),
            &t.if_condition,
            &t.unless_condition,
        );
    }
    out
}

/// One side of a comparison, or a value standing alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operand {
    /// A bare word or a quoted string, quotes removed.
    Text(String),
    /// `$(var <name>)` standing as a whole value: the launch configuration
    /// `<name>`, read before substitution ([`parse`] with `vars`).
    Var(String),
}

/// A condition in the expression language of `lexical.md` section 3.6.
/// `and` binds tighter than `or`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cond {
    Or(Box<Cond>, Box<Cond>),
    And(Box<Cond>, Box<Cond>),
    /// `lhs == rhs` (`equal`) or `lhs != rhs`: string equality.
    Compare {
        lhs: Operand,
        rhs: Operand,
        equal: bool,
    },
    /// A value alone: true exactly when it is `true`.
    Truth(Operand),
}

impl Cond {
    /// The truth value, reading each `$(var)` through `var`; `None` when a
    /// variable has no value.
    pub fn eval(&self, var: &dyn Fn(&str) -> Option<String>) -> Option<bool> {
        let text = |o: &Operand| match o {
            Operand::Text(t) => Some(t.clone()),
            Operand::Var(n) => var(n),
        };
        Some(match self {
            Cond::Or(a, b) => a.eval(var)? || b.eval(var)?,
            Cond::And(a, b) => a.eval(var)? && b.eval(var)?,
            Cond::Compare { lhs, rhs, equal } => (text(lhs)? == text(rhs)?) == *equal,
            Cond::Truth(o) => text(o)? == "true",
        })
    }
}

/// What a condition's text is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parsed {
    /// The whole text, trimmed, is an expression.
    Expr(Cond),
    /// It is not (an empty text included): its truth value is whether the
    /// trimmed text is `true`.
    Fallback(bool),
}

/// Parse a condition. With `vars`, a `$(var <name>)` standing as a whole
/// value is an [`Operand::Var`], so the text can be read before
/// substitution, as the `satisfiability` rule does; without, `$` is not a
/// word character, as for [`evaluate`], which reads substituted text.
pub fn parse(text: &str, vars: bool) -> Parsed {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Parsed::Fallback(false);
    }
    match parse_or(trimmed, vars) {
        Some((c, rest)) if rest.trim().is_empty() => Parsed::Expr(c),
        _ => Parsed::Fallback(trimmed == "true"),
    }
}

/// Check if an entity should be included based on its `if:` and `unless:` conditions.
///
/// Returns `true` if the entity should be kept.
///
/// # Errors
///
/// A condition that still holds `$(` ([`evaluate`]).
pub fn should_include(if_cond: Option<&str>, unless_cond: Option<&str>) -> Result<bool, CondError> {
    for c in [if_cond, unless_cond].into_iter().flatten() {
        evaluate(c)?;
    }
    Ok(keep(if_cond, unless_cond))
}

fn keep(if_cond: Option<&str>, unless_cond: Option<&str>) -> bool {
    !if_cond.is_some_and(|e| !evaluate_substituted(e))
        && !unless_cond.is_some_and(evaluate_substituted)
}

/// Filter a manifest in place, removing entities where conditions are false.
///
/// # Errors
///
/// Every condition that still holds `$(`, before anything is removed
/// ([`CondError::Unsubstituted`]): run [`crate::substitute_manifest`] first.
pub fn filter_manifest(manifest: &mut crate::Manifest) -> Result<(), CondError> {
    let left: Vec<(String, String)> = conditions(manifest)
        .into_iter()
        .filter(|(_, t)| t.contains("$("))
        .collect();
    if !left.is_empty() {
        return Err(CondError::Unsubstituted { conditions: left });
    }
    // Collect conditional node names BEFORE filtering — used by cleanup
    // to infer which refs are optional (their node had a condition).
    //
    // An include is collected into the same set (issue #0043). A topic names
    // a child scope's group as `include_name/group_name`, which is the same
    // `owner/member` shape a node endpoint ref has, so a ref into an include
    // that a condition removed has to be dropped for exactly the reason a ref
    // into a removed node is — and a ref into an UNCONDITIONAL missing one
    // has to survive for exactly the reason that one does, or the cleanup
    // starts hiding typos.
    let mut conditional_nodes: std::collections::HashSet<String> = manifest
        .nodes
        .iter()
        .filter(|(_, node)| node.if_condition.is_some() || node.unless_condition.is_some())
        .map(|(name, _)| name.clone())
        .collect();
    conditional_nodes.extend(
        manifest
            .includes
            .iter()
            .filter(|(_, inc)| inc.if_condition.is_some() || inc.unless_condition.is_some())
            .map(|(name, _)| name.clone()),
    );

    // What each retain removes is recorded (v0.3.53): an item a condition
    // drops is not declared in this launch configuration, so a consumer
    // reads no value under it and judges no deviation that names it.
    let mut undeclared: Vec<String> = Vec::new();
    let mut gone = |section: &str, name: &str, keep: bool| {
        if !keep {
            undeclared.push(format!("{section}.{name}"));
        }
        keep
    };
    manifest.nodes.retain(|k, node| {
        gone(
            "nodes",
            k,
            keep(
                node.if_condition.as_deref(),
                node.unless_condition.as_deref(),
            ),
        )
    });
    manifest.topics.retain(|k, topic| {
        gone(
            "topics",
            k,
            keep(
                topic.if_condition.as_deref(),
                topic.unless_condition.as_deref(),
            ),
        )
    });
    manifest.services.retain(|k, svc| {
        gone(
            "services",
            k,
            keep(svc.if_condition.as_deref(), svc.unless_condition.as_deref()),
        )
    });
    manifest.actions.retain(|k, act| {
        gone(
            "actions",
            k,
            keep(act.if_condition.as_deref(), act.unless_condition.as_deref()),
        )
    });
    manifest.paths.retain(|k, path| {
        gone(
            "event_chains",
            k,
            keep(
                path.if_condition.as_deref(),
                path.unless_condition.as_deref(),
            ),
        )
    });
    manifest.includes.retain(|k, inc| {
        gone(
            "includes",
            k,
            keep(inc.if_condition.as_deref(), inc.unless_condition.as_deref()),
        )
    });

    // Filter node-level paths too
    for (n, node) in manifest.nodes.iter_mut() {
        node.paths.retain(|k, path| {
            gone(
                &format!("nodes.{n}.paths"),
                k,
                keep(
                    path.if_condition.as_deref(),
                    path.unless_condition.as_deref(),
                ),
            )
        });
    }

    // Endpoints (since v0.3.59, autoware-contract #85): one the code creates
    // only under some launch arguments is not declared where its condition
    // is false. The `node/endpoint` references to it go with it (below).
    let mut dropped_endpoints: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (n, node) in manifest.nodes.iter_mut() {
        for (kind, eps) in [
            ("pub", &mut node.publishers),
            ("sub", &mut node.subscribers),
            ("cli", &mut node.cli),
        ] {
            eps.retain(|e, p| {
                let keep = keep(p.if_condition.as_deref(), p.unless_condition.as_deref());
                if !keep {
                    dropped_endpoints.insert(format!("{n}/{e}"));
                }
                gone(&format!("nodes.{n}.{kind}"), e, keep)
            });
            for p in eps.values_mut() {
                p.if_condition = None;
                p.unless_condition = None;
            }
        }
        node.srv.retain(|e, p| {
            let keep = keep(p.if_condition.as_deref(), p.unless_condition.as_deref());
            if !keep {
                dropped_endpoints.insert(format!("{n}/{e}"));
            }
            gone(&format!("nodes.{n}.srv"), e, keep)
        });
        for p in node.srv.values_mut() {
            p.if_condition = None;
            p.unless_condition = None;
        }
        // The node's own paths lose the dropped endpoints (since v0.3.60): a
        // path reads, outputs and is triggered only by what the node creates.
        // A path whose every trigger input is gone can never run, so it is
        // not declared either; a path that loses only some keeps the rest.
        let prefix = format!("{n}/");
        let mine: std::collections::HashSet<&str> = dropped_endpoints
            .iter()
            .filter_map(|d| d.strip_prefix(&prefix))
            .filter(|e| !e.contains('/'))
            .collect();
        if !mine.is_empty() {
            node.paths.retain(|k, path| {
                path.reads.retain(|e| !mine.contains(e.as_str()));
                path.selects.retain(|e, _| !mine.contains(e.as_str()));
                for sel in path.selects.values_mut() {
                    sel.retain(|e| !mine.contains(e.as_str()));
                }
                path.output.retain(|e| !mine.contains(e.as_str()));
                let mut keep = true;
                if let Some(crate::Trigger::Input(eps)) = path.trigger.as_mut() {
                    let before = eps.len();
                    eps.retain(|e| !mine.contains(e.as_str()));
                    keep = before == 0 || !eps.is_empty();
                }
                gone(&format!("nodes.{n}.paths"), k, keep)
            });
        }
    }
    if !dropped_endpoints.is_empty() {
        let drop = |v: &mut Vec<String>| {
            let before = v.len();
            v.retain(|r| !dropped_endpoints.contains(r));
            before != v.len()
        };
        // An entity left with no endpoint by the drop, and no external side,
        // is not declared either (an entity written bare stays, as below).
        let mut emptied: Vec<String> = Vec::new();
        for (k, t) in manifest.topics.iter_mut() {
            let hit = drop(&mut t.publishers) | drop(&mut t.subscribers);
            if hit && t.publishers.is_empty() && t.subscribers.is_empty() && t.external.is_none() {
                emptied.push(k.clone());
            }
        }
        manifest
            .topics
            .retain(|k, _| gone("topics", k, !emptied.contains(k)));
        emptied.clear();
        for (k, s) in manifest.services.iter_mut() {
            let hit = drop(&mut s.server) | drop(&mut s.client);
            if hit && s.server.is_empty() && s.client.is_empty() && s.external.is_none() {
                emptied.push(k.clone());
            }
        }
        manifest
            .services
            .retain(|k, _| gone("services", k, !emptied.contains(k)));
        emptied.clear();
        for (k, a) in manifest.actions.iter_mut() {
            let hit = drop(&mut a.server) | drop(&mut a.client);
            if hit && a.server.is_empty() && a.client.is_empty() && a.external.is_none() {
                emptied.push(k.clone());
            }
        }
        manifest
            .actions
            .retain(|k, _| gone("actions", k, !emptied.contains(k)));
    }

    // Clear conditions on surviving entities — they've been evaluated
    for node in manifest.nodes.values_mut() {
        node.if_condition = None;
        node.unless_condition = None;
        for path in node.paths.values_mut() {
            path.if_condition = None;
            path.unless_condition = None;
        }
    }
    for topic in manifest.topics.values_mut() {
        topic.if_condition = None;
        topic.unless_condition = None;
    }
    for svc in manifest.services.values_mut() {
        svc.if_condition = None;
        svc.unless_condition = None;
    }
    for act in manifest.actions.values_mut() {
        act.if_condition = None;
        act.unless_condition = None;
    }
    for path in manifest.paths.values_mut() {
        path.if_condition = None;
        path.unless_condition = None;
    }
    for inc in manifest.includes.values_mut() {
        inc.if_condition = None;
        inc.unless_condition = None;
    }

    // Recurse into the inline includes that survived. An inline include is a
    // nested scope -- `<group>` in the launch file -- so a condition on a node
    // INSIDE one is as real as a condition on the group, and evaluating the
    // outer while ignoring the inner would be a contract that mirrors only the
    // top level of the launch tree. Before conditional includes existed this
    // was invisible: an inner conditional node simply survived with its
    // condition still set, which is also the one place a surviving entity kept
    // one. Recursion happens AFTER the outer retain, so a dropped include is
    // never walked, and each nested manifest gets its own ref cleanup against
    // its own node set.
    for (name, inc) in manifest.includes.iter_mut() {
        let crate::types::IncludeKind::Inline(inner) = &mut inc.kind;
        filter_manifest(inner)?;
        undeclared.extend(
            inner
                .undeclared
                .iter()
                .map(|p| format!("includes.{name}.{p}")),
        );
    }
    manifest.undeclared.extend(undeclared);

    // Clean up dangling endpoint references. An entity left with no
    // endpoint because every one was a dropped node's is not declared
    // either, and is recorded the same way.
    let before: Vec<String> = section_keys(manifest);
    cleanup_dangling_refs(manifest, &conditional_nodes);
    let after: std::collections::HashSet<String> = section_keys(manifest).into_iter().collect();
    manifest
        .undeclared
        .extend(before.into_iter().filter(|k| !after.contains(k)));
    Ok(())
}

/// `topics.<t>`, `services.<s>`, `actions.<a>`: the entities the
/// dangling-ref cleanup may remove.
fn section_keys(m: &crate::Manifest) -> Vec<String> {
    let mut out: Vec<String> = m.topics.keys().map(|k| format!("topics.{k}")).collect();
    out.extend(m.services.keys().map(|k| format!("services.{k}")));
    out.extend(m.actions.keys().map(|k| format!("actions.{k}")));
    out
}

/// Remove refs to filtered-out conditional nodes (inferred as optional).
/// Refs to unconditional nodes that are missing are kept — the checker will error.
fn cleanup_dangling_refs(
    manifest: &mut crate::Manifest,
    conditional_nodes: &std::collections::HashSet<String>,
) {
    // Owners a `owner/member` ref can name: the manifest's nodes, and the
    // child scopes its `includes:` bring in (`check/src/graph.rs` wires a
    // topic to a scope vertex through exactly that spelling).
    let node_names: std::collections::HashSet<&str> = manifest
        .nodes
        .keys()
        .chain(manifest.includes.keys())
        .map(|s| s.as_str())
        .collect();

    // A topic declared with no endpoints at all (a type for a topic the
    // consumer derives from the launch tree, play_launch phase 102 E3) was
    // never emptied by this cleanup, so it is kept.
    let declared_bare: std::collections::HashSet<String> = manifest
        .topics
        .iter()
        .filter(|(_, t)| t.publishers.is_empty() && t.subscribers.is_empty())
        .map(|(k, _)| k.clone())
        .collect();
    for topic in manifest.topics.values_mut() {
        cleanup_ref_list(&mut topic.publishers, &node_names, conditional_nodes);
        cleanup_ref_list(&mut topic.subscribers, &node_names, conditional_nodes);
    }
    for svc in manifest.services.values_mut() {
        cleanup_ref_list(&mut svc.server, &node_names, conditional_nodes);
        cleanup_ref_list(&mut svc.client, &node_names, conditional_nodes);
    }
    for act in manifest.actions.values_mut() {
        cleanup_ref_list(&mut act.server, &node_names, conditional_nodes);
        cleanup_ref_list(&mut act.client, &node_names, conditional_nodes);
    }

    // Remove empty entities (both pub and sub / both server and client gone).
    // A topic that marks an external side stays: the mark is its content
    // (phase 90 G3 made `topics.<n>.external` the one place for what an
    // `external_topics:` entry said, and that entry was never dropped).
    manifest.topics.retain(|k, t| {
        !t.publishers.is_empty()
            || !t.subscribers.is_empty()
            || t.external.is_some()
            || declared_bare.contains(k)
    });
    // A service or action marking an external side stays for the same
    // reason: `external: server` with the clients in another scope is the
    // whole declaration (v0.3.45; it was dropped, so the clients elsewhere
    // read "0 servers").
    manifest
        .services
        .retain(|_, s| !s.server.is_empty() || !s.client.is_empty() || s.external.is_some());
    manifest
        .actions
        .retain(|_, a| !a.server.is_empty() || !a.client.is_empty() || a.external.is_some());
}

impl crate::Manifest {
    /// Whether the dotted path `at` lies under an item a condition removed
    /// ([`crate::Manifest::undeclared`]): the item itself or a key below it.
    pub fn undeclared_at(&self, at: &str) -> bool {
        self.undeclared.iter().any(|d| {
            at.strip_prefix(d.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        })
    }
}

/// Remove refs whose node was conditional and got filtered out (inferred optional).
/// Keep refs to unconditional nodes even if missing (checker will error — likely a typo).
fn cleanup_ref_list(
    refs: &mut Vec<String>,
    node_names: &std::collections::HashSet<&str>,
    conditional_nodes: &std::collections::HashSet<String>,
) {
    refs.retain(|r| {
        if let Some((node, _)) = r.split_once('/') {
            if node_names.contains(node) {
                // Node present — keep
                true
            } else if conditional_nodes.contains(node) {
                // Node was conditional and got filtered — drop silently
                false
            } else {
                // Node was unconditional but missing — keep (checker will error)
                true
            }
        } else {
            // No slash — not a node/endpoint ref, keep as-is
            true
        }
    });
}

// ── Expression parser ──
// Grammar (docs/design/lexical.md section 3.6):
//   or_expr  := and_expr ('or' and_expr)*
//   and_expr := atom ('and' atom)*
//   atom     := '(' or_expr ')' | value (('==' | '!=') value)?
//   value    := quoted_string | bare_word | '$(var ' name ')'   (the last with `vars`)

/// `kw` after optional whitespace, not followed by a word character.
fn keyword<'a>(input: &'a str, kw: &str) -> Option<&'a str> {
    let after = input.trim_start().strip_prefix(kw)?;
    (!after.starts_with(|c: char| c.is_alphanumeric() || c == '_')).then_some(after)
}

fn parse_or(input: &str, vars: bool) -> Option<(Cond, &str)> {
    let (mut c, mut rest) = parse_and(input, vars)?;
    while let Some(after) = keyword(rest, "or") {
        let (rhs, r) = parse_and(after, vars)?;
        c = Cond::Or(Box::new(c), Box::new(rhs));
        rest = r;
    }
    Some((c, rest))
}

fn parse_and(input: &str, vars: bool) -> Option<(Cond, &str)> {
    let (mut c, mut rest) = parse_atom(input, vars)?;
    while let Some(after) = keyword(rest, "and") {
        let (rhs, r) = parse_atom(after, vars)?;
        c = Cond::And(Box::new(c), Box::new(rhs));
        rest = r;
    }
    Some((c, rest))
}

fn parse_atom(input: &str, vars: bool) -> Option<(Cond, &str)> {
    let trimmed = input.trim_start();
    if let Some(inner) = trimmed.strip_prefix('(') {
        let (c, rest) = parse_or(inner, vars)?;
        let rest = rest.trim_start().strip_prefix(')')?;
        return Some((c, rest));
    }
    let (lhs, rest) = parse_value(trimmed, vars)?;
    let rest_trimmed = rest.trim_start();
    for (op, equal) in [("==", true), ("!=", false)] {
        if let Some(after) = rest_trimmed.strip_prefix(op) {
            let (rhs, rest2) = parse_value(after, vars)?;
            return Some((Cond::Compare { lhs, rhs, equal }, rest2));
        }
    }
    Some((Cond::Truth(lhs), rest))
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/')
}

/// A `$(var <name>)` that is the whole of `text`, as `subst::substitute_str`
/// reads one: the name is what lies between `$(var ` and the `)` (D10).
fn whole_var(text: &str) -> Option<String> {
    let inner = text.strip_prefix("$(var ")?.strip_suffix(')')?;
    crate::subst::is_config_name(inner).then(|| inner.to_string())
}

fn parse_value(input: &str, vars: bool) -> Option<(Operand, &str)> {
    let trimmed = input.trim_start();
    for q in ['\'', '"'] {
        if let Some(inner) = trimmed.strip_prefix(q) {
            let end = inner.find(q)?;
            let text = &inner[..end];
            let operand = match whole_var(text) {
                Some(name) if vars => Operand::Var(name),
                // A substitution inside a quoted value that is not the
                // whole of it has a text that depends on the value.
                _ if vars && text.contains("$(var ") => return None,
                _ => Operand::Text(text.to_string()),
            };
            return Some((operand, &inner[end + 1..]));
        }
    }
    if vars && trimmed.starts_with("$(var ") {
        let close = trimmed.find(')')?;
        let rest = &trimmed[close + 1..];
        // Adjacent word characters would join the substituted value into
        // one word with them; that text is not this operand.
        if rest.starts_with(is_word_char) {
            return None;
        }
        return Some((Operand::Var(whole_var(&trimmed[..=close])?), rest));
    }
    let end = trimmed
        .find(|c: char| !is_word_char(c))
        .unwrap_or(trimmed.len());
    if end == 0 {
        return None;
    }
    if vars && trimmed[end..].starts_with("$(var ") {
        return None;
    }
    Some((Operand::Text(trimmed[..end].to_string()), &trimmed[end..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// v0.3.53: what a condition removes is recorded by the path a
    /// diagnostic names it with, an include's under `includes.<i>.`.
    #[test]
    fn a_dropped_item_is_recorded_undeclared() {
        let mut m = crate::parse_manifest_str(
            "nodes:\n  a:\n    if: 'false'\n  b:\n    paths:\n      p: { if: 'false', output: [o] }\n    pub: { o: {} }\n\
             event_chains:\n  c: { if: 'false', output: [/x] }\n  d: { output: [/x] }\n\
             includes:\n  i:\n    nodes:\n      n: { unless: 'true' }\n\
             topics:\n  /only_a: { type: T, pub: [a/o] }\n",
        )
        .unwrap();
        filter_manifest(&mut m).unwrap();
        let mut u = m.undeclared.clone();
        u.sort();
        assert_eq!(
            u,
            [
                "event_chains.c",
                "includes.i.nodes.n",
                "nodes.a",
                "nodes.b.paths.p",
                "topics./only_a"
            ]
        );
        assert!(m.undeclared_at("event_chains.c"));
        assert!(m.undeclared_at("event_chains.c.max_latency"));
        assert!(!m.undeclared_at("event_chains.cc"));
        assert!(!m.undeclared_at("event_chains.d"));
    }

    // ── Boolean evaluation ──

    #[test]
    fn test_bool_true() {
        assert!(evaluate("true").unwrap());
    }

    #[test]
    fn test_bool_false() {
        assert!(!evaluate("false").unwrap());
    }

    #[test]
    fn test_bool_empty() {
        assert!(!evaluate("").unwrap());
    }

    #[test]
    fn test_bool_arbitrary() {
        assert!(!evaluate("yes").unwrap());
        assert!(!evaluate("1").unwrap());
    }

    // ── Comparison ──

    #[test]
    fn test_eq_true() {
        assert!(evaluate("'true' == 'true'").unwrap());
    }

    #[test]
    fn test_eq_false() {
        assert!(!evaluate("'true' == 'false'").unwrap());
    }

    #[test]
    fn test_neq() {
        assert!(evaluate("'a' != 'b'").unwrap());
        assert!(!evaluate("'a' != 'a'").unwrap());
    }

    #[test]
    fn test_bare_words() {
        assert!(evaluate("true == true").unwrap());
        assert!(!evaluate("true == false").unwrap());
    }

    // ── Compound ──

    #[test]
    fn test_and() {
        assert!(evaluate("true and true").unwrap());
        assert!(!evaluate("true and false").unwrap());
        assert!(!evaluate("false and true").unwrap());
    }

    #[test]
    fn test_or() {
        assert!(evaluate("true or false").unwrap());
        assert!(evaluate("false or true").unwrap());
        assert!(!evaluate("false or false").unwrap());
    }

    #[test]
    fn test_compound_with_comparison() {
        assert!(evaluate("'a' == 'a' and 'b' == 'b'").unwrap());
        assert!(!evaluate("'a' == 'a' and 'b' == 'c'").unwrap());
        assert!(evaluate("'a' == 'x' or 'b' == 'b'").unwrap());
    }

    #[test]
    fn test_parentheses() {
        assert!(evaluate("(true)").unwrap());
        assert!(evaluate("(true and true)").unwrap());
        assert!(evaluate("(false or true) and true").unwrap());
        assert!(!evaluate("(false or true) and false").unwrap());
    }

    // ── should_include ──

    #[test]
    fn test_include_no_conditions() {
        assert!(keep(None, None));
    }

    #[test]
    fn test_include_if_true() {
        assert!(keep(Some("true"), None));
    }

    #[test]
    fn test_include_if_false() {
        assert!(!keep(Some("false"), None));
    }

    #[test]
    fn test_include_unless_true() {
        assert!(!keep(None, Some("true")));
    }

    #[test]
    fn test_include_unless_false() {
        assert!(keep(None, Some("false")));
    }

    #[test]
    fn test_include_if_and_unless() {
        assert!(keep(Some("true"), Some("false")));
        assert!(!keep(Some("true"), Some("true")));
        assert!(!keep(Some("false"), Some("false")));
    }

    // ── filter_manifest ──

    #[test]
    fn test_filter_manifest() {
        let yaml = r#"
version: 1
nodes:
  enabled_node:
    if: "true"
    pub: [output]
  disabled_node:
    if: "false"
    pub: [output]
  unless_enabled:
    unless: "false"
    pub: [output]
  unless_disabled:
    unless: "true"
    pub: [output]
  no_condition:
    pub: [output]
topics:
  enabled_topic:
    if: "true"
    type: std_msgs/msg/String
    pub: [enabled_node/output]
  disabled_topic:
    if: "false"
    type: std_msgs/msg/String
    pub: [disabled_node/output]
"#;
        let mut m = crate::parse_manifest_str(yaml).unwrap();
        assert_eq!(m.nodes.len(), 5);
        assert_eq!(m.topics.len(), 2);

        filter_manifest(&mut m).unwrap();

        assert_eq!(m.nodes.len(), 3);
        assert!(m.nodes.contains_key("enabled_node"));
        assert!(m.nodes.contains_key("unless_enabled"));
        assert!(m.nodes.contains_key("no_condition"));
        assert!(!m.nodes.contains_key("disabled_node"));
        assert!(!m.nodes.contains_key("unless_disabled"));

        assert_eq!(m.topics.len(), 1);
        assert!(m.topics.contains_key("enabled_topic"));
    }

    // ── Optional endpoint refs (? suffix) ──

    #[test]
    fn test_conditional_ref_dropped_when_node_filtered() {
        let yaml = r#"
version: 1
nodes:
  always_node:
    pub: [output]
  conditional_node:
    if: "false"
    sub: [input]
topics:
  data:
    type: std_msgs/msg/String
    pub: [always_node/output]
    sub:
      - conditional_node/input
"#;
        let mut m = crate::parse_manifest_str(yaml).unwrap();
        filter_manifest(&mut m).unwrap();

        assert!(!m.nodes.contains_key("conditional_node"));
        // Ref to conditional node silently dropped (inferred optional)
        let subs = &m.topics["data"].subscribers;
        assert!(
            subs.is_empty(),
            "conditional ref should be dropped: {subs:?}"
        );
    }

    #[test]
    fn test_conditional_ref_kept_when_node_present() {
        let yaml = r#"
version: 1
nodes:
  always_node:
    pub: [output]
  conditional_node:
    if: "true"
    sub: [input]
topics:
  data:
    type: std_msgs/msg/String
    pub: [always_node/output]
    sub:
      - conditional_node/input
"#;
        let mut m = crate::parse_manifest_str(yaml).unwrap();
        filter_manifest(&mut m).unwrap();

        assert!(m.nodes.contains_key("conditional_node"));
        // Conditional node present — ref kept
        let subs = &m.topics["data"].subscribers;
        assert_eq!(subs, &vec!["conditional_node/input".to_string()]);
    }

    #[test]
    fn test_unconditional_ref_kept_even_when_node_missing() {
        // Ref to an unconditional node that somehow doesn't exist
        // (shouldn't happen, but ref is kept so checker can error)
        let yaml = r#"
version: 1
nodes:
  always_node:
    pub: [output]
topics:
  data:
    type: std_msgs/msg/String
    pub: [always_node/output]
    sub:
      - nonexistent_node/input
"#;
        let mut m = crate::parse_manifest_str(yaml).unwrap();
        filter_manifest(&mut m).unwrap();

        // Ref to unconditional node kept (checker will error)
        let subs = &m.topics["data"].subscribers;
        assert_eq!(subs, &vec!["nonexistent_node/input".to_string()]);
    }

    #[test]
    fn test_mixed_conditional_and_unconditional_refs() {
        let yaml = r#"
version: 1
nodes:
  required_node:
    sub: [input]
  optional_node_a:
    if: "false"
    sub: [input]
  optional_node_b:
    if: "true"
    sub: [input]
topics:
  data:
    type: std_msgs/msg/String
    pub: []
    sub:
      - required_node/input
      - optional_node_a/input
      - optional_node_b/input
"#;
        let mut m = crate::parse_manifest_str(yaml).unwrap();
        filter_manifest(&mut m).unwrap();

        let subs = &m.topics["data"].subscribers;
        assert_eq!(subs.len(), 2);
        assert_eq!(subs[0], "required_node/input"); // unconditional — kept
        assert_eq!(subs[1], "optional_node_b/input"); // conditional, node present — kept
        // optional_node_a conditional + filtered — dropped
    }

    // ── Empty entity and scope group removal ──

    #[test]
    fn test_empty_topic_removed_after_filtering() {
        let yaml = r#"
version: 1
nodes:
  opt_pub:
    if: "false"
    pub: [out]
  opt_sub:
    if: "false"
    sub: [in_data]
topics:
  gone_topic:
    type: std_msgs/msg/String
    pub: [opt_pub/out]
    sub: [opt_sub/in_data]
  half_topic:
    type: std_msgs/msg/String
    pub: [opt_pub/out]
    sub: []
"#;
        let mut m = crate::parse_manifest_str(yaml).unwrap();
        filter_manifest(&mut m).unwrap();

        // gone_topic: both sides empty → removed
        assert!(!m.topics.contains_key("gone_topic"));
        // half_topic: pub empty but sub also empty → removed
        assert!(!m.topics.contains_key("half_topic"));
    }

    /// play_launch phase 102 E3: a topic declared with only a type (the
    /// type of a topic the consumer derives from the launch tree's remaps)
    /// had no endpoint to lose, and is kept; Autoware's
    /// `/planning/scenario_planning/max_velocity` was dropped this way and
    /// its `commands` predicate read as untyped.
    #[test]
    fn a_topic_declared_with_only_a_type_is_kept() {
        let yaml = r#"
version: 1
nodes:
  opt_pub:
    if: "false"
    pub: [out]
topics:
  typed_only:
    type: std_msgs/msg/Bool
  gone_topic:
    type: std_msgs/msg/String
    pub: [opt_pub/out]
"#;
        let mut m = crate::parse_manifest_str(yaml).unwrap();
        filter_manifest(&mut m).unwrap();
        assert!(m.topics.contains_key("typed_only"));
        assert!(!m.topics.contains_key("gone_topic"));
    }

    // ── Conditional includes (issue #0043) ──

    /// K47: a condition still holding `$(` has no truth value. Evaluating it
    /// is an error, never false, and `filter_manifest` removes nothing.
    #[test]
    fn a_leftover_substitution_is_an_error_not_false() {
        assert!(matches!(
            evaluate("$(var main)"),
            Err(CondError::Unsubstituted { .. })
        ));
        assert!(should_include(Some("$(var main)"), None).is_err());
        let yaml = "args:\n  main: { type: bool }\nnodes:\n  clu:\n    if: $(var main)\n    pub: [out]\n\
                    includes:\n  g:\n    nodes:\n      inner: { unless: $(var main) }\n";
        let mut m = crate::parse::parse_manifest_str(yaml).unwrap();
        let e = filter_manifest(&mut m).unwrap_err();
        let CondError::Unsubstituted { conditions } = &e;
        let paths: Vec<&str> = conditions.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(
            paths,
            ["nodes.clu.if", "includes.g.nodes.inner.unless"],
            "{e}"
        );
        assert!(m.nodes.contains_key("clu"), "nothing is removed");
    }

    /// K47: `substitute_manifest` reaches an inline include's body, so its
    /// conditions are judged with the launch's value, not dropped.
    #[test]
    fn an_inline_include_is_substituted_with_the_scope_arguments() {
        let yaml = "args:\n  main: { type: bool }\nincludes:\n  g:\n    if: $(var main)\n    nodes:\n      inner: { if: $(var main) }\n";
        let m = crate::parse::parse_manifest_str(yaml).unwrap();
        let args = std::collections::HashMap::from([("main".to_string(), "true".to_string())]);
        let mut s = crate::substitute_manifest(&m, &args).unwrap();
        filter_manifest(&mut s).unwrap();
        let inner = s.includes["g"].inline().expect("the include is kept");
        assert!(inner.nodes.contains_key("inner"));
    }

    /// K47: the parser refuses a condition reading an undeclared argument; an
    /// inline include may read the arguments of the scope around it.
    #[test]
    fn a_condition_reads_only_declared_arguments() {
        let e = crate::parse::parse_manifest_str("nodes:\n  clu:\n    if: $(var main)\n")
            .unwrap_err()
            .to_string();
        assert!(
            e.contains("nodes.clu.if") && e.contains("`main`") && e.contains("args:"),
            "{e}"
        );
        crate::parse::parse_manifest_str(
            "args:\n  main:\nincludes:\n  g:\n    nodes:\n      inner: { if: $(var main) == 'x' }\n",
        )
        .expect("an inline include reads the outer arguments");
    }

    #[test]
    fn test_conditions_inside_an_inline_include_are_evaluated() {
        // An inline include is a nested scope — `<group>` in the launch file —
        // so a condition on a node INSIDE one is as real as a condition on the
        // group itself. Before the recursion this node survived with its
        // condition still set, which made it the one surviving entity in a
        // filtered manifest that kept one.
        let yaml = r#"
version: 1
includes:
  sensors:
    if: "true"
    nodes:
      lidar_driver:
        if: "false"
        pub:
          scan: {}
      camera_driver:
        if: "true"
        pub:
          image: {}
"#;
        let mut m = crate::parse::parse_manifest_str(yaml).unwrap();
        crate::cond::filter_manifest(&mut m).unwrap();

        let inner = m.includes["sensors"].inline().expect("inline include");
        assert!(
            !inner.nodes.contains_key("lidar_driver"),
            "a false node inside an inline include must be dropped, got {:?}",
            inner.nodes.keys().collect::<Vec<_>>()
        );
        assert!(inner.nodes.contains_key("camera_driver"));
        assert!(
            inner.nodes["camera_driver"].if_condition.is_none(),
            "a surviving nested node must have its condition cleared, like every other survivor"
        );
    }

    #[test]
    fn test_conditional_include_dropped_and_refs_cleaned() {
        // Both spellings of a false condition, and a topic wired into each.
        let yaml = r#"
version: 1
nodes:
  always_node:
    pub: [output]
    sub: [feedback]
includes:
  perception:
    if: "false"
    nodes:
      lidar:
        sub: [points_in]
  planning:
    unless: "true"
    nodes:
      planner:
        pub: [route]
topics:
  data:
    type: std_msgs/msg/String
    pub: [always_node/output]
    sub:
      - perception/points_in
  feedback:
    type: std_msgs/msg/String
    pub: [planning/route_out]
    sub: [always_node/feedback]
"#;
        let mut m = crate::parse_manifest_str(yaml).unwrap();
        assert_eq!(m.includes.len(), 2);

        filter_manifest(&mut m).unwrap();

        assert!(m.includes.is_empty(), "both includes are false");
        // The ref into the dropped external include is gone; the topic keeps
        // its publisher, so it survives with no subscriber.
        assert!(
            m.topics["data"].subscribers.is_empty(),
            "ref into a dropped include should be cleaned up: {:?}",
            m.topics["data"].subscribers
        );
        // The ref into the dropped inline include is gone, but the topic keeps
        // its other side, so it survives with no publisher.
        assert!(m.topics["feedback"].publishers.is_empty());
        assert_eq!(
            m.topics["feedback"].subscribers,
            vec!["always_node/feedback".to_string()]
        );
    }

    #[test]
    fn test_true_include_survives_with_condition_cleared() {
        let yaml = r#"
version: 1
nodes:
  always_node:
    pub: [output]
includes:
  perception:
    if: "true"
    nodes:
      lidar:
        sub: [points_in]
  planning:
    unless: "false"
    nodes:
      planner:
        pub: [route]
topics:
  data:
    type: std_msgs/msg/String
    pub: [always_node/output]
    sub:
      - perception/points_in
"#;
        let mut m = crate::parse_manifest_str(yaml).unwrap();
        filter_manifest(&mut m).unwrap();

        assert_eq!(m.includes.len(), 2);
        for (name, inc) in &m.includes {
            assert!(
                inc.if_condition.is_none() && inc.unless_condition.is_none(),
                "condition on surviving include {name} should be cleared"
            );
        }
        assert!(m.includes["perception"].inline().is_some());
        assert!(m.includes["planning"].inline().is_some());
        // Ref into a surviving include is kept.
        assert_eq!(
            m.topics["data"].subscribers,
            vec!["perception/points_in".to_string()]
        );
    }

    /// Phase 90 G3: a topic with no endpoints that marks an external side is
    /// kept, as the `external_topics:` entry it replaces always was. Since
    /// v0.3.14 one with neither is kept too: it states a type, and only a
    /// topic the cleanup emptied is dropped (`a_topic_declared_with_only_a_type_is_kept`).
    #[test]
    fn test_an_external_topic_without_endpoints_is_kept() {
        let yaml = r#"
version: 1
topics:
  /sensing/points:
    type: std_msgs/msg/String
    external: pub
  /unused:
    type: std_msgs/msg/String
"#;
        let mut m = crate::parse_manifest_str(yaml).unwrap();
        filter_manifest(&mut m).unwrap();
        assert!(m.topics.contains_key("/sensing/points"));
        assert!(m.topics.contains_key("/unused"));
    }

    /// A service or action with no endpoints that marks an external side is
    /// kept, as a topic is: `external: server` in the scope that owns the
    /// boundary, with the clients declared in other scopes.
    #[test]
    fn test_an_external_service_or_action_without_endpoints_is_kept() {
        let yaml = r#"
version: 1
services:
  /control/control_mode_request:
    type: std_srvs/srv/Trigger
    external: server
  /gone:
    type: std_srvs/srv/Trigger
actions:
  /planning/route:
    type: example_interfaces/action/Fibonacci
    external: client
  /gone_action:
    type: example_interfaces/action/Fibonacci
"#;
        let mut m = crate::parse_manifest_str(yaml).unwrap();
        filter_manifest(&mut m).unwrap();
        assert!(m.services.contains_key("/control/control_mode_request"));
        assert!(m.actions.contains_key("/planning/route"));
        // Without a mark and without endpoints the cleanup still drops them.
        assert!(!m.services.contains_key("/gone"));
        assert!(!m.actions.contains_key("/gone_action"));
    }

    #[test]
    fn test_unconditional_missing_include_ref_kept() {
        // The negative control: without it, the cleanup above would be
        // indistinguishable from one that silently swallows typos.
        let yaml = r#"
version: 1
nodes:
  always_node:
    pub: [output]
includes:
  perception:
    nodes:
      lidar:
        sub: [points_in]
topics:
  data:
    type: std_msgs/msg/String
    pub: [always_node/output]
    sub:
      - percption/points_in
"#;
        let mut m = crate::parse_manifest_str(yaml).unwrap();
        filter_manifest(&mut m).unwrap();

        assert_eq!(m.includes.len(), 1, "unconditional include survives");
        assert_eq!(
            m.topics["data"].subscribers,
            vec!["percption/points_in".to_string()],
            "a ref to no known owner is kept for the checker to error on"
        );
    }

    /// autoware-contract #85 (since v0.3.59): an endpoint the code creates
    /// only under some launch arguments carries the condition; where it is
    /// false the endpoint, the references to it and an entity left empty go.
    #[test]
    fn a_false_endpoint_condition_drops_the_endpoint_and_its_refs() {
        let yaml = r#"
nodes:
  tracker:
    sub:
      detection01: {}
      detection03: { if: "false" }
    srv:
      reset: { unless: "true" }
topics:
  /in01:
    type: std_msgs/msg/Empty
    sub: [tracker/detection01]
    external: pub
  /in03:
    type: std_msgs/msg/Empty
    sub: [tracker/detection03]
  /shared:
    type: std_msgs/msg/Empty
    sub: [tracker/detection03, tracker/detection01]
services:
  /reset:
    type: std_srvs/srv/Trigger
    server: [tracker/reset]
"#;
        let mut m = crate::parse_manifest_str(yaml).unwrap();
        filter_manifest(&mut m).unwrap();
        let t = &m.nodes["tracker"];
        assert!(t.subscribers.contains_key("detection01"));
        assert!(!t.subscribers.contains_key("detection03"));
        assert!(t.srv.is_empty());
        assert!(!m.topics.contains_key("/in03"), "emptied by the drop");
        assert_eq!(
            m.topics["/shared"].subscribers,
            vec!["tracker/detection01".to_string()]
        );
        assert!(!m.services.contains_key("/reset"));
        for p in [
            "nodes.tracker.sub.detection03",
            "nodes.tracker.srv.reset",
            "topics./in03",
            "services./reset",
        ] {
            assert!(
                m.undeclared.iter().any(|u| u == p),
                "{p}: {:?}",
                m.undeclared
            );
        }
        assert!(t.subscribers["detection01"].if_condition.is_none());
    }

    #[test]
    fn a_dropped_endpoint_leaves_the_node_paths_that_name_it() {
        let yaml = r#"
nodes:
  init:
    srv:
      initialize: {}
    sub:
      gnss: { if: "false", sampled: true }
      twist: { sampled: true }
      only: { if: "false" }
    pub:
      state: {}
      debug: { unless: "true" }
    paths:
      on_initialize:
        trigger: { input: [initialize] }
        reads: [gnss, twist]
        output: [state, debug]
      on_only:
        trigger: { input: [only] }
        output: [state]
      on_either:
        trigger: { input: [only, initialize] }
        output: [state]
"#;
        let mut m = crate::parse_manifest_str(yaml).unwrap();
        filter_manifest(&mut m).unwrap();
        let paths = &m.nodes["init"].paths;
        assert_eq!(paths["on_initialize"].reads, vec!["twist".to_string()]);
        assert_eq!(paths["on_initialize"].output, vec!["state".to_string()]);
        assert!(!paths.contains_key("on_only"), "its only trigger is gone");
        assert_eq!(
            paths["on_either"].trigger,
            Some(crate::Trigger::Input(vec!["initialize".to_string()]))
        );
        assert!(m.undeclared.iter().any(|u| u == "nodes.init.paths.on_only"));
    }

    #[test]
    fn a_true_endpoint_condition_keeps_it_and_clears_it() {
        let yaml = r#"
nodes:
  tracker:
    sub:
      detection03: { if: "true", max_latency: 5ms }
topics:
  /in03:
    type: std_msgs/msg/Empty
    sub: [tracker/detection03]
    external: pub
"#;
        let mut m = crate::parse_manifest_str(yaml).unwrap();
        filter_manifest(&mut m).unwrap();
        let ep = &m.nodes["tracker"].subscribers["detection03"];
        assert!(ep.if_condition.is_none());
        assert_eq!(m.topics["/in03"].subscribers.len(), 1);
    }
}
