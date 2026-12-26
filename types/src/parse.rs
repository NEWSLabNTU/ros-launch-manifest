//! YAML parser for manifest files using yaml-rust2.
//!
//! Parses YAML into typed [`Manifest`] AST. Handles both plain list
//! and map forms for endpoints (e.g., `pub: [a, b]` vs `pub: {a: {min_rate_hz: 10}}`).

use crate::{
    bound::{Bound, ParamBinding, Quantity, spelled},
    duration::Duration,
    field_table::{self, Context},
    span::SpanIndex,
    types::*,
    values::{self, LetDecl, Resolved, ValueRef},
};
use std::{collections::BTreeMap, path::Path};
use yaml_rust2::{Yaml, YamlLoader};

/// One parse's reference-bearing values (play_launch phase 94): the
/// expressions found, the `let:` names declared so far, the node key being
/// parsed, and, on the second pass, the values to put in place.
#[derive(Default)]
struct ValuePass {
    values: Option<BTreeMap<String, Resolved>>,
    refs: Vec<ValueRef>,
    lets: Vec<String>,
    /// The dimensions of the `let:` entries read so far, where static.
    let_dims: BTreeMap<String, rlx::dim::Dim>,
    node: Option<String>,
    spellings: Vec<DeprecatedSpelling>,
}

thread_local! {
    static VALUE_PASS: std::cell::RefCell<ValuePass> = std::cell::RefCell::new(ValuePass::default());
}

/// An old spelling read for one release; the consumer warns.
#[allow(dead_code)] // the next rename's
fn note_spelling(at: String, old: &'static str, new: &'static str) {
    note_deprecated(at, old, new, "");
}

/// A deprecated key read for one release, with the sentence that says why
/// (play_launch phase 107: a key that moves or is written another way, not
/// a rename); the consumer warns.
fn note_deprecated(at: String, old: &'static str, new: &'static str, note: &'static str) {
    VALUE_PASS.with(|p| {
        p.borrow_mut()
            .spellings
            .push(DeprecatedSpelling { at, old, new, note })
    });
}

/// The key `new`, or its old spelling `old` read for one release (noted
/// for the consumer's `deprecated-spelling`). Returns the key the document
/// wrote, `new` when it wrote neither; both is an error naming the new key.
#[allow(dead_code)] // the next rename's
fn spelled_key(
    doc: &Yaml,
    ctx: &str,
    old: &'static str,
    new: &'static str,
) -> Result<&'static str, ParseError> {
    if doc[old].is_badvalue() {
        return Ok(new);
    }
    if !doc[new].is_badvalue() {
        return Err(field_err(
            ctx,
            old,
            &format!("`{old}:` is the old spelling of `{new}:` -- write `{new}:` alone"),
        ));
    }
    note_spelling(format_path(ctx, old), old, new);
    Ok(old)
}

/// A scalar that reads the launch tree or a `let:` entry: its text.
fn ref_text(y: &Yaml) -> Option<&str> {
    y.as_str().filter(|s| values::is_reference(s))
}

/// A reference-bearing value at `path`, for a key of dimension `want`: the
/// expression is checked and kept, and the value the consumer resolved, if
/// any, returned in SI units (`None`: unknown).
fn read_reference(text: &str, path: &str, want: rlx::dim::Dim) -> Result<Option<f64>, ParseError> {
    let syntax = |m: String| ParseError::Field {
        path: path.to_string(),
        message: format!("value-syntax: `{text}`: {m}"),
    };
    let expr = values::parse_expr(text).map_err(syntax)?;
    VALUE_PASS
        .with(|p| {
            let p = p.borrow();
            values::check_static_with(&expr, want, &p.lets, &p.let_dims, text)
        })
        .map_err(|m| ParseError::Field {
            path: path.to_string(),
            message: format!("value-syntax: {m}"),
        })?;
    Ok(VALUE_PASS.with(|p| {
        let mut p = p.borrow_mut();
        let node = p.node.clone();
        p.refs.push(ValueRef {
            path: path.to_string(),
            written: text.to_string(),
            expr,
            want,
            node,
            resolved: None,
            unset: Vec::new(),
        });
        p.values.as_ref().and_then(|v| v.get(path)).map(|r| r.si)
    }))
}

/// A duration at `doc[key]`, a reference-bearing one included (`ctx` names
/// where, for the reference). A reference with no value yet is `None`. A
/// literal's error is reported as [`yaml_duration`] reports it, under `ctx`
/// when `framed`.
fn yaml_duration_at(
    doc: &Yaml,
    key: &str,
    ctx: &str,
    framed: bool,
) -> Result<Option<Duration>, ParseError> {
    if let Some(text) = ref_text(&doc[key]) {
        return Ok(read_reference(text, &format_path(ctx, key), values::TIME)?
            .map(|s| Duration::from_nanos((s * 1e9).round() as i64)));
    }
    if framed {
        yaml_duration(doc, key).map_err(|e| reframe(e, ctx))
    } else {
        yaml_duration(doc, key)
    }
}

/// A rate, Hz, at `doc[key]`, a reference-bearing one included.
fn yaml_rate_at(doc: &Yaml, key: &str, ctx: &str) -> Result<Option<f64>, ParseError> {
    if let Some(text) = ref_text(&doc[key]) {
        return read_reference(text, &format_path(ctx, key), values::FREQUENCY);
    }
    yaml_f64(doc, key, ctx)
}

/// A rate, Hz, at `doc[key]`: a frequency with its unit (`100Hz`,
/// `1.5 kHz`, `$(param rate) Hz`; v0.3.21). A bare number is refused, so a
/// rate cannot be read as a period.
fn yaml_hz(doc: &Yaml, key: &str, ctx: &str) -> Result<Option<f64>, ParseError> {
    if ref_text(&doc[key]).is_some() {
        return yaml_rate_at(doc, key, ctx);
    }
    match &doc[key] {
        Yaml::BadValue | Yaml::Null => Ok(None),
        Yaml::Integer(i) => Err(rate_no_unit(ctx, key, &i.to_string())),
        Yaml::Real(r) => Err(rate_no_unit(ctx, key, r)),
        Yaml::String(t) => parse_rate_literal(t, key)
            .map(Some)
            .map_err(|m| field_err(ctx, key, &m)),
        other => Err(type_err(ctx, key, "a frequency such as `100Hz`", other)),
    }
}

fn rate_no_unit(ctx: &str, key: &str, shown: &str) -> ParseError {
    field_err(
        ctx,
        key,
        &format!(
            "`{key}: {shown}` has no unit -- write `{key}: {shown}Hz` (or kHz). The unit is \
             required so a rate cannot be read as a period, or 1000x wrong, and still parse"
        ),
    )
}

/// A frequency literal (`100Hz`, `100 Hz`, `1.5kHz`) in Hz, through rlx's
/// unit table: a bare number and a unit of another dimension are refused.
pub(crate) fn parse_rate_literal(text: &str, key: &str) -> Result<f64, String> {
    use rlx::units::QuantityError;
    let t = text.trim();
    // The one quantity grammar (D6 of docs/design/lexical.md): ASCII, a
    // number, optional ASCII space, a unit.
    let (value, unit) = match rlx::units::split_quantity(t) {
        Ok(q) => q,
        Err(QuantityError::NonAscii(c)) => {
            return Err(format!("`{t}`: {}", rlx::units::non_ascii_hint(c)));
        }
        Err(QuantityError::NoUnit) => {
            return Err(format!("`{t}` has no unit -- write `{t}Hz` (or kHz)"));
        }
        Err(QuantityError::BadUnit(unit)) => {
            return Err(format!(
                "`{unit}` is not a unit; a rate is written in Hz or kHz (`100Hz`)"
            ));
        }
        Err(QuantityError::NoNumber) => {
            return Err(format!(
                "`{t}` is not a frequency; write a number with a unit, such as `100Hz`"
            ));
        }
    };
    // `1e999` overflows to infinity.
    if !value.is_finite() {
        return Err(format!(
            "`{t}` is not a finite rate; write a number with a unit, such as `100Hz`"
        ));
    }
    let Some(u) = rlx::units::lookup(unit) else {
        return Err(format!(
            "`{unit}` is not a unit; a rate is written in Hz or kHz (`100Hz`)"
        ));
    };
    if rlx::dim::Dim(u.dim) != values::FREQUENCY {
        return Err(format!(
            "`{t}` is not a frequency; a rate is written in Hz or kHz (a period of 10 ms is \
             `100Hz`)"
        ));
    }
    let hz = value * u.scale;
    // One range per key, whatever the spelling (D7).
    values::literal_range(hz, values::FREQUENCY, key, t)?;
    Ok(hz)
}

/// A count at `doc[key]`, a reference-bearing one included.
fn yaml_count_at(doc: &Yaml, key: &str, ctx: &str) -> Result<Option<u32>, ParseError> {
    if let Some(text) = ref_text(&doc[key]) {
        return Ok(
            read_reference(text, &format_path(ctx, key), values::SCALAR)?
                .map(|n| n.round().clamp(0.0, u32::MAX as f64) as u32),
        );
    }
    yaml_u32(doc, key, ctx)
}

/// `source:` beside a value read from the launch tree: refused, since the
/// reference is the value's source.
fn source_on_reference(map: &Yaml, value_key: &str, ctx: &str) -> Result<(), ParseError> {
    if ref_text(&map[value_key]).is_some() && !map["source"].is_badvalue() {
        return Err(field_err(
            ctx,
            "source",
            "source-on-reference: a value read from the launch tree has its provenance \
             recorded automatically (`source: { param | var | let }`), so `source:` beside a \
             reference states a second, competing origin. Delete `source:`; or, when the \
             number is a requirement somebody chose, write the number and bind the parameter \
             to check it (`{ duration: 10s, param: <parameter>, source: requirement }`)",
        ));
    }
    Ok(())
}

/// Parse error with optional source location.
#[derive(Debug, thiserror::Error)]
pub enum ParseError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("YAML syntax error: {0}")]
    YamlSyntax(String),
    #[error("at '{path}': {message}")]
    Field { path: String, message: String },
}

/// Result of parsing a manifest, including source text and span index
/// for diagnostic reporting.
#[derive(Debug, Clone)]
pub struct ParseResult {
    pub manifest: Manifest,
    /// Original source text (for codespan-reporting).
    pub source: String,
    /// Span index mapping YAML key paths to byte ranges.
    pub spans: SpanIndex,
}

/// Parse a manifest file from disk.
pub fn parse_manifest(path: &Path) -> Result<Manifest, ParseError> {
    let content = std::fs::read_to_string(path)?;
    parse_manifest_str(&content)
}

/// Parse a manifest file from disk, returning source and spans.
pub fn parse_manifest_with_spans(path: &Path) -> Result<ParseResult, ParseError> {
    let content = std::fs::read_to_string(path)?;
    parse_manifest_str_with_spans(&content)
}

/// Parse a manifest from a YAML string.
///
/// A value that reads the launch tree (`$(param …)`, `$(var …)`) is kept
/// as an expression in [`Manifest::value_refs`] and its key left absent: a
/// contract read alone has no launch tree, so the value is unknown. A value
/// that reads only `let:` entries of literals is evaluated and put in place.
/// The consumer that holds the launch tree uses
/// [`crate::values::resolve_manifest_str`] instead.
pub fn parse_manifest_str(source: &str) -> Result<Manifest, ParseError> {
    let first = parse_manifest_str_with_values(source, None)?;
    if first.value_refs.is_empty() && first.lets.is_empty() {
        return Ok(first);
    }
    let resolution = first.resolve_values(&values::NoLaunchTree);
    if resolution.values.is_empty() {
        return Ok(first);
    }
    let mut m = parse_manifest_str_with_values(source, Some(&resolution.values))?;
    for r in &mut m.value_refs {
        r.resolved = resolution.values.get(&r.path).cloned();
    }
    Ok(m)
}

/// One parse, with the values of a previous parse's references put in
/// place when `values` is given (the second of [`resolve_manifest_str`]'s
/// two passes).
///
/// [`resolve_manifest_str`]: crate::values::resolve_manifest_str
pub fn parse_manifest_str_with_values(
    source: &str,
    values: Option<&BTreeMap<String, Resolved>>,
) -> Result<Manifest, ParseError> {
    let docs =
        YamlLoader::load_from_str(source).map_err(|e| ParseError::YamlSyntax(e.to_string()))?;
    if docs.is_empty() {
        return Ok(Manifest {
            version: 1,
            ..Default::default()
        });
    }
    // The grammar the file needs, BEFORE any key of
    // the body is read -- a file written for a newer grammar would otherwise
    // be refused for its first new key, which reads as the author's typo.
    check_grammar_header(&docs[0])?;
    let outer = VALUE_PASS.with(|p| {
        std::mem::replace(
            &mut *p.borrow_mut(),
            ValuePass {
                values: values.cloned(),
                ..ValuePass::default()
            },
        )
    });
    let result = with_unknown_keys_collected(|| parse_manifest_yaml(&docs[0], ""));
    let pass = VALUE_PASS.with(|p| std::mem::replace(&mut *p.borrow_mut(), outer));
    let mut m = result?;
    let mut seen_at = std::collections::BTreeSet::new();
    m.deprecated_spellings = pass
        .spellings
        .into_iter()
        .filter(|s| seen_at.insert(s.at.clone()))
        .collect();
    crate::transport::apply_links(&mut m, &BTreeMap::new())?;
    refuse_undeclared_condition_args(&m, &std::collections::BTreeSet::new(), "")?;
    let mut seen = std::collections::BTreeSet::new();
    m.value_refs = pass
        .refs
        .into_iter()
        .filter(|r| seen.insert(r.path.clone()))
        .collect();
    Ok(m)
}

/// Refuse an `if:` or `unless:` that reads a launch argument the contract
/// does not declare under `args:` (since v0.3.66). Such a condition can only
/// be judged with a value nothing states, and a realizer that substitutes
/// only declared arguments would read `$(var main)` as a bare word and drop
/// the entity in silence. An inline include (`<group>`) reads the arguments
/// of the scopes around it, and its own.
fn refuse_undeclared_condition_args(
    m: &Manifest,
    outer: &std::collections::BTreeSet<String>,
    prefix: &str,
) -> Result<(), ParseError> {
    let mut declared = outer.clone();
    declared.extend(m.args.keys().cloned());
    for (path, text) in crate::cond::scope_conditions(m) {
        if let Some(name) = crate::cond::read_args(&text)
            .into_iter()
            .find(|n| !declared.contains(*n))
        {
            return Err(ParseError::Field {
                path: format!("{prefix}{path}"),
                message: format!(
                    "`{text}` reads launch argument `{name}`, which the contract does not \
                     declare under `args:`; declare it (`args: {{ {name}: {{}} }}`) so every \
                     launch of this contract must state it"
                ),
            });
        }
    }
    for (k, inc) in &m.includes {
        let crate::types::IncludeKind::Inline(inner) = &inc.kind;
        refuse_undeclared_condition_args(inner, &declared, &format!("{prefix}includes.{k}."))?;
    }
    Ok(())
}

/// A release spelled `0.1.49`, `v0.1.49`, `>=0.1.49` or `>= v0.1.49`, as
/// `(major, minor, patch)`.
pub fn parse_grammar_version(raw: &str) -> Option<(u64, u64, u64)> {
    let v = raw.trim();
    let v = v.strip_prefix(">=").unwrap_or(v).trim_start();
    let v = v.strip_prefix('v').unwrap_or(v);
    // Digits only: `parse::<u64>` alone also reads a leading `+` (D3 of
    // docs/design/lexical.md).
    let mut it = v.split('.').map(|p| {
        (!p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
            .then(|| p.parse::<u64>().ok())
            .flatten()
    });
    let (Some(Some(a)), Some(Some(b)), Some(Some(c)), None) =
        (it.next(), it.next(), it.next(), it.next())
    else {
        return None;
    };
    Some((a, b, c))
}

/// Refuse a file whose `rlm:` header names a grammar newer than this crate's
/// ([`crate::GRAMMAR_VERSION`]), naming both releases. A checker older than the
/// header key itself (before v0.1.49) refuses `rlm:` as an unknown key instead,
/// the fallback the header cannot avoid.
fn check_grammar_header(doc: &Yaml) -> Result<(), ParseError> {
    let v = &doc["rlm"];
    if v.is_badvalue() {
        return Ok(());
    }
    let ours = parse_grammar_version(crate::GRAMMAR_VERSION).expect("GRAMMAR_VERSION parses");
    let raw = match v {
        Yaml::String(s) => s.clone(),
        other => {
            return Err(field_err(
                "",
                "rlm",
                &format!(
                    "expected the grammar release this file needs as a string, like `rlm: \
                     v{}`; found {}",
                    crate::GRAMMAR_VERSION,
                    yaml_kind(other)
                ),
            ));
        }
    };
    let Some(needed) = parse_grammar_version(&raw) else {
        return Err(field_err(
            "",
            "rlm",
            &format!(
                "`{raw}` is not a grammar release: write `v<major>.<minor>.<patch>` (or with \
                 `>=`), like `rlm: v{}`",
                crate::GRAMMAR_VERSION
            ),
        ));
    };
    if needed > ours {
        return Err(field_err(
            "",
            "rlm",
            &format!(
                "this contract needs rlm >= v{}.{}.{}; this checker reads rlm v{}. Upgrade the \
                 checker -- its grammar is older than the file's, so a key of the file may be \
                 one it does not know",
                needed.0,
                needed.1,
                needed.2,
                crate::GRAMMAR_VERSION
            ),
        ));
    }
    Ok(())
}

/// Parse a manifest from a YAML string, returning source and spans.
pub fn parse_manifest_str_with_spans(source: &str) -> Result<ParseResult, ParseError> {
    let manifest = parse_manifest_str(source)?;
    let spans = SpanIndex::build(source);
    Ok(ParseResult {
        manifest,
        source: source.to_string(),
        spans,
    })
}

thread_local! {
    /// Whether the manifest being parsed has a non-empty `use:` (phase 91
    /// E4). Read by [`reject_unknown_keys`], which then lets an unknown key
    /// through in the contexts an extension may extend, for the consumer to
    /// check against the extensions it loads. Scoped by [`ExtensionMode`],
    /// so an inline include's own `use:` governs only its own keys.
    static EXTENSIBLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Sets [`EXTENSIBLE`] for one manifest's parse and restores the outer
/// value when dropped, error paths included.
struct ExtensionMode(bool);

impl ExtensionMode {
    fn enter(on: bool) -> Self {
        ExtensionMode(EXTENSIBLE.with(|c| c.replace(on)))
    }
}

impl Drop for ExtensionMode {
    fn drop(&mut self) {
        EXTENSIBLE.with(|c| c.set(self.0));
    }
}

/// The contexts an extension may declare keys in (design section 3).
fn extensible(context: Context) -> bool {
    matches!(context, Context::Hazard | Context::Settle)
}

/// `use: { <name>: "<requirement>" }` (phase 91 E4).
fn parse_uses(doc: &Yaml, ctx: &str) -> Result<Vec<UseDecl>, ParseError> {
    let section = &doc["use"];
    let hash = match section {
        Yaml::BadValue | Yaml::Null => return Ok(Vec::new()),
        Yaml::Hash(h) => h,
        other => {
            return Err(type_err(
                ctx,
                "use",
                "a map of extension -> version requirement",
                other,
            ));
        }
    };
    let uctx = &format_path(ctx, "use");
    let mut out: Vec<UseDecl> = Vec::new();
    for (k, v) in hash {
        let name = yaml_str_owned(k);
        if !is_dotted_name(&name) {
            return Err(field_err(
                uctx,
                &name,
                &format!(
                    "`{name}` is not an extension name: dotted lowercase words (`vehicle.braking`)"
                ),
            ));
        }
        let text = match v {
            Yaml::String(t) | Yaml::Real(t) => t.clone(),
            Yaml::Integer(i) => i.to_string(),
            other => {
                return Err(type_err(
                    uctx,
                    &name,
                    "a version requirement (`\"^1\"`)",
                    other,
                ));
            }
        };
        let req = VersionReq::parse(&text).ok_or_else(|| {
            field_err(
                uctx,
                &name,
                &format!(
                    "`{text}` is not a version requirement: `^1`, `~0.2`, `=1.0.0` or `>=1.0.0` \
                     (quote it: `\"^1\"`)"
                ),
            )
        })?;
        out.push(UseDecl { name, req });
    }
    Ok(out)
}

/// The keys of `doc` the field table does not know, in the order written:
/// in an extensible context of a manifest with `use:`, the extensions'
/// keys (phase 91 E4).
fn extension_keys(doc: &Yaml, ctx: &str, context: Context) -> Result<Vec<ExtKey>, ParseError> {
    let Some(hash) = doc.as_hash() else {
        return Ok(Vec::new());
    };
    let extensible = EXTENSIBLE.with(|c| c.get());
    let mut out = Vec::new();
    for (k, v) in hash {
        let Some(key) = k.as_str() else { continue };
        if field_table::lookup(context, key).is_some() {
            continue;
        }
        // Without `use:`, only the legacy vehicle keys (v0.2.0), which
        // the consumer reads through an implicit `vehicle.braking`.
        if !extensible && !crate::extension::is_legacy_key(context, key) {
            continue;
        }
        let scalar = |y: &Yaml| match y {
            Yaml::String(t) | Yaml::Real(t) => Some(t.clone()),
            Yaml::Integer(i) => Some(i.to_string()),
            Yaml::Boolean(b) => Some(b.to_string()),
            _ => None,
        };
        let value = match v {
            Yaml::Hash(m) => {
                let mut pairs = Vec::new();
                for (mk, mv) in m {
                    match (scalar(mk), scalar(mv)) {
                        (Some(a), Some(b)) => pairs.push((a, b)),
                        _ => {
                            return Err(type_err(
                                &format_path(ctx, key),
                                "",
                                "a table of scalar -> scalar entries",
                                v,
                            ));
                        }
                    }
                }
                ExtValue::Map(pairs)
            }
            other => match scalar(other) {
                Some(t) => ExtValue::Scalar(t),
                None => {
                    return Err(type_err(ctx, key, "a value or a table of values", other));
                }
            },
        };
        out.push(ExtKey {
            key: key.to_string(),
            value,
        });
    }
    Ok(out)
}

fn parse_manifest_yaml(doc: &Yaml, ctx: &str) -> Result<Manifest, ParseError> {
    reject_chains(doc, ctx)?;
    let uses = parse_uses(doc, ctx)?;
    let _mode = ExtensionMode::enter(!uses.is_empty());
    reject_unknown_keys(doc, ctx, Context::Manifest)?;
    // `if:`/`unless:` at a manifest root are the INLINE include's condition
    // (issue #0043), and an inline include is the only manifest that has one:
    // a standalone file is not pulled in by anything, so a condition there
    // selects nothing. Phase 69 established that a key which cannot act is an
    // error, not something to discard quietly.
    if ctx.is_empty() {
        for key in ["if", "unless"] {
            if !doc[key].is_badvalue() {
                return Err(field_err(
                    ctx,
                    key,
                    "a condition at a manifest root belongs to the `includes:` entry that \
                     pulls the file in — write it there (`includes.<name>.{manifest: …, \
                     if: …}`). At the root of a standalone manifest it would select nothing",
                ));
            }
        }
    }
    let lets = parse_lets(doc, ctx)?;
    let manifest = Manifest {
        lets,
        value_refs: Vec::new(),
        deprecated_spellings: Vec::new(),
        undeclared: Vec::new(),
        version: {
            let v = yaml_u32(doc, "version", ctx)?;
            if v.is_some() {
                note_deprecated(
                    format_path(ctx, "version"),
                    "version",
                    "no key: `rlm:` names the grammar a contract is written for",
                    "the manifest format version is read by nothing (register K27)",
                );
            }
            v.unwrap_or(1)
        },
        rlm: if ctx.is_empty() {
            doc["rlm"].as_str().map(str::to_string)
        } else {
            None
        },
        uses,
        args: parse_args(doc, ctx)?,
        nodes: parse_nodes(doc, ctx)?,
        topics: parse_topics(doc, ctx)?,
        links: parse_links(doc, ctx)?,
        services: parse_services(doc, ctx)?,
        actions: parse_actions(doc, ctx)?,
        includes: parse_includes(doc, ctx)?,
        paths: parse_paths(doc, ctx, false)?,
        hazards: parse_hazards(doc, ctx)?,
        functions: parse_functions(doc, ctx)?,
        modes: parse_modes(doc, ctx)?,
        independence: parse_independence(doc, ctx)?,
        acknowledged: parse_acknowledged(doc, ctx)?,
        exports: parse_exports(doc, ctx)?,
    };
    check_qos_args(&manifest, ctx)?;
    Ok(manifest)
}

/// `let:` (play_launch phase 94): names for values, stated once, in order.
/// Root only: the names are the file's. An entry reads only the entries
/// before it, so a forward reference or a cycle is refused here.
fn parse_lets(doc: &Yaml, ctx: &str) -> Result<Vec<LetDecl>, ParseError> {
    let section = &doc["let"];
    let hash = match section {
        Yaml::BadValue => return Ok(Vec::new()),
        Yaml::Hash(h) => h,
        other => {
            return Err(type_err(
                ctx,
                "let",
                "a mapping of name -> value (`odd_speed: 8.33 m/s`)",
                other,
            ));
        }
    };
    if !ctx.is_empty() {
        return Err(field_err(
            ctx,
            "let",
            "`let:` is the contract file's: write it at the root of the file, not in an \
             inline include",
        ));
    }
    let names: Vec<String> = hash.keys().map(yaml_str_owned).collect();
    let mut out: Vec<LetDecl> = Vec::new();
    for (i, (k, v)) in hash.iter().enumerate() {
        let name = yaml_str_owned(k);
        let at = format!("let.{name}");
        let ok_name = name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !ok_name {
            return Err(field_err(
                "let",
                &name,
                &format!("`{name}` is not a name: letters, digits and `_`"),
            ));
        }
        let text = match v {
            Yaml::String(t) | Yaml::Real(t) => t.clone(),
            Yaml::Integer(n) => n.to_string(),
            other => {
                return Err(type_err("let", &name, "a value (`8.33 m/s`)", other));
            }
        };
        let expr = values::parse_expr(&text).map_err(|m| ParseError::Field {
            path: at.clone(),
            message: format!("value-syntax: `{text}`: {m}"),
        })?;
        {
            for used in expr.lets() {
                if used == name {
                    return Err(field_err(
                        "let",
                        &name,
                        &format!("`{name}: {text}` reads itself: a cycle has no value"),
                    ));
                }
                match names.iter().position(|n| n == used) {
                    Some(j) if j > i => {
                        return Err(field_err(
                            "let",
                            &name,
                            &format!(
                                "`{name}: {text}` reads `{used}`, declared after it: an entry \
                                 reads only the entries before it (move `{used}` up; two \
                                 entries that read each other are a cycle and have no value)"
                            ),
                        ));
                    }
                    Some(_) => {}
                    None => {
                        return Err(field_err(
                            "let",
                            &name,
                            &format!(
                                "`$(let {used})` in `{name}: {text}` names no entry of `let:`"
                            ),
                        ));
                    }
                }
            }
        }
        // A reference without a unit reads a dimensionless number: an entry
        // may hold one only where the rest of the entry gives it a dimension
        // (`$(param steps) / ($(param rate) Hz)`, v0.3.44).
        let dim = VALUE_PASS.with(|p| values::dim_of(&expr, &p.borrow().let_dims).ok());
        if let Some(r) = expr.unitless_refs().first()
            && dim.is_none_or(|d| d.is_scalar())
        {
            return Err(field_err(
                "let",
                &name,
                &format!(
                    "value-syntax: `{r}` needs a unit: a parameter or launch configuration \
                     carries none (`{r} s`, `{r} Hz`; a count is read without one only \
                     where the entry gives the value its dimension, `{r} / ($(param rate) Hz)`)"
                ),
            ));
        }
        if let Some(d) = dim {
            VALUE_PASS.with(|p| p.borrow_mut().let_dims.insert(name.clone(), d));
        }
        out.push(LetDecl {
            name: name.clone(),
            written: text,
            expr,
        });
        VALUE_PASS.with(|p| p.borrow_mut().lets.push(name));
    }
    Ok(out)
}

/// `deviations:` (`acknowledged:` before v0.3.32, play_launch phase 85 D8 and
/// phase 107 N3): a list of `{ rule, at, reason }`,
/// each key required and a non-empty string. Only at a contract's root: the
/// list is the file's, and an inline include is part of the same file. Two
/// entries naming the same rule and path are refused, since the second could
/// never match anything.
fn parse_acknowledged(doc: &Yaml, ctx: &str) -> Result<Vec<AckDecl>, ParseError> {
    let key = "deviations";
    let section = &doc[key];
    if section.is_badvalue() {
        return Ok(Vec::new());
    }
    if !ctx.is_empty() {
        return Err(field_err(
            ctx,
            key,
            "a deviation list belongs at the contract's root, not in an inline \
             include -- write the entry there, with the path the diagnostic reports",
        ));
    }
    let Yaml::Array(items) = section else {
        return Err(type_err(
            ctx,
            key,
            "a list of `{ rule, at, reason }`",
            section,
        ));
    };
    let mut out: Vec<AckDecl> = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        let actx = &format!("deviations[{i}]");
        if !item.is_hash() {
            return Err(ParseError::Field {
                path: actx.clone(),
                message: format!(
                    "expected a map `{{ rule, at, reason }}`, got {}",
                    yaml_kind(item)
                ),
            });
        }
        reject_unknown_keys(item, actx, Context::Acknowledged)?;
        let field = |key: &str, what: &str| -> Result<String, ParseError> {
            match yaml_string(item, key, actx)? {
                Some(s) if !s.trim().is_empty() => Ok(s),
                Some(_) => Err(field_err(actx, key, &format!("must not be empty: {what}"))),
                None => Err(field_err(actx, key, &format!("required: {what}"))),
            }
        };
        let rule = field(
            "rule",
            "the rule id the diagnostic prints, e.g. `reaction-unguarded`",
        )?;
        let at = field(
            "at",
            "the dotted path the diagnostic reports, e.g. `hazards.<h>.reaction`",
        )?;
        let reason = field(
            "reason",
            "why the finding is kept; a deviation without one hides it",
        )?;
        if let Some(j) = out.iter().position(|a| a.rule == rule && a.at == at) {
            return Err(field_err(
                actx,
                "at",
                &format!(
                    "deviations[{j}] already names rule `{rule}` at `{at}`; a second entry \
                     could never match anything"
                ),
            ));
        }
        out.push(AckDecl { rule, at, reason });
    }
    Ok(out)
}

/// `links:` (play_launch phase 97): `<name>: { max_transport, clock }`.
fn parse_links(doc: &Yaml, ctx: &str) -> Result<BTreeMap<String, LinkDecl>, ParseError> {
    let mut out = BTreeMap::new();
    let section = &doc["links"];
    let hash = match section {
        Yaml::BadValue => return Ok(out),
        Yaml::Hash(h) => h,
        other => {
            return Err(type_err(
                ctx,
                "links",
                "a mapping of link name -> `{ max_transport, clock }`",
                other,
            ));
        }
    };
    for (k, v) in hash {
        let name = yaml_str_owned(k);
        let lctx = &format_path(ctx, &format!("links.{name}"));
        if !v.is_hash() {
            return Err(type_err(
                ctx,
                &format!("links.{name}"),
                "`{ max_transport, clock }`",
                v,
            ));
        }
        reject_unknown_keys(v, lctx, Context::Link)?;
        // A value read from the launch tree (`$(var hop) ms`, v0.3.53) is
        // unknown until the consumer evaluates it, as every other bound's is:
        // the link stands, with no number, and the reference is kept.
        let mt = &v["max_transport"];
        let reads_tree = ref_text(mt).is_some() || ref_text(&mt["duration"]).is_some();
        let max_transport = yaml_bound(v, "max_transport", lctx, Context::Link)?;
        if max_transport.is_none() && !reads_tree {
            return Err(field_err(
                lctx,
                "max_transport",
                "required: the bound on one message's transport across the link, written \
                 (`5ms`, `{ duration: 5ms, source: requirement }`) or read from the launch \
                 tree (`$(var hop_same_host) ms`)",
            ));
        }
        if !v["clock"].is_badvalue() {
            note_deprecated(
                format_path(lctx, "clock"),
                "clock",
                "nothing: whether a link's ends share a clock is the target's",
                "a target fact, and no rule reads it (register K19)",
            );
        }
        let clock = match yaml_string(v, "clock", lctx)?.as_deref() {
            None | Some("unsynced") => LinkClock::Unsynced,
            Some("synced") => LinkClock::Synced,
            Some(other) => {
                return Err(field_err(
                    lctx,
                    "clock",
                    &format!(
                        "`{other}` is not a link clock -- accepted: synced (the ends' clocks \
                         are comparable: a stamp's age is the transport), unsynced (only \
                         arrivals can be timed; the default)"
                    ),
                ));
            }
        };
        let loss = match &v["loss"] {
            Yaml::BadValue => None,
            l @ Yaml::Hash(_) => {
                let loss_ctx = &format_path(lctx, "loss");
                reject_unknown_keys(l, loss_ctx, Context::Loss)?;
                let b = weakly_hard_count(l, loss_ctx, Context::Loss)?;
                if b.is_none() && ref_text(&l["max"]).is_none() && ref_text(&l["in"]).is_none() {
                    return Err(field_err(
                        loss_ctx,
                        "max",
                        "required: `{ max, in }`, at most `max` lost in any `in` consecutive",
                    ));
                }
                b
            }
            other => {
                return Err(type_err(lctx, "loss", "`{ max: <n>, in: <n> }`", other));
            }
        };
        out.insert(
            name,
            LinkDecl {
                max_transport,
                clock,
                loss,
            },
        );
    }
    Ok(out)
}

/// A duration bound (phase 90 G2): the key `key` of `context`, read into
/// the [`Bound`] its row of [`crate::BOUND_KEYS`] gives. A bare duration
/// (`max_latency: 149ms`), or -- for a key whose form allows it -- the map
/// form `{ duration, source }` (phase 10 B7), which also takes `param` on a
/// key that can be bound to a parameter (`max_outage`).
fn yaml_bound(
    doc: &Yaml,
    key: &str,
    ctx: &str,
    context: Context,
) -> Result<Option<Bound>, ParseError> {
    let form = crate::bound::bound_key(context, key)
        .unwrap_or_else(|| panic!("`{key}` in {} is not a bound key", context.label()))
        .form;
    let v = &doc[key];
    let Yaml::Hash(_) = v else {
        if ref_text(v).is_some() {
            return Ok(yaml_duration_at(doc, key, ctx, false)?
                .map(|d| spelled(context, key, Quantity::Duration(d))));
        }
        return Ok(yaml_duration(doc, key)?.map(|d| spelled(context, key, Quantity::Duration(d))));
    };
    if form == crate::bound::Form::Bare {
        // What `yaml_duration` says about a map where a duration belongs.
        return Ok(yaml_duration(doc, key)?.map(|d| spelled(context, key, Quantity::Duration(d))));
    }
    let bctx = &format_path(ctx, key);
    reject_unknown_keys(v, bctx, Context::Budget)?;
    source_on_reference(v, "duration", bctx)?;
    let read = ref_text(&v["duration"]).is_some();
    let Some(d) = yaml_duration_at(v, "duration", bctx, true)? else {
        if read {
            // A value read from the launch tree that has none yet: unknown,
            // as an undeclared bound (the reference is kept).
            return Ok(None);
        }
        return Err(field_err(
            bctx,
            "duration",
            "required: the budget itself, with a unit (`149ms`)",
        ));
    };
    let param = yaml_string(v, "param", bctx)?;
    if param.is_some() && form != crate::bound::Form::MapParam {
        return Err(field_err(
            bctx,
            "param",
            &format!(
                "`{key}` cannot be bound to a parameter; `param:` binds `max_outage` (a subscriber's \
                 silence bound) and a dwell. A value read from the launch tree is written \
                 `$(param <name>) <unit>`"
            ),
        ));
    }
    let mut b = spelled(context, key, Quantity::Duration(d));
    b.param = param.map(ParamBinding::Own);
    if !v["source"].is_badvalue() {
        b.source = Some(parse_source(&v["source"], bctx)?);
    }
    b.supervise = parse_supervise(v, bctx, false)?;
    Ok(Some(b))
}

/// `supervise:` in a budget's map form (phase 93): `{ reaction: <path> |
/// enters: <mode>, mechanism: executor | timer }`. `None` when absent. A
/// settle's (`settle`) also takes `observes: <node>/<subscriber>` (v0.1.62).
fn parse_supervise(v: &Yaml, ctx: &str, settle: bool) -> Result<Option<Supervision>, ParseError> {
    let section = &v["supervise"];
    if section.is_badvalue() {
        return Ok(None);
    }
    let sctx = &format_path(ctx, "supervise");
    let Yaml::Hash(_) = section else {
        return Err(type_err(
            ctx,
            "supervise",
            "`{ reaction: <path>, mechanism: executor | timer }`",
            section,
        ));
    };
    reject_unknown_keys(section, sctx, Context::Supervise)?;
    let reaction = yaml_string(section, "reaction", sctx)?;
    let enters = yaml_string(section, "enters", sctx)?;
    let reaction = match (reaction, enters) {
        (Some(r), None) => SuperviseReaction::Reaction(r),
        (None, Some(m)) => SuperviseReaction::Enters(m),
        (Some(_), Some(_)) => {
            return Err(field_err(
                sctx,
                "enters",
                "a miss either starts a path (`reaction: <path>`) or enters a mode (`enters:                  <mode>`), not both -- keep one",
            ));
        }
        (None, None) => {
            return Err(field_err(
                sctx,
                "reaction",
                "required: what a miss starts -- a path of this node or an event chain                  (`reaction: <path>`), or a mode (`enters: <mode>`)",
            ));
        }
    };
    // Since v0.3.36 the platform file states the mechanism, the response
    // check and the resume (`mechanism`, `early` and `resume` here are
    // refused rows); a placeholder until `Manifest::apply_realization`
    // fills it or reports it unstated.
    let (mechanism, mechanism_from) = (SuperviseMechanism::Executor, Realized::Unstated);
    let observes = parse_observes(section, sctx, settle)?;
    let (early, resume) = (None, None);
    Ok(Some(Supervision {
        reaction,
        mechanism,
        mechanism_from,
        observes,
        early,
        resume,
    }))
}

/// `observes: { input, reached }` under a settle's `supervise:` (v0.3.25).
/// The bare string (v0.1.62) reads for one release as `{ input }`.
fn parse_observes(v: &Yaml, ctx: &str, settle: bool) -> Result<Option<Observes>, ParseError> {
    let section = &v["observes"];
    if section.is_badvalue() {
        return Ok(None);
    }
    if !settle {
        return Err(field_err(
            ctx,
            "observes",
            "names what a supervised settle's safe state is seen on; only a settle's \
             `supervise:` observes (`safe_state.settle: { ..., supervise: { enters, \
             mechanism, observes: { input, reached } } }`)",
        ));
    }
    let octx = &format_path(ctx, "observes");
    let (input, reached) = match section {
        Yaml::String(t) => {
            return Err(field_err(
                ctx,
                "observes",
                &format!(
                    "`observes: {t}` is refused since v0.3.27 (a map since v0.3.25): write \
                     `observes: {{ input: {t} }}`, and `reached:` beside it for what shows the \
                     safe state reached. `play_launch migrate <contract> --write` rewrites it"
                ),
            ));
        }
        Yaml::Hash(_) => {
            reject_unknown_keys(section, octx, Context::SuperviseObserves)?;
            let input = yaml_string(section, "input", octx)?.ok_or_else(|| {
                field_err(
                    octx,
                    "input",
                    "required: the subscriber the safe state is seen on, `<node>/<subscriber>`",
                )
            })?;
            let reached = match &section["reached"] {
                Yaml::BadValue => None,
                r @ Yaml::Hash(_) => Some(parse_predicate_map(r, &format_path(octx, "reached"))?),
                other => {
                    return Err(type_err(
                        octx,
                        "reached",
                        "a predicate `{ field: <name>, <op>: <constant> }`",
                        other,
                    ));
                }
            };
            (input, reached)
        }
        other => {
            return Err(type_err(
                ctx,
                "observes",
                "`{ input: <node>/<subscriber>, reached: { field, <op>: <constant> } }`",
                other,
            ));
        }
    };
    let ok = input
        .split_once('/')
        .is_some_and(|(n, e)| !n.is_empty() && !e.is_empty() && !e.contains('/'));
    if !ok {
        return Err(field_err(
            octx,
            "input",
            &format!(
                "`{input}` is not `<node>/<subscriber>`: name a subscriber of a node of this \
                 manifest, the input the safe state is seen on"
            ),
        ));
    }
    Ok(Some(Observes { input, reached }))
}

/// The `realization:` section of a platform file (play_launch phase 107 C,
/// v0.3.34), as YAML text: the platform file's parser hands it over, so
/// `early` and `resume` are read by the contract's own rules. See
/// [`crate::realization`] for the shape.
pub fn parse_realization_str(source: &str) -> Result<crate::realization::Realization, ParseError> {
    use crate::realization::{
        ChainRealization, FaultReactionRealization, NodeRealization, Realization,
        ReservationRealization, SuperviseRealization, TopicRealization,
    };
    let docs =
        YamlLoader::load_from_str(source).map_err(|e| ParseError::YamlSyntax(e.to_string()))?;
    let doc = docs.into_iter().next().unwrap_or(Yaml::Null);
    let ctx = "realization";
    let only = |v: &Yaml, ctx: &str, keys: &[&str]| -> Result<(), ParseError> {
        if let Yaml::Hash(h) = v {
            for k in h.keys() {
                let k = k.as_str().unwrap_or("");
                if !keys.contains(&k) {
                    return Err(field_err(
                        ctx,
                        k,
                        &format!("unknown key; accepted: {}", keys.join(", ")),
                    ));
                }
            }
        }
        Ok(())
    };
    let entries = |v: &Yaml, ctx: &str, key: &str| -> Result<Vec<(String, Yaml)>, ParseError> {
        match &v[key] {
            Yaml::BadValue | Yaml::Null => Ok(Vec::new()),
            Yaml::Hash(h) => h
                .iter()
                .map(|(k, v)| {
                    k.as_str()
                        .map(|k| (k.to_string(), v.clone()))
                        .ok_or_else(|| field_err(ctx, key, "keys must be strings"))
                })
                .collect(),
            other => Err(type_err(ctx, key, "a mapping", other)),
        }
    };
    let policy = |v: &Yaml, ctx: &str, key: &str| -> Result<MissAction, ParseError> {
        match v.as_str() {
            Some("continue") => Ok(MissAction::Continue),
            Some("skip_next") => Ok(MissAction::SkipNext),
            Some("abort") => Ok(MissAction::Abort),
            _ => Err(field_err(
                ctx,
                key,
                "a deadline policy is `continue`, `skip_next` or `abort`",
            )),
        }
    };
    let supervise = |v: &Yaml, ctx: &str| -> Result<SuperviseRealization, ParseError> {
        if !v.is_hash() {
            return Err(type_err(
                ctx,
                "supervise",
                "`{ mechanism, early, resume }`",
                v,
            ));
        }
        only(v, ctx, &["mechanism", "early", "resume"])?;
        let mechanism = match yaml_string(v, "mechanism", ctx)?.as_deref() {
            None => None,
            Some("executor") => Some(SuperviseMechanism::Executor),
            Some("timer") => Some(SuperviseMechanism::Timer),
            Some(other) => {
                return Err(field_err(
                    ctx,
                    "mechanism",
                    &format!(
                        "`{other}` is not a supervision mechanism -- accepted: executor, timer"
                    ),
                ));
            }
        };
        Ok(SuperviseRealization {
            mechanism,
            early: parse_early(v, ctx, true)?,
            resume: parse_resume(v, ctx)?,
        })
    };
    let mut out = Realization::default();
    if doc.is_null() {
        return Ok(out);
    }
    if !doc.is_hash() {
        return Err(type_err("", ctx, "`{ nodes, event_chains }`", &doc));
    }
    only(&doc, ctx, &["nodes", "event_chains", "topics", "e2e"])?;
    for (n, nv) in entries(&doc, ctx, "nodes")? {
        let nctx = format_path(&format_path(ctx, "nodes"), &n);
        only(
            &nv,
            &nctx,
            &[
                "fault_reaction",
                "supervise",
                "deadline_policy",
                "reservations",
                "arrival_ceiling",
            ],
        )?;
        let mut nr = NodeRealization::default();
        for (ep, ev) in entries(&nv, &nctx, "fault_reaction")? {
            let ectx = format_path(&format_path(&nctx, "fault_reaction"), &ep);
            only(&ev, &ectx, &["mechanism"])?;
            let mechanism = match yaml_string(&ev, "mechanism", &ectx)?.as_deref() {
                None => None,
                Some("qos") => Some(DetectMechanism::Qos),
                Some("diagnostics") => Some(DetectMechanism::Diagnostics),
                Some("application") => Some(DetectMechanism::Application),
                Some(other) => {
                    return Err(field_err(
                        &ectx,
                        "mechanism",
                        &format!(
                            "`{other}` is not a detection mechanism -- accepted: qos, \
                             diagnostics, application"
                        ),
                    ));
                }
            };
            nr.fault_reaction
                .insert(ep, FaultReactionRealization { mechanism });
        }
        for (rel, sv) in entries(&nv, &nctx, "supervise")? {
            let sctx = format_path(&format_path(&nctx, "supervise"), &rel);
            nr.supervise.insert(rel, supervise(&sv, &sctx)?);
        }
        let pctx = format_path(&nctx, "deadline_policy");
        for (p, pv) in entries(&nv, &nctx, "deadline_policy")? {
            let a = policy(&pv, &pctx, &p)?;
            nr.deadline_policy.insert(p, a);
        }
        for (ep, rv) in entries(&nv, &nctx, "reservations")? {
            let rctx = format_path(&format_path(&nctx, "reservations"), &ep);
            if ep
                .split_once('.')
                .is_none_or(|(k, e)| k.is_empty() || e.is_empty())
            {
                return Err(field_err(
                    &format_path(&nctx, "reservations"),
                    &ep,
                    "a reservation is keyed by the input it serves, `sub.<endpoint>` or \
                     `srv.<endpoint>`",
                ));
            }
            if !rv.is_hash() {
                return Err(type_err(
                    &format_path(&nctx, "reservations"),
                    &ep,
                    "`{ budget, period }`",
                    &rv,
                ));
            }
            only(&rv, &rctx, &["budget", "period"])?;
            let positive = |key: &str| -> Result<Duration, ParseError> {
                match yaml_duration_at(&rv, key, &rctx, true)? {
                    Some(d) if d.as_nanos() > 0 => Ok(d),
                    Some(d) => Err(field_err(
                        &rctx,
                        key,
                        &format!("must be a duration > 0, got {d}"),
                    )),
                    None => Err(field_err(
                        &rctx,
                        key,
                        "required: a reservation is a budget Q per period P, both with a unit \
                         (`{ budget: 2ms, period: 100ms }`)",
                    )),
                }
            };
            let budget = positive("budget")?;
            let period = positive("period")?;
            if budget > period {
                return Err(field_err(
                    &rctx,
                    "budget",
                    &format!(
                        "`budget` {budget} exceeds its `period` {period}: a server cannot run \
                         longer than its period"
                    ),
                ));
            }
            nr.reservations
                .insert(ep, ReservationRealization { budget, period });
        }
        // Since v0.3.72: how the target holds an input to its arrival curve.
        let actx = format_path(&nctx, "arrival_ceiling");
        for (ep, av) in entries(&nv, &nctx, "arrival_ceiling")? {
            if ep
                .split_once('.')
                .is_none_or(|(k, e)| k.is_empty() || e.is_empty())
            {
                return Err(field_err(
                    &actx,
                    &ep,
                    "an arrival ceiling is keyed by the input it holds to its arrival curve, \
                     `sub.<endpoint>` or `srv.<endpoint>`",
                ));
            }
            const ACCEPTED: &str =
                "an arrival ceiling is `monitor`, `{ enforce: defer }` or `{ enforce: drop }`";
            let ceiling = match &av {
                Yaml::String(s) if s == "monitor" => ArrivalCeiling::Monitor,
                Yaml::Hash(_) => {
                    let ectx = format_path(&actx, &ep);
                    only(&av, &ectx, &["enforce"])?;
                    match yaml_string(&av, "enforce", &ectx)?.as_deref() {
                        Some("defer") => ArrivalCeiling::Enforce(BeyondCurve::Defer),
                        Some("drop") => ArrivalCeiling::Enforce(BeyondCurve::Drop),
                        Some(other) => {
                            return Err(field_err(
                                &ectx,
                                "enforce",
                                &format!(
                                    "`{other}` is not what an enforced ceiling does beyond the \
                                     curve -- accepted: defer, drop"
                                ),
                            ));
                        }
                        None => {
                            return Err(field_err(
                                &ectx,
                                "enforce",
                                &format!("required: {ACCEPTED}"),
                            ));
                        }
                    }
                }
                Yaml::String(other) => {
                    return Err(field_err(
                        &actx,
                        &ep,
                        &format!("`{other}` is not an arrival ceiling: {ACCEPTED}"),
                    ));
                }
                other => return Err(type_err(&actx, &ep, ACCEPTED, other)),
            };
            nr.arrival_ceiling.insert(ep, ceiling);
        }
        out.nodes.insert(n, nr);
    }
    for (c, cv) in entries(&doc, ctx, "event_chains")? {
        let cctx = format_path(&format_path(ctx, "event_chains"), &c);
        only(&cv, &cctx, &["supervise", "deadline_policy"])?;
        let mut cr = ChainRealization::default();
        for (rel, sv) in entries(&cv, &cctx, "supervise")? {
            let sctx = format_path(&format_path(&cctx, "supervise"), &rel);
            cr.supervise.insert(rel, supervise(&sv, &sctx)?);
        }
        if !cv["deadline_policy"].is_badvalue() {
            cr.deadline_policy = Some(policy(&cv["deadline_policy"], &cctx, "deadline_policy")?);
        }
        out.event_chains.insert(c, cr);
    }
    for (t, tv) in entries(&doc, ctx, "topics")? {
        let tctx = format_path(&format_path(ctx, "topics"), &t);
        only(&tv, &tctx, &["e2e"])?;
        let tr = TopicRealization {
            e2e_carrier: realization_e2e(&tv["e2e"], &tctx)?,
        };
        out.topics.insert(t, tr);
    }
    // The target-wide default (since v0.3.70): every protected topic with no
    // `topics.<t>.e2e` of its own.
    out.e2e_carrier = realization_e2e(&doc["e2e"], ctx)?;
    Ok(out)
}

/// `e2e: { carrier: companion | native }` under `ctx` (a topic's
/// `realization.topics.<t>`, or `realization` for the target-wide default).
/// `None` when absent.
fn realization_e2e(ev: &Yaml, ctx: &str) -> Result<Option<E2eCarrier>, ParseError> {
    if ev.is_badvalue() {
        return Ok(None);
    }
    let ectx = format_path(ctx, "e2e");
    if !ev.is_hash() {
        return Err(type_err(
            ctx,
            "e2e",
            "`{ carrier: companion | native }`",
            ev,
        ));
    }
    if let Yaml::Hash(h) = ev
        && let Some(k) = h
            .keys()
            .map(|k| k.as_str().unwrap_or(""))
            .find(|k| *k != "carrier")
    {
        return Err(field_err(&ectx, k, "unknown key; accepted: carrier"));
    }
    Ok(Some(match yaml_string(ev, "carrier", &ectx)?.as_deref() {
        Some("companion") => E2eCarrier::Companion,
        Some("native") => E2eCarrier::Native,
        Some(other) => {
            return Err(field_err(
                &ectx,
                "carrier",
                &format!("`{other}` is not a carrier -- accepted: companion, native"),
            ));
        }
        None => {
            return Err(field_err(
                &ectx,
                "carrier",
                "required: how this target carries the protection, `companion` or `native`",
            ));
        }
    }))
}

/// `resume: { after: <n> periods | <duration> }` under a `supervise:`
/// (v0.3.2). `None` when absent.
fn parse_resume(v: &Yaml, ctx: &str) -> Result<Option<Resume>, ParseError> {
    let section = &v["resume"];
    if section.is_badvalue() {
        return Ok(None);
    }
    let rctx = &format_path(ctx, "resume");
    let Yaml::Hash(_) = section else {
        return Err(type_err(
            ctx,
            "resume",
            "`{ after: <n> periods }` or `{ after: <duration> }`",
            section,
        ));
    };
    reject_unknown_keys(section, rctx, Context::SuperviseResume)?;
    let required = || {
        field_err(
            rctx,
            "after",
            "required: how long the handed-back output may stay silent before the reaction \
             resumes it -- a count of the handing-back path's periods (`after: 3 periods`) or a \
             duration (`after: 100ms`)",
        )
    };
    let after = match &section["after"] {
        Yaml::BadValue | Yaml::Null => return Err(required()),
        Yaml::String(t) if t.trim().ends_with("periods") || t.trim().ends_with("period") => {
            let n = t
                .trim()
                .trim_end_matches("periods")
                .trim_end_matches("period")
                .trim();
            match n.parse::<u32>() {
                Ok(n) if n > 0 => ResumeAfter::Periods(n),
                _ => {
                    return Err(field_err(
                        rctx,
                        "after",
                        &format!(
                            "`{t}`: the count of periods is a positive whole number (`3 periods`)"
                        ),
                    ));
                }
            }
        }
        Yaml::Integer(i) => {
            return Err(field_err(
                rctx,
                "after",
                &format!("`after: {i}` has no unit -- write `{i} periods` or a duration (`{i}ms`)"),
            ));
        }
        _ => {
            let d = yaml_duration(section, "after")
                .map_err(|e| reframe(e, rctx))?
                .ok_or_else(required)?;
            if d.as_millis_f64() <= 0.0 {
                return Err(field_err(rctx, "after", "must be positive"));
            }
            ResumeAfter::Duration(d)
        }
    };
    Ok(Some(Resume { after }))
}

/// `early: { within: <duration>, drop: <speed> }` under a settle's
/// `supervise:` (v0.3.1). `None` when absent.
fn parse_early(v: &Yaml, ctx: &str, settle: bool) -> Result<Option<EarlyCheck>, ParseError> {
    let section = &v["early"];
    if section.is_badvalue() {
        return Ok(None);
    }
    if !settle {
        return Err(field_err(
            ctx,
            "early",
            "is a settle's response check (the observed field has started to decrease by `within`); \
             only a settle's `supervise:` takes it (`safe_state.settle: { ..., supervise: { \
             reaction, mechanism, observes, early: { within, decrease } } }`)",
        ));
    }
    let ectx = &format_path(ctx, "early");
    let Yaml::Hash(_) = section else {
        return Err(type_err(
            ctx,
            "early",
            "`{ within: <duration>, drop: <speed> }`",
            section,
        ));
    };
    reject_unknown_keys(section, ectx, Context::SuperviseEarly)?;
    let within = yaml_duration(section, "within")
        .map_err(|e| reframe(e, ectx))?
        .ok_or_else(|| {
            field_err(
                ectx,
                "within",
                "required: when the check runs, from the safe state's command (`within: 1019ms`)",
            )
        })?;
    if within.as_millis_f64() <= 0.0 {
        return Err(field_err(ectx, "within", "must be positive"));
    }
    // v0.3.25: `decrease`, a quantity of any dimension.
    let key = "decrease";
    let decrease_text = match &section[key] {
        Yaml::String(t) => t.clone(),
        Yaml::BadValue | Yaml::Null => {
            return Err(field_err(
                ectx,
                "decrease",
                "required: the least the observed field decreases by `within`, with its unit \
                 (`decrease: 0.15 m/s`)",
            ));
        }
        Yaml::Integer(i) => {
            return Err(field_err(
                ectx,
                key,
                &format!("`{key}: {i}` has no unit -- write it with one (`{key}: {i} m/s`)"),
            ));
        }
        Yaml::Real(r) => {
            return Err(field_err(
                ectx,
                key,
                &format!("`{key}: {r}` has no unit -- write it with one (`{key}: {r} m/s`)"),
            ));
        }
        other => return Err(type_err(ectx, key, "a quantity (`0.15 m/s`)", other)),
    };
    let q = rlx::value::quantity_literal(&decrease_text)
        .map_err(|d| field_err(ectx, key, &d.message))?;
    if !(q.si.is_finite() && q.si > 0.0) {
        return Err(field_err(
            ectx,
            key,
            &format!("`{decrease_text}` must be positive"),
        ));
    }
    Ok(Some(EarlyCheck {
        within,
        decrease_si: q.si,
        decrease_dim: q.dim.0,
        decrease_text,
    }))
}

/// A rate bound (phase 90 G2) at `key` of `context`, a frequency with its
/// unit (v0.3.21).
fn yaml_rate_bound(
    doc: &Yaml,
    key: &'static str,
    ctx: &str,
    context: Context,
) -> Result<Option<Bound>, ParseError> {
    Ok(yaml_hz(doc, key, ctx)?.map(|v| spelled(context, key, Quantity::Hz(v))))
}

/// `source:` (phase 10 B7): `requirement | measured | derived | analysed`,
/// or `{ measured: { max, n, period, margin } }`, or `{ measured: { margin,
/// terms: { <name>: { max, n, period } } } }`.
fn parse_source(v: &Yaml, ctx: &str) -> Result<BudgetSource, ParseError> {
    let kinds = || {
        SourceKind::ALL
            .iter()
            .map(|k| k.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let kind_of = |name: &str| {
        SourceKind::ALL
            .into_iter()
            .find(|k| k.as_str() == name)
            .ok_or_else(|| {
                field_err(
                    ctx,
                    "source",
                    &format!("`{name}` is not a source -- accepted: {}", kinds()),
                )
            })
    };
    match v {
        Yaml::String(s) => Ok(BudgetSource {
            kind: kind_of(s)?,
            measured: None,
            derived: None,
        }),
        Yaml::Hash(h) if h.len() == 1 => {
            let (k, body) = h.iter().next().expect("len == 1");
            let kind = kind_of(&yaml_str_owned(k))?;
            if kind == SourceKind::Derived {
                return Ok(BudgetSource {
                    kind,
                    measured: None,
                    derived: Some(Box::new(parse_derivation(
                        body,
                        &format_path(ctx, "source.derived"),
                    )?)),
                });
            }
            if kind != SourceKind::Measured {
                return Err(field_err(
                    ctx,
                    "source",
                    &format!(
                        "only `measured` carries observations and `derived` a derivation \
                         record; write `source: {kind}`"
                    ),
                ));
            }
            let mctx = &format_path(ctx, "source.measured");
            reject_unknown_keys(body, mctx, Context::Measured)?;
            note_deprecated(
                format_path(ctx, "source"),
                "source: { measured: { ... } }",
                "the number alone here, the observations under `measured:` in the target's platform file",
                "observations hold for the target they were taken on, and a contract is read \
                 for every target; the bound keeps its value as the designed one \
                 (contract-semantics.md, register K11 and K12)",
            );
            let margin = yaml_f64(body, "margin", mctx)?.ok_or_else(|| {
                field_err(
                    mctx,
                    "margin",
                    "required: the margin over the observed maximum, a fraction (`0.2`)",
                )
            })?;
            if !(margin.is_finite() && margin >= 0.0) {
                return Err(field_err(mctx, "margin", "must be a fraction >= 0"));
            }
            let term =
                |t: &Yaml, tctx: &str, name: Option<String>| -> Result<MeasuredTerm, ParseError> {
                    let max = yaml_duration(t, "max")
                        .map_err(|e| reframe(e, tctx))?
                        .ok_or_else(|| {
                            field_err(tctx, "max", "required: the largest value observed")
                        })?;
                    let n = match &t["n"] {
                        Yaml::BadValue | Yaml::Null => None,
                        Yaml::Integer(i) if *i > 0 => Some(*i as u64),
                        other => return Err(type_err(tctx, "n", "a positive sample count", other)),
                    };
                    Ok(MeasuredTerm {
                        name,
                        max,
                        n,
                        period: yaml_duration(t, "period").map_err(|e| reframe(e, tctx))?,
                    })
                };
            let terms = match (&body["terms"], body["max"].is_badvalue()) {
                (Yaml::BadValue, true) => {
                    return Err(field_err(
                        mctx,
                        "max",
                        "required: the observed maximum (`max`), or several terms (`terms`)",
                    ));
                }
                (Yaml::BadValue, false) => vec![term(body, mctx, None)?],
                (Yaml::Hash(th), true) => {
                    let tctx = &format_path(mctx, "terms");
                    let mut out = Vec::new();
                    for (tk, tv) in th {
                        let name = yaml_str_owned(tk);
                        let one = &format_path(tctx, &name);
                        reject_unknown_keys(tv, one, Context::MeasuredTerm)?;
                        out.push(term(tv, one, Some(name))?);
                    }
                    if out.is_empty() {
                        return Err(field_err(mctx, "terms", "names no term"));
                    }
                    out
                }
                (Yaml::Hash(_), false) => {
                    return Err(field_err(
                        mctx,
                        "terms",
                        "state one maximum (`max`) or several terms (`terms`), not both",
                    ));
                }
                (other, _) => {
                    return Err(type_err(
                        mctx,
                        "terms",
                        "a map of name -> { max, n, period }",
                        other,
                    ));
                }
            };
            Ok(BudgetSource {
                kind,
                measured: Some(Measurement {
                    margin,
                    terms,
                    run: yaml_string(body, "run", mctx)?,
                }),
                derived: None,
            })
        }
        other => Err(type_err(
            ctx,
            "source",
            "a source name, `{ measured: { max, n, margin } }` or `{ derived: { by, version } }`",
            other,
        )),
    }
}

/// `source: { derived: { by, version, sha256, inputs, trace } }` (phase 91
/// E1). The record is read as written: nothing here can check it against
/// the extension, so it is only refused when it is malformed.
fn parse_derivation(v: &Yaml, ctx: &str) -> Result<Derivation, ParseError> {
    if !matches!(v, Yaml::Hash(_)) {
        return Err(type_err(
            ctx,
            "",
            "a map `{ by, version, sha256, inputs, trace }`",
            v,
        ));
    }
    reject_unknown_keys(v, ctx, Context::Derived)?;
    let by = yaml_string(v, "by", ctx)?
        .ok_or_else(|| field_err(ctx, "by", "required: the extension that derived the value"))?;
    if !is_dotted_name(&by) {
        return Err(field_err(
            ctx,
            "by",
            &format!("`{by}` is not an extension name: dotted lowercase words (`vehicle.braking`)"),
        ));
    }
    let version = yaml_scalar_text(v, "version", ctx)?
        .ok_or_else(|| field_err(ctx, "version", "required: the extension's version"))?;
    if !is_semver(&version) {
        return Err(field_err(
            ctx,
            "version",
            &format!("`{version}` is not a version: `MAJOR.MINOR.PATCH` (`1.0.0`)"),
        ));
    }
    let sha256 = yaml_string(v, "sha256", ctx)?;
    if let Some(h) = &sha256
        && !(h.len() == 64 && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
    {
        return Err(field_err(
            ctx,
            "sha256",
            "64 lowercase hex digits: the sha256 of the extension's canonical form",
        ));
    }
    let mut inputs = Vec::new();
    match &v["inputs"] {
        Yaml::BadValue | Yaml::Null => {}
        Yaml::Hash(h) => {
            for (k, val) in h {
                let name = yaml_str_owned(k);
                let text = match val {
                    Yaml::String(t) | Yaml::Real(t) => t.clone(),
                    Yaml::Integer(i) => i.to_string(),
                    Yaml::Boolean(b) => b.to_string(),
                    other => {
                        return Err(type_err(
                            &format_path(ctx, "inputs"),
                            &name,
                            "a scalar, the value as the derivation read it",
                            other,
                        ));
                    }
                };
                inputs.push((name, text));
            }
        }
        other => return Err(type_err(ctx, "inputs", "a map of name -> value", other)),
    }
    let mut trace = Vec::new();
    match &v["trace"] {
        Yaml::BadValue | Yaml::Null => {}
        Yaml::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                match item {
                    Yaml::String(t) => trace.push(t.clone()),
                    other => {
                        return Err(type_err(
                            ctx,
                            &format!("trace[{i}]"),
                            "a line of text",
                            other,
                        ));
                    }
                }
            }
        }
        other => return Err(type_err(ctx, "trace", "a list of lines", other)),
    }
    Ok(Derivation {
        by,
        version,
        sha256,
        inputs,
        trace,
    })
}

/// A dotted lowercase name: `vehicle.braking`, `machine.iso13855`.
pub(crate) fn is_dotted_name(s: &str) -> bool {
    !s.is_empty()
        && s.split('.').all(|w| {
            let mut c = w.chars();
            matches!(c.next(), Some('a'..='z'))
                && c.all(|ch| matches!(ch, 'a'..='z' | '0'..='9' | '_'))
        })
}

/// `MAJOR.MINOR.PATCH`, digits only.
pub(crate) fn is_semver(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// A scalar's text whatever YAML typed it as: `version: 1.0.0` is a string
/// but `version: 1.0` would be a real, and the message should be about the
/// version, not the YAML type.
fn yaml_scalar_text(doc: &Yaml, key: &str, ctx: &str) -> Result<Option<String>, ParseError> {
    match &doc[key] {
        Yaml::BadValue | Yaml::Null => Ok(None),
        Yaml::String(t) | Yaml::Real(t) => Ok(Some(t.clone())),
        Yaml::Integer(i) => Ok(Some(i.to_string())),
        other => Err(type_err(ctx, key, "a version, `MAJOR.MINOR.PATCH`", other)),
    }
}

/// A guard group in the two shapes phase 71 established: a bare list is
/// any-of (losing any member is the fault), `{ all_of: [...] }` is a
/// redundant set (lost only when every member is). The redundant set is a
/// function's shape only: inline in `hazards.<h>.monitors` it was removed in
/// v0.1.59 (phase 90 G7), and [`parse_hazard_guard`] refuses it.
fn parse_guard_group(v: &Yaml, ctx: &str, key: &str) -> Result<MonitorGroup, ParseError> {
    match v {
        Yaml::String(t) => Ok(MonitorGroup {
            members: vec![t.clone()],
            all_of: false,
        }),
        Yaml::Array(_) => Ok(MonitorGroup {
            members: yaml_direct_string_list(v, key, ctx)?,
            all_of: false,
        }),
        Yaml::Hash(_) => {
            reject_unknown_keys(v, ctx, Context::Function)?;
            let members = yaml_string_list(v, "all_of", ctx)?;
            if members.len() < 2 {
                return Err(field_err(
                    ctx,
                    "all_of",
                    "a redundant group needs at least two members — a single topic is \
                     written bare",
                ));
            }
            Ok(MonitorGroup {
                members,
                all_of: true,
            })
        }
        other => Err(type_err(
            ctx,
            key,
            "a topic name, a list of them, or `{ all_of: [...] }`",
            other,
        )),
    }
}

/// One `hazards.<h>.monitors[i]`: a topic, a list of them, or a function's
/// name. A mapping is refused: its only key was the inline `all_of`, removed
/// in v0.1.59 (phase 90 G7) for the same group named in `functions:`, and the
/// removed row's message says so.
fn parse_hazard_guard(v: &Yaml, ctx: &str, key: &str) -> Result<MonitorGroup, ParseError> {
    if let Yaml::Hash(_) = v {
        reject_unknown_keys(v, ctx, Context::HazardMonitor)?;
        return Err(type_err(
            ctx,
            key,
            "a topic name, a list of them, or the name of a capability",
            v,
        ));
    }
    parse_guard_group(v, ctx, key)
}

fn parse_functions(doc: &Yaml, ctx: &str) -> Result<BTreeMap<String, FunctionDecl>, ParseError> {
    let mut out = BTreeMap::new();
    let key = "capabilities";
    let section = &doc[key];
    if section.is_badvalue() {
        return Ok(out);
    }
    let hash = section
        .as_hash()
        .ok_or_else(|| type_err(ctx, key, "a mapping", section))?;
    for (k, v) in hash {
        let name = yaml_str_owned(k);
        let fctx = format_path(ctx, &format!("{key}.{name}"));
        out.insert(name, parse_function(v, &fctx)?);
    }
    Ok(out)
}

/// One `functions.<name>`: the three guard-group shapes phase 75 accepts, or
/// (v0.1.46) a VALUE function, `{ of: [...], when: {...} }`.
///
/// The map form is closed three ways. `all_of` is a redundant group and
/// takes no predicate: "lost by value when every member is" is not a thing
/// any detector evaluates. `of` without `when` is the bare list spelled
/// twice, and `when` without `of` reads no topic -- both refused, so each
/// meaning has one spelling.
fn parse_function(v: &Yaml, ctx: &str) -> Result<FunctionDecl, ParseError> {
    let Yaml::Hash(_) = v else {
        return Ok(FunctionDecl {
            group: parse_guard_group(v, ctx, "capabilities.<name>")?,
            when: None,
            m: None,
        });
    };
    reject_unknown_keys(v, ctx, Context::Function)?;
    let has = |key: &str| !v[key].is_badvalue();
    if has("m") && !has("all_of") {
        return Err(field_err(
            ctx,
            "m",
            "`m` counts the members of a redundant group -- only beside `all_of:`",
        ));
    }
    match (has("all_of"), has("of"), has("when")) {
        (true, false, false) => {
            let group = parse_guard_group(v, ctx, "capabilities.<name>")?;
            let m = match yaml_u32(v, "m", ctx)? {
                None => None,
                Some(m) if m >= 1 && (m as usize) <= group.members.len() => Some(m),
                Some(m) => {
                    return Err(field_err(
                        ctx,
                        "m",
                        &format!(
                            "`m: {m}` -- a group of {} members is held by 1 to {} of them",
                            group.members.len(),
                            group.members.len()
                        ),
                    ));
                }
            };
            Ok(FunctionDecl {
                group,
                when: None,
                m,
            })
        }
        (true, _, _) => Err(field_err(
            ctx,
            "all_of",
            "a redundant group takes no `of:` or `when:` -- a value capability is `{ of: [...], \
             when: {...} }`, lost by value on ANY member, and a redundant group is lost only by \
             silence",
        )),
        (false, true, true) => {
            let members = parse_string_or_list(v, "of", ctx)?;
            if members.is_empty() {
                return Err(field_err(
                    ctx,
                    "of",
                    "a value capability reads at least one topic",
                ));
            }
            Ok(FunctionDecl {
                group: MonitorGroup {
                    members,
                    all_of: false,
                },
                when: parse_predicate(v, ctx)?,
                m: None,
            })
        }
        (false, true, false) => Err(field_err(
            ctx,
            "of",
            "`of:` without `when:` is the plain list written twice -- write the members bare \
             (`functions.<name>: [...]`), or add the `when:` that loses the function by value",
        )),
        (false, false, true) => Err(field_err(
            ctx,
            "when",
            "a predicate needs the topics it reads -- write `{ of: [<topic>], when: {...} }`",
        )),
        (false, false, false) => Err(field_err(
            ctx,
            "all_of",
            "an empty mapping -- a capability is a topic, a list, `{ all_of: [...] }` or \
             `{ of: [...], when: {...} }`",
        )),
    }
}

/// `when: { field: <name>, <op>: <constant> }` (v0.1.46), on a hazard or a
/// value function. Exactly one operator key; an ordering operator needs a
/// number. `None` when the key is absent.
fn parse_predicate(doc: &Yaml, ctx: &str) -> Result<Option<ValuePredicate>, ParseError> {
    let section = &doc["when"];
    if section.is_badvalue() {
        return Ok(None);
    }
    let pctx = &format_path(ctx, "when");
    let Yaml::Hash(_) = section else {
        return Err(type_err(
            ctx,
            "when",
            "a mapping `{ field: <name>, <op>: <constant> }`",
            section,
        ));
    };
    parse_predicate_map(section, pctx).map(Some)
}

/// One predicate mapping, `{ field: <name>, <op>: <constant> }`, at `pctx`:
/// a `when:` or one entry of a mode's `commands`.
fn parse_predicate_map(section: &Yaml, pctx: &str) -> Result<ValuePredicate, ParseError> {
    reject_unknown_keys(section, pctx, Context::Predicate)?;
    let field = yaml_string(section, "field", pctx)?.ok_or_else(|| {
        field_err(
            pctx,
            "field",
            "required: the message field the predicate reads, a dotted path from the root",
        )
    })?;
    if field.is_empty() || field.split('.').any(str::is_empty) {
        return Err(field_err(
            pctx,
            "field",
            &format!("`{field}` is not a field path -- dot-separated names, none empty"),
        ));
    }
    let ops: Vec<CompareOp> = CompareOp::ALL
        .into_iter()
        .filter(|op| !section[op.key()].is_badvalue())
        .collect();
    let accepted = CompareOp::ALL.map(CompareOp::key).join(", ");
    let op = match ops.as_slice() {
        [one] => *one,
        [] => {
            return Err(field_err(
                pctx,
                "field",
                &format!("no operator -- write exactly one of {accepted} with the constant"),
            ));
        }
        many => {
            let named: Vec<&str> = many.iter().map(|o| o.key()).collect();
            return Err(field_err(
                pctx,
                named[1],
                &format!(
                    "{} operators ({}) -- a predicate has exactly one. There are no \
                     conjunctions: a second condition is a second capability",
                    many.len(),
                    named.join(", ")
                ),
            ));
        }
    };
    let raw = &section[op.key()];
    // v0.3.18: a number read from the launch tree or a `let:` entry, of any
    // dimension (the grammar does not know the field's), in SI units.
    if let Some(text) = ref_text(raw) {
        let at = format_path(pctx, op.key());
        let value = match read_reference(text, &at, values::ANY)? {
            Some(si) => PredicateValue::Float(si),
            None => PredicateValue::Read(text.to_string()),
        };
        return Ok(ValuePredicate { field, op, value });
    }
    let value = match raw {
        Yaml::Boolean(b) => PredicateValue::Bool(*b),
        Yaml::Integer(i) => PredicateValue::Int(*i),
        Yaml::Real(r) => PredicateValue::Float(
            r.parse()
                .map_err(|_| type_err(pctx, op.key(), "a number", raw))?,
        ),
        Yaml::String(t) => PredicateValue::from_text(t),
        other => {
            return Err(type_err(
                pctx,
                op.key(),
                "a scalar constant: a bool, a number, a message constant name or a string",
                other,
            ));
        }
    };
    if op.is_ordering() && value.as_f64().is_none() {
        return Err(field_err(
            pctx,
            op.key(),
            &format!(
                "`{}: {value}` -- an ordering operator compares numbers; use `equals` or \
                 `not_equals` for anything else",
                op.key()
            ),
        ));
    }
    Ok(ValuePredicate { field, op, value })
}

/// `modes.<m>.commands` (v0.3.13): `{ <topic>: [<predicate>, ...] }`.
fn parse_commands(
    doc: &Yaml,
    ctx: &str,
) -> Result<BTreeMap<String, Vec<ValuePredicate>>, ParseError> {
    let mut out = BTreeMap::new();
    let section = &doc["commands"];
    if section.is_badvalue() {
        return Ok(out);
    }
    let hash = section.as_hash().ok_or_else(|| {
        type_err(
            ctx,
            "commands",
            "a mapping `{ <topic>: [{ field, <op>: <constant> }, ...] }`",
            section,
        )
    })?;
    if hash.is_empty() {
        return Err(field_err(
            ctx,
            "commands",
            "an empty mapping -- name the topic this level commands, or omit the key",
        ));
    }
    let cctx = format_path(ctx, "commands");
    for (k, v) in hash {
        let topic = yaml_str_owned(k);
        let items: Vec<&Yaml> = match v {
            Yaml::Array(items) => items.iter().collect(),
            Yaml::Hash(_) => vec![v],
            other => {
                return Err(type_err(
                    &cctx,
                    &topic,
                    "a list of predicates `[{ field, <op>: <constant> }, ...]`",
                    other,
                ));
            }
        };
        if items.is_empty() {
            return Err(field_err(
                &cctx,
                &topic,
                "no predicate -- a commanded topic states what its messages satisfy",
            ));
        }
        let mut preds = Vec::new();
        for (i, item) in items.into_iter().enumerate() {
            let pctx = format_path(&cctx, &format!("{topic}[{i}]"));
            let Yaml::Hash(_) = item else {
                return Err(type_err(
                    &cctx,
                    &format!("{topic}[{i}]"),
                    "a mapping `{ field: <name>, <op>: <constant> }`",
                    item,
                ));
            };
            preds.push(parse_predicate_map(item, &pctx)?);
        }
        out.insert(topic, preds);
    }
    Ok(out)
}

/// `independence:` at a manifest's top (v0.3.13): a list of
/// `{ of: [...], not_sharing: [...] }`.
/// `exports:` on a manifest scope (since v0.3.68, register K55,
/// `docs/design/visibility-and-exports.md`): `{ out, in, services: { server,
/// client }, actions: { server, client } }`, each a list of names relative
/// to the scope's namespace. Present, even empty, the scope is closed.
fn parse_exports(doc: &Yaml, ctx: &str) -> Result<Option<ExportsDecl>, ParseError> {
    let section = &doc["exports"];
    match section {
        Yaml::BadValue => return Ok(None),
        Yaml::Hash(_) => {}
        Yaml::Null => {
            return Err(field_err(
                ctx,
                "exports",
                "an empty `exports:` closes the scope with nothing exported: write                  `exports: {}` to say so, or delete the key to leave the scope open",
            ));
        }
        other => {
            return Err(type_err(
                ctx,
                "exports",
                "a mapping `{ out: [..], in: [..], services: {..}, actions: {..} }`",
                other,
            ));
        }
    }
    let ectx = format_path(ctx, "exports");
    reject_unknown_keys(section, &ectx, Context::Exports)?;
    let sides = |key: &str| -> Result<ExportSides, ParseError> {
        let y = &section[key];
        match y {
            Yaml::BadValue | Yaml::Null => Ok(ExportSides::default()),
            Yaml::Hash(_) => {
                let sctx = format_path(&ectx, key);
                reject_unknown_keys(y, &sctx, Context::ExportSides)?;
                Ok(ExportSides {
                    server: yaml_string_list(y, "server", &sctx)?,
                    client: yaml_string_list(y, "client", &sctx)?,
                })
            }
            other => Err(type_err(
                &ectx,
                key,
                "a mapping `{ server: [..], client: [..] }`",
                other,
            )),
        }
    };
    Ok(Some(ExportsDecl {
        out: yaml_string_list(section, "out", &ectx)?,
        inbound: yaml_string_list(section, "in", &ectx)?,
        services: sides("services")?,
        actions: sides("actions")?,
    }))
}

/// `topics.<t>.visibility` (since v0.3.68): `private | public`.
fn parse_visibility(yaml: &Yaml, ctx: &str) -> Result<Option<Visibility>, ParseError> {
    match yaml_string(yaml, "visibility", ctx)?.as_deref() {
        None => Ok(None),
        Some("private") => Ok(Some(Visibility::Private)),
        Some("public") => Ok(Some(Visibility::Public)),
        Some(other) => Err(field_err(
            ctx,
            "visibility",
            &format!(
                "`visibility: {other}` is not a visibility: `private` (no consumer outside \
                 the declaring scope) or `public` (the default). There is no tree-wide \
                 level: give the tree's root scope an `exports:` block instead"
            ),
        )),
    }
}

fn parse_independence(doc: &Yaml, ctx: &str) -> Result<Vec<IndependenceDecl>, ParseError> {
    let section = &doc["independence"];
    let items = match section {
        Yaml::BadValue => return Ok(Vec::new()),
        Yaml::Array(items) => items,
        other => {
            return Err(type_err(
                ctx,
                "independence",
                "a list of `{ of: [...], coupling_factors: [...] }`",
                other,
            ));
        }
    };
    let mut out = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let ictx = format_path(ctx, &format!("independence[{i}]"));
        reject_unknown_keys(item, &ictx, Context::Independence)?;
        let of = yaml_string_list(item, "of", &ictx)?;
        if of.len() < 2 {
            return Err(field_err(
                &ictx,
                "of",
                "independence is between at least two nodes or capabilities",
            ));
        }
        let key = "coupling_factors";
        let mut not_sharing: Vec<SharedFact> = Vec::new();
        for raw in parse_string_or_list(item, key, &ictx)? {
            let fact = match raw.as_str() {
                "process" => SharedFact::Process,
                "container" => SharedFact::Container,
                "cpus" => SharedFact::Cpus,
                "host" => {
                    return Err(field_err(
                        &ictx,
                        key,
                        "`host` is not a fact one model can check: every node of one resolved model runs on one host, so independence across hosts is the separation of two models -- accepted: process, container, cpus",
                    ));
                }
                other => {
                    return Err(field_err(
                        &ictx,
                        key,
                        &format!(
                            "`{other}` is not a coupling factor this checker has -- accepted: process, container, cpus"
                        ),
                    ));
                }
            };
            if !not_sharing.contains(&fact) {
                not_sharing.push(fact);
            }
        }
        if not_sharing.is_empty() {
            return Err(field_err(
                &ictx,
                key,
                "required: at least one of process, container, cpus",
            ));
        }
        out.push(IndependenceDecl { of, not_sharing });
    }
    Ok(out)
}

/// `<node>.<parameter>`, split at the first dot.
fn parse_param_ref(raw: &str, ctx: &str, key: &str) -> Result<ParamRef, ParseError> {
    match raw.split_once('.') {
        Some((node, name)) if !node.is_empty() && !name.is_empty() => Ok(ParamRef {
            node: node.to_string(),
            name: name.to_string(),
        }),
        _ => Err(field_err(
            ctx,
            key,
            &format!(
                "`{raw}` does not name a parameter -- write `<node>.<parameter>`, the node as \
                 `nodes:` spells it (`mrm_handler.takeover_request_timeout`)"
            ),
        )),
    }
}

/// `yaml_duration` reports with an empty context; put the real one back.
fn reframe(e: ParseError, ctx: &str) -> ParseError {
    match e {
        ParseError::Field { path, message } => ParseError::Field {
            path: format_path(ctx, &path),
            message,
        },
        other => other,
    }
}

/// `modes.<m>.dwell` (play_launch phase 107 D, v0.3.33): `{ min, max,
/// param, source }`. The bound holds `min`; the second value is `max` when
/// written. The same checks as the range form of `min_dwell`.
fn parse_dwell(doc: &Yaml, ctx: &str) -> Result<(Option<Bound>, Option<Duration>), ParseError> {
    let section = &doc["dwell"];
    let wctx = &format_path(ctx, "dwell");
    let Yaml::Hash(_) = section else {
        return Err(type_err(
            ctx,
            "dwell",
            "a mapping `{ min, max, param, source }` (a bare duration is `{ min: <d> }`)",
            section,
        ));
    };
    reject_unknown_keys(section, wctx, Context::Dwell)?;
    if !section["supervise"].is_badvalue() {
        return Err(field_err(
            wctx,
            "supervise",
            "a dwell is a least time the level lasts, not a budget something can overrun: \
             there is nothing to supervise",
        ));
    }
    let read_min = ref_text(&section["min"]).is_some();
    let read_max = ref_text(&section["max"]).is_some();
    let min = yaml_duration_at(section, "min", wctx, true)?;
    if min.is_none() && !read_min {
        return Err(field_err(
            wctx,
            "min",
            "required: the least time the level lasts while available, with a unit (`10s`)",
        ));
    }
    let max = yaml_duration_at(section, "max", wctx, true)?;
    if (read_min || read_max) && !section["source"].is_badvalue() {
        return Err(field_err(
            wctx,
            "source",
            "source-on-reference: a value read from the launch tree has its provenance \
             recorded automatically, so `source:` beside a reference states a second, \
             competing origin. Delete `source:`",
        ));
    }
    let Some(min) = min else {
        // A value read from the launch tree with no value yet: unknown.
        return Ok((None, None));
    };
    if read_max && max.is_none() {
        return Ok((None, None));
    }
    if min.as_millis_f64() <= 0.0 {
        return Err(field_err(
            wctx,
            "min",
            "a dwell of zero is no dwell -- the level would be left the moment it was entered",
        ));
    }
    if let Some(max) = max
        && max < min
    {
        return Err(field_err(
            wctx,
            "max",
            &format!(
                "`max` ({max}) is below `min` ({min}): the longest the level lasts cannot be \
                 shorter than the least time it promises"
            ),
        ));
    }
    let param = yaml_string(section, "param", wctx)?
        .map(|raw| parse_param_ref(&raw, wctx, "param"))
        .transpose()?;
    let source = if section["source"].is_badvalue() {
        None
    } else {
        Some(parse_source(&section["source"], wctx)?)
    };
    let mut b = spelled(Context::Mode, "dwell", Quantity::Duration(min));
    b.param = param.map(ParamBinding::Node);
    b.source = source;
    Ok((Some(b), max))
}

/// One `modes.<m>.transitions[i]` (v0.3.33) as written, before it is
/// told apart into the exit or the advance it means.
struct WrittenTransition {
    to: String,
    holds: String,
    at: String,
}

/// `modes.<m>.transitions` (play_launch phase 107 D, v0.3.33): a list of
/// `{ to, guard: { holds } }`. A guard tests a capability holding only.
fn parse_transitions(doc: &Yaml, ctx: &str) -> Result<Vec<WrittenTransition>, ParseError> {
    let section = &doc["transitions"];
    let items = match section {
        Yaml::BadValue | Yaml::Null => return Ok(Vec::new()),
        Yaml::Array(items) => items,
        other => {
            return Err(type_err(
                ctx,
                "transitions",
                "a list of `{ to: <mode>, guard: { holds: <capability> } }`",
                other,
            ));
        }
    };
    let mut out = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let key = format!("transitions[{i}]");
        let tctx = format_path(ctx, &key);
        let Yaml::Hash(_) = item else {
            return Err(type_err(
                ctx,
                &key,
                "a mapping `{ to: <mode>, guard: { holds: <capability> } }`",
                item,
            ));
        };
        reject_unknown_keys(item, &tctx, Context::Transition)?;
        let to = yaml_string(item, "to", &tctx)?
            .ok_or_else(|| field_err(&tctx, "to", "required: the mode the transition takes"))?;
        let guard = &item["guard"];
        let gctx = format_path(&tctx, "guard");
        let Yaml::Hash(_) = guard else {
            if guard.is_badvalue() {
                return Err(field_err(
                    &tctx,
                    "guard",
                    "required: when the transition is taken, `{ holds: <capability> }`",
                ));
            }
            return Err(type_err(
                &tctx,
                "guard",
                "a mapping `{ holds: <capability> }`",
                guard,
            ));
        };
        if !guard["lost"].is_badvalue() {
            return Err(field_err(
                &gctx,
                "lost",
                "a guard tests a capability HOLDING: what losing one does is the level's \
                 `fallback:` sequence, not a transition",
            ));
        }
        reject_unknown_keys(guard, &gctx, Context::Guard)?;
        let holds = yaml_string(guard, "holds", &gctx)?.ok_or_else(|| {
            field_err(
                &gctx,
                "holds",
                "required: the capability whose holding takes the transition",
            )
        })?;
        out.push(WrittenTransition {
            to,
            holds,
            at: tctx,
        });
    }
    Ok(out)
}

/// `modes.<m>.requires` (v0.3.33 accepts `{ lost: <capability> }` items):
/// the names that must hold, and the names of which one must be lost.
fn parse_requires(doc: &Yaml, ctx: &str) -> Result<(Vec<String>, Vec<String>), ParseError> {
    let Yaml::Array(items) = &doc["requires"] else {
        return Ok((parse_string_or_list(doc, "requires", ctx)?, Vec::new()));
    };
    let (mut held, mut lost) = (Vec::new(), Vec::new());
    for (i, item) in items.iter().enumerate() {
        let key = format!("requires[{i}]");
        match item {
            Yaml::String(_) | Yaml::Integer(_) | Yaml::Real(_) | Yaml::Boolean(_) => {
                held.push(yaml_str_owned(item));
            }
            Yaml::Hash(_) => {
                let ictx = format_path(ctx, &key);
                reject_unknown_keys(item, &ictx, Context::RequiresItem)?;
                let name = yaml_string(item, "lost", &ictx)?.ok_or_else(|| {
                    field_err(
                        &ictx,
                        "lost",
                        "required: the capability of which at least one must be lost",
                    )
                })?;
                lost.push(name);
            }
            other => {
                return Err(type_err(
                    ctx,
                    &key,
                    "a capability name or `{ lost: <capability> }`",
                    other,
                ));
            }
        }
    }
    Ok((held, lost))
}

fn parse_modes(doc: &Yaml, ctx: &str) -> Result<BTreeMap<String, ModeDecl>, ParseError> {
    let mut out = BTreeMap::new();
    let section = &doc["modes"];
    if section.is_badvalue() {
        return Ok(out);
    }
    let hash = section
        .as_hash()
        .ok_or_else(|| type_err(ctx, "modes", "a mapping", section))?;
    // The next level of each level in the file's fallback sequences: what
    // tells a downward transition (the old `advance:`) from any other (the
    // old `exit:`). A list that fails to parse is reported in the loop.
    let mut next_level: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (k, v) in hash {
        let mctx = format_path(ctx, &format!("modes.{}", yaml_str_owned(k)));
        if let Ok(fallback) = parse_string_or_list(v, "fallback", &mctx) {
            for w in fallback.windows(2) {
                let n = next_level.entry(w[0].clone()).or_default();
                if !n.contains(&w[1]) {
                    n.push(w[1].clone());
                }
            }
        }
    }
    for (k, v) in hash {
        let name = yaml_str_owned(k);
        let mctx = format_path(ctx, &format!("modes.{name}"));
        reject_unknown_keys(v, &mctx, Context::Mode)?;
        let overrides = parse_mode_overrides(v, &mctx)?;
        let has_dwell = !v["dwell"].is_badvalue();
        let (min_dwell, dwell_max) = if has_dwell {
            parse_dwell(v, &mctx)?
        } else {
            (None, None)
        };
        let mut exit: Option<ModeExit> = None;
        let mut exit_key = "transitions".to_string();
        let mut advance: Option<ModeAdvance> = None;
        let mut advance_key = "transitions".to_string();
        for t in parse_transitions(v, &mctx)? {
            let nexts = next_level.get(&name).map(Vec::as_slice).unwrap_or_default();
            let downward = nexts.contains(&t.to);
            if downward && nexts.len() > 1 {
                return Err(ParseError::Field {
                    path: t.at,
                    message: format!(
                        "`{name}` is followed by {} in different fallback sequences, so a \
                         transition to `{}` cannot say whether it leaves the dwell early \
                         (to the next level) or ends the sequence there. Give the level one \
                         next level",
                        nexts
                            .iter()
                            .map(|n| format!("`{n}`"))
                            .collect::<Vec<_>>()
                            .join(" and "),
                        t.to
                    ),
                });
            }
            let kind = if downward {
                "to the next level of the fallback sequence"
            } else {
                "out of the fallback sequence"
            };
            let taken = if downward {
                advance.is_some()
            } else {
                exit.is_some()
            };
            if taken {
                return Err(ParseError::Field {
                    path: t.at,
                    message: format!("a level has at most one transition {kind}"),
                });
            }
            let at =
                t.at.rsplit_once('.')
                    .map_or(t.at.clone(), |(_, k)| k.to_string());
            if downward {
                advance = Some(ModeAdvance { holds: t.holds });
                advance_key = at;
            } else {
                exit = Some(ModeExit {
                    holds: t.holds,
                    to: t.to,
                });
                exit_key = at;
            }
        }
        if advance.is_some() && min_dwell.is_none() && !has_dwell {
            return Err(field_err(
                &mctx,
                &advance_key,
                "leaving a dwell early is only for a level with a `dwell:` -- a level \
                 without one is left at once anyway",
            ));
        }
        let (requires, requires_lost) = parse_requires(v, &mctx)?;
        if let Some(both) = requires_lost.iter().find(|f| requires.contains(f)) {
            return Err(field_err(
                &mctx,
                "requires",
                &format!(
                    "`{both}` is required both held and lost: the level would need it held and \
                     lost at once, so it could never be available"
                ),
            ));
        }
        // A transition is a way out of a TIMED level only. On a level with
        // no dwell it would be a general mode transition, which the grammar
        // deliberately does not have (`operational-modes.md`).
        if exit.is_some() && min_dwell.is_none() && !has_dwell {
            return Err(field_err(
                &mctx,
                &exit_key,
                "a transition is only for a level with a `dwell:` -- add the dwell this \
                 level waits out, or drop the transition. A general mode transition is not \
                 in the grammar",
            ));
        }
        out.insert(
            name,
            ModeDecl {
                description: yaml_string(v, "description", &mctx)?,
                requires,
                fallback: parse_string_or_list(v, "fallback", &mctx)?,
                reaction: yaml_string(v, "reaction", &mctx)?,
                overrides,
                min_dwell,
                dwell_max,
                exit,
                advance,
                requires_lost,
                within: yaml_bound(v, "within", &mctx, Context::Mode)?,
                commands: parse_commands(v, &mctx)?,
            },
        );
    }
    Ok(out)
}

/// `overrides:` is a nested mapping mirroring the contract's own shape, and
/// it is flattened to `(dotted target, value)` pairs here — the checker
/// resolves the target when it runs the mode. Flattening at parse time
/// keeps the type one shape rather than a partial mirror of every
/// declaration struct.
fn parse_mode_overrides(doc: &Yaml, ctx: &str) -> Result<Vec<ModeOverride>, ParseError> {
    let section = &doc["overrides"];
    if section.is_badvalue() {
        return Ok(Vec::new());
    }
    let ctx = &format_path(ctx, "overrides");
    let mut out = Vec::new();
    fn walk(
        v: &Yaml,
        prefix: &str,
        ctx: &str,
        out: &mut Vec<ModeOverride>,
    ) -> Result<(), ParseError> {
        let hash = v
            .as_hash()
            .ok_or_else(|| type_err(ctx, prefix, "a mapping", v))?;
        for (k, val) in hash {
            let key = yaml_str_owned(k);
            let target = if prefix.is_empty() {
                key.clone()
            } else {
                format!("{prefix}.{key}")
            };
            match val {
                Yaml::Hash(_) => walk(val, &target, ctx, out)?,
                Yaml::String(s) => out.push(ModeOverride {
                    target,
                    value: s.clone(),
                }),
                Yaml::Integer(_) | Yaml::Real(_) | Yaml::Boolean(_) => out.push(ModeOverride {
                    target,
                    value: yaml_str_owned(val),
                }),
                other => {
                    return Err(type_err(
                        ctx,
                        &target,
                        "a scalar value or a nested mapping",
                        other,
                    ));
                }
            }
        }
        Ok(())
    }
    walk(section, "", ctx, &mut out)?;
    // S3 (refused since v0.3.27): an override of an event chain names it
    // under `event_chains.` (v0.3.20), and a rate target names the key
    // without `_hz`, its value written with a unit (v0.3.21); it is carried
    // in Hz, as the consumer reads every rate.
    for o in &mut out {
        if o.target.starts_with("paths.") {
            return Err(field_err(
                ctx,
                &o.target,
                &format!(
                    "an override of an event chain names it under `event_chains.` since \
                     v0.3.20 (`paths.` is refused since v0.3.27): write `event_chains.{}`. \
                     `play_launch migrate <contract> --write` rewrites it",
                    &o.target["paths.".len()..]
                ),
            ));
        }
        let (head, last) = o.target.rsplit_once('.').unwrap_or(("", o.target.as_str()));
        let new = match last {
            "min_rate_hz" => Some("min_rate"),
            "max_rate_hz" => Some("max_rate"),
            "rate_hz" => Some("rate"),
            _ => None,
        };
        if let Some(new) = new {
            let at = if head.is_empty() {
                new.to_string()
            } else {
                format!("{head}.{new}")
            };
            return Err(field_err(
                ctx,
                &o.target,
                &format!(
                    "`{last}` is refused since v0.3.27 (renamed in v0.3.21): write `{at}` with \
                     a unit (`{at}: {}Hz`). `play_launch migrate <contract> --write` rewrites it",
                    o.value
                ),
            ));
        }
        if matches!(last, "min_rate" | "max_rate" | "rate") && !values::is_reference(&o.value) {
            let hz = parse_rate_literal(&o.value, &o.target)
                .map_err(|m| field_err(ctx, &o.target, &m))?;
            o.value = format!("{hz}");
        }
    }
    Ok(out)
}

fn parse_fault_kind(raw: &str, ctx: &str, key: &str) -> Result<FaultKind, ParseError> {
    match raw {
        "omission" => Ok(FaultKind::Omission),
        "late" => Ok(FaultKind::Late),
        "loss" => Ok(FaultKind::Loss),
        "reported" => Ok(FaultKind::Reported),
        "repetition" => Ok(FaultKind::Repetition),
        "resequencing" => Ok(FaultKind::Resequencing),
        "insertion" => Ok(FaultKind::Insertion),
        "overrun" => Err(field_err(
            ctx,
            key,
            "`overrun` is what a supervised budget detects, not a class a subscriber or a \
             guard observes: state it as `supervise: { reaction, mechanism }` in the budget's \
             map form",
        )),
        other => Err(field_err(
            ctx,
            key,
            &format!(
                "`{other}` is not a fault class — accepted: omission, late, loss, reported, \
                 repetition, resequencing, insertion (AADL EMV2's error types, restricted to \
                 what a subscriber can observe)"
            ),
        )),
    }
}

fn parse_hazards(doc: &Yaml, ctx: &str) -> Result<BTreeMap<String, HazardDecl>, ParseError> {
    let mut out = BTreeMap::new();
    let section = &doc["hazards"];
    if section.is_badvalue() {
        return Ok(out);
    }
    let hash = section
        .as_hash()
        .ok_or_else(|| type_err(ctx, "hazards", "a mapping", section))?;
    for (k, v) in hash {
        let name = yaml_str_owned(k);
        let hctx = format_path(ctx, &format!("hazards.{name}"));
        reject_unknown_keys(v, &hctx, Context::Hazard)?;
        // A guard is a topic, an `all_of` set, or (phase 75) the NAME of a
        // function declared at scope level — resolved by the loader, which
        // is the layer that knows the scope's functions.
        let mut monitors = Vec::new();
        match &v["monitors"] {
            Yaml::BadValue | Yaml::Null => {}
            Yaml::Array(items) => {
                for (i, item) in items.iter().enumerate() {
                    let gctx = format_path(&hctx, &format!("monitors[{i}]"));
                    monitors.push(parse_hazard_guard(item, &gctx, &format!("monitors[{i}]"))?);
                }
            }
            other => return Err(type_err(&hctx, "monitors", "a list", other)),
        }
        // Phase 82: a set. A scalar is the set of one; `on: []` is refused
        // because an empty set would read as "omitted" (= every class),
        // the opposite of what an empty list looks like it says.
        if matches!(&v["on"], Yaml::Array(a) if a.is_empty()) {
            return Err(field_err(
                &hctx,
                "on",
                "an empty set of fault classes; state at least one fault class or omit the key \
                 (omitted means every class)",
            ));
        }
        let mut on: Vec<FaultKind> = Vec::new();
        for raw in parse_string_or_list(v, "on", &hctx)? {
            let kind = parse_fault_kind(&raw, &hctx, "on")?;
            if !on.contains(&kind) {
                on.push(kind);
            }
        }
        let deadline_by = match yaml_string(v, "deadline_by", &hctx)? {
            None => None,
            Some(raw) => {
                let parsed = raw.split_once('/').and_then(|(e, c)| {
                    let check_ok = {
                        let mut ch = c.chars();
                        matches!(ch.next(), Some('a'..='z' | '_'))
                            && ch.all(|x| matches!(x, 'a'..='z' | '0'..='9' | '_'))
                    };
                    (is_dotted_name(e) && check_ok).then(|| CheckRef {
                        extension: e.to_string(),
                        check: c.to_string(),
                    })
                });
                Some(parsed.ok_or_else(|| {
                    field_err(
                        &hctx,
                        "deadline_by",
                        &format!(
                            "`{raw}` is not `<extension>/<check>` \
                             (`machine.iso13855/safety_distance`)"
                        ),
                    )
                })?)
            }
        };
        // v0.1.59: a hazard either leaves a mode (its fallback sequence) or
        // reacts by one event chain, never both.
        let leaves_key = "leaves";
        let enters = yaml_string(v, leaves_key, &hctx)?;
        let reaction = yaml_string(v, "reaction", &hctx)?;
        if enters.is_some() && reaction.is_some() {
            return Err(field_err(
                &hctx,
                leaves_key,
                "a hazard either leaves a mode (`leaves: <mode>`, its fallback sequence) or \
                 reacts by one event chain (`reaction: <chain>`), not both -- keep one",
            ));
        }
        out.insert(
            name,
            HazardDecl {
                integrity: yaml_string(v, "integrity", &hctx)?,
                description: yaml_string(v, "description", &hctx)?,
                monitors,
                on,
                ftti: yaml_bound(v, "ftti", &hctx, Context::Hazard)?,
                detection: yaml_bound(v, "fdti", &hctx, Context::Hazard)?,
                deadline_by,
                ext: extension_keys(v, &hctx, Context::Hazard)?,
                enters,
                reaction,
                when: parse_predicate(v, &hctx)?,
                requirement: parse_requirement(v, &hctx)?,
            },
        );
    }
    Ok(out)
}

/// `hazards.<h>.requirement: { id, source }` (v0.3.13).
fn parse_requirement(doc: &Yaml, ctx: &str) -> Result<Option<RequirementRef>, ParseError> {
    let section = &doc["requirement"];
    if section.is_badvalue() {
        return Ok(None);
    }
    let rctx = &format_path(ctx, "requirement");
    let Yaml::Hash(_) = section else {
        return Err(type_err(
            ctx,
            "requirement",
            "a mapping `{ id, source }`",
            section,
        ));
    };
    reject_unknown_keys(section, rctx, Context::Requirement)?;
    let id = yaml_string(section, "id", rctx)?
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| field_err(rctx, "id", "required: the requirement's id, non-empty"))?;
    Ok(Some(RequirementRef {
        id,
        source: yaml_string(section, "source", rctx)?,
    }))
}

/// `fault_reaction:` on a subscriber (`on_violation:` before v0.3.32,
/// refused since v0.3.36; play_launch phase 107 N5).
fn parse_on_violation(doc: &Yaml, ctx: &str) -> Result<Option<OnViolation>, ParseError> {
    let section = &doc["fault_reaction"];
    if section.is_badvalue() {
        return Ok(None);
    }
    let ctx = &format_path(ctx, "fault_reaction");
    reject_unknown_keys(section, ctx, Context::OnViolation)?;
    let on = parse_string_or_list(section, "on", ctx)?
        .iter()
        .map(|s| parse_fault_kind(s, ctx, "on"))
        .collect::<Result<Vec<_>, _>>()?;
    let reaction = yaml_string(section, "reaction", ctx)?.ok_or_else(|| {
        field_err(
            ctx,
            "reaction",
            "required: the path on this node that runs when the assumption is violated",
        )
    })?;
    // Since v0.3.36 the platform file states the mechanism (`mechanism`
    // here is a refused row); `qos`, the default, until
    // `Manifest::apply_realization` folds the platform's.
    let (mechanism, mechanism_from) = (DetectMechanism::Qos, Realized::Unstated);
    Ok(Some(OnViolation {
        on,
        reaction,
        within: yaml_bound(section, "within", ctx, Context::OnViolation)?,
        mechanism,
        mechanism_from,
    }))
}

/// `arrival_curve: { rate, burst }` on a subscriber (v0.1.64 as
/// `ingress:`, nano-ros RFC-0074; the old key is a `removed` row since
/// v0.3.9). Shape only: whether the device can absorb it is a property of
/// the board (its per-frame cost), which the consumer owns. Since v0.3.32
/// the map may hold `min_interarrival` too, or only it (play_launch phase
/// 107 B), which [`parse_input_release`] reads: a map with neither `rate`
/// nor `burst` is no token bucket.
fn parse_arrival_curve(doc: &Yaml, ctx: &str) -> Result<Option<ArrivalCurveDecl>, ParseError> {
    let key = "arrival_curve";
    let section = &doc[key];
    if section.is_badvalue() {
        return Ok(None);
    }
    let ctx = &format_path(ctx, key);
    if !matches!(section, Yaml::Hash(_)) {
        return Err(field_err(
            ctx,
            key,
            "expected a mapping `{ rate: <frequency>, burst: <n> }` or \
             `{ min_interarrival: <duration> }`",
        ));
    }
    reject_unknown_keys(section, ctx, Context::ArrivalCurve)?;
    if section["rate"].is_badvalue() && section["burst"].is_badvalue() {
        if section["min_interarrival"].is_badvalue() {
            return Err(field_err(
                ctx,
                "rate",
                "an arrival curve states a token bucket (`rate` and `burst`), a least time \
                 between arrivals (`min_interarrival`), or both; this one states nothing",
            ));
        }
        return Ok(None);
    }
    let read = ref_text(&section["rate"]).is_some() || ref_text(&section["burst"]).is_some();
    let rate = yaml_hz(section, "rate", ctx)?;
    let burst = yaml_count_at(section, "burst", ctx)?;
    if read && (rate.is_none() || burst.is_none()) {
        // Read from the launch tree, no value yet: unknown.
        return Ok(None);
    }
    let rate_hz = rate.ok_or_else(|| {
        field_err(
            ctx,
            "rate",
            "required: the sustained messages per second this subscriber absorbs",
        )
    })?;
    // A rate's range is the one check every rate key gets, literal or read
    // (`values::out_of_range`, D7): refused before this point.
    let burst = burst.ok_or_else(|| {
        field_err(
            ctx,
            "burst",
            "required: the messages that may arrive back to back. An ingress with no burst \
             would read as unbounded, which is the hole the bound exists to close",
        )
    })?;
    if burst == 0 {
        return Err(field_err(
            ctx,
            "burst",
            "must be >= 1: a burst of 0 admits nothing",
        ));
    }
    Ok(Some(ArrivalCurveDecl { rate_hz, burst }))
}

/// What bounds an input's arrivals (since v0.1.68, nano-ros RFC-0108 D1),
/// on a subscriber or a service server: `arrival_curve.min_interarrival`
/// in the contract, and a reservation (`budget` per `period`) only from the
/// platform file since v0.3.36. Returns `(min_interarrival, budget,
/// budget_period)`, the last two always `None` here.
///
/// Shape only: whether the stated arrivals fit the image is the consumer's
/// analysis. Refused here: a value that is not a positive duration.
type InputRelease = (Option<Duration>, Option<Duration>, Option<Duration>);

fn parse_input_release(doc: &Yaml, ctx: &str) -> Result<InputRelease, ParseError> {
    if doc.is_null() || doc.is_badvalue() {
        return Ok((None, None, None));
    }
    // A top-level `min_interarrival` and a `budget` + `budget_period` are
    // refused rows since v0.3.36 (play_launch phase 107 B and A1): the
    // first is written under `arrival_curve:`, the reservation in the
    // platform file, which `Manifest::apply_realization` folds in.
    let curve = &doc["arrival_curve"];
    if !curve.is_hash() || curve["min_interarrival"].is_badvalue() {
        return Ok((None, None, None));
    }
    let cctx = format_path(ctx, "arrival_curve");
    let d = yaml_duration_at(curve, "min_interarrival", &cctx, true)?;
    if let Some(d) = d
        && d.as_nanos() <= 0
    {
        return Err(field_err(
            &cctx,
            "min_interarrival",
            &format!("must be a duration > 0, got {d}"),
        ));
    }
    Ok((d, None, None))
}

fn parse_safe_state(doc: &Yaml, ctx: &str) -> Result<Option<SafeState>, ParseError> {
    let section = &doc["safe_state"];
    if section.is_badvalue() {
        return Ok(None);
    }
    let ctx = &format_path(ctx, "safe_state");
    reject_unknown_keys(section, ctx, Context::SafeState)?;
    let emits = yaml_string(section, "emits", ctx)?.ok_or_else(|| {
        field_err(
            ctx,
            "emits",
            "required: the endpoint this reaction commands the safe state on",
        )
    })?;
    // Phase 90 G6: `settle: <d>` is shorthand for `settle: { duration: <d> }`;
    // the map is `{ duration ; response ; source }` plus the keys of the
    // extensions the contract uses (v0.2.0: `decel` and `jerk` are
    // `vehicle.braking`'s).
    let (settle, settle_response, settle_map, settle_supervise, settle_ext) = match &section["settle"]
    {
        Yaml::Hash(_) => {
            let sctx = &format_path(ctx, "settle");
            let map = &section["settle"];
            reject_unknown_keys(map, sctx, Context::Settle)?;
            let settle_ext = extension_keys(map, sctx, Context::Settle)?;
            // v0.3.46: a duration read from the launch tree is written, and
            // unknown until the consumer evaluates it (the reference kept,
            // as every read bound's); never "required".
            source_on_reference(map, "duration", sctx)?;
            let read = ref_text(&map["duration"]).is_some();
            let mut literal =
                yaml_bound(map, "duration", sctx, Context::Settle).map_err(|e| reframe(e, sctx))?;
            if literal.is_none() && !read && settle_ext.is_empty() {
                return Err(field_err(
                    sctx,
                    "duration",
                    "required: a settle states its duration (`settle: { duration: 2s }`, or \
                     `settle: 2s`) or the keys an extension derives it from (`vehicle.braking`'s \
                     `decel` and `jerk`)",
                ));
            }
            if !map["source"].is_badvalue() && !read {
                let Some(b) = literal.as_mut() else {
                    return Err(field_err(
                        sctx,
                        "source",
                        "says where a written `duration` comes from, and none is written: a \
                         derived settle is derived from its keys. A measured or \
                         analysed `response` states its source in its own map form, \
                         `response: { duration, source }`",
                    ));
                };
                b.source = Some(parse_source(&map["source"], sctx)?);
            }
            // v0.1.62: the whole settle (the written duration or the
            // derived profile, plus the response) is what is supervised.
            let supervise = parse_supervise(map, sctx, true)?;
            let response = yaml_bound(map, "response", sctx, Context::Settle)?;
            (literal, response, true, supervise, settle_ext)
        }
        _ => (
            yaml_bound(section, "settle", ctx, Context::SafeState)?,
            None,
            false,
            None,
            Vec::new(),
        ),
    };
    Ok(Some(SafeState {
        emits,
        settle,
        settle_response,
        settle_map,
        settle_supervise,
        settle_ext,
    }))
}

// ── Nodes ──

fn parse_nodes(doc: &Yaml, ctx: &str) -> Result<BTreeMap<String, NodeDecl>, ParseError> {
    let mut nodes = BTreeMap::new();
    let section = &doc["nodes"];
    if section.is_badvalue() {
        return Ok(nodes);
    }
    let hash = section
        .as_hash()
        .ok_or_else(|| field_err(ctx, "nodes", "expected mapping"))?;
    for (k, v) in hash {
        let name = yaml_str_owned(k);
        let path = format_path(ctx, &format!("nodes.{name}"));
        let outer = VALUE_PASS.with(|p| p.borrow_mut().node.replace(name.clone()));
        let node = parse_node_decl(v, &path);
        VALUE_PASS.with(|p| p.borrow_mut().node = outer);
        let node = node?;
        // Validate endpoint uniqueness
        validate_endpoint_uniqueness(&node, &path)?;
        nodes.insert(name, node);
    }
    Ok(nodes)
}

fn parse_node_decl(yaml: &Yaml, ctx: &str) -> Result<NodeDecl, ParseError> {
    if yaml.is_null() || yaml.is_badvalue() {
        return Ok(NodeDecl::default());
    }
    reject_unknown_keys(yaml, ctx, Context::Node)?;
    Ok(NodeDecl {
        if_condition: yaml_string(yaml, "if", ctx)?,
        unless_condition: yaml_string(yaml, "unless", ctx)?,
        lifecycle: yaml_bool(yaml, "lifecycle", ctx)?,
        publishers: parse_endpoints(yaml, "pub", ctx)?,
        subscribers: parse_endpoints(yaml, "sub", ctx)?,
        srv: parse_srv_endpoints(yaml, "srv", ctx)?,
        cli: parse_endpoints(yaml, "cli", ctx)?,
        paths: parse_paths(yaml, ctx, true)?,
        criticality: parse_criticality(yaml, ctx)?,
        concurrency: parse_concurrency(yaml, ctx)?,
        params: parse_params(yaml, ctx)?,
    })
}

/// `params:` -- the parameters a node declares: a map of parameter name to
/// `{ type: <ROS 2 type> }`.
///
/// The names are the author's, so only the value under each is held to the
/// grammar table ([`Context::Param`]). Every failure is an error rather than
/// a skipped entry: a declaration that parses as absent sizes and checks
/// nothing, in silence -- the defect phases 69 and 70 closed for every other
/// key.
///
/// `None` when the key is absent ("not stated"), `Some(empty)` for
/// `params: {}` ("declares no parameters"). The two are different statements
/// and a consumer that sizes a store from every node's declarations tells
/// them apart, so they must not collapse here.
fn parse_params(doc: &Yaml, ctx: &str) -> Result<Option<BTreeMap<String, ParamDecl>>, ParseError> {
    let mut out = BTreeMap::new();
    let hash = match &doc["params"] {
        Yaml::BadValue => return Ok(None),
        Yaml::Hash(h) => h,
        other => {
            return Err(type_err(
                ctx,
                "params",
                "a mapping of parameter name to `{ type: ... }`",
                other,
            ));
        }
    };
    let accepted = ParamType::ALL.map(ParamType::as_str).join(", ");
    for (k, v) in hash {
        let name = yaml_str_owned(k);
        if name.is_empty() {
            return Err(field_err(
                ctx,
                "params",
                "a parameter name must be a non-empty scalar",
            ));
        }
        let key = format!("params.{name}");
        let path = format_path(ctx, &key);
        match v {
            Yaml::Hash(_) => {}
            Yaml::Null | Yaml::BadValue => {
                return Err(field_err(
                    &path,
                    "type",
                    &format!("missing -- a declared parameter needs `{{ type: <{accepted}> }}`"),
                ));
            }
            Yaml::String(s) if s.parse::<ParamType>().is_ok() => {
                return Err(field_err(
                    ctx,
                    &key,
                    &format!(
                        "expected a mapping -- write `{{ type: {s} }}`. The map form is what \
                         leaves room for later fields"
                    ),
                ));
            }
            other => {
                return Err(type_err(ctx, &key, "a mapping `{ type: ... }`", other));
            }
        }
        reject_unknown_keys(v, &path, Context::Param)?;
        let Some(raw) = yaml_string(v, "type", &path)? else {
            return Err(field_err(
                &path,
                "type",
                &format!("missing -- a declared parameter needs `{{ type: <{accepted}> }}`"),
            ));
        };
        let ty = raw.parse::<ParamType>().map_err(|()| {
            field_err(
                &path,
                "type",
                &format!(
                    "`{raw}` is not a ROS 2 parameter type -- accepted: {accepted}. An unknown \
                     type is never skipped: a declaration without a type sizes and checks nothing"
                ),
            )
        })?;
        let default = match &v["default"] {
            Yaml::BadValue | Yaml::Null => None,
            Yaml::Integer(n) => Some(n.to_string()),
            Yaml::Real(r) => Some(r.clone()),
            Yaml::Boolean(b) => Some(b.to_string()),
            Yaml::String(t) => Some(t.clone()),
            other => {
                return Err(type_err(&path, "default", "a scalar value", other));
            }
        };
        if let Some(d) = &default
            && matches!(ty, ParamType::Integer | ParamType::Double)
            && d.parse::<f64>().is_err()
        {
            return Err(field_err(
                &path,
                "default",
                &format!(
                    "`{d}` is not a number, and the parameter is {}",
                    ty.as_str()
                ),
            ));
        }
        out.insert(name, ParamDecl { ty, default });
    }
    Ok(Some(out))
}

/// Parse endpoints: either a list `[a, b]` or a map `{a: {min_rate_hz: 10}, b: null}`.
fn parse_endpoints(
    doc: &Yaml,
    key: &str,
    ctx: &str,
) -> Result<BTreeMap<String, EndpointProps>, ParseError> {
    let mut eps = BTreeMap::new();
    let section = &doc[key];
    if section.is_badvalue() {
        return Ok(eps);
    }
    match section {
        Yaml::Array(arr) => {
            for item in arr {
                let name = yaml_str_owned(item);
                reject_endpoint_path(ctx, key, &name)?;
                eps.insert(name, EndpointProps::default());
            }
        }
        Yaml::Hash(hash) => {
            for (k, v) in hash {
                let name = yaml_str_owned(k);
                reject_endpoint_path(ctx, key, &name)?;
                let path = format_path(ctx, &format!("{key}.{name}"));
                let props = parse_endpoint_props(v, &path)?;
                if key != "sub" {
                    for (set, k) in [
                        (props.max_latency.is_some(), "max_latency"),
                        (props.max_outage.is_some(), "max_outage"),
                        (props.availability.is_some(), "availability"),
                        (props.outages.is_some(), "outages"),
                        (props.max_publish_age.is_some(), "max_publish_age"),
                        (props.e2e.is_some(), "e2e"),
                    ] {
                        if set {
                            return Err(field_err(
                                &path,
                                k,
                                &format!(
                                    "`{k}` is a subscriber's requirement on what it receives; \
                                     a `{key}:` endpoint cannot state it"
                                ),
                            ));
                        }
                    }
                }
                if key != "pub" && props.source_latency.is_some() {
                    return Err(field_err(
                        &path,
                        "source_latency",
                        &format!(
                            "`source_latency` is a fact about a PUBLISHER: how old its data \
                             already is when it is published; a `{key}:` endpoint cannot \
                             state it (a subscriber states `max_publish_age`)"
                        ),
                    ));
                }
                if key != "sub" && props.arrival_curve.is_some() {
                    return Err(field_err(
                        &path,
                        "arrival_curve",
                        "`arrival_curve` bounds what a SUBSCRIBER is made to absorb; a publisher's \
                         output rate is `min_rate` / `max_rate`",
                    ));
                }
                if key != "sub" {
                    for (set, k) in [
                        (props.min_interarrival.is_some(), "min_interarrival"),
                        (props.budget.is_some(), "budget"),
                        (props.budget_period.is_some(), "budget_period"),
                    ] {
                        if set {
                            return Err(field_err(
                                &path,
                                k,
                                &format!(
                                    "`{k}` bounds the arrivals at an INPUT (a `sub:` endpoint or \
                                     a `srv:` server); a publisher's output rate is \
                                     `min_rate` / `max_rate`, and a client's responses \
                                     follow its own requests"
                                ),
                            ));
                        }
                    }
                }
                if key != "sub" && key != "cli" && props.link.is_some() {
                    return Err(field_err(
                        &path,
                        "link",
                        "`link` names the link a hop crosses: a SUBSCRIBER's (the edge \
                         that ends at it) or a CLIENT's (its request leg)",
                    ));
                }
                if key != "cli" && props.call.is_some() {
                    return Err(field_err(
                        &path,
                        "call",
                        "`call` says how a CLIENT waits for its response (`blocking` or \
                         `async`); a publisher or a subscriber sends or takes no response",
                    ));
                }
                if key != "cli" {
                    for (set, k) in [
                        (props.timeout.is_some(), "timeout"),
                        (props.on_timeout.is_some(), "on_timeout"),
                        (props.on_rejected.is_some(), "on_rejected"),
                    ] {
                        if set {
                            return Err(field_err(
                                &path,
                                k,
                                &format!(
                                    "`{k}` says what a CLIENT does while it waits for a \
                                     response; a publisher or a subscriber waits for none (a \
                                     subscriber's failure edge is `fault_reaction`)"
                                ),
                            ));
                        }
                    }
                }
                if key != "pub" && props.aperiodic.is_some() {
                    return Err(field_err(
                        &path,
                        "aperiodic",
                        "`aperiodic` is a publisher's statement (it publishes when asked and \
                         promises no rate); a subscriber that needs no rate simply states no \
                         `min_rate_hz`",
                    ));
                }
                eps.insert(name, props);
            }
        }
        _ => {
            return Err(field_err(ctx, key, "expected list or mapping"));
        }
    }
    Ok(eps)
}

/// Refuse a `/` in an endpoint key (`pub:`, `sub:`, `srv:`, `cli:`).
///
/// An endpoint key is a LOCAL name: the consumer prefixes the node's FQN to
/// it, so `sub: { /abs/topic: ... }` became the endpoint `/node//abs/topic`,
/// which matches no topic and was dropped in silence (the Autoware Safety
/// Island's contract had to explain this in its head comment). A relative
/// `a/b` is refused too: a `topics:` list names an endpoint as
/// `node/endpoint` and splits at the last `/`, so the key cannot carry one.
/// Where the endpoint is connected is the launch file's remap or the
/// `topics:` entry's business, never the key's.
fn reject_endpoint_path(ctx: &str, section: &str, name: &str) -> Result<(), ParseError> {
    if !name.contains('/') {
        return Ok(());
    }
    Err(field_err(
        ctx,
        &format!("{section}.{name}"),
        &format!(
            "endpoint key `{name}` contains `/`: an endpoint key is a local name, and the \
             node's FQN is prefixed to it (`{name}` would become `<node>/{name}`). Use the \
             endpoint's local name; remap the topic in the launch file or wire it under \
             `topics:`"
        ),
    ))
}

fn parse_endpoint_props(yaml: &Yaml, ctx: &str) -> Result<EndpointProps, ParseError> {
    if yaml.is_null() || yaml.is_badvalue() {
        return Ok(EndpointProps::default());
    }
    // `jitter:` on an endpoint was removed (phase 68). It was declared, copied
    // into the model, and read by NOTHING — no check, no mapper, no runtime
    // monitor, on either side of the toolchain. Jitter is a property of a
    // route, not of a single endpoint: what destabilises a controller is how
    // much the END-TO-END latency varies, and one publisher's spread does not
    // determine that. `max_jitter` on a path or scope path is the requirement
    // that replaced it, and `jitter-feasibility` checks it against the
    // sampling jitter the route already carries.
    if !yaml["jitter"].is_badvalue() || !yaml["jitter_ms"].is_badvalue() {
        return Err(field_err(
            ctx,
            "jitter",
            "`jitter:` on an endpoint was removed — nothing ever read it, and \
             jitter is a property of a ROUTE rather than of one endpoint. \
             Declare it on the path or event chain whose end-to-end variation \
             you mean:\n\
             \x20 paths:\n\
             \x20   <path name>:\n\
             \x20     max_jitter: <the tolerable spread>\n\
             `jitter-feasibility` then checks it against the sampling jitter \
             the route already carries — one whole period per clock boundary \
             crossed, which no priority assignment can reduce.",
        ));
    }
    reject_unknown_keys(yaml, ctx, Context::Endpoint)?;
    let (min_interarrival, budget, budget_period) = parse_input_release(yaml, ctx)?;
    let on_rejected = parse_call_reaction(yaml, "on_rejected", ctx)?;
    let (count, created) = parse_creation(yaml, ctx)?;
    let props = EndpointProps {
        if_condition: yaml_string(yaml, "if", ctx)?,
        unless_condition: yaml_string(yaml, "unless", ctx)?,
        min_rate_hz: yaml_rate_bound(yaml, "min_rate", ctx, Context::Endpoint)?,
        max_rate_hz: yaml_rate_bound(yaml, "max_rate", ctx, Context::Endpoint)?,
        max_latency: yaml_bound(yaml, "max_latency", ctx, Context::Endpoint)?,
        max_outage: yaml_bound(yaml, "max_outage", ctx, Context::Endpoint)?,
        max_publish_age: yaml_bound(yaml, "max_publish_age", ctx, Context::Endpoint)?,
        source_latency: yaml_bound(yaml, "source_latency", ctx, Context::Endpoint)?,
        e2e: parse_e2e_requirement(yaml, ctx)?,
        availability: parse_availability(yaml, ctx)?,
        outages: parse_outages(yaml, ctx)?,
        state: yaml_bool(yaml, "sampled", ctx)?,
        required: yaml_bool(yaml, "required", ctx)?,
        qos: parse_qos(yaml, ctx)?,
        // Filled from the link the endpoint names (`transport::apply_links`).
        max_transport: None,
        link_loss: None,
        link: yaml_string(yaml, "link", ctx)?,
        buffer: parse_buffer(yaml, ctx)?,
        on_violation: parse_on_violation(yaml, ctx)?,
        aperiodic: yaml_bool(yaml, "aperiodic", ctx)?,
        arrival_curve: parse_arrival_curve(yaml, ctx)?,
        min_interarrival,
        budget,
        budget_period,
        // Filled from the platform file (`Manifest::apply_realization`).
        arrival_ceiling: None,
        call: parse_call_mode(yaml, ctx)?,
        timeout: parse_call_timeout(yaml, ctx)?,
        on_timeout: parse_on_timeout(yaml, ctx)?,
        on_rejected: on_rejected.as_ref().map(|t| t.0.clone()),
        on_rejected_enters: on_rejected.is_some_and(|t| t.1),
        count,
        created,
    };
    if let (Some(gap), Some(need)) = (
        props.min_interarrival,
        props.min_rate_hz.as_ref().and_then(|b| b.hz()),
    ) && need > 0.0
        && gap.as_secs_f64() > 1.0 / need
    {
        return Err(field_err(
            ctx,
            "min_interarrival",
            &format!(
                "`min_interarrival` {gap} is longer than this subscriber's own `min_rate` \
                 {need} allows (one arrival every {:.3} ms at most): the input cannot arrive \
                 both that often and that seldom",
                1000.0 / need
            ),
        ));
    }
    if let (Some(ingress), Some(need)) = (
        props.arrival_curve,
        props.min_rate_hz.as_ref().and_then(|b| b.hz()),
    ) && ingress.rate_hz < need
    {
        return Err(field_err(
            ctx,
            "arrival_curve",
            &format!(
                "`arrival_curve.rate` {} Hz is below this subscriber's own `min_rate` {need} Hz: it \
                 would admit less than the endpoint requires",
                ingress.rate_hz
            ),
        ));
    }
    if props.aperiodic == Some(true) && props.min_rate_hz.is_some() {
        return Err(field_err(
            ctx,
            "aperiodic",
            "`aperiodic: true` says this publisher promises no rate, and `min_rate` promises \
             one: state one or the other",
        ));
    }
    if !yaml["availability"].is_badvalue() && yaml["max_outage"].is_badvalue() {
        return Err(field_err(
            ctx,
            "availability",
            "`availability` is the share of each window during which `max_outage` holds, so it \
             needs a `max_outage` on the same subscriber (`availability-without-outage`)",
        ));
    }
    if props.buffer.is_some() && props.state != Some(true) {
        return Err(field_err(
            ctx,
            "buffer",
            "'buffer' is only meaningful on a subscriber with 'sampled: true'",
        ));
    }
    Ok(props)
}

/// `availability: { min, over }` on a subscriber (since v0.3.48).
fn parse_availability(doc: &Yaml, ctx: &str) -> Result<Option<Availability>, ParseError> {
    let key = "availability";
    let section = &doc[key];
    if section.is_badvalue() {
        return Ok(None);
    }
    let actx = &format_path(ctx, key);
    if !matches!(section, Yaml::Hash(_)) {
        return Err(type_err(
            ctx,
            key,
            "`{ min: <fraction>, over: <duration> }`",
            section,
        ));
    }
    reject_unknown_keys(section, actx, Context::Availability)?;
    let min = yaml_f64(section, "min", actx)?.ok_or_else(|| {
        field_err(
            actx,
            "min",
            "required: the least share of each window that is available, a fraction in (0, 1]",
        )
    })?;
    if !(min > 0.0 && min <= 1.0) {
        return Err(field_err(
            actx,
            "min",
            &format!("{min} is not a fraction in (0, 1] (`0.999` is 99.9 %)"),
        ));
    }
    let read = ref_text(&section["over"]).is_some();
    let Some(over) = yaml_duration_at(section, "over", actx, true)? else {
        if read {
            return Ok(None);
        }
        return Err(field_err(
            actx,
            "over",
            "required: the window the share is taken over, a duration (`60s`)",
        ));
    };
    if over.as_nanos() <= 0 {
        return Err(field_err(actx, "over", "must be a positive duration"));
    }
    Ok(Some(Availability { min, over }))
}

/// `outages: { max, in }` on a subscriber (since v0.3.55, rlm #38).
fn parse_outages(doc: &Yaml, ctx: &str) -> Result<Option<Outages>, ParseError> {
    let key = "outages";
    let section = &doc[key];
    if section.is_badvalue() {
        return Ok(None);
    }
    let octx = &format_path(ctx, key);
    if !matches!(section, Yaml::Hash(_)) {
        return Err(type_err(
            ctx,
            key,
            "`{ max: <n>, in: <duration> }`",
            section,
        ));
    }
    reject_unknown_keys(section, octx, Context::Outages)?;
    let read = ref_text(&section["max"]).is_some() || ref_text(&section["in"]).is_some();
    let max = yaml_count_at(section, "max", octx)?;
    let within = yaml_duration_at(section, "in", octx, true)?;
    let (Some(max), Some(within)) = (max, within) else {
        if read {
            return Ok(None);
        }
        let missing = if max.is_none() { "max" } else { "in" };
        return Err(field_err(
            octx,
            missing,
            "required: `{ max: <n>, in: <duration> }`, at most `max` outage episodes start \
             in any window `in`",
        ));
    };
    if max == 0 {
        return Err(field_err(
            octx,
            "max",
            "must be at least 1: a subscriber that tolerates no outage episode at all states \
             it with `max_outage` no longer than the topic's nominal gap",
        ));
    }
    if within.as_nanos() <= 0 {
        return Err(field_err(octx, "in", "must be a positive duration"));
    }
    Ok(Some(Outages { max, within }))
}

/// Parse the `buffer:` discriminator (Vocabulary v2, Phase 44.1 §3).
/// `criticality` is a closed set. It used to accept any string, and the one
/// reader (`sched_derive::parse_criticality`) answered an unknown value with a
/// debug log and `None` — so `criticality: urgent` scheduled a node exactly as
/// if nothing had been declared, in silence. Same defect as an unknown key or
/// a wrong type: a declaration deleted without a word.
fn parse_criticality(doc: &Yaml, ctx: &str) -> Result<Option<String>, ParseError> {
    let Some(raw) = yaml_string(doc, "criticality", ctx)? else {
        return Ok(None);
    };
    match raw.as_str() {
        "high" | "medium" | "low" => Ok(Some(raw)),
        other => Err(field_err(
            ctx,
            "criticality",
            &format!(
                "`{other}` is not a criticality — accepted: high, medium, low. An unknown \
                 value used to be read as no declaration at all"
            ),
        )),
    }
}

/// `timeout:` on a client (since v0.2.5): a duration > 0, or a reference
/// whose number may not be known yet (the key's presence is kept).
fn parse_call_timeout(doc: &Yaml, ctx: &str) -> Result<Option<CallTimeout>, ParseError> {
    let v = &doc["timeout"];
    if v.is_badvalue() {
        return Ok(None);
    }
    let read = ref_text(v).map(str::to_string);
    let duration = yaml_duration_at(doc, "timeout", ctx, true)?;
    if read.is_none() && duration.is_none() {
        return Err(field_err(
            ctx,
            "timeout",
            "expected a duration with a unit (`10ms`, `$(param <name>) s`): how long the code \
             waits for the response before it gives up",
        ));
    }
    if let Some(d) = duration
        && d.as_nanos() <= 0
    {
        return Err(field_err(
            ctx,
            "timeout",
            &format!(
                "must be a duration > 0, got {d}: a client that gives up at once never takes a \
                 response"
            ),
        ));
    }
    Ok(Some(CallTimeout { duration, read }))
}

/// One of `enters: <mode>` and `reaction: <event chain>` in a client's
/// reaction (S3, v0.3.19): the target and whether `enters:` was written.
/// Which kind the name is, the consumer decides by lookup, as for a hazard;
/// a mode under `reaction:` is the old spelling it reports.
fn call_target(section: &Yaml, ctx: &str) -> Result<Option<(String, bool)>, ParseError> {
    let enters = yaml_string(section, "enters", ctx)?.filter(|r| !r.is_empty());
    let reaction = yaml_string(section, "reaction", ctx)?.filter(|r| !r.is_empty());
    match (enters, reaction) {
        (Some(_), Some(_)) => Err(field_err(
            ctx,
            "enters",
            "a call either falls to a mode (`enters: <mode>`) or runs an event chain \
             (`reaction: <chain>`), not both -- keep one",
        )),
        (Some(m), None) => Ok(Some((m, true))),
        (None, Some(r)) => Ok(Some((r, false))),
        (None, None) => Ok(None),
    }
}

/// A client's `{ enters: <mode> }` or `{ reaction: <event chain> }` at
/// `doc[key]` (since v0.2.5; `enters` since v0.3.19): `on_rejected`, and
/// `on_timeout.then`.
fn parse_call_reaction(
    doc: &Yaml,
    key: &str,
    ctx: &str,
) -> Result<Option<(String, bool)>, ParseError> {
    let section = &doc[key];
    if section.is_badvalue() {
        return Ok(None);
    }
    let rctx = &format_path(ctx, key);
    if !matches!(section, Yaml::Hash(_)) {
        return Err(field_err(
            ctx,
            key,
            "expected a mapping `{ enters: <mode> }` or `{ reaction: <event chain> }`",
        ));
    }
    reject_unknown_keys(section, rctx, Context::CallReaction)?;
    call_target(section, rctx)?.map(Some).ok_or_else(|| {
        field_err(
            rctx,
            "enters",
            "required: the mode the call falls to (`enters:`), or the event chain that runs \
             (`reaction:`)",
        )
    })
}

/// `on_timeout:` on a client (since v0.2.5): `{ enters | reaction }`, or `{ retry: {
/// attempts, backoff }, then: { enters | reaction } }`. A retry with no `attempts` or
/// no `then:` parses: whether it bounds a route is the consumer's question
/// (`call-retry-unbounded`), asked only of a call on a reaction route.
fn parse_on_timeout(doc: &Yaml, ctx: &str) -> Result<Option<OnTimeout>, ParseError> {
    let section = &doc["on_timeout"];
    if section.is_badvalue() {
        return Ok(None);
    }
    let octx = &format_path(ctx, "on_timeout");
    if !matches!(section, Yaml::Hash(_)) {
        return Err(field_err(
            ctx,
            "on_timeout",
            "expected a mapping `{ enters: <mode> }`, `{ reaction: <event chain> }` or `{ \
             retry: { attempts, backoff }, then: { enters | reaction } }`",
        ));
    }
    reject_unknown_keys(section, octx, Context::OnTimeout)?;
    let target = call_target(section, octx)?;
    let has_retry = !section["retry"].is_badvalue();
    let has_then = !section["then"].is_badvalue();
    if target.is_some() && (has_retry || has_then) {
        let key = if target.as_ref().is_some_and(|t| t.1) {
            "enters"
        } else {
            "reaction"
        };
        return Err(field_err(
            octx,
            key,
            &format!(
                "`{key}:` is what the code does when the first wait passes; with `retry:` the \
                 reaction comes after the last attempt, so write it as `then: {{ {key} }}`"
            ),
        ));
    }
    if has_then && !has_retry {
        return Err(field_err(
            octx,
            "then",
            "`then:` is what the code does after its retries; without `retry:` write \
             `enters:` or `reaction:` directly",
        ));
    }
    if !has_retry {
        let Some((r, enters)) = target else {
            return Err(field_err(
                octx,
                "enters",
                "required: the mode the call falls to (`enters:`), or the event chain that \
                 runs (`reaction:`), when the wait passes (or `retry:` with `then:`)",
            ));
        };
        return Ok(Some(OnTimeout {
            reaction: Some(r),
            enters,
            retry: None,
        }));
    }
    let rsec = &section["retry"];
    let rctx = &format_path(octx, "retry");
    let retry = match rsec {
        Yaml::Hash(_) => {
            reject_unknown_keys(rsec, rctx, Context::Retry)?;
            let attempts = yaml_count_at(rsec, "attempts", rctx)?;
            if attempts == Some(0) {
                return Err(field_err(
                    rctx,
                    "attempts",
                    "counts the tries in all, the first included: at least 1",
                ));
            }
            let backoff = yaml_duration_at(rsec, "backoff", rctx, true)?;
            if let Some(b) = backoff
                && b.as_nanos() < 0
            {
                return Err(field_err(
                    rctx,
                    "backoff",
                    &format!("must be a duration >= 0, got {b}"),
                ));
            }
            RetryDecl { attempts, backoff }
        }
        Yaml::Null => RetryDecl {
            attempts: None,
            backoff: None,
        },
        _ => {
            return Err(field_err(
                octx,
                "retry",
                "expected a mapping `{ attempts: <n>, backoff: <duration> }`",
            ));
        }
    };
    let then = parse_call_reaction(section, "then", octx)?;
    Ok(Some(OnTimeout {
        enters: then.as_ref().is_some_and(|t| t.1),
        reaction: then.map(|t| t.0),
        retry: Some(retry),
    }))
}

/// `call: blocking | async` on a client (since v0.1.69). A closed set: an
/// unknown value is an error, never "not stated".
/// `count:` and `created:` on an endpoint (since v0.3.48): how many times
/// the node's code creates it, and when. A count of 0 would declare an
/// endpoint the code never creates, so it is refused.
fn parse_creation(doc: &Yaml, ctx: &str) -> Result<(Option<u32>, Option<Created>), ParseError> {
    let count = yaml_u32(doc, "count", ctx)?;
    if count == Some(0) {
        return Err(field_err(
            ctx,
            "count",
            "`count: 0` declares an endpoint the code never creates -- remove the entry, or \
             state how many times the code creates it (at least 1)",
        ));
    }
    let created = match yaml_string(doc, "created", ctx)?.as_deref() {
        None => None,
        Some("init") => Some(Created::Init),
        Some("deferred") => Some(Created::Deferred),
        Some(other) => {
            return Err(field_err(
                ctx,
                "created",
                &format!(
                    "`{other}` is not a creation time -- accepted: init (before the node's \
                     first spin), deferred (after it)"
                ),
            ));
        }
    };
    Ok((count, created))
}

fn parse_call_mode(doc: &Yaml, ctx: &str) -> Result<Option<CallMode>, ParseError> {
    let Some(raw) = yaml_string(doc, "call", ctx)? else {
        return Ok(None);
    };
    match raw.as_str() {
        "blocking" => Ok(Some(CallMode::Blocking)),
        "async" => Ok(Some(CallMode::Async)),
        other => Err(field_err(
            ctx,
            "call",
            &format!(
                "`{other}` is not a call mode -- accepted: blocking (the sending callback \
                 waits for the response), async (a later callback takes it)"
            ),
        )),
    }
}

fn parse_buffer(doc: &Yaml, ctx: &str) -> Result<Option<Buffer>, ParseError> {
    let raw = match yaml_string(doc, "buffer", ctx)? {
        Some(s) => s,
        None => return Ok(None),
    };
    match raw.as_str() {
        "latest" => Ok(Some(Buffer::Latest)),
        "queue" => Ok(Some(Buffer::Queue)),
        other => Err(field_err(
            ctx,
            "buffer",
            &format!("invalid buffer '{other}', expected 'latest' or 'queue'"),
        )),
    }
}

/// A server's `arrival_curve:` (since v0.3.32, play_launch phase 107 B):
/// `{ min_interarrival }` only, which [`parse_input_release`] reads. A
/// token bucket is a subscriber's: what a server absorbs is bounded by its
/// clients' requests.
fn srv_arrival_curve(doc: &Yaml, ctx: &str) -> Result<(), ParseError> {
    let section = &doc["arrival_curve"];
    if section.is_badvalue() {
        return Ok(());
    }
    let actx = &format_path(ctx, "arrival_curve");
    if !section.is_hash() {
        return Err(field_err(
            ctx,
            "arrival_curve",
            "expected a mapping `{ min_interarrival: <duration> }`",
        ));
    }
    reject_unknown_keys(section, actx, Context::ArrivalCurve)?;
    for k in ["rate", "burst"] {
        if !section[k].is_badvalue() {
            return Err(field_err(
                actx,
                k,
                "a server's arrival curve is its `min_interarrival`; a token bucket (`rate`, \
                 `burst`) bounds what a SUBSCRIBER is made to absorb",
            ));
        }
    }
    if section["min_interarrival"].is_badvalue() {
        return Err(field_err(
            actx,
            "min_interarrival",
            "required: a server's arrival curve is the least time between two requests",
        ));
    }
    Ok(())
}

fn parse_srv_endpoints(
    doc: &Yaml,
    key: &str,
    ctx: &str,
) -> Result<BTreeMap<String, SrvEndpointProps>, ParseError> {
    let mut eps = BTreeMap::new();
    let section = &doc[key];
    if section.is_badvalue() {
        return Ok(eps);
    }
    match section {
        Yaml::Array(arr) => {
            for item in arr {
                let name = yaml_str_owned(item);
                reject_endpoint_path(ctx, key, &name)?;
                eps.insert(name, SrvEndpointProps::default());
            }
        }
        Yaml::Hash(hash) => {
            for (k, v) in hash {
                let name = yaml_str_owned(k);
                reject_endpoint_path(ctx, key, &name)?;
                let sctx = format_path(ctx, &format!("{key}.{name}"));
                reject_unknown_keys(v, &sctx, Context::SrvEndpoint)?;
                srv_arrival_curve(v, &sctx)?;
                let (min_interarrival, budget, budget_period) = parse_input_release(v, &sctx)?;
                let (count, created) = if v.is_null() || v.is_badvalue() {
                    (None, None)
                } else {
                    parse_creation(v, &sctx)?
                };
                let (if_condition, unless_condition) = if v.is_null() || v.is_badvalue() {
                    (None, None)
                } else {
                    (
                        yaml_string(v, "if", &sctx)?,
                        yaml_string(v, "unless", &sctx)?,
                    )
                };
                let props = SrvEndpointProps {
                    if_condition,
                    unless_condition,
                    max_response: if v.is_null() || v.is_badvalue() {
                        None
                    } else {
                        yaml_bound(
                            v,
                            "max_response",
                            &format_path(ctx, &name),
                            Context::SrvEndpoint,
                        )?
                    },
                    min_interarrival,
                    budget,
                    budget_period,
                    arrival_ceiling: None,
                    idempotent: if v.is_null() || v.is_badvalue() {
                        None
                    } else {
                        yaml_bool(v, "idempotent", &format_path(ctx, &format!("{key}.{name}")))?
                    },
                    stale_after: if v.is_null() || v.is_badvalue() {
                        None
                    } else {
                        let sctx = format_path(ctx, &format!("{key}.{name}"));
                        let d = yaml_duration_at(v, "stale_after", &sctx, true)?;
                        if let Some(d) = d
                            && d.as_nanos() <= 0
                        {
                            return Err(field_err(
                                &sctx,
                                "stale_after",
                                &format!("must be a duration > 0, got {d}"),
                            ));
                        }
                        d
                    },
                    count,
                    created,
                };
                eps.insert(name, props);
            }
        }
        _ => {
            return Err(field_err(ctx, key, "expected list or mapping"));
        }
    }
    Ok(eps)
}

fn validate_endpoint_uniqueness(node: &NodeDecl, ctx: &str) -> Result<(), ParseError> {
    let mut seen = std::collections::HashSet::new();
    for name in node
        .publishers
        .keys()
        .chain(node.subscribers.keys())
        .chain(node.srv.keys())
        .chain(node.cli.keys())
    {
        if !seen.insert(name.as_str()) {
            return Err(field_err(
                ctx,
                name,
                "duplicate endpoint name across pub/sub/srv/cli",
            ));
        }
    }
    Ok(())
}

// ── Topics ──

fn parse_topics(doc: &Yaml, ctx: &str) -> Result<BTreeMap<String, TopicDecl>, ParseError> {
    let mut topics = BTreeMap::new();
    let section = &doc["topics"];
    if section.is_badvalue() {
        return Ok(topics);
    }
    let hash = section
        .as_hash()
        .ok_or_else(|| field_err(ctx, "topics", "expected mapping"))?;
    for (k, v) in hash {
        let name = yaml_str_owned(k);
        let path = format_path(ctx, &format!("topics.{name}"));
        let topic = parse_topic_decl(v, &path)?;
        topics.insert(name, topic);
    }
    Ok(topics)
}

fn parse_topic_decl(yaml: &Yaml, ctx: &str) -> Result<TopicDecl, ParseError> {
    reject_unknown_keys(yaml, ctx, Context::Topic)?;
    // Shorthand: just a type string
    if let Some(s) = yaml.as_str() {
        return Ok(TopicDecl {
            if_condition: None,
            unless_condition: None,
            msg_type: s.to_string(),
            publishers: vec![],
            subscribers: vec![],
            qos: None,
            rate_hz: None,
            lossless: None,
            depends_on: None,
            external: None,
            on_silence: None,
            source_latency: None,
            e2e: None,
            visibility: None,
        });
    }
    let (external, on_silence, source_latency) = parse_topic_external(yaml, ctx)?;
    Ok(TopicDecl {
        if_condition: yaml_string(yaml, "if", ctx)?,
        unless_condition: yaml_string(yaml, "unless", ctx)?,
        msg_type: yaml_string(yaml, "type", ctx)?
            .ok_or_else(|| field_err(ctx, "type", "topic must have a type"))?,
        publishers: yaml_string_list(yaml, "pub", ctx)?,
        subscribers: yaml_string_list(yaml, "sub", ctx)?,
        qos: parse_qos(yaml, ctx)?,
        rate_hz: yaml_hz(yaml, "rate", ctx)?,
        lossless: yaml_bool(yaml, "lossless", ctx)?,
        depends_on: yaml_string(yaml, "depends_on", ctx)?,
        external,
        on_silence,
        source_latency,
        e2e: parse_topic_e2e(yaml, ctx)?,
        visibility: parse_visibility(yaml, ctx)?,
    })
}

/// `topics.<t>.e2e: { data_id }` (since v0.3.63, nano-ros #7325). The Data
/// ID is an integer 0..=0xFFFF, written in decimal or hex (`0x0101`, also
/// quoted). The carrier is the target's (`realization.topics.<t>.e2e`), so a
/// `carrier:` here is refused naming the platform file.
fn parse_topic_e2e(yaml: &Yaml, ctx: &str) -> Result<Option<E2eDecl>, ParseError> {
    let section = &yaml["e2e"];
    if section.is_badvalue() {
        return Ok(None);
    }
    let ectx = &format_path(ctx, "e2e");
    let Yaml::Hash(_) = section else {
        return Err(type_err(ctx, "e2e", "`{ data_id: <0..=0xFFFF> }`", section));
    };
    reject_unknown_keys(section, ectx, Context::E2e)?;
    let data_id = match &section["data_id"] {
        Yaml::BadValue | Yaml::Null => {
            return Err(field_err(
                ectx,
                "data_id",
                "required: the topic's Data ID, an integer 0..=0xFFFF (`data_id: 0x0101`); a \
                 protected topic with no Data ID would leave the receiver nothing to check a \
                 frame against",
            ));
        }
        Yaml::Integer(n) => u16::try_from(*n).ok(),
        Yaml::String(t) => {
            let t = t.trim();
            match t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
                Some(hex) => u64::from_str_radix(hex, 16).ok(),
                None => t.parse::<u64>().ok(),
            }
            .and_then(|n| u16::try_from(n).ok())
        }
        _ => None,
    };
    let Some(data_id) = data_id else {
        return Err(field_err(
            ectx,
            "data_id",
            "must be an integer 0..=0xFFFF, in decimal or hex (`0x0101`)",
        ));
    };
    Ok(Some(E2eDecl {
        data_id,
        carrier: None,
    }))
}

/// A subscriber's `e2e: required` (since v0.3.63).
fn parse_e2e_requirement(yaml: &Yaml, ctx: &str) -> Result<Option<E2eRequirement>, ParseError> {
    match &yaml["e2e"] {
        Yaml::BadValue => Ok(None),
        Yaml::String(t) if t == "required" => Ok(Some(E2eRequirement::Required)),
        other => Err(type_err(
            ctx,
            "e2e",
            "`required` (the subscriber takes only E2E protected samples; the Data ID is the \
             topic's, `topics.<t>.e2e: { data_id }`)",
            other,
        )),
    }
}

/// What `topics.<t>.external` states: the side, what an external consumer
/// does on silence, and an external producer's source latency.
type TopicExternal = (Option<ExternalSide>, Option<OnSilence>, Option<Bound>);

/// `topics.<t>.external`: a side, or (v0.3.13) the map `{ side, on_silence }`
/// (and, since v0.3.55, `source_latency`; since v0.3.56 a bound as the
/// endpoint's, read from the launch tree too).
fn parse_topic_external(yaml: &Yaml, ctx: &str) -> Result<TopicExternal, ParseError> {
    let section = &yaml["external"];
    let Yaml::Hash(_) = section else {
        return Ok((parse_external_side(yaml, "external", ctx)?, None, None));
    };
    let ectx = &format_path(ctx, "external");
    reject_unknown_keys(section, ectx, Context::External)?;
    let side = parse_external_side(section, "side", ectx)?
        .ok_or_else(|| field_err(ectx, "side", "required: pub, sub or both"))?;
    let on_silence = match &section["on_silence"] {
        Yaml::BadValue => None,
        s @ Yaml::Hash(_) => {
            let sctx = &format_path(ectx, "on_silence");
            reject_unknown_keys(s, sctx, Context::OnSilence)?;
            let after = yaml_duration(s, "after")
                .map_err(|e| reframe(e, sctx))?
                .ok_or_else(|| {
                    field_err(
                        sctx,
                        "after",
                        "required: the silence after which the external consumer is safe",
                    )
                })?;
            if after.as_millis_f64() <= 0.0 {
                return Err(field_err(sctx, "after", "must be positive"));
            }
            Some(OnSilence { after })
        }
        other => {
            return Err(type_err(
                ectx,
                "on_silence",
                "a mapping `{ after: <d> }`",
                other,
            ));
        }
    };
    if on_silence.is_some() && side == ExternalSide::Pub {
        return Err(field_err(
            ectx,
            "on_silence",
            "`on_silence` is what an external CONSUMER does -- only with `side: sub` or `both`",
        ));
    }
    let stated = !section["source_latency"].is_badvalue();
    let source_latency = yaml_bound(section, "source_latency", ectx, Context::External)?;
    if stated && side == ExternalSide::Sub {
        return Err(field_err(
            ectx,
            "source_latency",
            "`source_latency` is how old an external PRODUCER's data is when it is \
             published -- only with `side: pub` or `both`",
        ));
    }
    Ok((Some(side), on_silence, source_latency))
}

/// Parse an `ExternalSide` enum from a string-valued YAML field.
fn parse_external_side(
    doc: &Yaml,
    key: &str,
    ctx: &str,
) -> Result<Option<ExternalSide>, ParseError> {
    let raw = match yaml_string(doc, key, ctx)? {
        Some(s) => s,
        None => return Ok(None),
    };
    match raw.as_str() {
        "pub" => Ok(Some(ExternalSide::Pub)),
        "sub" => Ok(Some(ExternalSide::Sub)),
        "both" => Ok(Some(ExternalSide::Both)),
        _ => Err(field_err(
            ctx,
            key,
            &format!("invalid external side '{raw}', expected 'pub', 'sub', or 'both'"),
        )),
    }
}

/// Parse an `external:` selector on a service or action.
///
/// Separate from [`parse_external_side`] because the vocabulary differs:
/// `server`/`client` here, `pub`/`sub` there. Sharing one parser would accept
/// `external: pub` on a service, which names nothing.
fn parse_external_endpoint_side(
    doc: &Yaml,
    key: &str,
    ctx: &str,
) -> Result<Option<ExternalEndpointSide>, ParseError> {
    let raw = match yaml_string(doc, key, ctx)? {
        Some(s) => s,
        None => return Ok(None),
    };
    match raw.as_str() {
        "server" => Ok(Some(ExternalEndpointSide::Server)),
        "client" => Ok(Some(ExternalEndpointSide::Client)),
        "both" => Ok(Some(ExternalEndpointSide::Both)),
        _ => Err(field_err(
            ctx,
            key,
            &format!("invalid external side '{raw}', expected 'server', 'client', or 'both'"),
        )),
    }
}

// ── Services & Actions ──

fn parse_services(doc: &Yaml, ctx: &str) -> Result<BTreeMap<String, ServiceDecl>, ParseError> {
    let mut out = BTreeMap::new();
    let section = &doc["services"];
    if section.is_badvalue() {
        return Ok(out);
    }
    let hash = section
        .as_hash()
        .ok_or_else(|| field_err(ctx, "services", "expected mapping"))?;
    for (k, v) in hash {
        let name = yaml_str_owned(k);
        reject_unknown_keys(
            v,
            &format_path(ctx, &format!("services.{name}")),
            Context::Service,
        )?;
        out.insert(
            name,
            ServiceDecl {
                if_condition: yaml_string(v, "if", ctx)?,
                unless_condition: yaml_string(v, "unless", ctx)?,
                srv_type: yaml_string(v, "type", ctx)?.unwrap_or_default(),
                server: yaml_string_list(v, "server", ctx)?,
                client: yaml_string_list(v, "client", ctx)?,
                external: parse_external_endpoint_side(v, "external", ctx)?,
            },
        );
    }
    Ok(out)
}

fn parse_actions(doc: &Yaml, ctx: &str) -> Result<BTreeMap<String, ActionDecl>, ParseError> {
    let mut out = BTreeMap::new();
    let section = &doc["actions"];
    if section.is_badvalue() {
        return Ok(out);
    }
    let hash = section
        .as_hash()
        .ok_or_else(|| field_err(ctx, "actions", "expected mapping"))?;
    for (k, v) in hash {
        let name = yaml_str_owned(k);
        reject_unknown_keys(
            v,
            &format_path(ctx, &format!("actions.{name}")),
            Context::Action,
        )?;
        let call_mode = parse_call_mode(v, &format_path(ctx, &format!("actions.{name}")))?;
        out.insert(
            name,
            ActionDecl {
                if_condition: yaml_string(v, "if", ctx)?,
                unless_condition: yaml_string(v, "unless", ctx)?,
                action_type: yaml_string(v, "type", ctx)?.unwrap_or_default(),
                server: yaml_string_list(v, "server", ctx)?,
                client: yaml_string_list(v, "client", ctx)?,
                external: parse_external_endpoint_side(v, "external", ctx)?,
                call: call_mode,
            },
        );
    }
    Ok(out)
}

// ── Includes ──

fn parse_includes(doc: &Yaml, ctx: &str) -> Result<BTreeMap<String, IncludeDecl>, ParseError> {
    let mut out = BTreeMap::new();
    let section = &doc["includes"];
    if section.is_badvalue() {
        return Ok(out);
    }
    let hash = section
        .as_hash()
        .ok_or_else(|| field_err(ctx, "includes", "expected mapping"))?;
    for (k, v) in hash {
        let name = yaml_str_owned(k);
        let path = format_path(ctx, &format!("includes.{name}"));
        // The file-reference form `{ manifest: <file> }` was removed in
        // v0.1.59 (phase 90 G7): the removal message names the inline form.
        if !v["manifest"].is_badvalue() {
            let removed = field_table::lookup(Context::IncludeExternal, "manifest")
                .expect("the removed row is in the table");
            return Err(field_err(&path, "manifest", removed.doc));
        }
        // `if:`/`unless:` (issue #0043) sit at the inline manifest's root.
        let if_condition = yaml_string(v, "if", &path)?;
        let unless_condition = yaml_string(v, "unless", &path)?;
        let kind = IncludeKind::Inline(Box::new(parse_manifest_yaml(v, &path)?));
        out.insert(
            name,
            IncludeDecl {
                if_condition,
                unless_condition,
                kind,
            },
        );
    }
    Ok(out)
}

// ── Args ──

/// Parse `args:` section. All args are mandatory — values from scope table.
///
/// Accepts:
/// - List form: `args: [a, b]` → all free strings
/// - Map form with null values: `args: { a:, b: }` → all free strings
/// - Map form with type: `args: { x: { type: bool } }` → typed
/// - Map form with choices: `args: { x: { choices: [a, b] } }` → enum
fn parse_args(doc: &Yaml, ctx: &str) -> Result<BTreeMap<String, ArgDecl>, ParseError> {
    let mut out = BTreeMap::new();
    let section = &doc["args"];
    match section {
        Yaml::BadValue | Yaml::Null => {}
        Yaml::Array(arr) => {
            for name in yaml_scalar_list(arr, "args", ctx)? {
                out.insert(name, ArgDecl::String);
            }
        }
        Yaml::Hash(hash) => {
            for (k, v) in hash {
                let name = yaml_str_owned(k);
                let decl = parse_arg_decl(v, &format_path(ctx, &format!("args.{name}")))?;
                out.insert(name, decl);
            }
        }
        other => return Err(type_err(ctx, "args", "a list of names or a mapping", other)),
    }
    Ok(out)
}
fn parse_arg_decl(yaml: &Yaml, ctx: &str) -> Result<ArgDecl, ParseError> {
    if yaml.is_null() || yaml.is_badvalue() {
        return Ok(ArgDecl::String);
    }
    // Since v0.3.61 (autoware-contract #34): `args.<n>` is a closed map
    // like every other context. `default:` was read nowhere and accepted in
    // silence, so a contract could state a default that was never applied.
    reject_unknown_keys(yaml, ctx, Context::Arg)?;
    // Check for { type: bool }
    if let Some(type_str) = yaml_string(yaml, "type", ctx)? {
        if type_str == "bool" {
            return Ok(ArgDecl::Bool);
        }
        // "string" or any other type → free string
        return Ok(ArgDecl::String);
    }
    // Check for { choices: [a, b, c] }
    let choices = yaml_string_list(yaml, "choices", ctx)?;
    if !choices.is_empty() {
        return Ok(ArgDecl::Choices(choices));
    }
    Ok(ArgDecl::String)
}

// ── Paths ──

/// The message of a node path's `drop:` (removed in v0.1.60, phase 90 G3).
pub const NODE_PATH_DROP_REMOVED: &str = "Removed in v0.1.60 (phase 90 G3) -- a node path's \
     `drop:` was read by nothing (no rule, monitor or code generator). Since v0.3.48 loss is \
     stated in time on the subscribers of the topic the path outputs (`max_outage`, \
     `availability`), or as `topics.<t>.lossless: true`; a topic's and an event chain's `drop:` \
     are refused too. `play_launch migrate` deletes it, naming the subscribers.";

/// `paths:` of a manifest level (`node == false`: scope paths) or of a
/// node (`node == true`).
fn parse_paths(
    doc: &Yaml,
    ctx: &str,
    node: bool,
) -> Result<BTreeMap<String, PathDecl>, ParseError> {
    let mut out = BTreeMap::new();
    // A manifest level's requirements are `event_chains:` (v0.3.20); a
    // node's internal paths are `paths:`.
    let key = if node { "paths" } else { "event_chains" };
    let section = &doc[key];
    if section.is_badvalue() {
        return Ok(out);
    }
    let hash = section
        .as_hash()
        .ok_or_else(|| field_err(ctx, key, "expected mapping"))?;
    for (k, v) in hash {
        let name = yaml_str_owned(k);
        let path_ctx = format_path(ctx, &format!("{key}.{name}"));
        if node && !v["drop"].is_badvalue() {
            return Err(field_err(&path_ctx, "drop", NODE_PATH_DROP_REMOVED));
        }
        if node && !v["route"].is_badvalue() {
            return Err(field_err(
                &path_ctx,
                "route",
                "`route:` says which route of an EVENT CHAIN its bound is judged on; a node \
                 path is one callback, with one route",
            ));
        }
        if !node && !v["reads"].is_badvalue() {
            return Err(field_err(
                &path_ctx,
                "reads",
                "`reads:` names the sampled subscriptions a NODE path reads; an event chain \
                 reads nothing (its route is derived from the nodes' paths)",
            ));
        }
        let path = parse_path_decl(v, &path_ctx)?;
        out.insert(name, path);
    }
    Ok(out)
}

fn parse_path_decl(yaml: &Yaml, ctx: &str) -> Result<PathDecl, ParseError> {
    // `correlation:` was removed (phase 70). Parsed, exported to the causal
    // graph, lowered to a model enum — and branched on by NOTHING: no check,
    // no mapper, no monitor. `sync:` is what states how a fan-in path treats
    // its inputs, and `sync-feasibility` / `sync-budget` read that.
    if !yaml["correlation"].is_badvalue() {
        return Err(field_err(
            ctx,
            "correlation",
            "`correlation:` was removed — nothing ever read it. A fan-in path \
             states its policy with `sync:`, which IS checked:\n\
             \x20 sync: { policy: approximate, max_interval: <window> }   # was `timestamp`\n\
             \x20 (no `sync:` at all)                                       # was `latest`\n\
             `sync-budget` checks the window against `max_latency`.",
        ));
    }
    reject_unknown_keys(yaml, ctx, Context::Path)?;
    let trigger = parse_trigger(yaml, ctx)?;
    // An E2E verdict path (since v0.3.70) is released by the verdict, and the
    // verdict carries what it reports: the path reads no sampled input, and a
    // `reads:` beside it would claim a take the verdict never makes.
    if matches!(trigger, Some(Trigger::E2eVerdict(_))) && !yaml["reads"].is_badvalue() {
        return Err(field_err(
            ctx,
            "reads",
            "a path released by `event: { e2e_verdict }` reads no sampled input: the E2E \
             verdict releases it and carries what it reports. Delete `reads:`, or split the \
             reading into a path of its own",
        ));
    }

    let sync = parse_sync(yaml, ctx)?;
    // `parse_trigger` returns no trigger for a timer whose rate is an
    // unevaluated reference; keep the reference so the path still reads as
    // timer-triggered (rlm#9).
    let timer_rate_unread = match (&trigger, &yaml["trigger"]["timer"]) {
        (None, t @ Yaml::Hash(_)) => {
            let rk = if t["period"].is_badvalue() {
                "rate"
            } else {
                "period"
            };
            ref_text(&t[rk])
                .or_else(|| ref_text(&t[rk]["value"]))
                .map(str::to_string)
        }
        _ => None,
    };

    let path = PathDecl {
        if_condition: yaml_string(yaml, "if", ctx)?,
        unless_condition: yaml_string(yaml, "unless", ctx)?,
        output: yaml_string_list(yaml, "output", ctx)?,
        max_latency: yaml_bound(yaml, "max_latency", ctx, Context::Path)?,
        trigger,
        sync,
        max_jitter: yaml_bound(yaml, "max_jitter", ctx, Context::Path)?,
        min_latency: {
            let b = yaml_bound(yaml, "min_latency", ctx, Context::Path)?;
            if b.is_some() {
                note_deprecated(
                    format_path(ctx, "min_latency"),
                    "min_latency",
                    "`measured.paths.<node>/<path>.min` in the target's platform file",
                    "a best case is measured, and holds for the target it was measured on; a \
                     contract is read for every target (register K19)",
                );
            }
            b
        },
        miss: parse_miss_spec(yaml, ctx)?,
        safe_state: parse_safe_state(yaml, ctx)?,
        // `trigger.timer.param` / `period_param` are refused since v0.3.36
        // (play_launch phase 107 A4): the rate reads the parameter itself.
        timer_param: None,
        timer_rate_source: match &yaml["trigger"]["timer"] {
            t @ Yaml::Hash(_) if t["rate"].is_hash() && ref_text(&t["rate"]["value"]).is_none() => {
                timer_rate(t, ctx)?.and_then(|(_, src)| src)
            }
            _ => None,
        },
        timer_rate_unread,
        reads: parse_reads(yaml, ctx)?.0,
        selects: parse_reads(yaml, ctx)?.1,
        reads_stated: !yaml["reads"].is_badvalue(),
        route: parse_chain_route(yaml, ctx)?,
        in_mode: parse_in_mode(yaml, ctx)?,
    };

    // Vocabulary v2 §2: sync only meaningful with an input trigger with
    // >=2 endpoints — cheap and unambiguous to check at parse time.
    if path.sync.is_some() {
        let ok = matches!(
            path.effective_trigger(),
            EffectiveTrigger::Input(eps) if eps.len() >= 2
        );
        if !ok {
            return Err(field_err(
                ctx,
                "sync",
                "'sync:' requires an input trigger with at least 2 endpoints",
            ));
        }
    }

    Ok(path)
}

/// `in_mode:` of a node path or an event chain (since v0.3.59): a mapping
/// of node-internal mode name to the value, each a scalar (written as text).
fn parse_in_mode(yaml: &Yaml, ctx: &str) -> Result<BTreeMap<String, String>, ParseError> {
    let mut out = BTreeMap::new();
    let section = &yaml["in_mode"];
    match section {
        Yaml::BadValue | Yaml::Null => {}
        Yaml::Hash(h) => {
            if h.is_empty() {
                return Err(field_err(
                    ctx,
                    "in_mode",
                    "`in_mode: {}` names no mode; leave the key out for a path that runs in \
                     every mode, or a chain judged over every mode's routes",
                ));
            }
            for (k, v) in h {
                let mode = yaml_str_owned(k);
                let value = match v {
                    Yaml::String(s) => s.clone(),
                    Yaml::Integer(i) => i.to_string(),
                    Yaml::Real(r) => r.clone(),
                    Yaml::Boolean(b) => b.to_string(),
                    other => {
                        return Err(type_err(
                            &format_path(ctx, "in_mode"),
                            &mode,
                            "the mode's value, a scalar",
                            other,
                        ));
                    }
                };
                if mode.is_empty() || value.is_empty() {
                    return Err(field_err(
                        ctx,
                        "in_mode",
                        "a mode and its value are non-empty names (`in_mode: { gate_mode: AUTO }`)",
                    ));
                }
                out.insert(mode, value);
            }
        }
        other => {
            return Err(type_err(
                ctx,
                "in_mode",
                "a mapping of mode to value",
                other,
            ));
        }
    }
    Ok(out)
}

/// `route:` of an event chain (since v0.3.54): `earliest` or `latest`.
fn parse_chain_route(yaml: &Yaml, ctx: &str) -> Result<Option<ChainRoute>, ParseError> {
    match yaml_string(yaml, "route", ctx)?.as_deref() {
        None => Ok(None),
        Some("latest") => Ok(Some(ChainRoute::Latest)),
        Some("earliest") => Ok(Some(ChainRoute::Earliest)),
        Some(other) => Err(field_err(
            ctx,
            "route",
            &format!(
                "`route: {other}` is not a route: write `earliest` (the bound holds for the \
                 first output that reflects the input, the route that delivers first) or \
                 `latest` (every route has delivered, the default)"
            ),
        )),
    }
}

// ── Trigger ──

/// Parse `trigger:` (Vocabulary v2, Phase 44.1 §1). Bare-string forms
/// (`once`, `aperiodic` -- `spontaneous` before phase 98 N6, refused
/// since v0.3.9 naming it) or single-key mapping forms (`timer:`,
/// `input:`).
fn parse_trigger(doc: &Yaml, ctx: &str) -> Result<Option<Trigger>, ParseError> {
    const SPONTANEOUS: &str = "spontaneous"; // terms: allow (refused by name)
    let section = &doc["trigger"];
    if section.is_badvalue() {
        return Ok(None);
    }
    if let Some(s) = section.as_str() {
        return match s {
            "once" => Ok(Some(Trigger::Once)),
            "aperiodic" => Ok(Some(Trigger::Aperiodic)),
            // The refusal names the old value.
            old if old == SPONTANEOUS => Err(field_err(
                ctx,
                "trigger",
                &format!(
                    "`trigger: {old}` was renamed `trigger: aperiodic` in v0.3.7 (phase 98): \
                     an activation with no period and no minimum separation is an aperiodic \
                     task. `play_launch migrate <contract> --write` rewrites it"
                ),
            )),
            other => Err(field_err(
                ctx,
                "trigger",
                &format!(
                    "invalid trigger '{other}', expected 'once', 'aperiodic', \
                     or a mapping with 'timer', 'input' or 'event'"
                ),
            )),
        };
    }
    let hash = section.as_hash().ok_or_else(|| {
        field_err(
            ctx,
            "trigger",
            "expected 'once', 'aperiodic', or a mapping with 'timer', 'input' or 'event'",
        )
    })?;
    if hash.len() != 1 {
        return Err(field_err(
            ctx,
            "trigger",
            "expected exactly one of 'timer', 'input' or 'event'",
        ));
    }
    let (k, v) = hash.iter().next().expect("len == 1");
    let key = yaml_str_owned(k);
    match key.as_str() {
        "timer" => {
            reject_unknown_keys(v, &format_path(ctx, "trigger.timer"), Context::TriggerTimer)?;
            let rk = if v["period"].is_badvalue() {
                "rate"
            } else {
                "period"
            };
            let read = ref_text(&v[rk]).is_some() || ref_text(&v[rk]["value"]).is_some();
            let rate = timer_rate(v, ctx)?;
            if read && rate.is_none() {
                // The rate is read from the launch tree and has no value
                // yet: the trigger is unknown, never a guessed timer.
                let _ = yaml_bound(
                    v,
                    "jitter",
                    &format_path(ctx, "trigger.timer"),
                    Context::TriggerTimer,
                )?;
                return Ok(None);
            }
            let rate_hz = rate.map(|(hz, _)| hz).ok_or_else(|| {
                field_err(
                    ctx,
                    "trigger.timer",
                    "requires `rate` (a frequency, `100Hz`) or `period` (a duration, `10ms`)",
                )
            })?;
            // Positive: a literal rate is range-checked as it is read, a
            // read one as it is evaluated, and a period is checked > 0 (D7).
            let jitter = yaml_bound(
                v,
                "jitter",
                &format_path(ctx, "trigger.timer"),
                Context::TriggerTimer,
            )?;
            if let Some(j) = jitter.as_ref().and_then(Bound::duration)
                && j.as_millis_f64() >= 1000.0 / rate_hz
            {
                return Err(field_err(
                    ctx,
                    "trigger.timer.jitter",
                    &format!(
                        "a release jitter of {}ms is a whole period ({}ms at {rate_hz} Hz) or \
                         more: a tick that late is a missed tick, not a late one",
                        j.as_millis_f64(),
                        1000.0 / rate_hz
                    ),
                ));
            }
            if jitter.is_some() {
                note_deprecated(
                    format_path(ctx, "trigger.timer.jitter"),
                    "trigger.timer.jitter",
                    "measured.timers.<node>/<path>.jitter",
                    "a timer's release jitter is a fact of the target it runs on, and a \
                     contract is read for every target: state it in that target's platform \
                     file under `measured:` (contract-semantics.md, register K12)",
                );
            }
            Ok(Some(Trigger::Timer { rate_hz, jitter }))
        }
        "input" => {
            let endpoints = yaml_direct_string_list(v, "input", ctx)?;
            Ok(Some(Trigger::Input(endpoints)))
        }
        "event" => parse_event_trigger(v, ctx).map(Some),
        other => Err(field_err(
            ctx,
            "trigger",
            &format!("invalid trigger key '{other}', expected 'timer', 'input' or 'event'"),
        )),
    }
}

/// `trigger: { event: { deadline_missed | liveliness_lost: [ep, ...] } }`
/// (since v0.3.68, register K54): exactly one event kind, a non-empty list
/// of the node's subscribers. Whether each names a subscriber and states the
/// matching QoS key is the checker's (`event-trigger-unknown`,
/// `event-trigger-qos-unstated`), where the node's endpoints are known.
/// `e2e_verdict: { topics, depth }` (since v0.3.70, nano-ros #7776) is the
/// third alternative: [`parse_e2e_verdict_trigger`].
fn parse_event_trigger(v: &Yaml, ctx: &str) -> Result<Trigger, ParseError> {
    let ectx = format_path(ctx, "trigger.event");
    const EXPECTED: &str = "exactly one of `deadline_missed` or `liveliness_lost`, a list of \
                            this node's subscribers (`event: { deadline_missed: [cmd] }`), or \
                            `e2e_verdict: { topics: all | [/topic, ...], depth: N }`";
    let hash = v
        .as_hash()
        .ok_or_else(|| field_err(ctx, "trigger.event", EXPECTED))?;
    if hash.len() != 1 {
        return Err(field_err(ctx, "trigger.event", EXPECTED));
    }
    let (k, _) = hash.iter().next().expect("len == 1");
    let key = yaml_str_owned(k);
    let kind = match key.as_str() {
        "deadline_missed" => QosEvent::DeadlineMissed,
        "liveliness_lost" => QosEvent::LivelinessLost,
        "e2e_verdict" => return parse_e2e_verdict_trigger(&v["e2e_verdict"], &ectx),
        other => {
            return Err(field_err(
                ctx,
                "trigger.event",
                &format!("`{other}` is not an event: expected {EXPECTED}"),
            ));
        }
    };
    let endpoints = yaml_direct_string_list(&v[key.as_str()], &key, &ectx)?;
    if endpoints.is_empty() {
        return Err(field_err(
            &ectx,
            &key,
            "names at least one subscriber of this node",
        ));
    }
    Ok(Trigger::Event { kind, endpoints })
}

/// `trigger: { event: { e2e_verdict: { topics: all | [/t, ...], depth: N } }
/// }` (since v0.3.70, nano-ros #7776). `topics` is the string `all` or a
/// non-empty list of absolute topic names; `depth` is the verdict queue
/// depth, required and >= 1. Whether each listed topic is protected is the
/// checker's (`e2e-verdict-unprotected`); what `all` names is the
/// consumer's, per unit ([`crate::consequence::resolve_e2e_verdict_topics`]).
fn parse_e2e_verdict_trigger(v: &Yaml, ectx: &str) -> Result<Trigger, ParseError> {
    let vctx = format_path(ectx, "e2e_verdict");
    if v.as_hash().is_none() {
        return Err(field_err(
            ectx,
            "e2e_verdict",
            "expected a mapping `{ topics: all | [/topic, ...], depth: N }`",
        ));
    }
    reject_unknown_keys(v, &vctx, Context::TriggerE2eVerdict)?;
    let topics = match &v["topics"] {
        Yaml::BadValue | Yaml::Null => {
            return Err(field_err(
                &vctx,
                "topics",
                "required: `all`, or a list of the protected topics whose verdicts release the \
                 path",
            ));
        }
        Yaml::String(s) if s == "all" => VerdictTopics::All,
        Yaml::String(s) => {
            return Err(field_err(
                &vctx,
                "topics",
                &format!(
                    "`{s}` is neither `all` nor a list: write `all`, or a list of absolute topic \
                     names (`[{s}]`)"
                ),
            ));
        }
        Yaml::Array(arr) => {
            let list = yaml_scalar_list(arr, "topics", &vctx)?;
            if list.is_empty() {
                return Err(field_err(
                    &vctx,
                    "topics",
                    "names at least one protected topic, or is `all`",
                ));
            }
            if let Some(rel) = list.iter().find(|t| !t.starts_with('/')) {
                return Err(field_err(
                    &vctx,
                    "topics",
                    &format!(
                        "`{rel}` is not an absolute topic name: a verdict belongs to a topic, \
                         written from the root (`/{rel}`)"
                    ),
                ));
            }
            VerdictTopics::Listed(list)
        }
        other => {
            return Err(type_err(
                &vctx,
                "topics",
                "`all` or a list of topics",
                other,
            ));
        }
    };
    let depth = yaml_u32(v, "depth", &vctx)?.ok_or_else(|| {
        field_err(
            &vctx,
            "depth",
            "required: the verdict queue depth, an integer >= 1 (there is no default)",
        )
    })?;
    if depth == 0 {
        return Err(field_err(
            &vctx,
            "depth",
            "must be >= 1: a queue of 0 holds no verdict",
        ));
    }
    Ok(Trigger::E2eVerdict(E2eVerdictTrigger { topics, depth }))
}

/// A timer's rate (phase 93): the value, or the map form `{ value, source }`
/// so the rate can say where it comes from (`source: allocated`: chosen
/// inside the range the consumer derives). `rate: 100Hz` since v0.3.21.
/// `timer` is the map under `trigger: { timer }`.
fn timer_rate(timer: &Yaml, ctx: &str) -> Result<Option<(f64, Option<BudgetSource>)>, ParseError> {
    let tctx = &format_path(ctx, "trigger.timer");
    // `period:` (v0.3.31, play_launch phase 107 A4): the same timer at
    // `1 / period`.
    if !timer["period"].is_badvalue() {
        if !timer["rate"].is_badvalue() {
            return Err(field_err(
                tctx,
                "period",
                "a timer states its `rate` or its `period`, not both",
            ));
        }
        let Some(d) = yaml_duration_at(timer, "period", tctx, true)? else {
            return Ok(None);
        };
        if d.as_nanos() <= 0 {
            return Err(field_err(tctx, "period", "must be > 0"));
        }
        return Ok(Some((1e9 / d.as_nanos() as f64, None)));
    }
    let v = &timer["rate"];
    let Yaml::Hash(_) = v else {
        return Ok(yaml_hz(timer, "rate", tctx)?.map(|hz| (hz, None)));
    };
    let rctx = &format_path(tctx, "rate");
    reject_unknown_keys(v, rctx, Context::TimerRate)?;
    source_on_reference(v, "value", rctx)?;
    if ref_text(&v["value"]).is_some() {
        return Ok(yaml_rate_at(v, "value", rctx)?.map(|hz| (hz, None)));
    }
    let hz = yaml_hz(v, "value", rctx)?.ok_or_else(|| {
        field_err(
            rctx,
            "value",
            "required: the rate itself (`rate: { value: 10Hz }`)",
        )
    })?;
    let source = if v["source"].is_badvalue() {
        None
    } else {
        Some(parse_source(&v["source"], rctx)?)
    };
    Ok(Some((hz, source)))
}

// ── Sync ──

/// Parse `sync:` (Vocabulary v2, Phase 44.1 §2).
fn parse_sync(doc: &Yaml, ctx: &str) -> Result<Option<Sync>, ParseError> {
    let section = &doc["sync"];
    if section.is_badvalue() {
        return Ok(None);
    }
    // Nested block: diagnostics name the block, not its parent.
    let ctx = &format_path(ctx, "sync");
    reject_unknown_keys(section, ctx, Context::Sync)?;
    let policy_str = yaml_string(section, "policy", ctx)?.ok_or_else(|| {
        field_err(
            ctx,
            "policy",
            "required: 'exact', 'approximate', or 'timeout_any'",
        )
    })?;
    let policy = match policy_str.as_str() {
        "exact" => SyncPolicy::Exact,
        "approximate" => SyncPolicy::Approximate,
        "timeout_any" => SyncPolicy::TimeoutAny,
        other => {
            return Err(field_err(
                ctx,
                "policy",
                &format!(
                    "invalid policy '{other}', expected 'exact', 'approximate', or 'timeout_any'"
                ),
            ));
        }
    };
    // A window read from the launch tree is written even while it has no
    // value: unknown until the consumer resolves it, never "required".
    let read_interval = ref_text(&section["max_interval"]).is_some();
    let read_timeout = ref_text(&section["timeout"]).is_some();
    let max_interval = yaml_duration_at(section, "max_interval", ctx, false)?;
    let timeout = yaml_duration_at(section, "timeout", ctx, false)?;
    match policy {
        SyncPolicy::TimeoutAny => {
            if timeout.is_none() && !read_timeout {
                return Err(field_err(
                    ctx,
                    "timeout",
                    "required when policy is 'timeout_any'",
                ));
            }
        }
        SyncPolicy::Exact | SyncPolicy::Approximate => {
            if max_interval.is_none() && !read_interval {
                return Err(field_err(
                    ctx,
                    "max_interval",
                    "required when policy is 'exact' or 'approximate'",
                ));
            }
        }
    }
    Ok(Some(Sync {
        policy,
        max_interval,
        timeout,
    }))
}

// ── Chains (removed) ──

/// Reject a manifest that still carries the retired `chains:` section.
///
/// `chains:` named a route hop by hop. The route is derivable from the facts a
/// contract must declare anyway — a path's `trigger:` says what causes it, its
/// `output:` says what it publishes, and the topic graph joins the two — so an
/// authored `segments:` list was a second copy of something the tool already
/// knows, and `chain-link` existed solely to catch the two disagreeing.
///
/// This is a hard error, not a silent drop, for the reason phase 47 made
/// `record.json` a clap failure rather than a warning: a contract whose
/// end-to-end budget is quietly ignored still resolves, still produces a
/// schedule, and the missing requirement shows up as a missed deadline on a
/// running system rather than as a message.
///
/// # On `semantics: age`
///
/// A scope path has no `semantics:` field, so this looks like it drops a
/// requirement. It does not: **nothing ever branched on `ChainSemantics`** —
/// no check, no mapper, no arithmetic. `age` and `reaction` produced identical
/// results, which made it a write-only field of exactly the kind
/// `contract-axes.md` §2 is about. The fact that actually expresses staleness
/// today is a subscriber's `max_latency:` and `max_outage:`.
/// Reject a key the schema does not define in this context.
///
/// Before phase 69 an unrecognised key was silently discarded, so
/// `max_latencyy: 5ms` deleted a budget and `rate_hzz: 100` deleted the
/// declaration that the `derivable-rate` rule reads — silencing the one
/// diagnostic that pointed at the mistake. Measured across the whole
/// 42-file corpus, exactly ONE key was affected (`srv.<ep>.request`), which
/// is why this is a hard error rather than a deprecation window.
///
/// Contexts whose keys are chosen by the author (`nodes:`, `topics:`,
/// `pub:`, …) have no [`Context`] variant, so they cannot reach this
/// function at all — the exemption is structural, not an omission.
///
/// A [`Status::Removed`] key is rejected here too, but only when no
/// dedicated check has already fired: `chains:` and `jitter:` are caught
/// earlier by handlers that explain the migration, and this is the backstop
/// for the ones that are not (`segments:`).
fn reject_unknown_keys(doc: &Yaml, ctx: &str, context: Context) -> Result<(), ParseError> {
    let Some(hash) = doc.as_hash() else {
        return Ok(());
    };
    for k in hash.keys() {
        let Some(key) = k.as_str() else {
            continue;
        };
        match field_table::lookup(context, key) {
            Some(f) if f.status == field_table::Status::Removed => {
                return Err(field_err(ctx, key, f.doc));
            }
            Some(_) => continue,
            None if extensible(context) && EXTENSIBLE.with(|c| c.get()) => continue,
            // v0.2.0: the vehicle keys moved to the bundled
            // `vehicle.braking`; without `use:` they are read for one
            // release, and the consumer loads it implicitly.
            None if crate::extension::is_legacy_key(context, key) => continue,
            None => {
                let near = field_table::nearest_all(context, key);
                let detail = match near.as_slice() {
                    [] => format!(
                        "accepted here: {}",
                        field_table::suggestions(context).join(", ")
                    ),
                    [one] => format!("did you mean `{one}`?"),
                    many => format!(
                        "did you mean one of {}?",
                        many.iter()
                            .map(|k| format!("`{k}`"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                };
                let err = field_err(
                    ctx,
                    key,
                    &format!(
                        "unknown key in `{}` — {detail}. An unrecognised key used to be \
                         discarded in silence, which deleted whatever it was meant to \
                         declare",
                        context.label()
                    ),
                );
                // Phase 85 I10: inside a manifest parse, keep going and
                // report every unknown key of the file in one refusal.
                if let Some(err) = collect_unknown_key(err) {
                    return Err(err);
                }
            }
        }
    }
    Ok(())
}

thread_local! {
    /// Unknown-key refusals gathered during one [`parse_manifest_str`] call
    /// (phase 85 I10). `None` outside one: [`reject_unknown_keys`] then
    /// returns the first refusal, as before.
    static UNKNOWN_KEYS: std::cell::RefCell<Option<Vec<ParseError>>> =
        const { std::cell::RefCell::new(None) };
}

/// Hold `err` for the end of the parse when a collection is open; hand it
/// back to be returned at once when none is.
fn collect_unknown_key(err: ParseError) -> Option<ParseError> {
    UNKNOWN_KEYS.with(|u| match u.borrow_mut().as_mut() {
        Some(list) => {
            list.push(err);
            None
        }
        None => Some(err),
    })
}

/// Run `parse` collecting every unknown key, and fold them into ONE refusal
/// (phase 85 I10). A file with two typos used to take two runs to find
/// both. An unknown key is skipped by the parser (it reads known keys only),
/// so parsing on past one is safe; any other error still stops the parse
/// and is reported after the unknown keys found before it. One unknown key
/// alone reads exactly as it always did.
fn with_unknown_keys_collected<T>(
    parse: impl FnOnce() -> Result<T, ParseError>,
) -> Result<T, ParseError> {
    let outer = UNKNOWN_KEYS.with(|u| u.borrow_mut().replace(Vec::new()));
    let result = parse();
    let found = UNKNOWN_KEYS
        .with(|u| std::mem::replace(&mut *u.borrow_mut(), outer))
        .unwrap_or_default();
    let mut found = found.into_iter();
    let Some(first) = found.next() else {
        return result;
    };
    // The "used to be discarded" sentence is said once, by the first.
    let rest: Vec<String> = found
        .map(|e| {
            e.to_string().replace(
                ". An unrecognised key used to be discarded in silence, which deleted \
                     whatever it was meant to declare",
                "",
            )
        })
        .chain(result.err().map(|e| e.to_string()))
        .collect();
    if rest.is_empty() {
        return Err(first);
    }
    let ParseError::Field { path, message } = first else {
        return Err(first);
    };
    Err(ParseError::Field {
        path,
        message: format!(
            "{message}. Also refused in this file ({} more): {}",
            rest.len(),
            rest.join("; ")
        ),
    })
}

fn reject_chains(doc: &Yaml, ctx: &str) -> Result<(), ParseError> {
    if doc["chains"].is_badvalue() {
        return Ok(());
    }
    Err(field_err(
        ctx,
        "chains",
        "`chains:`/`segments:` were removed — a written route is a second copy \
         of the graph. State the same requirement as an event chain, which names \
         only its two ends and lets the route be derived from the `trigger:` \
         and `output:` facts the nodes already declare:\n\
         \x20 event_chains:\n\
         \x20   <chain name>:\n\
         \x20     trigger: { input: [<first topic>] }\n\
         \x20     output: [<last topic>]\n\
         \x20     max_latency: <the chain's max_latency>\n\
         A `semantics:` line can be dropped: nothing ever branched on it, and \
         a subscriber's `max_outage:` is what states staleness today.",
    ))
}

// ── Drop ──

/// An `N / W` count bound.
fn count_bound(context: Context, key: &str, c: DropCount) -> Bound {
    spelled(context, key, Quantity::CountPer(c))
}

/// `max` more than its window, in either spelling of a weakly-hard count
/// (D8 of docs/design/lexical.md: the `N / W` shorthand took it).
fn more_than_window(n: u32, w: u32) -> String {
    format!("{n} is more than the {w} events of its window (`in`)")
}

/// The weakly-hard count of a `drop:` or `miss:` block (Bernat, Burns and
/// Llamosí 2001: at most `m` in any `K` consecutive), written `max: m, in:
/// K` since v0.3.32 (play_launch phase 107 N1). The old `"m / K"` string
/// (`max_count`, `tolerate`) is a refused row since v0.3.36.
fn weakly_hard_count(
    section: &Yaml,
    ctx: &str,
    context: Context,
) -> Result<Option<Bound>, ParseError> {
    let max = yaml_count_at(section, "max", ctx)?;
    let within = yaml_count_at(section, "in", ctx)?;
    let written_new = !section["max"].is_badvalue() || !section["in"].is_badvalue();
    match (max, within) {
        (None, None) if !written_new => Ok(None),
        // Read from the launch tree, no value yet: unknown.
        (None, _) | (_, None)
            if ref_text(&section["max"]).is_some() || ref_text(&section["in"]).is_some() =>
        {
            Ok(None)
        }
        (Some(_), None) => Err(field_err(
            ctx,
            "in",
            "required beside `max`: the window, in consecutive events, that `max` counts in",
        )),
        (None, _) => Err(field_err(
            ctx,
            "max",
            "required beside `in`: how many of those consecutive events may fail",
        )),
        (Some(n), Some(w)) => {
            if w == 0 {
                return Err(field_err(
                    ctx,
                    "in",
                    "must be >= 1: a window of 0 holds nothing",
                ));
            }
            if n > w {
                return Err(field_err(ctx, "max", &more_than_window(n, w)));
            }
            Ok(Some(count_bound(context, "max", DropCount { n, w })))
        }
    }
}

// ── QoS ──

/// Returns `Err` rather than `None` on a malformed duration: phase 59's whole
/// argument is that a wrong unit must not pass quietly, and swallowing the
/// error here to keep an `Option` return would do exactly that.
fn parse_qos(doc: &Yaml, ctx: &str) -> Result<Option<QosDecl>, ParseError> {
    let section = &doc["qos"];
    if section.is_badvalue() {
        return Ok(None);
    }
    // Nested block: diagnostics name the block, not its parent.
    let ctx = &format_path(ctx, "qos");
    reject_unknown_keys(section, ctx, Context::Qos)?;
    let field = |f: crate::qos::QosField| qos_enum(section, f, ctx);
    Ok(Some(QosDecl {
        reliability: field(crate::qos::QosField::Reliability)?,
        durability: field(crate::qos::QosField::Durability)?,
        depth: yaml_u32(section, "depth", ctx)?,
        history: field(crate::qos::QosField::History)?,
        lifespan: yaml_duration_at(section, "lifespan", ctx, false)?,
        liveliness: field(crate::qos::QosField::Liveliness)?,
        deadline: yaml_duration_at(section, "deadline", ctx, false)?,
        lease_duration: yaml_duration_at(section, "lease_duration", ctx, false)?,
    }))
}

/// A QoS enum value (issue #0083): a literal from the ROS 2 set, or exactly
/// `$(var <arg>)`. The arg is tested against `args:` once the whole file is
/// read ([`check_qos_args`]); any other reference is refused here, since the
/// launch tree's `$(param)` and `@<node>` reads evaluate to numbers only.
fn qos_enum(
    section: &Yaml,
    field: crate::qos::QosField,
    ctx: &str,
) -> Result<Option<String>, ParseError> {
    use crate::qos::{Written, classify};
    let Some(v) = yaml_string(section, field.key(), ctx)? else {
        return Ok(None);
    };
    match classify(&v) {
        Written::Literal(l) => field
            .check(l)
            .map_err(|m| field_err(ctx, field.key(), &m))?,
        Written::Var(_) => {}
        Written::Other => {
            return Err(field_err(
                ctx,
                field.key(),
                &format!(
                    "`{}: {v}` is not evaluated: a QoS enum takes a literal ({}) or exactly \
                     `$(var <arg>)` naming an arg of this contract's `args:` (with `choices:` \
                     from that set, so every launch configuration is checked)",
                    field.key(),
                    field.allowed_list()
                ),
            ));
        }
    }
    Ok(Some(v))
}

/// Every `$(var <arg>)` in a QoS enum names an arg of `args:`; an arg with
/// `choices:` offers only values of the field's set, so the reference is
/// checked for every launch configuration at parse time. A free-string arg
/// is tested when `substitute_manifest` evaluates it; a `type: bool` arg can
/// never be a QoS value.
fn check_qos_args(m: &Manifest, ctx: &str) -> Result<(), ParseError> {
    use crate::qos::{QosField, Written, classify};
    let mut blocks: Vec<(String, &QosDecl)> = Vec::new();
    for (name, t) in &m.topics {
        if let Some(q) = &t.qos {
            blocks.push((format!("topics.{name}.qos"), q));
        }
    }
    for (n, node) in &m.nodes {
        for (kind, eps) in [
            ("pub", &node.publishers),
            ("sub", &node.subscribers),
            ("cli", &node.cli),
        ] {
            for (e, props) in eps {
                if let Some(q) = &props.qos {
                    blocks.push((format!("nodes.{n}.{kind}.{e}.qos"), q));
                }
            }
        }
    }
    for (path, q) in blocks {
        let path = format_path(ctx, &path);
        for f in QosField::ALL {
            let Some(v) = f.get(q) else { continue };
            let Written::Var(arg) = classify(v) else {
                continue;
            };
            let err = |msg: String| Err(field_err(&path, f.key(), &msg));
            match m.args.get(arg) {
                None => {
                    return err(format!(
                        "`{}: {v}` reads `{arg}`, which is not an arg of this contract: \
                         declare it under `args:` with `choices:` from {}",
                        f.key(),
                        f.allowed_list()
                    ));
                }
                Some(ArgDecl::Bool) => {
                    return err(format!(
                        "`{}: {v}` reads `{arg}`, a `type: bool` arg; its values \
                         `true`/`false` are not QoS values (accepted: {})",
                        f.key(),
                        f.allowed_list()
                    ));
                }
                Some(ArgDecl::Choices(cs)) => {
                    if let Some(bad) = cs.iter().find(|c| !f.is_allowed(c)) {
                        return err(format!(
                            "`{}: {v}` reads `{arg}`, whose choice `{bad}` is not a ROS 2 {} \
                             value; accepted: {}",
                            f.key(),
                            f.key(),
                            f.allowed_list()
                        ));
                    }
                }
                Some(ArgDecl::String) => {}
            }
        }
    }
    Ok(())
}

// ── YAML helpers ──

fn yaml_str_owned(y: &Yaml) -> String {
    match y {
        Yaml::String(s) => s.clone(),
        Yaml::Integer(i) => i.to_string(),
        Yaml::Real(s) => s.clone(),
        Yaml::Boolean(b) => b.to_string(),
        _ => String::new(),
    }
}

/// What a YAML node IS, for a message that says what was found.
fn yaml_kind(y: &Yaml) -> &'static str {
    match y {
        Yaml::String(_) => "a quoted string",
        Yaml::Integer(_) => "an integer",
        Yaml::Real(_) => "a float",
        Yaml::Boolean(_) => "a boolean",
        Yaml::Array(_) => "a list",
        Yaml::Hash(_) => "a mapping",
        Yaml::Null => "null",
        Yaml::Alias(_) => "an alias",
        Yaml::BadValue => "nothing",
    }
}

/// A value of the wrong TYPE is an error, not `None` (phase 70).
///
/// Every one of these helpers used to answer "not a string" / "not a number"
/// with `None`, so `max_count: 5` (an integer where a `"N / W"` string is
/// expected), `rate_hz: "100"` (a quoted number), `lifecycle: "true"` and a
/// bare-scalar `output:` all parsed as ABSENT — deleting a declaration in
/// silence, which is exactly what phase 69's unknown-key check exists to
/// prevent one level up. A wrong type is the same defect with a different
/// spelling.
fn type_err(ctx: &str, key: &str, expected: &str, found: &Yaml) -> ParseError {
    field_err(
        ctx,
        key,
        &format!(
            "expected {expected}, got {}. A value of the wrong type used to be read as \
             absent, which deleted the declaration in silence",
            yaml_kind(found)
        ),
    )
}

fn yaml_string(doc: &Yaml, key: &str, ctx: &str) -> Result<Option<String>, ParseError> {
    match &doc[key] {
        Yaml::BadValue | Yaml::Null => Ok(None),
        Yaml::String(s) => Ok(Some(s.clone())),
        other => Err(type_err(ctx, key, "a string", other)),
    }
}
fn yaml_duration(doc: &Yaml, key: &str) -> Result<Option<Duration>, ParseError> {
    let no_unit = |shown: String| {
        field_err(
            "",
            key,
            &format!(
                "`{key}: {shown}` has no unit — write `{key}: {shown}ms` (or ns/us/s). \
                 The unit is required so a value cannot be 1000x wrong and still parse"
            ),
        )
    };
    match &doc[key] {
        Yaml::String(text) => {
            let d: Duration = text
                .parse()
                .map_err(|e: crate::duration::DurationParseError| {
                    field_err("", key, &e.to_string())
                })?;
            // One range per key, whatever the spelling (D7).
            values::literal_range(d.as_secs_f64(), values::TIME, key, text.trim())
                .map_err(|m| field_err("", key, &m))?;
            Ok(Some(d))
        }
        Yaml::Integer(i) => Err(no_unit(i.to_string())),
        Yaml::Real(r) => Err(no_unit(r.clone())),
        _ => Ok(None),
    }
}

/// `miss:` — deadline-miss tolerance and handling (phase 67).
///
/// The weakly-hard shape `{ max, in, max_consecutive }`, with the "N / W"
/// shorthand.
fn parse_miss_spec(doc: &Yaml, ctx: &str) -> Result<Option<MissSpec>, ParseError> {
    let section = &doc["miss"];
    if section.is_badvalue() {
        return Ok(None);
    }
    // Nested block: diagnostics name the block, not its parent.
    let ctx = &format_path(ctx, "miss");
    // Shorthand: `miss: "2 / 100"` — tolerance only, default action.
    if let Some(text) = section.as_str() {
        let count: DropCount = text
            .parse()
            .map_err(|e: String| field_err(ctx, "miss", &e))?;
        if count.n > count.w {
            return Err(field_err(ctx, "miss", &more_than_window(count.n, count.w)));
        }
        return Ok(Some(MissSpec {
            tolerate: Some(count_bound(Context::Miss, "max", count)),
            consecutive: None,
            action: None,
            action_from: Realized::Unstated,
        }));
    }
    reject_unknown_keys(section, ctx, Context::Miss)?;
    let tolerate = weakly_hard_count(section, ctx, Context::Miss)?;
    // `action` is a refused row since v0.3.36 (play_launch phase 107 C):
    // the platform file's `deadline_policy`, folded by
    // `Manifest::apply_realization`.
    Ok(Some(MissSpec {
        tolerate,
        consecutive: yaml_count_at(section, "max_consecutive", ctx)?
            .map(|n| spelled(Context::Miss, "max_consecutive", Quantity::Count(n))),
        action_from: Realized::Unstated,
        action: None,
    }))
}

/// `concurrency:` — which of a node's paths may not run concurrently.
///
/// An ABSENT section and an empty `exclusive:` list mean opposite things, so
/// the distinction is preserved rather than normalised away: absent means every
/// path serializes (the conservative default `rclcpp` and embedded executors
/// already take), while `exclusive: []` says they may all run concurrently.
fn parse_concurrency(doc: &Yaml, ctx: &str) -> Result<Option<ConcurrencyDecl>, ParseError> {
    let section = &doc["concurrency"];
    if section.is_badvalue() {
        return Ok(None);
    }
    reject_unknown_keys(section, ctx, Context::Concurrency)?;
    let mut exclusive: Vec<Vec<String>> = Vec::new();
    if let Yaml::Array(groups) = &section["exclusive"] {
        for (i, group) in groups.iter().enumerate() {
            match group {
                Yaml::Array(names) => exclusive.push(names.iter().map(yaml_str_owned).collect()),
                _ => {
                    return Err(field_err(
                        ctx,
                        &format!("concurrency.exclusive[{i}]"),
                        "expected a list of path names, e.g. `- [to_boxes, to_masks]`",
                    ));
                }
            }
        }
    }
    Ok(Some(ConcurrencyDecl { exclusive }))
}

fn yaml_f64(doc: &Yaml, key: &str, ctx: &str) -> Result<Option<f64>, ParseError> {
    match &doc[key] {
        Yaml::BadValue | Yaml::Null => Ok(None),
        Yaml::Real(r) => r
            .parse()
            .map(Some)
            .map_err(|_| type_err(ctx, key, "a number", &doc[key])),
        Yaml::Integer(i) => Ok(Some(*i as f64)),
        // A quoted number. yaml-rust2 hands `"100"` and `100Hz` over alike,
        // as a string, so the message is chosen by what the text is.
        Yaml::String(s) if s.trim().parse::<f64>().is_ok() => Err(field_err(
            ctx,
            key,
            "expected a number, got a quoted string — remove the quotes. A quoted \
             number used to be read as absent, which deleted the declaration in silence",
        )),
        Yaml::String(s) => Err(field_err(
            ctx,
            key,
            &format!("expected a number, got `{s}`"),
        )),
        other => Err(type_err(ctx, key, "a number", other)),
    }
}
fn yaml_u32(doc: &Yaml, key: &str, ctx: &str) -> Result<Option<u32>, ParseError> {
    match &doc[key] {
        Yaml::BadValue | Yaml::Null => Ok(None),
        Yaml::Integer(i) if *i >= 0 && *i <= u32::MAX as i64 => Ok(Some(*i as u32)),
        Yaml::Integer(_) => Err(field_err(ctx, key, "expected a non-negative integer")),
        other => Err(type_err(ctx, key, "a non-negative integer", other)),
    }
}
fn yaml_bool(doc: &Yaml, key: &str, ctx: &str) -> Result<Option<bool>, ParseError> {
    match &doc[key] {
        Yaml::BadValue | Yaml::Null => Ok(None),
        Yaml::Boolean(b) => Ok(Some(*b)),
        Yaml::String(_) => Err(field_err(
            ctx,
            key,
            "expected a boolean, got a quoted string — write `true` or `false` without quotes",
        )),
        other => Err(type_err(ctx, key, "a boolean", other)),
    }
}
/// Every element must be a scalar; `yaml_str_owned` used to turn a nested
/// mapping or list into `""` and carry on.
fn yaml_scalar_list(arr: &[Yaml], key: &str, ctx: &str) -> Result<Vec<String>, ParseError> {
    arr.iter()
        .enumerate()
        .map(|(i, y)| match y {
            Yaml::String(_) | Yaml::Integer(_) | Yaml::Real(_) | Yaml::Boolean(_) => {
                Ok(yaml_str_owned(y))
            }
            other => Err(type_err(ctx, &format!("{key}[{i}]"), "a scalar", other)),
        })
        .collect()
}
/// `reads:` of a node path: plain names, or (since v0.3.68, register K56) a
/// map `{ ep: <name>, selects: [<subscriber>, ...] }` naming a selector
/// read. Returns the names in order, and the selectors with what each
/// selects among.
type ReadsDecl = (Vec<String>, BTreeMap<String, Vec<String>>);
fn parse_reads(doc: &Yaml, ctx: &str) -> Result<ReadsDecl, ParseError> {
    let arr = match &doc["reads"] {
        Yaml::Array(arr) if arr.iter().any(|e| e.as_hash().is_some()) => arr,
        _ => return Ok((yaml_string_list(doc, "reads", ctx)?, BTreeMap::new())),
    };
    let mut names = Vec::new();
    let mut selects = BTreeMap::new();
    for (i, e) in arr.iter().enumerate() {
        if e.as_hash().is_none() {
            names.extend(yaml_scalar_list(std::slice::from_ref(e), "reads", ctx)?);
            continue;
        }
        let at = format_path(ctx, &format!("reads[{i}]"));
        reject_unknown_keys(e, &at, Context::ReadsEntry)?;
        let ep = yaml_string(e, "ep", &at)?.ok_or_else(|| {
            field_err(
                &at,
                "ep",
                "a `reads:` entry written as a map names its sampled input in `ep:`",
            )
        })?;
        let sel = yaml_string_list(e, "selects", &at)?;
        if sel.is_empty() {
            return Err(field_err(
                &at,
                "selects",
                "a `reads:` entry written as a map states what the read `selects` among, a \
                 non-empty list of the node's subscribers; a read that carries its content is \
                 a plain name",
            ));
        }
        names.push(ep.clone());
        selects.insert(ep, sel);
    }
    Ok((names, selects))
}

fn yaml_string_list(doc: &Yaml, key: &str, ctx: &str) -> Result<Vec<String>, ParseError> {
    match &doc[key] {
        Yaml::BadValue | Yaml::Null => Ok(vec![]),
        Yaml::Array(arr) => yaml_scalar_list(arr, key, ctx),
        Yaml::String(s) => Err(field_err(
            ctx,
            key,
            &format!(
                "expected a list, got a bare scalar — write `{key}: [{s}]`. A scalar here \
                 used to be read as an empty list, which deleted the declaration in silence"
            ),
        )),
        other => Err(type_err(ctx, key, "a list", other)),
    }
}
/// `input:` and `trigger.input` accept a bare scalar as a one-element list.
fn parse_string_or_list(doc: &Yaml, key: &str, ctx: &str) -> Result<Vec<String>, ParseError> {
    yaml_direct_string_list(&doc[key], key, ctx)
}
fn yaml_direct_string_list(y: &Yaml, key: &str, ctx: &str) -> Result<Vec<String>, ParseError> {
    match y {
        Yaml::BadValue | Yaml::Null => Ok(vec![]),
        Yaml::String(s) => Ok(vec![s.clone()]),
        Yaml::Array(arr) => yaml_scalar_list(arr, key, ctx),
        other => Err(type_err(ctx, key, "a list or a single name", other)),
    }
}

fn field_err(ctx: &str, field: &str, message: &str) -> ParseError {
    ParseError::Field {
        path: format_path(ctx, field),
        message: message.to_string(),
    }
}

fn format_path(ctx: &str, field: &str) -> String {
    if ctx.is_empty() {
        field.to_string()
    } else {
        format!("{ctx}.{field}")
    }
}

#[cfg(test)]
mod tests {
    use crate::bound::OptBound;

    /// Phase 69: the three typos that motivated the field table. Each one
    /// used to parse cleanly and silently discard what it was meant to
    /// declare.
    #[test]
    fn a_typo_is_an_error_and_names_the_key_it_meant() {
        let cases = [
            (
                "nodes:\n  n:\n    paths:\n      p:\n        max_latencyy: 5ms\n",
                "max_latency",
            ),
            (
                "topics:\n  /t:\n    type: std_msgs/msg/String\n    rate_hzz: 100\n",
                "rate_hz",
            ),
            ("nodes:\n  n:\n    lifecycl: true\n", "lifecycle"),
        ];
        for (yaml, expected) in cases {
            let err = super::parse_manifest_str(yaml)
                .expect_err("a typo must not parse")
                .to_string();
            assert!(
                err.contains("unknown key") && err.contains(expected),
                "expected a suggestion of `{expected}`, got: {err}"
            );
        }
    }

    /// A key with no near neighbour gets the accepted list instead of a
    /// confident wrong guess.
    #[test]
    fn an_unrelated_key_is_rejected_without_a_misleading_suggestion() {
        let err = super::parse_manifest_str("nodes:\n  n:\n    bogus_field: 1\n")
            .expect_err("an unknown key must not parse")
            .to_string();
        assert!(err.contains("accepted here"), "got: {err}");
        assert!(!err.contains("did you mean"), "got: {err}");
    }

    /// `segments:` was named in the `chains:` migration message but had no
    /// check of its own, so a stray one stayed silent after phase 68 removed
    /// it. The table is that backstop.
    #[test]
    fn a_removed_key_with_no_dedicated_check_is_still_rejected() {
        let err = super::parse_manifest_str(
            "event_chains:\n  p:\n    output: [/b]\n    segments: [a, b]\n",
        )
        .expect_err("`segments:` must not parse")
        .to_string();
        assert!(err.contains("Removed in phase 68"), "got: {err}");
    }

    /// The dedicated migration messages must keep winning over the generic
    /// one — they name the replacement, which the generic message cannot.
    #[test]
    fn a_removed_key_with_a_dedicated_check_keeps_its_own_message() {
        let err = super::parse_manifest_str("chains:\n  c:\n    segments: []\n")
            .expect_err("`chains:` must not parse")
            .to_string();
        assert!(
            err.contains("State the same requirement as an event chain"),
            "got: {err}"
        );

        let err =
            super::parse_manifest_str("nodes:\n  n:\n    pub:\n      out:\n        jitter_ms: 5\n")
                .expect_err("`jitter_ms:` must not parse")
                .to_string();
        assert!(err.contains("property of a ROUTE"), "got: {err}");
    }

    /// A timer rate's error names the timer's path (play_launch phase 103
    /// D9: it named `paths.<p>.rate_hz`, a key that does not exist).
    #[test]
    fn a_timer_rate_error_names_the_timer() {
        let yaml = "nodes:\n  n:\n    paths:\n      p:\n        trigger: { timer: { rate: 10 } }\n        output: [o]\n";
        let err = parse_manifest_str(yaml).unwrap_err().to_string();
        assert!(err.contains("trigger.timer.rate"), "got: {err}");
        assert!(err.contains("`rate: 10Hz`"), "got: {err}");
        // The refusal of the old key names the timer too (v0.3.27).
        let yaml = "nodes:\n  n:\n    paths:\n      p:\n        trigger: { timer: { rate_hz: 10 } }\n        output: [o]\n";
        let err = parse_manifest_str(yaml).unwrap_err().to_string();
        assert!(err.contains("trigger.timer.rate_hz"), "got: {err}");
    }

    /// A value of the wrong TYPE is an error (phase 70), not an absent field.
    /// Each of these used to parse clean with the declaration deleted.
    #[test]
    fn a_wrong_type_is_rejected_not_read_as_absent() {
        let cases: &[(&str, &str)] = &[
            // a string where a count is expected
            (
                "links:\n  l: { max_transport: 1ms, loss: { max: five, in: 5 } }\n",
                "expected a non-negative integer",
            ),
            // a quoted number
            (
                "nodes:\n  n:\n    sub:\n      a: {}\n    pub:\n      o: {}\n    paths:\n      p:\n        trigger: { input: [a] }\n        output: [o]\n        max_latency: { duration: 5ms, source: { measured: { margin: \"0.2\" } } }\n",
                "remove the quotes",
            ),
            // a rate without its unit (v0.3.21)
            (
                "topics:\n  t:\n    type: T\n    rate: 100\n",
                "has no unit -- write `rate: 100Hz`",
            ),
            // a quoted boolean
            ("nodes:\n  n:\n    lifecycle: \"true\"\n", "without quotes"),
            // a bare scalar where a list is expected
            (
                "nodes:\n  n:\n    paths:\n      p:\n        output: o\n",
                "write `output: [o]`",
            ),
            // a mapping where a string is expected
            (
                "nodes:\n  n:\n    criticality: { level: high }\n",
                "got a mapping",
            ),
            // a negative depth
            (
                "topics:\n  t:\n    type: T\n    qos: { depth: -1 }\n",
                "non-negative",
            ),
        ];
        for (yaml, needle) in cases {
            let err = super::parse_manifest_str(yaml)
                .expect_err(&format!("must not parse:\n{yaml}"))
                .to_string();
            assert!(err.contains(needle), "for:\n{yaml}\ngot: {err}");
        }
    }

    /// The error names WHERE, not just what.
    #[test]
    fn a_type_error_carries_its_path() {
        let err = super::parse_manifest_str(
            "event_chains:\n  clean:\n    output: [o]\n    miss: { max: five, in: 5 }\n",
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("event_chains.clean.miss.max"), "got: {err}");
    }

    /// v0.3.15: the legacy `input:` is refused, naming `trigger:`.
    #[test]
    fn legacy_input_is_refused_naming_the_trigger() {
        let e = super::parse_manifest_str(
            "nodes:\n  n:\n    sub:\n      a: {}\n    pub:\n      o: {}\n    paths:\n      p:\n        input: a\n        output: [o]\n",
        )
        .unwrap_err()
        .to_string();
        assert!(
            e.contains("trigger: { input: [...] }") && e.contains("v0.3.15"),
            "{e}"
        );
    }

    /// Phase 75: functions, modes and per-mode overrides parse, and a
    /// hazard may guard a function by name.
    #[test]
    fn functions_modes_and_overrides_parse() {
        let yaml = r#"
capabilities:
  pose_estimation: { all_of: [/loc/ndt, /loc/gnss] }
  trajectory: [/planning/trajectory]
  scan: /sensing/scan
modes:
  autonomous:
    description: full autonomy
    requires: [pose_estimation, trajectory]
    fallback: [comfortable_stop, emergency_stop]
  comfortable_stop:
    requires: [pose_estimation]
    reaction: system.comfortable_stop
    overrides:
      event_chains:
        lidar_to_brake: { max_latency: 100ms }
      nodes:
        detector:
          sub: { scan: { min_rate: 10Hz } }
  emergency_stop:
    requires: []
    reaction: system.emergency_stop
hazards:
  lost_pose:
    monitors: [pose_estimation]
    ftti: 2s
    reaction: autonomous
"#;
        let m = parse_manifest_str(yaml).unwrap();
        assert!(m.functions["pose_estimation"].group.all_of);
        assert_eq!(m.functions["pose_estimation"].group.members.len(), 2);
        assert!(!m.functions["trajectory"].group.all_of);
        assert_eq!(m.functions["scan"].group.members, vec!["/sensing/scan"]);
        let auto = &m.modes["autonomous"];
        assert_eq!(auto.requires, vec!["pose_estimation", "trajectory"]);
        assert_eq!(auto.fallback, vec!["comfortable_stop", "emergency_stop"]);
        let cs = &m.modes["comfortable_stop"];
        assert_eq!(cs.reaction.as_deref(), Some("system.comfortable_stop"));
        let targets: Vec<&str> = cs.overrides.iter().map(|o| o.target.as_str()).collect();
        assert!(
            targets.contains(&"event_chains.lidar_to_brake.max_latency"),
            "{targets:?}"
        );
        assert!(
            targets.contains(&"nodes.detector.sub.scan.min_rate"),
            "{targets:?}"
        );
        assert_eq!(
            cs.overrides
                .iter()
                .find(|o| o.target.ends_with("max_latency"))
                .unwrap()
                .value,
            "100ms"
        );
        // A hazard guards the function by NAME; the loader resolves it.
        assert_eq!(
            m.hazards["lost_pose"].monitors[0].members,
            vec!["pose_estimation"]
        );
    }

    /// A file states the grammar it needs, and a
    /// newer one is refused before the body is read, naming both releases.
    #[test]
    fn a_contract_states_the_grammar_it_needs() {
        let ours = crate::GRAMMAR_VERSION;
        for ok in [
            format!("v{ours}"),
            ours.to_string(),
            format!(">= v{ours}"),
            "v0.1.0".into(),
        ] {
            let m = super::parse_manifest_str(&format!("rlm: \"{ok}\"\n"))
                .unwrap_or_else(|e| panic!("{ok}: {e}"));
            assert_eq!(m.rlm.as_deref(), Some(ok.as_str()));
        }
        // Newer than this grammar: refused even though the body also carries
        // a key this grammar does not know -- the header is read first.
        let err = super::parse_manifest_str("rlm: v99.0.0\nhazards:\n  h:\n    not_a_key_yet: 1\n")
            .unwrap_err()
            .to_string();
        assert!(
            err.contains(&format!(
                "this contract needs rlm >= v99.0.0; this checker reads rlm v{ours}"
            )),
            "{err}"
        );
        assert!(!err.contains("not_a_key_yet"), "{err}");
        for (bad, needle) in [
            ("rlm: latest\n", "is not a grammar release"),
            ("rlm: 1\n", "as a string"),
        ] {
            let err = super::parse_manifest_str(bad).unwrap_err().to_string();
            assert!(err.contains(needle), "{bad}: {err}");
        }
    }

    /// `GRAMMAR_VERSION` is the release this crate is: equal to the newest
    /// released heading of `CHANGELOG.md`, or its successor while an
    /// `## Unreleased` section is on top. A `## vX.Y.Z - (unreleased)`
    /// heading names the next release before it is tagged; the version is
    /// bumped at tag time, so it may still be the previous one.
    #[test]
    fn the_grammar_version_is_the_release() {
        let log = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../CHANGELOG.md"),
        )
        .expect("CHANGELOG.md");
        let headings: Vec<&str> = log.lines().filter(|l| l.starts_with("## ")).collect();
        let version_of = |h: &str| {
            h.strip_prefix("## v")
                .and_then(|h| h.split_whitespace().next())
                .and_then(super::parse_grammar_version)
        };
        let pending = |h: &str| h.ends_with("(unreleased)");
        let released = headings
            .iter()
            .filter(|h| !pending(h))
            .find_map(|h| version_of(h))
            .expect("a released heading");
        let ours = super::parse_grammar_version(crate::GRAMMAR_VERSION).unwrap();
        match headings.first() {
            Some(&"## Unreleased") => {
                assert!(ours > released, "{ours:?} must be after {released:?}")
            }
            Some(h) if pending(h) => {
                let next = version_of(h).expect("an unreleased heading names its version");
                assert!(next > released, "{next:?} must be after {released:?}");
                assert!(
                    ours == released || ours == next,
                    "GRAMMAR_VERSION must be {released:?} or the pending {next:?}"
                );
            }
            _ => assert_eq!(ours, released, "GRAMMAR_VERSION must be the newest release"),
        }
    }

    /// `deviations:` (v0.2.3, play_launch phase 85 D8): a root list of
    /// `{ rule, at, reason }`, every key required and non-empty, unknown keys
    /// and wrong types refused like everywhere else.
    #[test]
    fn acknowledged_is_a_root_list_of_rule_at_reason() {
        let m = super::parse_manifest_str(
            "deviations:\n  - { rule: reaction-unguarded, at: hazards.h.reaction, reason: kept on purpose }\n  - rule: derivable-rate\n    at: topics./a.rate_hz\n    reason: the island keeps it\n",
        )
        .unwrap();
        assert_eq!(m.acknowledged.len(), 2);
        assert_eq!(
            m.acknowledged[0],
            crate::AckDecl {
                rule: "reaction-unguarded".into(),
                at: "hazards.h.reaction".into(),
                reason: "kept on purpose".into(),
            }
        );
        assert_eq!(m.acknowledged[1].at, "topics./a.rate_hz");
        assert!(
            super::parse_manifest_str("")
                .unwrap()
                .acknowledged
                .is_empty()
        );

        for (bad, needle) in [
            (
                "deviations:\n  - { rule: r, at: p }\n",
                "deviations[0].reason': required",
            ),
            (
                "deviations:\n  - { rule: r, at: p, reason: \"  \" }\n",
                "deviations[0].reason': must not be empty",
            ),
            (
                "deviations:\n  - { at: p, reason: x }\n",
                "deviations[0].rule': required",
            ),
            (
                "deviations:\n  - { rule: r, at: p, reason: x, why: y }\n",
                "unknown key in `deviations[]`",
            ),
            (
                "deviations:\n  - { rule: r, at: p, reasn: x }\n",
                "did you mean `reason`",
            ),
            (
                "deviations: { rule: r, at: p, reason: x }\n",
                "expected a list",
            ),
            ("deviations:\n  - r\n", "expected a map"),
            (
                "deviations:\n  - { rule: 3, at: p, reason: x }\n",
                "expected a string",
            ),
            (
                "deviations:\n  - { rule: r, at: p, reason: x }\n  - { rule: r, at: p, reason: y }\n",
                "deviations[0] already names rule `r` at `p`",
            ),
            (
                "includes:\n  child:\n    deviations:\n      - { rule: r, at: p, reason: x }\n",
                "belongs at the contract's root",
            ),
        ] {
            let err = super::parse_manifest_str(bad).unwrap_err().to_string();
            assert!(err.contains(needle), "{bad}: {err}");
        }
    }

    /// `topics.<t>.e2e` and a subscriber's `e2e: required` (v0.3.63).
    #[test]
    fn e2e_is_a_topics_data_id_and_a_subscribers_requirement() {
        let m = super::parse_manifest_str(
            "nodes:\n  s: { sub: { a: { e2e: required } } }\ntopics:\n  /a: { type: T, sub: [s/a], e2e: { data_id: 0x0101 } }\n  /b: { type: T, e2e: { data_id: '0x010A' } }\n  /c: { type: T, e2e: { data_id: 7 } }\n",
        )
        .unwrap();
        assert_eq!(m.topics["/a"].e2e.unwrap().data_id, 0x0101);
        assert_eq!(m.topics["/b"].e2e.unwrap().data_id, 0x010A);
        assert_eq!(m.topics["/c"].e2e.unwrap().data_id, 7);
        assert_eq!(m.topics["/a"].e2e.unwrap().carrier, None);
        assert_eq!(
            m.nodes["s"].subscribers["a"].e2e,
            Some(E2eRequirement::Required)
        );
        for (bad, needle) in [
            (
                "topics:\n  /a: { type: T, e2e: {} }\n",
                "required: the topic's Data ID",
            ),
            (
                "topics:\n  /a: { type: T, e2e: { data_id: 70000 } }\n",
                "0..=0xFFFF",
            ),
            (
                "topics:\n  /a: { type: T, e2e: { data_id: -1 } }\n",
                "0..=0xFFFF",
            ),
            (
                "topics:\n  /a: { type: T, e2e: { data_id: 1, carrier: companion } }\n",
                "platform file",
            ),
            ("topics:\n  /a: { type: T, e2e: 257 }\n", "data_id"),
            (
                "nodes:\n  s: { sub: { a: { e2e: optional } } }\n",
                "required",
            ),
            (
                "nodes:\n  p: { pub: { a: { e2e: required } } }\n",
                "cannot state it",
            ),
        ] {
            let err = super::parse_manifest_str(bad).unwrap_err().to_string();
            assert!(err.contains(needle), "{bad}: {err}");
        }
    }

    /// `ingress` (v0.1.64): a subscriber's `{ rate_hz, burst }`, both
    /// required, refused on a publisher and below the endpoint's own need.
    #[test]
    fn ingress_is_a_subscribers_token_bucket() {
        let m = super::parse_manifest_str(
            "nodes:\n  n:\n    sub:\n      cmd: { min_rate: 10Hz, arrival_curve: { rate: 200Hz, burst: 4 } }\n",
        )
        .unwrap();
        let ing = m.nodes["n"].subscribers["cmd"]
            .arrival_curve
            .expect("ingress");
        assert_eq!(ing.rate_hz, 200.0);
        assert_eq!(ing.burst, 4);
        for (bad, needle) in [
            (
                "nodes:\n  n:\n    sub:\n      cmd: { arrival_curve: { rate: 200Hz } }\n",
                "required: the messages that may arrive back to back",
            ),
            (
                "nodes:\n  n:\n    sub:\n      cmd: { arrival_curve: { burst: 4 } }\n",
                "required: the sustained messages per second",
            ),
            (
                "nodes:\n  n:\n    sub:\n      cmd: { arrival_curve: { rate: 200Hz, burst: 0 } }\n",
                "must be >= 1",
            ),
            (
                "nodes:\n  n:\n    sub:\n      cmd: { arrival_curve: { rate: 0Hz, burst: 4 } }\n",
                "value-range: `rate: 0Hz` evaluates to 0 Hz, which is not a positive rate",
            ),
            (
                "nodes:\n  n:\n    sub:\n      cmd: { arrival_curve: { rate: 200Hz, burst: 4, cap: 9 } }\n",
                "cap",
            ),
            (
                "nodes:\n  n:\n    pub:\n      cmd: { arrival_curve: { rate: 200Hz, burst: 4 } }\n",
                "bounds what a SUBSCRIBER",
            ),
            (
                "nodes:\n  n:\n    sub:\n      cmd: { min_rate: 50Hz, arrival_curve: { rate: 20Hz, burst: 4 } }\n",
                "below this subscriber's own `min_rate`",
            ),
        ] {
            let err = super::parse_manifest_str(bad).unwrap_err().to_string();
            assert!(err.contains(needle), "{bad}: {err}");
        }
    }

    /// v0.1.68 (nano-ros RFC-0108 D1): an input's release bound,
    /// `arrival_curve.min_interarrival`, on a subscriber and on a service
    /// server, and a reservation `{ budget, period }` from the platform file
    /// (since v0.3.35; in the contract refused since v0.3.36). Neither
    /// belongs on a publisher or a client.
    #[test]
    fn an_inputs_release_bound_is_a_minimum_interarrival_or_a_budget() {
        let mut m = super::parse_manifest_str(
            "nodes:\n  n:\n    sub:\n      a: { min_rate: 10Hz, arrival_curve: { min_interarrival: 50ms } }\n\
             \x20     b: {}\n\
             \x20     c: { min_rate: 10Hz }\n\
             \x20   srv:\n      s: { arrival_curve: { min_interarrival: 100ms } }\n\
             \x20     t: { max_response: 5ms }\n",
        )
        .unwrap();
        let r = super::parse_realization_str(
            "nodes:\n  n:\n    reservations:\n      sub.b: { budget: 2ms, period: 100ms }\n      srv.t: { budget: 1ms, period: 20ms }\n",
        )
        .unwrap();
        let rep = m.apply_realization(&r, &|_| None);
        assert!(rep.notes.is_empty(), "{:?}", rep.notes);
        let n = &m.nodes["n"];
        let ms = |d: Option<Duration>| d.map(|d| d.as_millis_f64());
        assert_eq!(ms(n.subscribers["a"].min_interarrival), Some(50.0));
        assert_eq!(ms(n.subscribers["a"].budget), None);
        assert_eq!(ms(n.subscribers["b"].budget), Some(2.0));
        assert_eq!(ms(n.subscribers["b"].budget_period), Some(100.0));
        assert_eq!(ms(n.subscribers["c"].min_interarrival), None);
        assert_eq!(ms(n.srv["s"].min_interarrival), Some(100.0));
        assert_eq!(ms(n.srv["t"].budget), Some(1.0));
        assert_eq!(ms(n.srv["t"].budget_period), Some(20.0));
        assert!(n.srv["t"].max_response.is_some());
        for (bad, needle) in [
            (
                "nodes:\n  n:\n    sub:\n      a: { budget: 2ms, budget_period: 100ms }\n",
                "Refused since v0.3.36",
            ),
            (
                "nodes:\n  n:\n    sub:\n      a: { arrival_curve: { min_interarrival: 0ms } }\n",
                "must be a duration > 0",
            ),
            (
                "nodes:\n  n:\n    sub:\n      a: { arrival_curve: { min_interarrival: 50 } }\n",
                "has no unit",
            ),
            (
                "nodes:\n  n:\n    pub:\n      o: { arrival_curve: { min_interarrival: 50ms } }\n",
                "bounds the arrivals at an INPUT",
            ),
            (
                "nodes:\n  n:\n    sub:\n      a: { min_rate: 10Hz, arrival_curve: { min_interarrival: 150ms } }\n",
                "cannot arrive both that often and that seldom",
            ),
        ] {
            let err = super::parse_manifest_str(bad).unwrap_err().to_string();
            assert!(err.contains(needle), "{bad}: {err}");
        }
    }

    /// v0.1.69 (nano-ros RFC-0108 D8.3): a client states how it waits for
    /// its response, `call: blocking | async`, on a `cli:` endpoint and on an
    /// action (for every client it lists). Absent stays "not stated"; any
    /// other value, and the key on a publisher or a subscriber, is refused.
    /// nano-ros #7030 (register K36): an endpoint the code creates more than
    /// once is ONE entry with `count`, on every endpoint kind, and `created`
    /// says when. Absent stays absent (1, init), so a contract stating
    /// neither reads as before.
    #[test]
    fn an_endpoint_states_how_many_times_and_when_the_code_creates_it() {
        let m = super::parse_manifest_str(
            "nodes:\n  n:\n    sub:\n      kin: { sampled: true, count: 2 }\n\
             \x20     late: { count: 3, created: deferred }\n\
             \x20     one: {}\n\
             \x20   pub:\n      out: { count: 1, created: init }\n\
             \x20   srv:\n      s: { count: 2 }\n\
             \x20   cli:\n      c: { created: deferred }\n",
        )
        .unwrap();
        let n = &m.nodes["n"];
        assert_eq!(n.subscribers["kin"].count, Some(2));
        assert_eq!(n.subscribers["kin"].created, None);
        assert_eq!(n.subscribers["late"].created, Some(Created::Deferred));
        assert_eq!(n.subscribers["one"].count, None);
        assert_eq!(n.publishers["out"].created, Some(Created::Init));
        assert_eq!(n.srv["s"].count, Some(2));
        assert_eq!(n.cli["c"].created, Some(Created::Deferred));
        for (bad, needle) in [
            (
                "nodes:\n  n:\n    sub:\n      a: { count: 0 }\n",
                "never creates",
            ),
            (
                "nodes:\n  n:\n    srv:\n      a: { count: 0 }\n",
                "never creates",
            ),
            (
                "nodes:\n  n:\n    sub:\n      a: { count: -1 }\n",
                "non-negative",
            ),
            (
                "nodes:\n  n:\n    sub:\n      a: { created: later }\n",
                "is not a creation time",
            ),
        ] {
            let err = super::parse_manifest_str(bad).unwrap_err().to_string();
            assert!(err.contains(needle), "{bad}: {err}");
        }
    }

    #[test]
    fn a_clients_call_is_blocking_or_async() {
        let m = super::parse_manifest_str(
            "nodes:\n  n:\n    cli:\n      a: { call: blocking }\n\
             \x20     b: { call: async }\n\
             \x20     c: {}\n\
             actions:\n  go:\n    type: x/action/Go\n    client: [n/go]\n    call: blocking\n\
             \x20 stay:\n    type: x/action/Go\n    client: [n/stay]\n",
        )
        .unwrap();
        let n = &m.nodes["n"];
        assert_eq!(n.cli["a"].call, Some(CallMode::Blocking));
        assert_eq!(n.cli["b"].call, Some(CallMode::Async));
        assert_eq!(n.cli["c"].call, None);
        assert_eq!(m.actions["go"].call, Some(CallMode::Blocking));
        assert_eq!(m.actions["stay"].call, None);
        for (bad, needle) in [
            (
                "nodes:\n  n:\n    cli:\n      a: { call: sync }\n",
                "is not a call mode",
            ),
            (
                "actions:\n  go:\n    type: x/action/Go\n    call: maybe\n",
                "is not a call mode",
            ),
            (
                "nodes:\n  n:\n    pub:\n      o: { call: async }\n",
                "how a CLIENT waits",
            ),
            (
                "nodes:\n  n:\n    sub:\n      i: { call: blocking }\n",
                "how a CLIENT waits",
            ),
            (
                "nodes:\n  n:\n    srv:\n      s: { call: blocking }\n",
                "call",
            ),
        ] {
            let err = super::parse_manifest_str(bad).unwrap_err().to_string();
            assert!(err.contains(needle), "{bad}: {err}");
        }
    }

    /// A client's facts about the wait (v0.2.5, play_launch phase 95):
    /// `timeout`, `on_timeout` in both shapes, `on_rejected`; a server's
    /// `idempotent` and `stale_after`; a client's `link`. Every
    /// malformed shape is refused, and a retry missing its bound parses (the
    /// consumer judges it, on a reaction route only).
    #[test]
    fn a_clients_wait_and_fallback_parse() {
        let m = super::parse_manifest_str(
            "nodes:\n  n:\n    cli:\n\
             \x20     a: { call: blocking, timeout: 10ms, on_timeout: { reaction: stop }, \
             on_rejected: { reaction: stop }, link: leg }\n\
             \x20     b: { timeout: 2s, on_timeout: { retry: { attempts: 3, backoff: 5ms }, \
             then: { reaction: estop } } }\n\
             \x20     c: { on_timeout: { retry: {} } }\n\
             \x20     d: { on_timeout: { retry: { attempts: 2 } } }\n\
             \x20 s:\n    srv:\n      op: { idempotent: true, stale_after: 50ms }\n\
             \x20     plain: {}\n\
             services:\n  op:\n    type: x/srv/Op\n    server: [s/op]\n    client: [n/a]\n\
             links:\n  leg: { max_transport: 1.5ms }\n",
        )
        .unwrap();
        let n = &m.nodes["n"];
        let a = &n.cli["a"];
        assert_eq!(a.timeout.as_ref().and_then(CallTimeout::ms), Some(10.0));
        assert_eq!(
            a.on_timeout.as_ref().and_then(|o| o.reaction.as_deref()),
            Some("stop")
        );
        assert_eq!(a.on_timeout.as_ref().and_then(OnTimeout::attempts), Some(1));
        assert_eq!(a.on_rejected.as_deref(), Some("stop"));
        assert_eq!(a.max_transport.ms(), Some(1.5));
        let b = n.cli["b"].on_timeout.as_ref().unwrap();
        assert_eq!(b.attempts(), Some(3));
        assert_eq!(b.backoff_ms(), 5.0);
        assert_eq!(b.reaction.as_deref(), Some("estop"));
        let c = n.cli["c"].on_timeout.as_ref().unwrap();
        assert_eq!(c.attempts(), None);
        assert_eq!(c.reaction, None);
        assert_eq!(n.cli["d"].on_timeout.as_ref().unwrap().reaction, None);
        let op = &m.nodes["s"].srv["op"];
        assert_eq!(op.idempotent, Some(true));
        assert_eq!(op.stale_after.map(|d| d.as_secs_f64() * 1000.0), Some(50.0));
        assert_eq!(m.nodes["s"].srv["plain"].idempotent, None);
        for (bad, needle) in [
            (
                "nodes:\n  n:\n    pub:\n      o: { timeout: 1s }\n",
                "a CLIENT does",
            ),
            (
                "nodes:\n  n:\n    sub:\n      i: { on_timeout: { reaction: x } }\n",
                "a CLIENT does",
            ),
            (
                "nodes:\n  n:\n    sub:\n      i: { on_rejected: { reaction: x } }\n",
                "a CLIENT does",
            ),
            ("nodes:\n  n:\n    cli:\n      a: { timeout: 0ms }\n", "> 0"),
            ("nodes:\n  n:\n    cli:\n      a: { timeout: 10 }\n", "unit"),
            (
                "nodes:\n  n:\n    cli:\n      a: { on_timeout: stop }\n",
                "expected a mapping",
            ),
            (
                "nodes:\n  n:\n    cli:\n      a: { on_timeout: {} }\n",
                "required: the mode",
            ),
            (
                "nodes:\n  n:\n    cli:\n      a: { on_timeout: { reaction: x, retry: { attempts: 2 } } }\n",
                "then: { reaction }",
            ),
            (
                "nodes:\n  n:\n    cli:\n      a: { on_timeout: { then: { reaction: x } } }\n",
                "without `retry:`",
            ),
            (
                "nodes:\n  n:\n    cli:\n      a: { on_timeout: { retry: { attempts: 0 } } }\n",
                "at least 1",
            ),
            (
                "nodes:\n  n:\n    cli:\n      a: { on_timeout: { retry: 3 } }\n",
                "expected a mapping",
            ),
            (
                "nodes:\n  n:\n    cli:\n      a: { on_timeout: { retry: { tries: 3 } } }\n",
                "attempts",
            ),
            (
                "nodes:\n  n:\n    cli:\n      a: { on_timeout: { retry: { attempts: 2 }, then: {} } }\n",
                "required: the mode",
            ),
            (
                "nodes:\n  n:\n    cli:\n      a: { on_rejected: x }\n",
                "expected a mapping",
            ),
            (
                "nodes:\n  n:\n    cli:\n      a: { on_rejected: { mode: x } }\n",
                "reaction",
            ),
            (
                "nodes:\n  n:\n    srv:\n      s: { idempotent: \"yes\" }\n",
                "idempotent",
            ),
            (
                "nodes:\n  n:\n    srv:\n      s: { stale_after: 0s }\n",
                "> 0",
            ),
            (
                "nodes:\n  n:\n    srv:\n      s: { timeout: 1s }\n",
                "timeout",
            ),
            (
                "nodes:\n  n:\n    cli:\n      a: { idempotent: true }\n",
                "idempotent",
            ),
        ] {
            let err = super::parse_manifest_str(bad).unwrap_err().to_string();
            assert!(err.contains(needle), "{bad}: {err}");
        }
    }

    /// `on_demand: true` is a publisher's
    /// statement that it promises no rate; beside a `min_rate`, or on a
    /// subscriber, it is refused.
    /// S3 (v0.3.21): a rate is a frequency with its unit; the old `_hz`
    /// keys are refused since v0.3.27 (`s3_every_old_spelling_is_refused`).
    #[test]
    fn s3_rates_take_a_unit() {
        let m = super::parse_manifest_str(
            "nodes:\n  n:\n    pub:\n      o: { min_rate: 10Hz, max_rate: 1.5 kHz }\n    sub:\n      i: { arrival_curve: { rate: 200Hz, burst: 4 } }\n    paths:\n      t: { trigger: { timer: { rate: { value: 50Hz, source: allocated } } }, output: [o] }\ntopics:\n  /a: { type: T, rate: 10 Hz }\nmodes:\n  m:\n    overrides:\n      nodes: { n: { pub: { o: { min_rate: 2kHz } } } }\n      topics: { /a: { rate: 5Hz } }\n",
        )
        .unwrap();
        let o = &m.nodes["n"].publishers["o"];
        assert_eq!(o.min_rate_hz.as_ref().and_then(|b| b.hz()), Some(10.0));
        assert_eq!(o.max_rate_hz.as_ref().and_then(|b| b.hz()), Some(1500.0));
        assert_eq!(
            m.nodes["n"].subscribers["i"].arrival_curve.unwrap().rate_hz,
            200.0
        );
        assert!(matches!(
            m.nodes["n"].paths["t"].trigger,
            Some(Trigger::Timer { rate_hz, .. }) if rate_hz == 50.0
        ));
        assert_eq!(m.topics["/a"].rate_hz, Some(10.0));
        let ov: Vec<_> = m.modes["m"]
            .overrides
            .iter()
            .map(|o| (o.target.as_str(), o.value.as_str()))
            .collect();
        assert_eq!(
            ov,
            vec![("nodes.n.pub.o.min_rate", "2000"), ("topics./a.rate", "5"),]
        );
        let bounds: Vec<String> = m.bounds().into_iter().map(|(k, _)| k).collect();
        assert!(
            bounds.contains(&"nodes.n.pub.o.min_rate".to_string()),
            "{bounds:?}"
        );
        assert!(m.deprecated_spellings.is_empty());
        for (yaml, needle) in [
            (
                "nodes:\n  n:\n    pub:\n      o: { min_rate: 10 }\n",
                "has no unit -- write `min_rate: 10Hz`",
            ),
            (
                "nodes:\n  n:\n    pub:\n      o: { min_rate: 10ms }\n",
                "is not a frequency",
            ),
            (
                "nodes:\n  n:\n    pub:\n      o: { min_rate: 10furlongs }\n",
                "is not a unit",
            ),
            ("topics:\n  /a: { type: T, rate: 100 }\n", "has no unit"),
            (
                "nodes:\n  n:\n    paths:\n      t: { trigger: { timer: { rate: 10 } }, output: [o] }\n",
                "has no unit",
            ),
            (
                "modes:\n  m:\n    overrides: { topics: { /a: { rate: 5 } } }\n",
                "has no unit",
            ),
        ] {
            let err = super::parse_manifest_str(yaml).expect_err(yaml).to_string();
            assert!(err.contains(needle), "{yaml}: {err}");
        }
    }

    /// S3 at R+1 and R+2 (v0.3.27): every old spelling is refused, one
    /// case per key, each naming its replacement.
    #[test]
    fn s3_every_old_spelling_is_refused_naming_its_replacement() {
        let sv = "        safe_state: { emits: o, settle: { decel: d, jerk: j, supervise: { reaction: r, observes: h/k } } }\n";
        let path = |body: &str| {
            format!(
                "nodes:\n  n:\n    sub:\n      a: {{}}\n    pub:\n      o: {{}}\n    paths:\n      p:\n        trigger: {{ input: [a] }}\n        output: [o]\n{body}"
            )
        };
        let cases: Vec<(String, &str)> = vec![
            ("functions: { a: [/t] }\n".into(), "capabilities:"),
            (
                "hazards:\n  h: { monitors: [/t], ftti: 1s, enters: m }\n".into(),
                "leaves:",
            ),
            (
                "paths:\n  e:\n    output: [/b]\n".into(),
                "event_chains:",
            ),
            (
                "nodes:\n  n:\n    pub:\n      o: { min_rate_hz: 10 }\n".into(),
                "min_rate: 100Hz",
            ),
            (
                "nodes:\n  n:\n    sub:\n      i: { max_rate_hz: 10 }\n".into(),
                "max_rate: 100Hz",
            ),
            (
                "topics:\n  /a: { type: T, rate_hz: 10 }\n".into(),
                "rate: 100Hz",
            ),
            (
                "nodes:\n  n:\n    paths:\n      t: { trigger: { timer: { rate_hz: 10 } }, output: [o] }\n".into(),
                "trigger: { timer: { rate: 100Hz } }",
            ),
            (
                "nodes:\n  n:\n    sub:\n      i: { arrival_curve: { rate_hz: 10, burst: 2 } }\n".into(),
                "rate: 100Hz",
            ),
            (
                "modes:\n  m:\n    overrides: { topics: { /a: { rate_hz: 5 } } }\n".into(),
                "topics./a.rate: 5Hz",
            ),
            (
                "modes:\n  m:\n    overrides: { paths: { c: { max_latency: 5ms } } }\n".into(),
                "event_chains.c",
            ),
            (
                "policy: { unsupervised_measured: error }\n".into(),
                "--deny",
            ),
            (
                "supervision: { tick: 1ms, switch: 0.05ms }\n".into(),
                "platform file",
            ),
            (
                "integrity_levels: [QM, ASIL_A, ASIL_B, ASIL_C, ASIL_D]\n".into(),
                "use: { iso26262",
            ),
            (
                "nodes:\n  n:\n    pub:\n      o: { max_transport: 5ms }\n".into(),
                "link",
            ),
            (
                "nodes:\n  n:\n    sub:\n      i: { max_transport: 5ms }\n".into(),
                "link",
            ),
            (
                "nodes:\n  n:\n    cli:\n      c: { max_transport: 5ms }\n".into(),
                "link",
            ),
            (
                "services:\n  /s: { type: T, max_transport: 5ms }\n".into(),
                "link",
            ),
            (path(sv), "observes: { input: h/k }"),
        ];
        for (yaml, needle) in &cases {
            let err = super::parse_manifest_str(yaml).expect_err(yaml).to_string();
            assert!(
                err.contains("since v0.3.27") && err.contains(needle),
                "{yaml}: {err}"
            );
        }
        // `early.drop`, in the platform file's supervision since v0.3.34.
        let e = super::parse_realization_str(
            "nodes:\n  op:\n    supervise:\n      paths.stop.safe_state.settle: { early: { within: 1s, drop: 1 m/s } }\n",
        )
        .unwrap_err()
        .to_string();
        assert!(e.contains("decrease:"), "{e}");
    }

    /// S3 (v0.3.19): a hazard either leaves a mode or reacts by a chain; a
    /// client names a mode with `enters:` and an event chain with
    /// `reaction:`, never both.
    #[test]
    fn s3_a_hazard_and_a_call_take_one_reaction() {
        for (yaml, needle) in [
            (
                "hazards:\n  h: { monitors: [/t], leaves: m, reaction: c }\n",
                "either leaves a mode",
            ),
            (
                "nodes:\n  n:\n    cli:\n      c: { timeout: 1s, on_timeout: { enters: m, reaction: c } }\n",
                "either falls to a mode",
            ),
            (
                "nodes:\n  n:\n    cli:\n      c: { on_rejected: {} }\n",
                "required: the mode the call falls to",
            ),
        ] {
            let err = super::parse_manifest_str(yaml).expect_err(yaml).to_string();
            assert!(err.contains(needle), "{yaml}: {err}");
        }
        let m = super::parse_manifest_str(
            "capabilities: { a: [/t] }\nhazards:\n  h: { monitors: [a], leaves: m }\nnodes:\n  n:\n    cli:\n      c: { timeout: 1s, on_timeout: { enters: m }, on_rejected: { reaction: chain } }\n",
        )
        .unwrap();
        assert!(m.functions.contains_key("a"));
        assert_eq!(m.hazards["h"].enters.as_deref(), Some("m"));
        let c = &m.nodes["n"].cli["c"];
        assert!(c.on_timeout.as_ref().unwrap().enters);
        assert_eq!(c.on_rejected.as_deref(), Some("chain"));
        assert!(!c.on_rejected_enters);
        assert!(m.deprecated_spellings.is_empty());
    }

    #[test]
    fn on_demand_is_a_publishers_statement() {
        let m = super::parse_manifest_str(
            "nodes:\n  op:\n    pub:\n      limit: { aperiodic: true }\n",
        )
        .expect("parses");
        assert_eq!(m.nodes["op"].publishers["limit"].aperiodic, Some(true));
        for (yaml, needle) in [
            (
                "nodes:\n  op:\n    pub:\n      limit: { aperiodic: true, min_rate: 10Hz }\n",
                "state one or the other",
            ),
            (
                "nodes:\n  op:\n    sub:\n      limit: { aperiodic: true }\n",
                "is a publisher's statement",
            ),
            (
                "nodes:\n  op:\n    pub:\n      limit: { aperiodic: yes_please }\n",
                "aperiodic",
            ),
        ] {
            let err = super::parse_manifest_str(yaml)
                .expect_err(&format!("must not parse:\n{yaml}"))
                .to_string();
            assert!(err.contains(needle), "`{needle}` not in: {err}");
        }
    }

    #[test]
    fn mode_keys_are_closed_and_overrides_reject_a_list() {
        for (yaml, needle) in [
            (
                "modes:\n  m:\n    requiress: [a]\n",
                "did you mean `requires`?",
            ),
            (
                "modes:\n  m:\n    overrides: { paths: [a] }\n",
                "a scalar value or a nested mapping",
            ),
            ("capabilities:\n  f: { all_of: [/only] }\n", "at least two"),
            ("modes: [a, b]\n", "expected a mapping"),
        ] {
            let err = super::parse_manifest_str(yaml)
                .expect_err(&format!("must not parse:\n{yaml}"))
                .to_string();
            assert!(err.contains(needle), "for:\n{yaml}\ngot: {err}");
        }
    }

    /// Phase 71: the fault-reaction vocabulary parses, and every closed set
    /// refuses an unknown member.
    #[test]
    fn hazards_on_violation_and_safe_state_parse() {
        let yaml = r#"
hazards:
  drive_blind:
    integrity: ASIL_D
    description: vehicle continues with no obstacle data
    monitors:
      - /safety/scan
      - pose
    on: omission
    ftti: 500ms
    reaction: safety.stop
nodes:
  brake:
    sub:
      obstacles:
        max_outage: 60ms
        fault_reaction:
          on: [late, omission]
          reaction: emergency_stop
          within: 20ms
    pub:
      brake_cmd: {}
    paths:
      emergency_stop:
        trigger: { input: [obstacles] }
        output: [brake_cmd]
        max_latency: 5ms
        safe_state: { emits: brake_cmd, settle: 200ms }
"#;
        let m = parse_manifest_str(yaml).unwrap();
        let h = &m.hazards["drive_blind"];
        assert_eq!(h.monitors.len(), 2);
        assert!(!h.monitors[0].all_of && h.monitors[0].members == vec!["/safety/scan"]);
        // A redundant set is a function, guarded by name (phase 90 G7).
        assert!(!h.monitors[1].all_of && h.monitors[1].members == vec!["pose"]);
        assert_eq!(h.on, vec![FaultKind::Omission]);
        assert_eq!(h.ftti.ms().unwrap(), 500.0);
        assert_eq!(h.reaction.as_deref(), Some("safety.stop"));
        let ov = m.nodes["brake"].subscribers["obstacles"]
            .on_violation
            .as_ref()
            .unwrap();
        assert_eq!(ov.on, vec![FaultKind::Late, FaultKind::Omission]);
        assert_eq!(ov.reaction, "emergency_stop");
        assert_eq!(ov.within.ms().unwrap(), 20.0);
        // The mechanism is the platform file's since v0.3.34 (phase 107 C).
        assert_eq!(ov.mechanism_from, Realized::Unstated);
        let ss = m.nodes["brake"].paths["emergency_stop"]
            .safe_state
            .as_ref()
            .unwrap();
        assert_eq!(ss.emits, "brake_cmd");
        assert_eq!(ss.settle.ms().unwrap(), 200.0);
    }

    /// Phase 82: `hazards.<h>.on` is a set. A scalar is the set of one, a
    /// list is the set as written (duplicates dropped), and an omitted key
    /// is the empty set -- which consumers read as every class.
    #[test]
    fn hazard_on_is_a_set_of_fault_classes() {
        let on = |yaml: &str| {
            super::parse_manifest_str(yaml).unwrap().hazards["h"]
                .on
                .clone()
        };
        assert_eq!(
            on("hazards:\n  h:\n    on: omission\n"),
            vec![FaultKind::Omission]
        );
        assert_eq!(
            on("hazards:\n  h:\n    on: [omission, late]\n"),
            vec![FaultKind::Omission, FaultKind::Late]
        );
        assert_eq!(
            on("hazards:\n  h:\n    on: [late, late, reported]\n"),
            vec![FaultKind::Late, FaultKind::Reported]
        );
        assert!(on("hazards:\n  h:\n    ftti: 5ms\n").is_empty());
    }

    #[test]
    fn fault_reaction_closed_sets_refuse_unknown_members() {
        let cases: &[(&str, &str)] = &[
            ("hazards:\n  h:\n    on: crash\n", "not a fault class"),
            (
                "hazards:\n  h:\n    on: [omission, crash]\n",
                "not a fault class",
            ),
            (
                "hazards:\n  h:\n    on: []\n",
                "state at least one fault class or omit the key",
            ),
            (
                "hazards:\n  h:\n    on: { late: 1 }\n",
                "a list or a single name",
            ),
            (
                "nodes:\n  n:\n    sub:\n      a:\n        fault_reaction: { on: [value], reaction: r }\n",
                "not a fault class",
            ),
            (
                "nodes:\n  n:\n    sub:\n      a:\n        fault_reaction: { on: [late] }\n",
                "required",
            ),
            (
                "hazards:\n  h:\n    monitors: [{ all_of: [/a, /b] }]\n",
                "Removed in v0.1.59",
            ),
            (
                "hazards:\n  h:\n    monitors: [{ any: [/a] }]\n",
                "unknown key",
            ),
            ("hazards:\n  h:\n    fttii: 5ms\n", "did you mean `ftti`"),
            (
                "nodes:\n  n:\n    paths:\n      p:\n        output: [o]\n        safe_state: { settle: 1ms }\n",
                "required",
            ),
        ];
        for (yaml, needle) in cases {
            let err = super::parse_manifest_str(yaml)
                .expect_err(&format!("must not parse:\n{yaml}"))
                .to_string();
            assert!(err.contains(needle), "for:\n{yaml}\ngot: {err}");
        }
    }

    /// `correlation:` (phase 70) keeps a dedicated message too: the generic
    /// check would say "removed", and only this one names `sync:`.
    #[test]
    fn a_removed_correlation_names_sync_as_the_replacement() {
        let err = super::parse_manifest_str(
            "nodes:\n  n:\n    paths:\n      p:\n        output: [o]\n        correlation: timestamp\n",
        )
        .expect_err("`correlation:` must not parse")
        .to_string();
        assert!(err.contains("sync:"), "got: {err}");
        let err = super::parse_manifest_str("exclude_patterns: [/rosout]\n")
            .expect_err("`exclude_patterns:` must not parse")
            .to_string();
        assert!(err.contains("Removed in phase 70"), "got: {err}");
    }

    /// An author-chosen key must never be measured against the schema. A
    /// node named `max_latency` is legal, and so is a topic named after
    /// anything at all.
    #[test]
    fn author_chosen_keys_are_not_measured_against_the_schema() {
        let m = super::parse_manifest_str(
            "nodes:\n  max_latency:\n    pub: [out]\ntopics:\n  bogus_field:\n    type: std_msgs/msg/String\n",
        )
        .expect("author-chosen names are not schema keys");
        assert!(m.nodes.contains_key("max_latency"));
        assert!(m.topics.contains_key("bogus_field"));
    }

    /// A duration needs a unit, absent is `None`, and the retired `_ms`
    /// spelling (phase 70) is a parse error that names the replacement —
    /// not an alias, not an info-level nudge.
    #[test]
    fn duration_refuses_bare_numbers_and_the_retired_suffix() {
        use yaml_rust2::YamlLoader;
        let load = |t: &str| YamlLoader::load_from_str(t).unwrap().remove(0);

        let v = yaml_duration(&load("max_latency: 12ms"), "max_latency")
            .unwrap()
            .unwrap();
        assert_eq!(v.as_millis_f64(), 12.0);

        // A bare number is the 1000x error.
        let err = yaml_duration(&load("max_latency: 12"), "max_latency")
            .unwrap_err()
            .to_string();
        assert!(err.contains("has no unit"), "{err}");
        assert!(err.contains("max_latency: 12ms"), "{err}");

        // Absent is None, not an error.
        assert!(
            yaml_duration(&load("other: 1"), "max_latency")
                .unwrap()
                .is_none()
        );

        // The old name is gone, and the error says what to write instead.
        let err = super::parse_manifest_str(
            "nodes:\n  n:\n    paths:\n      p:\n        output: [o]\n        max_latency_ms: 5\n",
        )
        .expect_err("`max_latency_ms:` must not parse")
        .to_string();
        assert!(err.contains("Removed in phase 70"), "got: {err}");
        assert!(err.contains("max_latency: <n>ms"), "got: {err}");
    }

    /// `criticality` is a closed set (phase 70). `urgent` used to schedule a
    /// node exactly as if nothing had been declared.
    #[test]
    fn criticality_is_a_closed_set() {
        let err = super::parse_manifest_str("nodes:\n  n:\n    criticality: urgent\n")
            .expect_err("must not parse")
            .to_string();
        assert!(err.contains("accepted: high, medium, low"), "got: {err}");
        for ok in ["high", "medium", "low"] {
            super::parse_manifest_str(&format!("nodes:\n  n:\n    criticality: {ok}\n")).unwrap();
        }
    }

    use super::*;

    #[test]
    fn test_minimal_manifest() {
        let yaml = r#"
nodes:
  talker:
    pub: [chatter]
  listener:
    sub: [chatter]
topics:
  chatter:
    type: std_msgs/msg/String
    pub: [talker/chatter]
    sub: [listener/chatter]
"#;
        let m = parse_manifest_str(yaml).unwrap();
        assert_eq!(m.version, 1);
        assert_eq!(m.nodes.len(), 2);
        assert_eq!(m.topics.len(), 1);

        let talker = &m.nodes["talker"];
        assert!(talker.publishers.contains_key("chatter"));
        assert!(talker.subscribers.is_empty());

        let topic = &m.topics["chatter"];
        assert_eq!(topic.msg_type, "std_msgs/msg/String");
        assert_eq!(topic.publishers, vec!["talker/chatter"]);
        assert_eq!(topic.subscribers, vec!["listener/chatter"]);
    }

    #[test]
    fn test_endpoint_properties() {
        let yaml = r#"
nodes:
  ndt:
    sub:
      sensor_points:
        min_rate: 10Hz
      initial_pose:
        required: true
      regularization_pose:
        sampled: true
    pub:
      ndt_pose:
        min_rate: 10Hz
      exe_time_ms:
    srv:
      trigger_node:
        max_response: 100ms
"#;
        let m = parse_manifest_str(yaml).unwrap();
        let ndt = &m.nodes["ndt"];

        assert_eq!(
            ndt.subscribers["sensor_points"].min_rate_hz.hz(),
            Some(10.0)
        );
        assert_eq!(ndt.subscribers["initial_pose"].required, Some(true));
        assert_eq!(ndt.subscribers["regularization_pose"].state, Some(true));
        assert_eq!(ndt.publishers["ndt_pose"].min_rate_hz.hz(), Some(10.0));
        assert!(ndt.publishers.contains_key("exe_time_ms"));
        assert_eq!(ndt.srv["trigger_node"].max_response.ms(), Some(100.0));
    }

    #[test]
    fn test_lifecycle_node() {
        let yaml = r#"
nodes:
  lidar_driver:
    lifecycle: true
    pub:
      pointcloud:
        min_rate: 10Hz
  regular_node:
    pub:
      data: {}
"#;
        let m = parse_manifest_str(yaml).unwrap();
        assert_eq!(m.nodes["lidar_driver"].lifecycle, Some(true));
        assert_eq!(m.nodes["regular_node"].lifecycle, None);
    }

    #[test]
    fn test_node_criticality() {
        let yaml = r#"
nodes:
  control_node:
    criticality: high
  regular_node:
    pub:
      data: {}
"#;
        let m = parse_manifest_str(yaml).unwrap();
        assert_eq!(m.nodes["control_node"].criticality.as_deref(), Some("high"));
        assert_eq!(m.nodes["regular_node"].criticality, None);
    }

    #[test]
    fn test_paths() {
        let yaml = r#"
nodes:
  ndt:
    sub: [sensor_points]
    pub: [ndt_pose, exe_time_ms]
    paths:
      localization:
        trigger: { input: [sensor_points] }
        output: [ndt_pose]
        max_latency: 50ms
      debug:
        trigger: { input: [sensor_points] }
        output: [exe_time_ms]
event_chains:
  localization:
    trigger: { input: [sensor_points] }
    output: [ndt_pose]
"#;
        let m = parse_manifest_str(yaml).unwrap();
        let ndt = &m.nodes["ndt"];
        assert_eq!(ndt.paths.len(), 2);

        let loc = &ndt.paths["localization"];
        assert_eq!(
            loc.effective_trigger(),
            EffectiveTrigger::Input(vec!["sensor_points".into()])
        );
        assert_eq!(loc.output, vec!["ndt_pose"]);
        assert_eq!(loc.max_latency.ms(), Some(50.0));

        let debug = &ndt.paths["debug"];
        assert_eq!(
            debug.effective_trigger(),
            EffectiveTrigger::Input(vec!["sensor_points".into()])
        );
        assert!(debug.max_latency.is_none());
    }

    #[test]
    fn test_topic_with_contract() {
        let yaml = r#"
topics:
  pointcloud:
    type: sensor_msgs/msg/PointCloud2
    pub: [lidar_driver/pointcloud]
    sub: [cropbox_filter/input]
    qos:
      reliability: best_effort
      depth: 1
    rate: 10Hz
    lossless: true
    depends_on: debug_output
  debug_output: sensor_msgs/msg/PointCloud2
"#;
        let m = parse_manifest_str(yaml).unwrap();
        assert_eq!(m.topics.len(), 2);

        let pc = &m.topics["pointcloud"];
        assert_eq!(pc.msg_type, "sensor_msgs/msg/PointCloud2");
        assert_eq!(pc.rate_hz, Some(10.0));
        let qos = pc.qos.as_ref().unwrap();
        assert_eq!(qos.reliability.as_deref(), Some("best_effort"));
        assert_eq!(qos.depth, Some(1));
        assert_eq!(pc.lossless, Some(true));
        assert_eq!(pc.depends_on.as_deref(), Some("debug_output"));

        // Shorthand form
        let debug = &m.topics["debug_output"];
        assert_eq!(debug.msg_type, "sensor_msgs/msg/PointCloud2");
        assert!(debug.publishers.is_empty());
    }

    #[test]
    fn test_includes() {
        let yaml = r#"
includes:
  safety:
    nodes:
      emergency_stop:
        pub: [stop_cmd]
        sub: [diagnostics]
"#;
        let m = parse_manifest_str(yaml).unwrap();
        assert_eq!(m.includes.len(), 1);
        assert!(
            m.includes["safety"]
                .inline()
                .expect("expected Inline")
                .nodes
                .contains_key("emergency_stop")
        );
    }

    /// Phase 90 G7: the file-reference include is removed, and its key
    /// reaches the removal message, which names the inline form.
    #[test]
    fn test_include_file_reference_is_removed() {
        for yaml in [
            "includes:\n  lidar:\n    manifest: lidar.yaml\n",
            "includes:\n  lidar:\n    manifest: lidar.yaml\n    if: use_lidar\n",
        ] {
            let e = parse_manifest_str(yaml).unwrap_err().to_string();
            assert!(e.contains("includes.lidar.manifest"), "{e}");
            assert!(
                e.contains("Removed in v0.1.59") && e.contains("inline"),
                "{e}"
            );
        }
    }

    #[test]
    fn test_includes_carry_conditions() {
        // Issue #0043: the inline form IS a nested manifest, so the
        // condition is at its root.
        let yaml = r#"
includes:
  lidar:
    if: use_lidar
    nodes:
      cloud:
        pub: [points]
  safety:
    unless: "false"
    nodes:
      emergency_stop:
        pub: [stop_cmd]
"#;
        let m = parse_manifest_str(yaml).unwrap();
        assert_eq!(m.includes.len(), 2);

        let lidar = &m.includes["lidar"];
        assert_eq!(lidar.if_condition.as_deref(), Some("use_lidar"));
        assert_eq!(lidar.unless_condition, None);
        assert!(lidar.inline().is_some());

        let safety = &m.includes["safety"];
        assert_eq!(safety.if_condition, None);
        assert_eq!(safety.unless_condition.as_deref(), Some("false"));
        assert!(
            safety
                .inline()
                .expect("expected Inline")
                .nodes
                .contains_key("emergency_stop")
        );
    }

    /// autoware-contract #122 (since v0.3.59): `in_mode` on a node path and
    /// on an event chain; a path is off a chain's routes exactly when the
    /// chain fixes one of its modes at another value.
    #[test]
    fn in_mode_ties_a_path_to_a_node_internal_mode() {
        let yaml = r#"
nodes:
  gate:
    sub: [auto_cmd, external_cmd]
    pub: [cmd]
    paths:
      forward_auto:
        trigger: { input: [auto_cmd] }
        output: [cmd]
        in_mode: { gate_mode: AUTO }
      forward_external:
        trigger: { input: [external_cmd] }
        output: [cmd]
        in_mode: { gate_mode: EXTERNAL, engaged: true }
      status:
        trigger: { timer: { period: 100ms } }
        output: [cmd]
event_chains:
  auto_to_cmd:
    trigger: { input: [/auto] }
    output: [/cmd]
    max_latency: 40ms
    in_mode: { gate_mode: AUTO }
"#;
        let m = parse_manifest_str(yaml).unwrap();
        let chain = &m.paths["auto_to_cmd"].in_mode;
        let gate = &m.nodes["gate"].paths;
        assert_eq!(gate["forward_external"].in_mode["engaged"], "true");
        assert!(gate["forward_auto"].runs_in(chain));
        assert!(!gate["forward_external"].runs_in(chain));
        assert!(gate["status"].runs_in(chain));
        // A chain that fixes no mode keeps every path.
        assert!(gate["forward_external"].runs_in(&BTreeMap::new()));
        let err = parse_manifest_str(
            "nodes:\n  a:\n    pub: [o]\n    paths:\n      p:\n        trigger: { timer: { period: 1s } }\n        output: [o]\n        in_mode: {}\n",
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("names no mode"), "{err}");
    }

    #[test]
    fn test_root_condition_on_standalone_manifest_refused() {
        // A condition at the root of a file nobody includes selects nothing.
        for key in ["if", "unless"] {
            let yaml = format!("{key}: use_lidar\nnodes:\n  a:\n    pub: [out]\n");
            let err = parse_manifest_str(&yaml).unwrap_err().to_string();
            assert!(
                err.contains("belongs to the `includes:` entry"),
                "{key}: unexpected message: {err}"
            );
        }
    }

    #[test]
    fn test_scope_paths() {
        let yaml = r#"
event_chains:
  main:
    trigger: { input: [raw_data] }
    output: [detections]
    max_latency: 50ms
"#;
        let m = parse_manifest_str(yaml).unwrap();

        let main = &m.paths["main"];
        assert_eq!(
            main.effective_trigger(),
            EffectiveTrigger::Input(vec!["raw_data".into()])
        );
        assert_eq!(main.output, vec!["detections"]);
        assert_eq!(main.max_latency.ms(), Some(50.0));
    }

    #[test]
    fn test_multi_input_path() {
        let yaml = r#"
nodes:
  fusion:
    sub: [lidar_objects, camera_objects]
    pub: [fused]
    paths:
      fusion:
        trigger: { input: [lidar_objects, camera_objects] }
        output: [fused]
        max_latency: 20ms
"#;
        let m = parse_manifest_str(yaml).unwrap();
        let path = &m.nodes["fusion"].paths["fusion"];
        assert_eq!(
            path.effective_trigger(),
            EffectiveTrigger::Input(vec!["lidar_objects".into(), "camera_objects".into()])
        );
    }

    #[test]
    fn test_endpoint_uniqueness_violation() {
        let yaml = r#"
nodes:
  relay:
    pub: [data]
    sub: [data]
"#;
        let result = parse_manifest_str(yaml);
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(err.contains("duplicate endpoint name"), "got: {err}");
    }

    #[test]
    fn test_services_and_actions() {
        let yaml = r#"
services:
  configure:
    type: std_srvs/srv/SetBool
    server: [driver/configure]
    client: [controller/configure]
actions:
  navigate:
    type: nav2_msgs/action/NavigateToPose
    server: [navigator/navigate]
    client: [planner/navigate]
"#;
        let m = parse_manifest_str(yaml).unwrap();
        let svc = &m.services["configure"];
        assert_eq!(svc.srv_type, "std_srvs/srv/SetBool");
        assert_eq!(svc.server, vec!["driver/configure"]);

        let act = &m.actions["navigate"];
        assert_eq!(act.action_type, "nav2_msgs/action/NavigateToPose");
        assert_eq!(act.client, vec!["planner/navigate"]);
    }

    #[test]
    fn test_empty_manifest() {
        let m = parse_manifest_str("").unwrap();
        assert_eq!(m.version, 1);
        assert!(m.nodes.is_empty());
    }

    #[test]
    fn test_endpoint_qos_override() {
        let yaml = r#"
nodes:
  lidar:
    pub:
      pointcloud:
        qos:
          reliability: best_effort
          depth: 5
  perception:
    sub:
      pointcloud:
        qos: { reliability: reliable }
        link: in_process
  remote_viz:
    sub:
      pointcloud:
        link: network
links:
  in_process: { max_transport: 0ms }
  network: { max_transport: 10ms }
"#;
        let m = parse_manifest_str(yaml).unwrap();
        let lidar_pub = &m.nodes["lidar"].publishers["pointcloud"];
        let lidar_qos = lidar_pub.qos.as_ref().unwrap();
        assert_eq!(lidar_qos.reliability.as_deref(), Some("best_effort"));
        assert_eq!(lidar_qos.depth, Some(5));
        assert_eq!(lidar_pub.max_transport, None);

        let perception_sub = &m.nodes["perception"].subscribers["pointcloud"];
        let perception_qos = perception_sub.qos.as_ref().unwrap();
        assert_eq!(perception_qos.reliability.as_deref(), Some("reliable"));
        assert_eq!(perception_sub.max_transport.ms(), Some(0.0));

        let remote_sub = &m.nodes["remote_viz"].subscribers["pointcloud"];
        assert!(remote_sub.qos.is_none());
        assert_eq!(remote_sub.max_transport.ms(), Some(10.0));
    }

    #[test]
    fn test_endpoint_effective_qos_overlay() {
        use crate::types::QosDecl;
        let topic = QosDecl {
            reliability: Some("reliable".into()),
            durability: Some("transient_local".into()),
            depth: Some(10),
            ..Default::default()
        };
        let endpoint = QosDecl {
            reliability: Some("best_effort".into()),
            ..Default::default()
        };
        let eff = QosDecl::effective(Some(&topic), Some(&endpoint));
        // Endpoint override wins for reliability.
        assert_eq!(eff.reliability.as_deref(), Some("best_effort"));
        // Topic-level fields are inherited.
        assert_eq!(eff.durability.as_deref(), Some("transient_local"));
        assert_eq!(eff.depth, Some(10));

        // Empty endpoint qos = full inherit.
        let eff = QosDecl::effective(Some(&topic), Some(&QosDecl::default()));
        assert_eq!(eff.reliability.as_deref(), Some("reliable"));

        // No topic-level: endpoint stands alone.
        let eff = QosDecl::effective(None, Some(&endpoint));
        assert_eq!(eff.reliability.as_deref(), Some("best_effort"));
        assert_eq!(eff.durability, None);

        // Neither side: all None.
        let eff = QosDecl::effective(None, None);
        assert_eq!(eff.reliability, None);
        assert_eq!(eff.durability, None);
    }

    /// v0.3.68 (register K55): a scope's `exports:` and a topic's
    /// `visibility` parse, on the root and on an inline include; an unknown
    /// visibility and an unknown export key are refused.
    #[test]
    fn exports_and_visibility_parse() {
        let m = parse_manifest_str(
            "exports:\n  out: [objects]\n  in: [enable]\n  services: { server: [reset] }\n\
             includes:\n  inner:\n    exports: {}\n    topics:\n      t: { type: T, visibility: private }\n",
        )
        .unwrap();
        let e = m.exports.as_ref().unwrap();
        assert_eq!(e.out, ["objects"]);
        assert_eq!(e.inbound, ["enable"]);
        assert_eq!(e.services.server, ["reset"]);
        let inner = m.includes["inner"].inline().unwrap();
        assert_eq!(inner.exports, Some(ExportsDecl::default()));
        assert_eq!(inner.topics["t"].visibility, Some(Visibility::Private));
        let err = parse_manifest_str("topics:\n  t: { type: T, visibility: internal }\n")
            .unwrap_err()
            .to_string();
        assert!(err.contains("no tree-wide"), "{err}");
        assert!(parse_manifest_str("exports: { outt: [a] }\n").is_err());
        assert!(parse_manifest_str("exports:\n").is_err());
    }

    /// v0.3.15: the `external_topics:` section is refused, naming where
    /// each entry goes (deprecated since v0.1.59).
    #[test]
    fn test_external_topics_block_is_refused() {
        let yaml = "external_topics:\n  /tf:\n    external: pub\n";
        let err = parse_manifest_str(yaml).unwrap_err().to_string();
        assert!(err.contains("Removed in v0.3.15"), "got: {err}");
        assert!(err.contains("topics.<name>.external"), "got: {err}");
    }

    #[test]
    fn test_topic_external_flag() {
        use crate::types::ExternalSide;
        let yaml = r#"
nodes:
  consumer:
    sub: [data]
topics:
  /sensor/data:
    type: std_msgs/msg/String
    external: pub
    sub: [consumer/data]
"#;
        let m = parse_manifest_str(yaml).unwrap();
        let topic = &m.topics["/sensor/data"];
        assert_eq!(topic.external, Some(ExternalSide::Pub));
    }

    #[test]
    fn test_external_invalid_side_errors() {
        let yaml = r#"
topics:
  /tf: { type: tf2_msgs/msg/TFMessage, external: maybe }
"#;
        let err = parse_manifest_str(yaml).unwrap_err();
        let msg = err.to_string();
        assert!(
            msg.contains("invalid external side") || msg.contains("'maybe'"),
            "got: {msg}"
        );
    }

    /// v0.3.48 (nano-ros #6880): a topic's and an event chain's `drop:`
    /// and a subscriber's `max_age:` are refused, each naming what states
    /// the loss now.
    #[test]
    fn drop_and_max_age_are_refused_naming_the_replacement() {
        for (yaml, needle) in [
            ("topics:\n  t: { type: T, drop: 5 / 100 }\n", "max_outage"),
            (
                "event_chains:\n  e: { output: [o], drop: 1 / 10 }\n",
                "outage-tightness",
            ),
            (
                "nodes:\n  n:\n    sub:\n      a: { max_age: 50ms }\n",
                "max_latency",
            ),
        ] {
            let err = parse_manifest_str(yaml).unwrap_err().to_string();
            assert!(err.contains("since v0.3.48"), "{yaml}: {err}");
            assert!(err.contains(needle), "{yaml}: {err}");
        }
    }

    /// v0.3.55 (rlm #38): how often outage episodes may begin.
    #[test]
    fn outages_parse_and_refusals() {
        let m = parse_manifest_str(
            "nodes:\n  n:\n    sub:\n      a: { max_outage: 200ms, outages: { max: 3, in: 60s } }\n",
        )
        .unwrap();
        let o = m.nodes["n"].subscribers["a"].outages.unwrap();
        assert_eq!(o.max, 3);
        assert_eq!(o.within.as_millis_f64(), 60_000.0);
        for (yaml, needle) in [
            (
                "nodes:\n  n:\n    pub:\n      a: { outages: { max: 3, in: 60s } }\n",
                "subscriber's requirement",
            ),
            (
                "nodes:\n  n:\n    sub:\n      a: { outages: { max: 0, in: 60s } }\n",
                "at least 1",
            ),
            (
                "nodes:\n  n:\n    sub:\n      a: { outages: { max: 2, in: 0s } }\n",
                "positive",
            ),
            (
                "nodes:\n  n:\n    sub:\n      a: { outages: { max: 2 } }\n",
                "required",
            ),
            (
                "nodes:\n  n:\n    sub:\n      a: { outages: { max: 2, in: 1s, over: 1s } }\n",
                "over",
            ),
            ("nodes:\n  n:\n    sub:\n      a: { outages: 3 }\n", "max"),
        ] {
            let err = parse_manifest_str(yaml).unwrap_err().to_string();
            assert!(err.contains(needle), "{yaml}: {err}");
        }
    }

    /// v0.3.48: the transmission keys of a subscriber and a link.
    #[test]
    fn transmission_keys_parse() {
        let m = parse_manifest_str(
            "links:\n  l: { max_transport: 5ms, loss: { max: 1, in: 20 } }\n\
             nodes:\n  n:\n    sub:\n      a: { link: l, max_latency: 10ms, max_outage: 200ms, \
             availability: { min: 0.99, over: 60s } }\n",
        )
        .unwrap();
        let a = &m.nodes["n"].subscribers["a"];
        assert_eq!(a.max_latency.ms(), Some(10.0));
        assert_eq!(a.max_outage.ms(), Some(200.0));
        let av = a.availability.unwrap();
        assert_eq!(av.min, 0.99);
        assert_eq!(av.budget().as_millis_f64(), 600.0);
        assert_eq!(
            m.links["l"].loss.count_per(),
            Some(&DropCount { n: 1, w: 20 })
        );
        for (yaml, needle) in [
            (
                "nodes:\n  n:\n    sub:\n      a: { availability: { min: 0.9, over: 1s } }\n",
                "needs a `max_outage`",
            ),
            (
                "nodes:\n  n:\n    sub:\n      a: { max_outage: 1s, availability: { min: 1.5, over: 1s } }\n",
                "not a fraction",
            ),
            (
                "nodes:\n  n:\n    sub:\n      a: { max_outage: 1s, availability: { min: 0.5 } }\n",
                "required",
            ),
            (
                "nodes:\n  n:\n    pub:\n      a: { max_outage: 1s }\n",
                "subscriber's requirement",
            ),
            (
                "links:\n  l: { max_transport: 5ms, loss: { max: 3, in: 2 } }\n",
                "more than",
            ),
        ] {
            let err = parse_manifest_str(yaml).unwrap_err().to_string();
            assert!(err.contains(needle), "{yaml}: {err}");
        }
    }

    // ── phase 67 vocabulary ──

    const P67: &str = r#"
nodes:
  detector:
    sub: { image: { min_rate: 30Hz } }
    pub: { boxes: {}, masks: {} }
    concurrency:
      exclusive:
        - [to_boxes, to_masks]
    paths:
      to_boxes:
        trigger: { input: [image] }
        output: [boxes]
        max_latency: 20ms
        min_latency: 6ms
        max_jitter: 4ms
        miss:
          max: 2
          in: 100
          max_consecutive: 1
      to_masks:
        trigger: { input: [image] }
        output: [masks]
        max_latency: 35ms
topics:
  /image:
    type: sensor_msgs/msg/Image
    qos:
      reliability: reliable
      deadline: 33ms
      liveliness: automatic
      lease_duration: 200ms
"#;

    /// The whole phase-67 vocabulary must survive the HAND-ROLLED parser,
    /// which is the live path (`parse_manifest_with_spans`). A field added to
    /// the struct but not to `parse.rs` would be silently `None` in production
    /// while any serde round-trip test still passed.
    #[test]
    fn phase67_fields_reach_the_model_through_the_real_parser() {
        let m = parse_manifest_str(P67).unwrap();
        let d = &m.nodes["detector"];

        let boxes = &d.paths["to_boxes"];
        assert_eq!(boxes.max_jitter.ms().unwrap(), 4.0);
        assert_eq!(boxes.min_latency.ms().unwrap(), 6.0);

        let miss = boxes.miss.as_ref().expect("miss: parsed");
        let tol = miss.tolerate.count_per().expect("tolerate: parsed");
        assert_eq!((tol.n, tol.w), (2, 100));
        assert_eq!(miss.consecutive.count(), Some(1));
        // The action is the platform file's `deadline_policy` (v0.3.34).
        assert_eq!(miss.action, None);

        let ex = &d
            .concurrency
            .as_ref()
            .expect("concurrency: parsed")
            .exclusive;
        assert_eq!(
            ex,
            &vec![vec!["to_boxes".to_string(), "to_masks".to_string()]]
        );

        let qos = m.topics["/image"].qos.as_ref().expect("qos parsed");
        assert_eq!(qos.deadline.unwrap().as_millis_f64(), 33.0);
        assert_eq!(qos.lease_duration.unwrap().as_millis_f64(), 200.0);

        // A path that declares none of it stays absent, not defaulted.
        let masks = &d.paths["to_masks"];
        assert!(masks.max_jitter.is_none() && masks.min_latency.is_none());
        assert!(masks.miss.is_none());
    }

    /// New duration fields have no deprecated `_ms` spelling, so the unit is
    /// required — a bare number is the mistake the type exists to catch.
    #[test]
    fn a_new_duration_field_rejects_a_bare_number() {
        for field in ["max_jitter", "min_latency"] {
            let yaml = format!(
                "nodes:\n  n:\n    paths:\n      p:\n        \
                 output: [o]\n        {field}: 4\n"
            );
            let err = parse_manifest_str(&yaml).unwrap_err().to_string();
            assert!(
                err.contains("no unit") && err.contains(field),
                "{field} should demand a unit, got: {err}"
            );
        }
    }

    /// An unknown deadline policy is an error, not a silent `continue`. A
    /// vocabulary where a misspelt action quietly becomes the default is worse
    /// than one that offers fewer actions.
    #[test]
    fn an_unknown_miss_action_is_rejected() {
        // Since v0.3.36 the platform file's `deadline_policy` (phase 107 C).
        let err =
            super::parse_realization_str("nodes:\n  n:\n    deadline_policy: { p: kill_it }\n")
                .unwrap_err()
                .to_string();
        assert!(err.contains("skip_next"), "got: {err}");
    }

    /// `miss: "2 / 100"` is the same shorthand `drop:` accepts — same
    /// arithmetic, different event, so the author learns one spelling.
    #[test]
    fn miss_accepts_the_drop_shorthand() {
        let yaml = "nodes:\n  n:\n    paths:\n      p:\n        \
                    output: [o]\n        miss: 3 / 50\n";
        let m = parse_manifest_str(yaml).unwrap();
        let miss = m.nodes["n"].paths["p"].miss.as_ref().unwrap();
        let tol = miss.tolerate.count_per().unwrap();
        assert_eq!((tol.n, tol.w), (3, 50));
        assert_eq!(miss.action, None, "shorthand states tolerance only");
    }

    /// ABSENT and EMPTY mean opposite things and must not be normalised
    /// together: no `concurrency:` means every path serializes (the
    /// conservative default), while `exclusive: []` says they may all run
    /// concurrently.
    #[test]
    fn absent_concurrency_differs_from_an_empty_exclusive_list() {
        let absent =
            parse_manifest_str("nodes:\n  n:\n    paths:\n      p: { output: [o] }\n").unwrap();
        assert!(absent.nodes["n"].concurrency.is_none());

        let empty = parse_manifest_str(
            "nodes:\n  n:\n    concurrency: { exclusive: [] }\n    \
             paths:\n      p: { output: [o] }\n",
        )
        .unwrap();
        let c = empty.nodes["n"].concurrency.as_ref().expect("present");
        assert!(c.exclusive.is_empty());
    }

    // -- v0.1.46: the four keys of the takeover scenario --------------------

    fn err_of(yaml: &str) -> String {
        match parse_manifest_str(yaml) {
            Err(e) => e.to_string(),
            Ok(_) => panic!("expected a parse error for:\n{yaml}"),
        }
    }

    /// The demo contract's shapes, all four keys at once.
    #[test]
    fn the_four_takeover_keys_parse() {
        let yaml = r#"
capabilities:
  hpc_alive: [/system/operation_mode/availability]
  hpc_in_odd:
    of: [/system/operation_mode/availability]
    when: { field: autonomous, equals: false }
  driver_took_over: { of: /vehicle/status/control_mode, when: { field: mode, equals: MANUAL } }
hazards:
  odd_exit:
    monitors: [/system/operation_mode/availability]
    on: reported
    when: { field: autonomous, equals: false }
    entry_speed: 8.33
    ftti: 30s
    reaction: l3_engaged
modes:
  l3_engaged:
    requires: [hpc_alive, hpc_in_odd]
    fallback: [takeover_request, comfortable_stop, emergency_stop]
  takeover_request:
    requires: [hpc_alive]
    reaction: island.tor
    dwell: { min: 10s, param: mrm_handler.takeover_request_timeout }
    transitions: [{ to: manual, guard: { holds: driver_took_over } }]
  comfortable_stop:
    requires: [hpc_alive]
    reaction: island.comfortable_stop
    dwell: { min: 30s }
  manual: {}
nodes:
  op:
    paths:
      on_timer:
        trigger: { timer: { rate: 30Hz } }
        output: [cmd]
        safe_state:
          emits: cmd
          settle: { decel: target_acceleration, jerk: target_jerk }
      measured:
        output: [cmd2]
        safe_state: { emits: cmd2, settle: { decel: a, jerk: j, duration: 2034ms } }
"#;
        let m = parse_manifest_str(yaml).unwrap();

        let odd = &m.functions["hpc_in_odd"];
        assert_eq!(
            odd.group.members,
            vec!["/system/operation_mode/availability"]
        );
        assert!(!odd.group.all_of);
        let w = odd.when.as_ref().unwrap();
        assert_eq!(
            (w.field.as_str(), w.op, &w.value),
            (
                "autonomous",
                CompareOp::Equals,
                &PredicateValue::Bool(false)
            )
        );
        assert!(m.functions["hpc_alive"].when.is_none());
        let drv = m.functions["driver_took_over"].when.as_ref().unwrap();
        assert_eq!(drv.value, PredicateValue::Constant("MANUAL".into()));

        let h = &m.hazards["odd_exit"];
        // v0.2.0: a legacy vehicle key, read without `use:` as a key of
        // the bundled `vehicle.braking`.
        assert_eq!(
            h.ext,
            vec![ExtKey {
                key: "entry_speed".into(),
                value: ExtValue::Scalar("8.33".into())
            }]
        );
        assert_eq!(h.when.as_ref().unwrap().field, "autonomous");

        let tor = &m.modes["takeover_request"];
        let win = tor.min_dwell.as_ref().unwrap();
        assert_eq!(win.ms(), Some(10_000.0));
        assert_eq!(win.kind, crate::BoundKind::LeastTime);
        assert_eq!(
            win.param,
            Some(crate::ParamBinding::Node(ParamRef {
                node: "mrm_handler".into(),
                name: "takeover_request_timeout".into()
            }))
        );
        assert_eq!(
            tor.exit,
            Some(ModeExit {
                holds: "driver_took_over".into(),
                to: "manual".into()
            })
        );
        // The scalar form is a window with no parameter: unbound.
        let bare = m.modes["comfortable_stop"].min_dwell.as_ref().unwrap();
        assert_eq!((bare.ms(), &bare.param), (Some(30_000.0), &None));

        let ss = m.nodes["op"].paths["on_timer"].safe_state.as_ref().unwrap();
        assert_eq!(ss.settle, None);
        let keys: Vec<(&str, &ExtValue)> = ss
            .settle_ext
            .iter()
            .map(|k| (k.key.as_str(), &k.value))
            .collect();
        assert_eq!(
            keys,
            [
                ("decel", &ExtValue::Scalar("target_acceleration".into())),
                ("jerk", &ExtValue::Scalar("target_jerk".into())),
            ]
        );
        let both = m.nodes["op"].paths["measured"].safe_state.as_ref().unwrap();
        assert_eq!(both.settle.ms(), Some(2034.0));
        assert_eq!(both.settle_ext.len(), 2);
    }

    /// A literal settle is unchanged by the new map form.
    #[test]
    fn a_literal_settle_still_parses_as_before() {
        let m = parse_manifest_str(
            "nodes:\n  n:\n    paths:\n      p:\n        output: [o]\n        \
             safe_state: { emits: o, settle: 2034ms }\n",
        )
        .unwrap();
        let ss = m.nodes["n"].paths["p"].safe_state.as_ref().unwrap();
        assert_eq!(ss.settle.ms(), Some(2034.0));
        assert!(ss.settle_ext.is_empty());
    }

    #[test]
    fn a_predicate_has_exactly_one_operator_and_a_fitting_constant() {
        let h = |when: &str| {
            format!("hazards:\n  h:\n    monitors: [/t]\n    on: reported\n    when: {when}\n")
        };
        let e = err_of(&h("{ field: autonomous }"));
        assert!(e.contains("no operator"), "{e}");
        let e = err_of(&h("{ field: speed, gt: 1.0, lt: 5.0 }"));
        assert!(
            e.contains("exactly one") && e.contains("second capability"),
            "{e}"
        );
        let e = err_of(&h("{ field: autonomous, lt: false }"));
        assert!(e.contains("ordering operator compares numbers"), "{e}");
        let e = err_of(&h("{ equals: false }"));
        assert!(
            e.contains("hazards.h.when.field") && e.contains("required"),
            "{e}"
        );
        let e = err_of(&h("{ field: a..b, equals: 1 }"));
        assert!(e.contains("not a field path"), "{e}");
        let e = err_of(&h("{ field: a, eq: 1 }"));
        assert!(
            e.contains("unknown key in `when`") && e.contains("equals"),
            "{e}"
        );
        let e = err_of(&h("autonomous == false"));
        assert!(e.contains("expected a mapping"), "{e}");
        let e = err_of(&h("{ field: a, equals: [1, 2] }"));
        assert!(e.contains("a scalar constant"), "{e}");
        // The value classes.
        let v = |when: &str| {
            parse_manifest_str(&h(when)).unwrap().hazards["h"]
                .when
                .clone()
                .unwrap()
                .value
        };
        assert_eq!(v("{ field: v, ge: 16.7 }"), PredicateValue::Float(16.7));
        assert_eq!(v("{ field: v, le: 3 }"), PredicateValue::Int(3));
        assert_eq!(
            v("{ field: s, equals: NOT_READY }"),
            PredicateValue::Constant("NOT_READY".into())
        );
        assert_eq!(
            v("{ field: s, not_equals: ready }"),
            PredicateValue::Str("ready".into())
        );
    }

    #[test]
    fn a_function_map_is_closed() {
        let f = |body: &str| format!("capabilities:\n  f: {body}\n");
        let e = err_of(&f("{ of: [/t] }"));
        assert!(e.contains("without `when:`"), "{e}");
        let e = err_of(&f("{ when: { field: a, equals: 1 } }"));
        assert!(e.contains("needs the topics it reads"), "{e}");
        let e = err_of(&f("{ all_of: [/a, /b], when: { field: a, equals: 1 } }"));
        assert!(e.contains("redundant group takes no"), "{e}");
        let e = err_of(&f("{ of: [], when: { field: a, equals: 1 } }"));
        assert!(e.contains("at least one topic"), "{e}");
        let e = err_of(&f("{ any_of: [/a] }"));
        assert!(e.contains("unknown key in `capabilities.<name>`"), "{e}");
        // The phase-75 shapes are unchanged.
        let m = parse_manifest_str(&f("{ all_of: [/a, /b] }")).unwrap();
        assert!(m.functions["f"].group.all_of && m.functions["f"].when.is_none());
    }

    /// Phase 98 N6 at R+1 (v0.3.9): each key and value renamed in v0.3.7
    /// is refused the same way, by a message naming its replacement and
    /// `migrate` (one case per spelling), and the new spellings read.
    #[test]
    fn every_n6_spelling_is_refused_naming_its_replacement() {
        for (doc, at, new) in [
            (
                "hazards:\n  h: { guards: [a], ftti: 1s }\n",
                "hazards.h",
                "`monitors:`",
            ),
            (
                "nodes:\n  n:\n    pub:\n      cmd: { on_demand: true }\n",
                "nodes.n.pub.cmd",
                "`aperiodic:`",
            ),
            (
                "nodes:\n  n:\n    sub:\n      in: { ingress: { rate: 10Hz, burst: 2 } }\n",
                "nodes.n.sub.in",
                "`arrival_curve:`",
            ),
            (
                "nodes:\n  n:\n    paths:\n      p: { trigger: spontaneous }\n",
                "nodes.n.paths.p",
                "`trigger: aperiodic`",
            ),
        ] {
            let e = err_of(doc);
            assert!(
                e.contains(at) && e.contains(new) && e.contains("migrate"),
                "{e}"
            );
        }
        let n = parse_manifest_str("hazards:\n  h: { monitors: [a], ftti: 1s }\nnodes:\n  n:\n    pub:\n      cmd: { aperiodic: true }\n    sub:\n      in: { arrival_curve: { rate: 10Hz, burst: 2 } }\n    paths:\n      p: { trigger: aperiodic, output: [cmd] }\n").unwrap();
        assert_eq!(n.hazards["h"].monitors.len(), 1);
        assert_eq!(n.nodes["n"].publishers["cmd"].aperiodic, Some(true));
        assert_eq!(
            n.nodes["n"].subscribers["in"]
                .arrival_curve
                .map(|c| c.burst),
            Some(2)
        );
        assert_eq!(n.nodes["n"].paths["p"].trigger, Some(Trigger::Aperiodic));
    }

    /// Register K54 (v0.3.68): `trigger: { event: { <kind>: [ep] } }`, one
    /// kind, a non-empty list; anything else is refused naming the forms.
    #[test]
    fn an_event_trigger_names_one_qos_event_and_its_subscribers() {
        let doc = |event: &str| {
            format!(
                "nodes:\n  g:\n    sub:\n      a: {{}}\n      b: {{}}\n    pub:\n      s: {{}}\n    \
                 paths:\n      w: {{ trigger: {{ event: {event} }}, output: [s] }}\n"
            )
        };
        let m = parse_manifest_str(&doc("{ deadline_missed: [a, b] }")).unwrap();
        assert_eq!(
            m.nodes["g"].paths["w"].trigger,
            Some(Trigger::Event {
                kind: QosEvent::DeadlineMissed,
                endpoints: vec!["a".to_string(), "b".to_string()],
            })
        );
        let m = parse_manifest_str(&doc("{ liveliness_lost: a }")).unwrap();
        assert_eq!(
            m.nodes["g"].paths["w"].effective_trigger(),
            EffectiveTrigger::Event {
                kind: QosEvent::LivelinessLost,
                endpoints: vec!["a".to_string()],
            }
        );
        for bad in [
            "{ deadline_missed: [a], liveliness_lost: [b] }",
            "{ incompatible_qos: [a] }",
            "{ deadline_missed: [] }",
            "[a]",
        ] {
            let err = parse_manifest_str(&doc(bad)).unwrap_err().to_string();
            assert!(err.contains("trigger.event"), "{bad}: {err}");
        }
    }

    /// nano-ros #7776 (v0.3.70): `event: { e2e_verdict: { topics, depth } }`,
    /// `topics` is `all` or a non-empty list of absolute names, `depth` is
    /// required and >= 1; every refusal names the field.
    #[test]
    fn an_e2e_verdict_trigger_names_its_topics_and_a_depth() {
        let doc = |event: &str| {
            format!(
                "nodes:\n  g:\n    sub:\n      a: {{}}\n    pub:\n      s: {{}}\n    \
                 paths:\n      w: {{ trigger: {{ event: {event} }}, output: [s] }}\n"
            )
        };
        let m =
            parse_manifest_str(&doc("{ e2e_verdict: { topics: [/a, /b], depth: 4 } }")).unwrap();
        let listed = E2eVerdictTrigger {
            topics: VerdictTopics::Listed(vec!["/a".to_string(), "/b".to_string()]),
            depth: 4,
        };
        assert_eq!(
            m.nodes["g"].paths["w"].trigger,
            Some(Trigger::E2eVerdict(listed.clone()))
        );
        assert_eq!(
            m.nodes["g"].paths["w"].effective_trigger(),
            EffectiveTrigger::E2eVerdict(listed.clone())
        );
        let m = parse_manifest_str(&doc("{ e2e_verdict: { topics: all, depth: 1 } }")).unwrap();
        let all = E2eVerdictTrigger {
            topics: VerdictTopics::All,
            depth: 1,
        };
        assert_eq!(
            m.nodes["g"].paths["w"].trigger,
            Some(Trigger::E2eVerdict(all.clone()))
        );
        // The serialized form reads back as written.
        for t in [listed, all] {
            let json = serde_json::to_string(&t).unwrap();
            assert_eq!(serde_json::from_str::<E2eVerdictTrigger>(&json).unwrap(), t);
        }
        assert_eq!(
            serde_json::to_value(Trigger::E2eVerdict(E2eVerdictTrigger {
                topics: VerdictTopics::All,
                depth: 2,
            }))
            .unwrap(),
            serde_json::json!({ "e2e_verdict": { "topics": "all", "depth": 2 } })
        );

        let at = "nodes.g.paths.w.trigger.event.e2e_verdict";
        for (bad, field) in [
            ("{ e2e_verdict: { topics: [/a] } }", "depth"),
            ("{ e2e_verdict: { topics: [/a], depth: 0 } }", "depth"),
            ("{ e2e_verdict: { topics: [/a], depth: -1 } }", "depth"),
            ("{ e2e_verdict: { topics: [/a], depth: two } }", "depth"),
            ("{ e2e_verdict: { topics: [], depth: 1 } }", "topics"),
            ("{ e2e_verdict: { depth: 1 } }", "topics"),
            ("{ e2e_verdict: { topics: [a], depth: 1 } }", "topics"),
            ("{ e2e_verdict: { topics: some, depth: 1 } }", "topics"),
            (
                "{ e2e_verdict: { topics: all, depth: 1, burst: 2 } }",
                "burst",
            ),
        ] {
            let err = parse_manifest_str(&doc(bad)).unwrap_err().to_string();
            assert!(err.contains(&format!("{at}.{field}")), "{bad}: {err}");
        }
        for bad in [
            "{ e2e_verdict: { topics: all, depth: 1 }, deadline_missed: [a] }",
            "{ e2e_verdict: [/a] }",
        ] {
            let err = parse_manifest_str(&doc(bad)).unwrap_err().to_string();
            assert!(err.contains("trigger.event"), "{bad}: {err}");
        }
        // `reads:` is refused beside it, naming the verdict.
        let err = parse_manifest_str(
            "nodes:\n  g:\n    sub:\n      a: { sampled: true }\n    pub:\n      s: {}\n    \
             paths:\n      w: { trigger: { event: { e2e_verdict: { topics: all, depth: 1 } } }, \
             reads: [a], output: [s] }\n",
        )
        .unwrap_err()
        .to_string();
        assert!(
            err.contains("nodes.g.paths.w.reads") && err.contains("e2e_verdict"),
            "{err}"
        );
    }

    /// Phase 98 N4: each key renamed in v0.3.3 is refused since v0.3.6,
    /// by a message naming its replacement (one case per key, so a removal
    /// that forgot one fails).
    #[test]
    fn every_key_renamed_in_phase_98_is_refused_naming_its_replacement() {
        for (doc, at, new) in [
            ("modes:\n  m:\n    window: 10s\n", "modes.m", "`min_dwell:`"),
            (
                "hazards:\n  h:\n    severity: QM\n",
                "hazards.h",
                "`integrity:`",
            ),
            (
                "severity_levels: [a, b]\n",
                "severity_levels",
                "`integrity_levels:`",
            ),
        ] {
            let e = err_of(doc);
            assert!(
                e.contains(at) && e.contains(new) && e.contains("migrate"),
                "{e}"
            );
        }
        let new = parse_manifest_str("modes:\n  m:\n    dwell: { min: 10s }\n").unwrap();
        assert!(new.modes["m"].min_dwell.is_some());
    }

    /// v0.3.13 (play_launch phase 100 S1): a level's `commands`.
    #[test]
    fn a_mode_commands_its_topics() {
        let ok = parse_manifest_str(
            "modes:\n  stopped:\n    requires: []\n    commands:\n      /cmd_vel:\n        - { field: linear.x, equals: 0 }\n        - { field: angular.z, equals: 0 }\n      /lamp: { field: on, equals: true }\n",
        )
        .unwrap();
        let c = &ok.modes["stopped"].commands;
        assert_eq!(c["/cmd_vel"].len(), 2);
        assert_eq!(c["/cmd_vel"][0].field, "linear.x");
        assert_eq!(c["/lamp"].len(), 1, "one mapping is a list of one");
        let m = |body: &str| format!("modes:\n  s:\n    commands:\n{body}");
        let e = err_of(&m("      /cmd_vel: []\n"));
        assert!(e.contains("no predicate"), "{e}");
        let e = err_of(&m("      /cmd_vel: [{ field: x }]\n"));
        assert!(
            e.contains("modes.s.commands./cmd_vel[0]") && e.contains("no operator"),
            "{e}"
        );
        let e = err_of(&m("      /cmd_vel: [{ field: x, equals: 0, gt: 1 }]\n"));
        assert!(e.contains("exactly one"), "{e}");
        let e = err_of(&m("      /cmd_vel: [{ fild: x, equals: 0 }]\n"));
        assert!(e.contains("fild"), "{e}");
        let e = err_of("modes:\n  s:\n    commands: {}\n");
        assert!(e.contains("empty mapping"), "{e}");
    }

    /// v0.3.13 (phase 100 S2): `hazards.<h>.requirement`.
    #[test]
    fn a_hazard_names_its_requirement() {
        let ok = parse_manifest_str(
            "hazards:\n  h:\n    requirement: { id: R1, source: \"HARA rev 3\" }\n",
        )
        .unwrap();
        let r = ok.hazards["h"].requirement.as_ref().unwrap();
        assert_eq!(
            (r.id.as_str(), r.source.as_deref()),
            ("R1", Some("HARA rev 3"))
        );
        let e = err_of("hazards:\n  h:\n    requirement: { source: x }\n");
        assert!(
            e.contains("hazards.h.requirement.id") && e.contains("required"),
            "{e}"
        );
        let e = err_of("hazards:\n  h:\n    requirement: R1\n");
        assert!(e.contains("a mapping"), "{e}");
    }

    /// v0.3.13 (phase 101): `m` on a redundant group.
    #[test]
    fn a_redundant_group_states_its_count() {
        let ok = parse_manifest_str("capabilities:\n  att:\n    all_of: [/a, /b, /c]\n    m: 2\n")
            .unwrap();
        assert_eq!(ok.functions["att"].m, Some(2));
        for (m, needle) in [("0", "1 to 3"), ("4", "1 to 3")] {
            let e = err_of(&format!(
                "capabilities:\n  att:\n    all_of: [/a, /b, /c]\n    m: {m}\n"
            ));
            assert!(e.contains(needle), "{e}");
        }
        let e = err_of(
            "capabilities:\n  v:\n    of: [/a]\n    when: { field: x, equals: 1 }\n    m: 1\n",
        );
        assert!(e.contains("only beside `all_of:`"), "{e}");
    }

    /// v0.3.13 (phase 101): one form of independence; `host` refused.
    #[test]
    fn independence_names_deployment_facts() {
        let ok = parse_manifest_str(
            "independence:\n  - of: [/a, /b]\n    coupling_factors: [process, cpus, process]\n",
        )
        .unwrap();
        assert_eq!(
            ok.independence[0].not_sharing,
            vec![SharedFact::Process, SharedFact::Cpus]
        );
        let e = err_of("independence:\n  - of: [/a, /b]\n    coupling_factors: [host]\n");
        assert!(
            e.contains("one resolved model runs on one host") || e.contains("one host"),
            "{e}"
        );
        let e = err_of("independence:\n  - of: [/a]\n    coupling_factors: [process]\n");
        assert!(e.contains("at least two"), "{e}");
        let e = err_of("independence:\n  - of: [/a, /b]\n    coupling_factors: [power]\n");
        assert!(e.contains("accepted: process, container, cpus"), "{e}");
        let e = err_of("independence:\n  - of: [/a, /b]\n");
        assert!(
            e.contains("coupling_factors") && e.contains("required"),
            "{e}"
        );
    }

    /// v0.3.13 (phase 101): an external consumer's silence behaviour.
    #[test]
    fn an_external_consumer_states_what_it_does_on_silence() {
        let t = |ext: &str| {
            format!("topics:\n  /cmd:\n    type: geometry_msgs/msg/Twist\n    external: {ext}\n")
        };
        let ok = parse_manifest_str(&t("{ side: sub, on_silence: { after: 500ms } }")).unwrap();
        let topic = &ok.topics["/cmd"];
        assert_eq!(topic.external, Some(ExternalSide::Sub));
        assert!(topic.on_silence.is_some());
        let plain = parse_manifest_str(&t("sub")).unwrap();
        assert!(plain.topics["/cmd"].on_silence.is_none());
        let e = err_of(&t("{ side: pub, on_silence: { after: 1s } }"));
        assert!(e.contains("only with `side: sub`"), "{e}");
        let e = err_of(&t("{ on_silence: { after: 1s } }"));
        assert!(e.contains("side") && e.contains("required"), "{e}");
        let e = err_of(&t("{ side: sub, on_silence: {} }"));
        assert!(e.contains("after") && e.contains("required"), "{e}");
    }

    /// v0.3.55 (rlm #23): a subscriber's publish age and a publisher's (or
    /// an external producer's) source latency, each on its own side only.
    #[test]
    fn a_publish_age_is_a_subscribers_and_a_source_latency_a_publishers() {
        let ok = parse_manifest_str(
            "nodes:\n  n:\n    pub:\n      o: { source_latency: 2ms }\n    sub:\n      \
             i: { max_publish_age: { duration: 20ms, source: requirement } }\n",
        )
        .unwrap();
        let n = &ok.nodes["n"];
        assert_eq!(n.subscribers["i"].max_publish_age.ms(), Some(20.0));
        assert_eq!(n.publishers["o"].source_latency.ms(), Some(2.0));
        let e = err_of("nodes:\n  n:\n    pub:\n      o: { max_publish_age: 20ms }\n");
        assert!(e.contains("max_publish_age") && e.contains("`pub:`"), "{e}");
        let e = err_of("nodes:\n  n:\n    sub:\n      i: { source_latency: 2ms }\n");
        assert!(e.contains("source_latency") && e.contains("`sub:`"), "{e}");
        let t = |ext: &str| {
            format!("topics:\n  /imu:\n    type: sensor_msgs/msg/Imu\n    external: {ext}\n")
        };
        let ok = parse_manifest_str(&t("{ side: pub, source_latency: 30ms }")).unwrap();
        assert_eq!(ok.topics["/imu"].source_latency.ms(), Some(30.0));
        // v0.3.56: the endpoint's bound syntax, a reference and the map form
        // included. Read alone, a reference has no value: unknown, never 0.
        let ok = parse_manifest_str(&t("{ side: pub, source_latency: 60 s / $(var rpm) + 5ms }"))
            .unwrap();
        assert_eq!(ok.topics["/imu"].source_latency, None);
        assert_eq!(
            ok.value_refs
                .iter()
                .map(|r| r.path.as_str())
                .collect::<Vec<_>>(),
            ["topics./imu.external.source_latency"]
        );
        let ok = parse_manifest_str(&t(
            "{ side: pub, source_latency: { duration: 30ms, source: measured } }",
        ))
        .unwrap();
        let b = ok.topics["/imu"].source_latency.as_ref().unwrap();
        assert_eq!((b.ms(), b.kind), (Some(30.0), crate::bound::BoundKind::Age));
        assert!(b.source.is_some());
        let e = err_of(&t(
            "{ side: pub, source_latency: { duration: $(var d) ms, source: measured } }",
        ));
        assert!(e.contains("source-on-reference"), "{e}");
        let e = err_of(&t("{ side: sub, source_latency: $(var d) ms }"));
        assert!(e.contains("only with `side: pub`"), "{e}");
        let e = err_of(&t("{ side: sub, source_latency: 30ms }"));
        assert!(e.contains("only with `side: pub`"), "{e}");
        let e = err_of(&t("{ side: pub, source_latency: 30 }"));
        assert!(e.contains("no unit"), "{e}");
    }

    /// v0.3.13 (phase 101): three communication fault classes.
    #[test]
    fn three_communication_fault_classes_parse() {
        let ok =
            parse_manifest_str("hazards:\n  h:\n    on: [repetition, resequencing, insertion]\n")
                .unwrap();
        assert_eq!(
            ok.hazards["h"].on,
            vec![
                FaultKind::Repetition,
                FaultKind::Resequencing,
                FaultKind::Insertion
            ]
        );
        let e = err_of("hazards:\n  h:\n    on: corruption\n");
        assert!(e.contains("insertion"), "{e}");
    }

    #[test]
    fn a_dwell_is_positive_and_names_its_parameter() {
        let m = |mode: &str| format!("modes:\n  m:\n{mode}");
        let e = err_of(&m("    dwell: { min: 10 }\n"));
        assert!(
            e.contains("modes.m.dwell.min") && e.contains("no unit"),
            "{e}"
        );
        let e = err_of(&m("    dwell: { min: 0s }\n"));
        assert!(e.contains("a dwell of zero is no dwell"), "{e}");
        let e = err_of(&m("    dwell: { param: h.p }\n"));
        assert!(
            e.contains("modes.m.dwell.min") && e.contains("required"),
            "{e}"
        );
        let e = err_of(&m(
            "    dwell: { min: 10s, param: takeover_request_timeout }\n",
        ));
        assert!(e.contains("<node>.<parameter>"), "{e}");
        let e = err_of(&m("    dwell: { min: 10s, parameter: h.p }\n"));
        assert!(e.contains("accepted here: max, min, param"), "{e}");
        // A parameter name may itself contain dots; the node is the first
        // segment.
        let ok = parse_manifest_str(&m(
            "    dwell: { min: 500ms, param: mrm_handler.turning_hazard_on.emergency }\n",
        ))
        .unwrap();
        let p = ok.modes["m"].min_dwell.clone().unwrap().param.unwrap();
        assert_eq!(
            (p.node().unwrap(), p.name()),
            ("mrm_handler", "turning_hazard_on.emergency")
        );
    }

    #[test]
    fn an_exit_needs_a_window_and_both_ends() {
        let m = |mode: &str| format!("modes:\n  m:\n{mode}");
        let e = err_of(&m(
            "    transitions: [{ to: manual, guard: { holds: driver } }]\n",
        ));
        assert!(e.contains("only for a level with a `dwell:`"), "{e}");
        let e = err_of(&m(
            "    dwell: { min: 10s }\n    transitions: [{ guard: { holds: driver } }]\n",
        ));
        assert!(e.contains("to") && e.contains("required"), "{e}");
        let e = err_of(&m(
            "    dwell: { min: 10s }\n    transitions: [{ to: manual }]\n",
        ));
        assert!(e.contains("guard") && e.contains("required"), "{e}");
    }

    /// v0.1.59 (phase 90 G4): `exit.on` became `exit.holds`, so `on` names
    /// fault classes only. Since v0.3.15 the old spelling is refused, naming
    /// the new one.
    #[test]
    fn exit_on_is_refused_naming_holds() {
        let m = |exit: &str| format!("modes:\n  m:\n    dwell: {{ min: 10s }}\n{exit}");
        let new = parse_manifest_str(&m(
            "    transitions: [{ to: manual, guard: { holds: driver } }]\n",
        ))
        .unwrap();
        assert_eq!(new.modes["m"].exit.clone().unwrap().holds, "driver");
        let e = err_of(&m("    exit: { on: driver, to: manual }\n"));
        assert!(
            e.contains("Refused since v0.3.36") && e.contains("transitions"),
            "{e}"
        );
    }

    /// v0.3.18 (rlm#3): a dwell may be a range. `min` is the promise and
    /// sits in the bound; `max` is what the levels below are charged.
    #[test]
    fn a_dwell_may_be_a_range() {
        let m = |d: &str| format!("modes:\n  m:\n    dwell: {d}\n");
        let ok = parse_manifest_str(&m(
            "{ min: 8s, max: 15s, param: n.t_hold, source: requirement }",
        ))
        .unwrap();
        let md = &ok.modes["m"];
        assert_eq!(md.dwell_min_ms(), Some(8000.0));
        assert_eq!(md.dwell_charged_ms(), Some(15000.0));
        assert!(md.min_dwell.as_ref().unwrap().param.is_some());
        let single = parse_manifest_str(&m("{ min: 10s }")).unwrap();
        assert_eq!(single.modes["m"].dwell_charged_ms(), Some(10000.0));
        let e = err_of(&m("{ min: 15s, max: 8s }"));
        assert!(e.contains("below `min`"), "{e}");
        let e = err_of(&m("{ min: 0s, max: 8s }"));
        assert!(e.contains("no dwell"), "{e}");
        let e = err_of(&m("{ min: 8s, max: 15s, mid: 10s }"));
        assert!(e.contains("mid"), "{e}");
    }

    /// v0.3.18 (rlm#3, #4, #6): leaving a dwell early (a transition to the
    /// next level), a required loss and `within`.
    #[test]
    fn a_level_may_advance_require_a_loss_and_state_a_deadline() {
        let m =
            |body: &str| format!("modes:\n  a: {{ fallback: [m, n] }}\n  n: {{}}\n  m:\n{body}");
        let ok = parse_manifest_str(&m("    dwell: { min: 10s }\n    transitions: [{ to: n, guard: { holds: exhausted } }]\n\
             \x20   requires: [cam, { lost: hpc }]\n    within: { duration: 70ms, source: requirement }\n"))
        .unwrap();
        let md = &ok.modes["m"];
        assert_eq!(md.advance.as_ref().unwrap().holds, "exhausted");
        assert_eq!(md.requires_lost, ["hpc"]);
        assert_eq!(md.within.as_ref().and_then(Bound::ms), Some(70.0));
        let bare = parse_manifest_str(&m("    within: 2s\n")).unwrap();
        assert_eq!(
            bare.modes["m"].within.as_ref().and_then(Bound::ms),
            Some(2000.0)
        );
        let e = err_of(&m(
            "    transitions: [{ to: n, guard: { holds: exhausted } }]\n",
        ));
        assert!(e.contains("only for a level with a `dwell:`"), "{e}");
        let e = err_of(&m("    requires: [hpc, { lost: hpc }]\n"));
        assert!(e.contains("held and lost"), "{e}");
        let e = err_of(&m(
            "    dwell: { min: 10s }\n    transitions: [{ to: n, guard: { on: exhausted } }]\n",
        ));
        assert!(e.contains("modes.m.transitions[0]"), "{e}");
    }

    /// play_launch phase 107 D (v0.3.33): `dwell:`, `transitions:` and a
    /// `{ lost: }` item of `requires:` (the old keys are refused since
    /// v0.3.36).
    #[test]
    fn modes_are_guarded_transitions() {
        let new = "modes:\n  driving: { requires: [cam], fallback: [takeover, hold, stop] }\n  takeover:\n    requires: [cam]\n    dwell: { min: 8s, max: 15s, param: h.t }\n    transitions:\n      - { to: manual, guard: { holds: driver } }\n      - { to: hold, guard: { holds: margin } }\n  hold:\n    requires: [steer, { lost: hpc }]\n    dwell: { min: 2s }\n  stop: {}\n  manual: {}\n";
        let n = parse_manifest_str(new).unwrap();
        let t = &n.modes["takeover"];
        assert_eq!(t.exit.as_ref().unwrap().to, "manual");
        assert_eq!(t.advance.as_ref().unwrap().holds, "margin");
        assert_eq!(t.dwell_charged_ms(), Some(15000.0));
        assert_eq!(n.modes["hold"].requires_lost, ["hpc"]);
        assert!(
            n.deprecated_spellings.is_empty(),
            "{:?}",
            n.deprecated_spellings
        );
        assert!(
            n.bounds().iter().any(|(p, _)| p == "modes.takeover.dwell"),
            "{:?}",
            n.bounds().iter().map(|(p, _)| p).collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_transition_is_refused_where_it_cannot_be_read() {
        let m = |body: &str| format!("modes:\n{body}");
        // Two fallback sequences give `t` two next levels.
        let e = err_of(&m(
            "  a: { fallback: [t, x] }\n  b: { fallback: [t, y] }\n  t:\n    dwell: { min: 2s }\n    transitions: [{ to: x, guard: { holds: c } }]\n  x: {}\n  y: {}\n",
        ));
        assert!(
            e.contains("modes.t.transitions[0]") && e.contains("one next level"),
            "{e}"
        );
        // Two ways out of the sequence.
        let e = err_of(&m(
            "  t:\n    dwell: { min: 2s }\n    transitions: [{ to: x, guard: { holds: c } }, { to: y, guard: { holds: d } }]\n",
        ));
        assert!(
            e.contains("transitions[1]") && e.contains("at most one"),
            "{e}"
        );
        // A guard on a loss.
        let e = err_of(&m(
            "  t:\n    dwell: { min: 2s }\n    transitions: [{ to: x, guard: { lost: c } }]\n",
        ));
        assert!(e.contains("HOLDING") && e.contains("fallback"), "{e}");
        // No dwell.
        let e = err_of(&m(
            "  t:\n    transitions: [{ to: x, guard: { holds: c } }]\n",
        ));
        assert!(
            e.contains("modes.t.transitions[0]") && e.contains("`dwell:`"),
            "{e}"
        );
        // A dwell is a map with `min`.
        let e = err_of(&m("  t:\n    dwell: 2s\n"));
        assert!(e.contains("{ min: <d> }"), "{e}");
        let e = err_of(&m("  t:\n    dwell: { max: 2s }\n"));
        assert!(
            e.contains("modes.t.dwell.min") && e.contains("required"),
            "{e}"
        );
        let e = err_of(&m("  t:\n    dwell: { min: 5s, max: 2s }\n"));
        assert!(e.contains("below `min`"), "{e}");
        // Held and lost at once.
        let e = err_of(&m("  t:\n    requires: [a, { lost: a }]\n"));
        assert!(e.contains("held and lost"), "{e}");
        let e = err_of(&m("  t:\n    requires: [{ gone: a }]\n"));
        assert!(e.contains("gone"), "{e}");
    }

    /// v0.1.59 (phase 90 G4): a hazard leaves a mode (`enters:` before
    /// v0.3.19) or reacts by one event chain, never both. `reaction:` keeps
    /// parsing whatever it names; the consumer tells a mode from a path by
    /// lookup.
    #[test]
    fn a_hazard_leaves_a_mode_or_reacts_by_a_path_not_both() {
        let h = |body: &str| format!("hazards:\n  h:\n{body}");
        {
            let m = parse_manifest_str(&h("    leaves: driving\n")).unwrap();
            let d = &m.hazards["h"];
            assert_eq!(
                (d.enters.as_deref(), d.reaction.as_deref(), d.entry_key()),
                (Some("driving"), None, "leaves")
            );
            assert_eq!(d.entry().map(String::as_str), Some("driving"));
        }
        let m = parse_manifest_str(&h("    reaction: safety.stop\n")).unwrap();
        let d = &m.hazards["h"];
        assert_eq!(
            (d.entry().map(String::as_str), d.entry_key()),
            (Some("safety.stop"), "reaction")
        );
        let e = err_of(&h("    leaves: driving\n    reaction: safety.stop\n"));
        assert!(e.contains("not both"), "{e}");
    }

    /// v0.2.0: `entry_speed`, `decel` and `jerk` are `vehicle.braking`'s
    /// keys. Without `use:` they are collected as extension keys for the
    /// consumer's implicit load (values as written: the unit and the sign are
    /// the extension's to check); any other unknown key is still refused.
    #[test]
    fn the_legacy_vehicle_keys_are_extension_keys_without_use() {
        let h = |v: &str| format!("hazards:\n  h:\n    entry_speed: {v}\n");
        for v in ["16.7", "8", "30 km/h"] {
            let m = parse_manifest_str(&h(v)).unwrap();
            assert_eq!(m.hazards["h"].ext[0].value, ExtValue::Scalar(v.into()));
        }
        let e = err_of("hazards:\n  h:\n    max_altitude: 120 m\n");
        assert!(e.contains("unknown key"), "{e}");
        let e = err_of(
            "nodes:\n  n:\n    paths:\n      p:\n        output: [o]\n        \
             safe_state: { emits: o, settle: { decel: a, slow: b } }\n",
        );
        assert!(e.contains("unknown key") && e.contains("slow"), "{e}");
    }

    /// Phase 90 G6: `settle: <d>` is `settle: { duration: <d> }`, the map
    /// takes a response beside a written duration as beside a profile, and
    /// `source:` says where a written duration comes from.
    #[test]
    fn g6_settle_takes_one_map_form() {
        let ss = |settle: &str| {
            let m = parse_manifest_str(&format!(
                "nodes:\n  n:\n    paths:\n      p:\n        output: [o]\n        \
                 safe_state: {{ emits: o, settle: {settle} }}\n"
            ))
            .unwrap();
            m.nodes["n"].paths["p"].safe_state.clone().unwrap()
        };
        let bare = ss("2s");
        let map = ss("{ duration: 2s }");
        assert_eq!(bare.settle, map.settle);
        assert_eq!((bare.settle_map, map.settle_map), (false, true));
        assert_eq!(
            map.written_settle_ms(),
            Some(2000.0),
            "omitted response is 0"
        );
        let both = ss("{ duration: 2s, response: 300ms, source: measured }");
        assert_eq!(both.written_settle_ms(), Some(2300.0));
        assert!(both.settle_ext.is_empty());
        assert_eq!(
            both.settle.source().map(|s| s.kind),
            Some(crate::SourceKind::Measured)
        );
        let prof = ss("{ decel: a, jerk: j, response: 300ms }");
        assert_eq!(prof.settle, None);
        assert_eq!(prof.response_ms(), 300.0);
        assert_eq!(prof.settle_ext.len(), 2);
        let keys: Vec<String> = parse_manifest_str(
            "nodes:\n  n:\n    paths:\n      p:\n        output: [o]\n        \
             safe_state: { emits: o, settle: { duration: 2s, response: 300ms, source: measured } }\n",
        )
        .unwrap()
        .bounds()
        .into_iter()
        .map(|(k, _)| k)
        .collect();
        assert_eq!(
            keys,
            [
                "nodes.n.paths.p.safe_state.settle.duration",
                "nodes.n.paths.p.safe_state.settle.response"
            ]
        );
    }

    #[test]
    fn g6_a_settle_map_states_a_duration_or_a_profile() {
        let p = |settle: &str| {
            format!(
                "nodes:\n  n:\n    paths:\n      p:\n        output: [o]\n        \
                 safe_state: {{ emits: o, settle: {settle} }}\n"
            )
        };
        let e = err_of(&p("{ response: 300ms }"));
        assert!(
            e.contains("safe_state.settle.duration") && e.contains("extension derives"),
            "{e}"
        );
        let e = err_of(&p("{ decel: a, jerk: j, source: measured }"));
        assert!(
            e.contains("safe_state.settle.source") && e.contains("derived"),
            "{e}"
        );
    }

    /// Phase 90 G3: a node path's `drop:` is refused, naming the topic form;
    /// a scope path's stays.
    #[test]
    fn g3_a_node_path_drop_is_refused() {
        let e = err_of(
            "nodes:\n  n:\n    paths:\n      p:\n        output: [o]\n        \
             drop: 1 / 10\n",
        );
        assert!(
            e.contains("nodes.n.paths.p.drop")
                && e.contains("max_outage")
                && e.contains("play_launch migrate"),
            "{e}"
        );
        let e = err_of("event_chains:\n  e2e:\n    output: [o]\n    drop: 1 / 10\n");
        assert!(e.contains("Refused on an event chain since v0.3.48"), "{e}");
    }

    /// v0.3.15: the topic-level `max_transport` is refused (deprecated
    /// since v0.1.60), naming the subscriber.
    #[test]
    fn g3_a_topic_max_transport_is_refused() {
        let e = parse_manifest_str("topics:\n  /t: { type: T, max_transport: 5ms }\n")
            .unwrap_err()
            .to_string();
        assert!(
            e.contains("Removed in v0.3.15") && e.contains("subscriber"),
            "{e}"
        );
    }

    #[test]
    fn a_settle_map_takes_the_legacy_keys_and_nothing_else() {
        let p = |settle: &str| {
            format!(
                "nodes:\n  n:\n    paths:\n      p:\n        output: [o]\n        \
                 safe_state: {{ emits: o, settle: {settle} }}\n"
            )
        };
        // v0.2.0: a missing `jerk` is `vehicle.braking`'s to report (its
        // derivation names the key it lacks), not the grammar's.
        assert!(parse_manifest_str(&p("{ decel: target_acceleration }")).is_ok());
        let e = err_of(&p("{ decel: a, jerk: j, entry_speed: 3.0 }"));
        assert!(e.contains("unknown key in `safe_state.settle`"), "{e}");
        let e = err_of(&p("{ decel: a, jerk: j, duration: 2034 }"));
        assert!(e.contains("no unit"), "{e}");
    }

    /// An endpoint key is a local name. A `/`
    /// in it is refused in every endpoint section and both spellings, with
    /// the message saying where the topic is connected instead.
    #[test]
    fn an_endpoint_key_with_a_slash_is_refused() {
        for (section, body) in [
            ("pub", "{ /abs/topic: {} }"),
            ("sub", "{ /abs/topic: { min_rate: 10Hz } }"),
            ("sub", "[/abs/topic]"),
            ("cli", "{ ns/call: {} }"),
            ("srv", "{ /abs/serve: {} }"),
        ] {
            let e = err_of(&format!("nodes:\n  n:\n    {section}: {body}\n"));
            assert!(e.contains("contains `/`"), "{section} {body}: {e}");
            assert!(e.contains("an endpoint key is a local name"), "{e}");
            assert!(
                e.contains("remap the topic in the launch file or wire it under"),
                "{e}"
            );
            assert!(e.contains(&format!("at 'nodes.n.{section}.")), "{e}");
        }
        // A local name is unaffected.
        let m = parse_manifest_str("nodes:\n  n:\n    pub: { scan: {} }\n").unwrap();
        assert!(m.nodes["n"].publishers.contains_key("scan"));
    }

    /// Every unknown key of a file in one
    /// refusal, and `max_rates` suggests `max_rate`.
    #[test]
    fn every_unknown_key_is_named_at_once() {
        let yaml = "nodes:\n  n:\n    pub:\n      a: { max_rates: 10Hz }\n    \
                    paths:\n      p: { max_latencyy: 5ms }\ntopics:\n  /t: { type: std_msgs/msg/String, ratee: 1Hz }\n";
        let e = err_of(yaml);
        assert!(e.contains("at 'nodes.n.pub.a.max_rates'"), "{e}");
        assert!(e.contains("did you mean `max_rate`?"), "{e}");
        assert!(e.contains("Also refused in this file (2 more)"), "{e}");
        assert!(
            e.contains("max_latencyy") && e.contains("`max_latency`"),
            "{e}"
        );
        assert!(e.contains("ratee") && e.contains("`rate`"), "{e}");
        // One unknown key reads as it always did.
        let one = err_of("topics:\n  /t: { type: std_msgs/msg/String, ratee: 1Hz }\n");
        assert!(!one.contains("Also refused"), "{one}");
        // The collection does not leak into the next parse.
        assert!(parse_manifest_str("").is_ok());
    }

    /// Phase 10 B1, B2, B7: a timer and a `max_outage` bound to their
    /// parameters, a settle's response, and a budget's source in each form.
    #[test]
    fn phase10_budget_keys_parse() {
        let m = parse_manifest_str(
            r#"
hazards:
  h:
    monitors: [/a]
    ftti: { duration: 10s, source: requirement }
    reaction: r
modes:
  tor:
    requires: []
    dwell: { min: 10s, param: n.timeout, source: requirement }
links:
  serial:
    max_transport:
      duration: 56ms
      source: { measured: { max: 46.42ms, n: 12, margin: 0.2 } }
nodes:
  n:
    params:
      update_rate: { type: integer }
      period_s: { type: double }
      timeout: { type: double }
      response: { type: double }
    sub:
      a:
        max_outage: { duration: 500ms, param: timeout, source: requirement }
        link: serial
        fault_reaction:
          reaction: react
          within: { duration: 149ms, source: derived }
    paths:
      tick:
        trigger: { timer: { rate: 10Hz, jitter: { duration: 18ms, source: measured } } }
        output: [b]
      slow:
        trigger: { timer: { period: $(param period_s) s } }
        output: [b]
      react:
        trigger: { input: [a] }
        output: [b]
        max_latency:
          duration: 149ms
          source:
            measured:
              margin: 0.2
              terms:
                tick: { period: 100ms, max: 14.84ms, n: 1641 }
                work: { max: 25.04ms, n: 13 }
        safe_state:
          emits: b
          settle: { decel: d, jerk: j, response: { duration: 256ms, source: { measured: { max: 213.11ms, n: 3, margin: 0.2 } } } }
    pub:
      b: {}
"#,
        )
        .unwrap();
        let n = &m.nodes["n"];
        // `param`/`period_param` are refused since v0.3.36: the rate reads
        // the parameter itself, and binds nothing.
        assert_eq!(n.paths["tick"].timer_param, None);
        assert_eq!(n.paths["slow"].timer_param, None);
        assert_eq!(
            n.paths["tick"].timer_jitter().and_then(crate::Bound::ms),
            Some(18.0)
        );
        let a = &n.subscribers["a"];
        assert_eq!(a.max_outage.ms(), Some(500.0));
        assert_eq!(
            a.max_outage.param(),
            Some(&crate::ParamBinding::Own("timeout".into()))
        );
        assert_eq!(a.max_transport.ms(), Some(56.0));
        let react = &n.paths["react"];
        assert_eq!(react.max_latency.ms(), Some(149.0));
        let ss = react.safe_state.as_ref().unwrap();
        assert_eq!(ss.settle_ext.len(), 2);
        assert_eq!(ss.settle_response.ms(), Some(256.0));

        let sources = m.budget_sources();
        let src = |k: &str| *sources.get(k).unwrap_or_else(|| panic!("{k}"));
        assert_eq!(src("hazards.h.ftti").kind, SourceKind::Requirement);
        assert_eq!(src("modes.tor.dwell").kind, SourceKind::Requirement);
        assert_eq!(
            src("nodes.n.sub.a.max_outage").kind,
            SourceKind::Requirement
        );
        assert_eq!(
            src("nodes.n.sub.a.fault_reaction.within").kind,
            SourceKind::Derived
        );
        let jit = src("nodes.n.paths.tick.trigger.timer.jitter");
        assert_eq!(
            (jit.kind, jit.measured.is_none()),
            (SourceKind::Measured, true)
        );
        let link = src("nodes.n.sub.a.max_transport")
            .measured
            .as_ref()
            .unwrap();
        assert_eq!(link.budget_ms(), 56.0, "46.42 x 1.2 = 55.70 -> 56");
        let route = src("nodes.n.paths.react.max_latency")
            .measured
            .as_ref()
            .unwrap();
        assert_eq!(route.terms.len(), 2);
        assert_eq!(route.terms[0].name.as_deref(), Some("tick"));
        assert_eq!(
            route.budget_ms(),
            149.0,
            "100 + 14.84 x 1.2 -> 118, 25.04 x 1.2 -> 31"
        );
        let resp = src("nodes.n.paths.react.safe_state.settle.response")
            .measured
            .as_ref()
            .unwrap();
        assert_eq!(resp.budget_ms(), 256.0);
        assert_eq!(m.budget_sources().len(), 8);
    }

    /// The new keys refuse what they cannot mean.
    #[test]
    fn phase10_budget_keys_refuse_nonsense() {
        let base = |body: &str| {
            parse_manifest_str(&format!(
                "nodes:\n  n:\n    sub:\n      a: {{}}\n    paths:\n      p:\n{body}"
            ))
        };
        let err = |body: &str| base(body).unwrap_err().to_string();
        let e = err("        trigger: { timer: { rate: 10Hz, param: r } }\n");
        assert!(e.contains("Refused since v0.3.36"), "{e}");
        let e = err(
            "        trigger: { input: [a] }\n        max_latency: { duration: 5ms, param: x }\n",
        );
        assert!(e.contains("cannot be bound to a parameter"), "{e}");
        let e = err("        trigger: { input: [a] }\n        max_latency: { source: measured }\n");
        assert!(e.contains("required: the budget itself"), "{e}");
        let e = err(
            "        trigger: { input: [a] }\n        max_latency: { duration: 5ms, source: guessed }\n",
        );
        assert!(e.contains("is not a source"), "{e}");
        let e = err(
            "        trigger: { input: [a] }\n        max_latency: { duration: 5ms, source: { derived: x } }\n",
        );
        assert!(e.contains("a map `{ by, version"), "{e}");
        let e = err(
            "        trigger: { input: [a] }\n        max_latency: { duration: 5ms, source: { analysed: x } }\n",
        );
        assert!(e.contains("only `measured` carries observations"), "{e}");
        let e = err(
            "        trigger: { input: [a] }\n        max_latency: { duration: 5ms, source: { measured: { max: 4ms } } }\n",
        );
        assert!(e.contains("margin"), "{e}");
        let e = err(
            "        trigger: { input: [a] }\n        max_latency: { duration: 5ms, source: { measured: { max: 4ms, margin: 0.2, terms: { a: { max: 1ms } } } } }\n",
        );
        assert!(e.contains("not both"), "{e}");
        let e = err(
            "        trigger: { input: [a] }\n        max_latency: { duration: 5ms, source: { measured: { margin: 0.2, terms: { a: { mx: 1ms } } } } }\n",
        );
        assert!(e.contains("unknown key"), "{e}");
        // The bare forms are unchanged, and record no source.
        let m = base(
            "        trigger: { timer: { rate: 10Hz, jitter: 2ms } }\n        max_latency: 5ms\n",
        )
        .unwrap();
        assert!(m.budget_sources().is_empty());
        assert_eq!(m.nodes["n"].paths["p"].timer_param, None);
    }

    /// Phase 91 E4: `use:` lets a contract write the keys its extensions
    /// declare in `hazards.<h>` and `safe_state.settle`, kept as written;
    /// without `use:` the same key is refused as unknown.
    #[test]
    fn use_captures_extension_keys() {
        let body = "hazards:\n  h:\n    monitors: [/p]\n    on: reported\n    deadline_by: machine.iso13855/safety_distance\n    reaction: stop\n    detection_capability: 30 mm\n    device_response: 15ms\nnodes:\n  n:\n    paths:\n      stop:\n        trigger: { input: [a] }\n        output: [o]\n        safe_state:\n          emits: o\n          settle:\n            traction_cut_off: 1.0s\n            a_ebd: { 0 km/h: 0.75 m/s^2, 100 km/h: 0.70 m/s^2 }\n            response: 256ms\n";
        let m = super::parse_manifest_str(&format!(
            "use: {{ machine.iso13855: \"^0.3\", rail.ebd: \"~0.1\" }}\n{body}"
        ))
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            m.uses
                .iter()
                .map(|u| (u.name.as_str(), u.req.to_string()))
                .collect::<Vec<_>>(),
            vec![
                ("machine.iso13855", "^0.3".to_string()),
                ("rail.ebd", "~0.1".to_string())
            ]
        );
        let h = &m.hazards["h"];
        assert_eq!(
            h.ext,
            vec![
                crate::ExtKey {
                    key: "detection_capability".into(),
                    value: crate::ExtValue::Scalar("30 mm".into())
                },
                crate::ExtKey {
                    key: "device_response".into(),
                    value: crate::ExtValue::Scalar("15ms".into())
                },
            ]
        );
        let ss = m.nodes["n"].paths["stop"].safe_state.as_ref().unwrap();
        assert!(ss.settle.is_none());
        assert_eq!(
            ss.settle_ext[0].value,
            crate::ExtValue::Scalar("1.0s".into())
        );
        assert_eq!(
            ss.settle_ext[1].value,
            crate::ExtValue::Map(vec![
                ("0 km/h".into(), "0.75 m/s^2".into()),
                ("100 km/h".into(), "0.70 m/s^2".into())
            ])
        );
        let e = super::parse_manifest_str(body)
            .map(|_| ())
            .unwrap_err()
            .to_string();
        assert!(e.contains("unknown key in `safe_state.settle`"), "{e}");
        let e = super::parse_manifest_str(&format!("use: {{ rail.ebd: 1 }}\n{body}"))
            .map(|_| ())
            .unwrap_err()
            .to_string();
        assert!(e.contains("is not a version requirement"), "{e}");
    }

    #[test]
    fn version_requirements_have_cargo_semantics() {
        let ok = |r: &str, v: &str| crate::VersionReq::parse(r).unwrap().matches(v);
        assert!(ok("^1", "1.4.2") && !ok("^1", "2.0.0") && !ok("^1", "0.9.9"));
        assert!(ok("^0.1", "0.1.7") && !ok("^0.1", "0.2.0"));
        assert!(ok("^0.0.3", "0.0.3") && !ok("^0.0.3", "0.0.4"));
        assert!(ok("~1.2.3", "1.2.9") && !ok("~1.2.3", "1.3.0"));
        assert!(ok("=1.0.0", "1.0.0") && !ok("=1.0.0", "1.0.1"));
        assert!(ok(">=1.2.0", "3.0.0") && !ok(">=1.2.0", "1.1.9"));
        for bad in ["1", "^", "^1.x", "=1.0", "^1.2.3.4", ""] {
            assert!(crate::VersionReq::parse(bad).is_none(), "{bad}");
        }
    }

    /// Phase 91 E1: a derivation record on any bound, a hazard's
    /// `detection:` and `deadline_by:`, and `reaction_total` refused.
    #[test]
    fn derived_records_and_the_hazard_interface_parse() {
        let yaml = "hazards:\n  occlusion:\n    monitors: [/p]\n    on: reported\n    ftti: 1800s\n    reaction: stop\n    fdti:\n      duration: 3028.8s\n      source:\n        derived:\n          by: medical.occlusion\n          version: 0.1.0\n          sha256: 0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\n          inputs: { min_rate: 1 mL/h, alarm_threshold: 300 }\n          trace: ['(300 - 20) mmHg * 0.003 mL/mmHg = 0.84 mL', '0.84 mL / 1 mL/h = 50.40 min']\n  reach:\n    monitors: [/c]\n    on: reported\n    deadline_by: machine.iso13855/safety_distance\n    reaction: stop\n";
        let m = super::parse_manifest_str(yaml).unwrap_or_else(|e| panic!("{e}"));
        let h = &m.hazards["occlusion"];
        let det = h.detection.as_ref().expect("detection");
        let src = det.source.as_ref().expect("source");
        assert_eq!(src.kind, crate::SourceKind::Derived);
        let rec = src.derived.as_ref().expect("record");
        assert_eq!(rec.by, "medical.occlusion");
        assert_eq!(rec.version, "0.1.0");
        assert_eq!(
            rec.inputs,
            vec![
                ("min_rate".to_string(), "1 mL/h".to_string()),
                ("alarm_threshold".to_string(), "300".to_string())
            ]
        );
        assert_eq!(rec.trace.len(), 2);
        assert!(
            m.bounds()
                .iter()
                .any(|(at, _)| at == "hazards.occlusion.fdti")
        );
        let r = &m.hazards["reach"];
        assert!(r.ftti.is_none());
        assert_eq!(
            r.deadline_by.as_ref().map(|c| c.to_string()).as_deref(),
            Some("machine.iso13855/safety_distance")
        );
        // A bare `source: derived` stays a kind without a record.
        let bare = super::parse_manifest_str(
            "hazards:\n  h:\n    monitors: [/p]\n    ftti: { duration: 1s, source: derived }\n    reaction: r\n",
        )
        .unwrap();
        let s = bare.hazards["h"]
            .ftti
            .as_ref()
            .unwrap()
            .source
            .as_ref()
            .unwrap();
        assert_eq!(s.kind, crate::SourceKind::Derived);
        assert!(s.derived.is_none());
    }

    #[test]
    fn a_malformed_derivation_or_hazard_interface_is_refused() {
        let hz = |extra: &str| {
            super::parse_manifest_str(&format!(
                "hazards:\n  h:\n    monitors: [/p]\n    ftti: 1s\n    reaction: r\n{extra}"
            ))
            .map(|_| ())
            .unwrap_err()
            .to_string()
        };
        let rec = |body: &str| {
            hz(&format!(
                "    fdti: {{ duration: 1s, source: {{ derived: {body} }} }}\n"
            ))
        };
        let e = rec("{ version: 1.0.0 }");
        assert!(
            e.contains("required: the extension that derived the value"),
            "{e}"
        );
        let e = rec("{ by: vehicle.braking }");
        assert!(e.contains("required: the extension's version"), "{e}");
        let e = rec("{ by: Vehicle-Braking, version: 1.0.0 }");
        assert!(e.contains("is not an extension name"), "{e}");
        let e = rec("{ by: vehicle.braking, version: 1.0 }");
        assert!(e.contains("is not a version"), "{e}");
        let e = rec("{ by: vehicle.braking, version: 1.0.0, sha256: abc }");
        assert!(e.contains("64 lowercase hex digits"), "{e}");
        let e = rec("{ by: vehicle.braking, version: 1.0.0, trace: [1] }");
        assert!(e.contains("a line of text"), "{e}");
        let e = rec("{ by: vehicle.braking, version: 1.0.0, from: x }");
        assert!(e.contains("unknown key"), "{e}");
        let e = hz("    deadline_by: safety_distance\n");
        assert!(e.contains("is not `<extension>/<check>`"), "{e}");
        let e = hz("    reaction_total: 1s\n");
        assert!(e.contains("Read-only: the consumer computes it"), "{e}");
    }

    /// Phase 93: `supervise:` beside `source:` in a budget's map form, the
    /// derived level, `allocated` and the map form of a timer's `rate`
    /// (`policy:` and a contract's `supervision:` are refused since
    /// v0.3.27).
    #[test]
    fn supervision_keys_parse_and_round_trip() {
        let yaml = "nodes:\n  n:\n    paths:\n      p:\n        trigger: { input: [a] }\n        output: [o]\n        max_latency:\n          duration: 149ms\n          source: { measured: { margin: 0.2, terms: { tick: { period: 100ms, max: 14.84ms }, work: { max: 25.04ms } } } }\n          supervise: { reaction: brake }\n      brake:\n        trigger: { input: [a] }\n        output: [o]\n        max_latency: { duration: 5ms, source: analysed, supervise: { enters: safe } }\n      q:\n        trigger: { input: [a] }\n        output: [o]\n        max_latency: { duration: 9ms, source: { measured: { max: 7ms, margin: 0.2 } } }\n      t:\n        trigger: { timer: { rate: { value: 10Hz, source: allocated } } }\n        output: [o]\n";
        let mut m = super::parse_manifest_str(yaml).unwrap_or_else(|e| panic!("{e}"));
        // Since v0.3.36 the mechanism is the platform file's (phase 107 C).
        let r = super::parse_realization_str(
            "nodes:\n  n:\n    supervise:\n      paths.p.max_latency: { mechanism: timer }\n      paths.brake.max_latency: { mechanism: executor }\n",
        )
        .unwrap();
        let rep = m.apply_realization(&r, &|_| None);
        assert!(rep.notes.is_empty(), "{:?}", rep.notes);
        for (old, needle) in [
            ("policy: { unsupervised_measured: error }\n", "--deny"),
            (
                "supervision: { tick: 1ms, switch: 0.05ms }\n",
                "platform file",
            ),
        ] {
            let e = super::parse_manifest_str(&format!("{old}{yaml}"))
                .unwrap_err()
                .to_string();
            assert!(e.contains("since v0.3.27") && e.contains(needle), "{e}");
        }
        let paths = &m.nodes["n"].paths;
        let p = paths["p"].max_latency.as_ref().unwrap();
        assert_eq!(
            p.supervise,
            Some(Supervision {
                reaction: SuperviseReaction::Reaction("brake".into()),
                mechanism: SuperviseMechanism::Timer,
                mechanism_from: Realized::Platform,
                observes: None,
                early: None,
                resume: None,
            })
        );
        assert_eq!(p.level(), Some(BudgetLevel::Supervised));
        let brake = paths["brake"].max_latency.as_ref().unwrap();
        assert_eq!(
            brake.supervise.as_ref().unwrap().reaction,
            SuperviseReaction::Enters("safe".into())
        );
        assert_eq!(brake.level(), Some(BudgetLevel::Bound));
        assert_eq!(
            paths["q"].max_latency.as_ref().unwrap().level(),
            Some(BudgetLevel::Unsupervised)
        );
        assert!(matches!(
            paths["t"].trigger,
            Some(Trigger::Timer { rate_hz, .. }) if rate_hz == 10.0
        ));
        let srcs = m.budget_sources();
        assert_eq!(
            srcs["nodes.n.paths.t.trigger.timer.rate"].kind,
            SourceKind::Allocated
        );
        assert_eq!(m.supervised().len(), 2);
        // Round trip: the serialized bound carries `supervise`, and the
        // serialized manifest parses back to the same supervision.
        let v = serde_json::to_value(p).unwrap();
        assert_eq!(v["supervise"]["reaction"], "brake");
        assert_eq!(v["supervise"]["mechanism"], "timer");
        let v = serde_json::to_value(brake).unwrap();
        assert_eq!(v["supervise"]["enters"], "safe");
        let back = serde_json::to_string(&m).unwrap();
        let back: serde_json::Value = serde_json::from_str(&back).unwrap();
        assert!(back.get("policy").is_none());
        // The bare rate stays a number and states no source.
        let m = super::parse_manifest_str(
            "nodes:\n  n:\n    paths:\n      t:\n        trigger: { timer: { rate: 10Hz } }\n        output: [o]\n",
        )
        .unwrap();
        assert_eq!(m.nodes["n"].paths["t"].timer_rate_source, None);
    }

    /// Phase 93: what the supervision keys refuse.
    #[test]
    fn supervision_keys_refuse_what_cannot_act() {
        let node = |extra: &str| {
            super::parse_manifest_str(&format!(
                "nodes:\n  n:\n    paths:\n      p:\n        trigger: {{ input: [a] }}\n        output: [o]\n{extra}"
            ))
            .map(|_| ())
            .map_err(|e| e.to_string())
        };
        for (extra, needle) in [
            (
                "        max_latency: { duration: 5ms, supervise: {} }\n",
                "required: what a miss starts",
            ),
            (
                "        max_latency: { duration: 5ms, supervise: { reaction: r, enters: m } }\n",
                "not both",
            ),
            (
                "        max_latency: { duration: 5ms, supervise: { reaction: r, within: 1ms } }\n",
                "unknown key",
            ),
            (
                "        max_latency: { duration: 5ms, supervise: r }\n",
                "supervise",
            ),
        ] {
            let e = node(extra).unwrap_err();
            assert!(e.contains(needle), "{extra}: {e}");
        }
        // `overrun` is the supervision's verdict, not a class to watch for.
        let e = super::parse_manifest_str("hazards:\n  h: { monitors: [/a], on: overrun }\n")
            .unwrap_err()
            .to_string();
        assert!(e.contains("supervise:"), "{e}");
        let e = super::parse_realization_str(
            "nodes:\n  n:\n    supervise:\n      paths.p.max_latency: { mechanism: thread }\n",
        )
        .unwrap_err()
        .to_string();
        assert!(e.contains("not a supervision mechanism"), "{e}");
        // A window is a least time.
        let e = super::parse_manifest_str(
            "modes:\n  m: { requires: [/a], dwell: { min: 10s, supervise: { reaction: r } } }\n",
        )
        .unwrap_err()
        .to_string();
        assert!(e.contains("least time"), "{e}");
        let e = super::parse_manifest_str(
            "nodes:\n  n:\n    paths:\n      t:\n        trigger: { timer: { rate: { source: allocated } } }\n",
        )
        .unwrap_err()
        .to_string();
        assert!(e.contains("value"), "{e}");
    }

    /// v0.1.62: `supervise:` on a settle supervises the whole settle, a
    /// derived profile's too, and only a settle's takes `observes`.
    #[test]
    fn a_settle_is_supervised_whole() {
        let m = super::parse_manifest_str(
            "nodes:\n  op:\n    paths:\n      operate:\n        trigger: { input: [a] }\n        output: [o]\n        safe_state:\n          emits: o\n          settle:\n            decel: d\n            jerk: j\n            response: { duration: 943ms, source: { measured: { max: 785.43ms, n: 3, margin: 0.2 } } }\n            supervise: { enters: emergency_stop, observes: { input: h/kinematic_state } }\n      lit:\n        trigger: { input: [a] }\n        output: [o]\n        safe_state: { emits: o, settle: { duration: 2s, supervise: { reaction: operate } } }\n",
        )
        .unwrap();
        let ss = m.nodes["op"].paths["operate"].safe_state.as_ref().unwrap();
        let sv = ss.settle_supervise.as_ref().unwrap();
        assert_eq!(
            sv.reaction,
            SuperviseReaction::Enters("emergency_stop".into())
        );
        assert_eq!(sv.mechanism_from, Realized::Unstated);
        assert_eq!(
            sv.observes.as_ref().map(|o| o.input.as_str()),
            Some("h/kinematic_state")
        );
        // The response stays a measured budget of its own; the supervision is
        // the settle's.
        assert!(ss.settle_response.as_ref().unwrap().supervise.is_none());
        // A written duration's supervision is the settle's too (v0.1.61 kept
        // it on the duration's bound).
        let lit = m.nodes["op"].paths["lit"].safe_state.as_ref().unwrap();
        assert!(lit.settle.as_ref().unwrap().supervise.is_none());
        assert!(lit.settle_supervise.as_ref().unwrap().observes.is_none());
        let keys: Vec<String> = m
            .supervised_settles()
            .into_iter()
            .map(|(k, _, _)| k)
            .collect();
        assert_eq!(
            keys,
            [
                "nodes.op.paths.lit.safe_state.settle",
                "nodes.op.paths.operate.safe_state.settle"
            ]
        );
        assert!(m.supervised().is_empty());
        let node = |extra: &str| {
            super::parse_manifest_str(&format!(
                "nodes:\n  n:\n    paths:\n      p:\n        trigger: {{ input: [a] }}\n        output: [o]\n{extra}"
            ))
            .map(|_| ())
            .map_err(|e| e.to_string())
        };
        for (extra, needle) in [
            (
                "        max_latency: { duration: 5ms, supervise: { reaction: r, observes: h/k } }\n",
                "only a settle's",
            ),
            (
                "        safe_state: { emits: o, settle: { decel: d, jerk: j, response: { duration: 9ms, supervise: { reaction: r, observes: h/k } } } }\n",
                "only a settle's",
            ),
            (
                "        safe_state: { emits: o, settle: { decel: d, jerk: j, supervise: { reaction: r, observes: { input: kinematic_state } } } }\n",
                "not `<node>/<subscriber>`",
            ),
        ] {
            let e = node(extra).unwrap_err();
            assert!(e.contains(needle), "{extra}: {e}");
        }
    }

    /// v0.3.2: any supervision takes `resume: { after }`, a count of
    /// periods or a duration; a bare number, zero periods and an unknown
    /// key are refused. The platform file's since v0.3.34 (in the contract
    /// refused since v0.3.36).
    #[test]
    fn a_supervision_takes_a_resume() {
        let sv = |after: &str| {
            super::parse_realization_str(&format!(
                "nodes:\n  op:\n    supervise:\n      paths.p.max_latency: {{ mechanism: timer, resume: {after} }}\n"
            ))
            .map(|r| r.nodes["op"].supervise["paths.p.max_latency"].clone())
        };
        assert_eq!(
            sv("{ after: 3 periods }").unwrap().resume,
            Some(Resume {
                after: ResumeAfter::Periods(3)
            })
        );
        match sv("{ after: 100ms }").unwrap().resume {
            Some(Resume {
                after: ResumeAfter::Duration(d),
            }) => {
                assert!((d.as_millis_f64() - 100.0).abs() < 1e-9)
            }
            other => panic!("{other:?}"),
        }
        for bad in [
            "{ after: 3 }",
            "{ after: 0 periods }",
            "{}",
            "{ after: 3 periods, x: 1 }",
            "3",
        ] {
            let e = sv(bad).expect_err(bad);
            assert!(e.to_string().contains("resume"), "{bad}: {e}");
        }
    }

    /// v0.3.1: a settle's supervision takes a response check, `early: {
    /// within, decrease }` (v0.3.25); both are required and carry units.
    /// The platform file's since v0.3.34 (in the contract refused since
    /// v0.3.36), folded onto the settle's supervision, which keeps
    /// `observes`.
    #[test]
    fn a_supervised_settle_takes_an_early_check() {
        use crate::types::EarlyCheck;
        let mut m = super::parse_manifest_str(
            "nodes:\n  op:\n    paths:\n      operate:\n        trigger: { input: [a] }\n        output: [o]\n        safe_state:\n          emits: o\n          settle:\n            decel: d\n            jerk: j\n            response: 319ms\n            supervise:\n              reaction: r\n              observes: { input: h/kinematic_state, reached: { field: twist.twist.linear.x, le: 0.01 } }\n",
        )
        .unwrap();
        let r = super::parse_realization_str(
            "nodes:\n  op:\n    supervise:\n      paths.operate.safe_state.settle: { mechanism: timer, early: { within: 1019ms, decrease: 0.54 km/h } }\n",
        )
        .unwrap();
        let rep = m.apply_realization(&r, &|_| None);
        assert!(rep.notes.is_empty(), "{:?}", rep.notes);
        let ss = m.nodes["op"].paths["operate"].safe_state.as_ref().unwrap();
        let sv = ss.settle_supervise.as_ref().unwrap();
        let early: &EarlyCheck = sv.early.as_ref().unwrap();
        assert!((early.within.as_millis_f64() - 1019.0).abs() < 1e-9);
        assert!((early.speed_mps().unwrap() - 0.15).abs() < 1e-12);
        assert_eq!(early.decrease_text, "0.54 km/h");
        let o = sv.observes.as_ref().unwrap();
        assert_eq!(o.input, "h/kinematic_state");
        assert_eq!(o.reached.as_ref().unwrap().field, "twist.twist.linear.x");
        assert!(m.deprecated_spellings.is_empty());
        let early = |e: &str| {
            super::parse_realization_str(&format!(
                "nodes:\n  op:\n    supervise:\n      paths.operate.safe_state.settle: {{ early: {e} }}\n"
            ))
            .map(|r| r.nodes["op"].supervise["paths.operate.safe_state.settle"].early.clone())
            .map_err(|e| e.to_string())
        };
        // A quantity of another dimension is a decrease too; it is just not a
        // speed.
        let e = early("{ within: 1s, decrease: 5 kPa }").unwrap().unwrap();
        assert!(e.speed_mps().is_none());
        assert!((e.decrease_si - 5000.0).abs() < 1e-9);
        for (bad, needle) in [
            ("{ decrease: 0.1 m/s }", "required"),
            ("{ within: 1s }", "required"),
            ("{ within: 1000, decrease: 0.1 m/s }", "no unit"),
            ("{ within: 1s, decrease: 0.1 }", "no unit"),
            ("{ within: 1s, decrease: -1 m/s }", "positive"),
            (
                "{ within: 1s, decrease: 1 m/s, drop: 1 m/s }",
                "refused since v0.3.27",
            ),
            ("{ within: 1s, decrease: 1 m/s, at: x }", "at"),
        ] {
            let e = early(bad).unwrap_err();
            assert!(e.contains(needle), "{bad}: {e}");
        }
        // Only a settle's supervision takes one.
        let mut m = super::parse_manifest_str(
            "nodes:\n  op:\n    paths:\n      p:\n        trigger: { input: [a] }\n        output: [o]\n        max_latency: { duration: 5ms, supervise: { reaction: r } }\n",
        )
        .unwrap();
        let r = super::parse_realization_str(
            "nodes:\n  op:\n    supervise:\n      paths.p.max_latency: { mechanism: timer, early: { within: 1s, decrease: 1 m/s } }\n",
        )
        .unwrap();
        let rep = m.apply_realization(&r, &|_| None);
        assert!(
            rep.notes
                .iter()
                .any(|n| matches!(n, crate::realization::RealizationNote::Unusable { .. })),
            "{:?}",
            rep.notes
        );
    }

    /// v0.3.27: the old spellings, `observes: <node>/<sub>` and
    /// `early.drop` (read for one release from v0.3.25), are refused, each
    /// naming its replacement (`early` itself is the platform file's).
    #[test]
    fn a_string_observes_and_drop_are_refused() {
        let settle = |sv: &str| {
            format!(
                "nodes:\n  op:\n    paths:\n      operate:\n        trigger: {{ input: [a] }}\n        output: [o]\n        safe_state: {{ emits: o, settle: {{ decel: d, jerk: j, supervise: {{ reaction: r, {sv} }} }} }}\n"
            )
        };
        let e = super::parse_manifest_str(&settle("observes: h/kinematic_state"))
            .unwrap_err()
            .to_string();
        assert!(
            e.contains("refused since v0.3.27")
                && e.contains("write `observes: { input: h/kinematic_state }`"),
            "{e}"
        );
        // `early.drop` is checked in the platform file's supervision, where
        // `early` lives since v0.3.34 (`s3_every_old_spelling_is_refused...`).
    }

    fn qos_err(qos: &str, args: &str) -> String {
        let yaml = format!("{args}topics:\n  /t:\n    type: T\n    qos: {{ {qos} }}\n");
        match parse_manifest_str(&yaml) {
            Err(e) => e.to_string(),
            Ok(_) => panic!("`{qos}` parsed"),
        }
    }

    #[test]
    fn a_qos_enum_typo_is_refused() {
        // Issue #0083: any string used to parse, and the match passed it.
        let e = qos_err("durability: transient-local", "");
        assert!(e.contains("topics./t.qos.durability"), "{e}");
        assert!(e.contains("`durability: transient-local`"), "{e}");
        assert!(
            e.contains("accepted: volatile, transient_local, system_default, best_available"),
            "{e}"
        );
        for (q, needle) in [
            ("reliability: reliabel", "reliable, best_effort"),
            ("history: keep_some", "keep_last, keep_all, system_default"),
            ("liveliness: manual_by_node", "automatic, manual_by_topic"),
        ] {
            let e = qos_err(q, "");
            assert!(e.contains(needle), "{q}: {e}");
        }
        // The ROS 2 defaults are values.
        let yaml = "topics:\n  /t:\n    type: T\n    qos: { reliability: system_default, durability: best_available, history: system_default, liveliness: best_available }\n";
        assert!(parse_manifest_str(yaml).is_ok());
    }

    #[test]
    fn a_qos_enum_reference_must_name_a_checked_arg() {
        // Anything but `$(var <arg>)` is refused.
        let e = qos_err("durability: $(param durability)", "");
        assert!(
            e.contains("is not evaluated") && e.contains("`$(var <arg>)`"),
            "{e}"
        );
        // The arg must be declared.
        let e = qos_err("durability: $(var d)", "");
        assert!(e.contains("not an arg of this contract"), "{e}");
        // A bool arg is never a QoS value.
        let e = qos_err("durability: $(var d)", "args:\n  d: { type: bool }\n");
        assert!(e.contains("`type: bool`"), "{e}");
        // Every choice must be a value of the field.
        let e = qos_err(
            "durability: $(var d)",
            "args:\n  d: { choices: [volatile, transient-local] }\n",
        );
        assert!(e.contains("choice `transient-local`"), "{e}");
        assert!(e.contains("topics./t.qos.durability"), "{e}");
        // On an endpoint, the path names the endpoint.
        let yaml = "nodes:\n  n:\n    sub:\n      s:\n        qos: { reliability: $(var r) }\n";
        let e = parse_manifest_str(yaml).unwrap_err().to_string();
        assert!(e.contains("nodes.n.sub.s.qos.reliability"), "{e}");
        // Choices from the set parse.
        let yaml = "args:\n  d: { choices: [volatile, transient_local] }\ntopics:\n  /t:\n    type: T\n    qos: { durability: $(var d) }\n";
        assert!(parse_manifest_str(yaml).is_ok());
    }

    /// play_launch phase 107 A4: `period:` is the timer at `1 / period`;
    /// both `rate` and `period` is refused; a `$(param)` period with no
    /// value yet leaves the trigger unknown, never guessed.
    #[test]
    fn a_timer_states_its_rate_or_its_period() {
        let m = parse_manifest_str(
            "nodes:\n  n:\n    paths:\n      p: { trigger: { timer: { period: 10ms } }, output: [b] }\n    pub:\n      b: {}\n",
        )
        .unwrap();
        assert_eq!(
            m.nodes["n"].paths["p"].trigger,
            Some(Trigger::Timer {
                rate_hz: 100.0,
                jitter: None
            })
        );
        assert!(m.deprecated_spellings.is_empty());
        let err = parse_manifest_str(
            "nodes:\n  n:\n    paths:\n      p: { trigger: { timer: { rate: 10Hz, period: 100ms } } }\n",
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("not both"), "{err}");
        let m = parse_manifest_str(
            "nodes:\n  n:\n    paths:\n      p: { trigger: { timer: { period: $(param period_s) s } } }\n",
        )
        .unwrap();
        let p = &m.nodes["n"].paths["p"];
        assert_eq!(p.trigger, None);
        assert_eq!(p.timer_rate_unread.as_deref(), Some("$(param period_s) s"));
    }

    /// play_launch phase 107 at R+1 and R+2 (v0.3.36, by decision, as S3):
    /// every old spelling is a parse error naming its replacement and
    /// `migrate`, which still rewrites each.
    #[test]
    fn phase_107_every_old_spelling_is_refused_naming_its_replacement() {
        let sub = |props: &str| format!("nodes:\n  n:\n    sub:\n      a: {props}\n");
        let path = |props: &str| {
            format!(
                "nodes:\n  n:\n    pub:\n      o: {{}}\n    paths:\n      p: {{ trigger: {{ timer: {{ rate: 10Hz{props} }} }}, output: [o] }}\n"
            )
        };
        let mode = |props: &str| {
            format!(
                "modes:\n  a: {{ fallback: [m, s] }}\n  m: {{ dwell: {{ min: 1s }}, {props} }}\n  s: {{}}\n"
            )
        };
        let settle = |props: &str| {
            format!(
                "nodes:\n  op:\n    pub:\n      cmd: {{}}\n    paths:\n      stop:\n        trigger: {{ timer: {{ rate: 10Hz }} }}\n        output: [cmd]\n        safe_state:\n          emits: cmd\n          settle: {{ duration: 2s, supervise: {{ reaction: stop{props} }} }}\n"
            )
        };
        let cases: Vec<(String, &str, &str)> = vec![
            ("acknowledged:\n  - { rule: r, at: p, reason: x }\n".into(), "acknowledged", "deviations"),
            (sub("{ state: true }"), "nodes.n.sub.a.state", "sampled: true"),
            (sub("{ on_violation: { reaction: r } }"), "nodes.n.sub.a.on_violation", "fault_reaction:"),
            (sub("{ min_interarrival: 5ms }"), "nodes.n.sub.a.min_interarrival", "arrival_curve"),
            (
                "nodes:\n  n:\n    srv:\n      s: { min_interarrival: 5ms }\n".into(),
                "nodes.n.srv.s.min_interarrival",
                "arrival_curve",
            ),
            (sub("{ budget: 2ms, budget_period: 100ms }"), "nodes.n.sub.a.budget", "reservations"),
            (sub("{ budget_period: 100ms }"), "nodes.n.sub.a.budget_period", "reservations"),
            (
                "nodes:\n  n:\n    srv:\n      s: { budget: 1ms, budget_period: 20ms }\n".into(),
                "nodes.n.srv.s.budget",
                "reservations",
            ),
            (path(", param: r"), "trigger.timer.param", "$(param <name>) Hz"),
            (path(", period_param: s"), "trigger.timer.period_param", "$(param <name>) s"),
            (
                "nodes:\n  n:\n    pub:\n      o: {}\n    paths:\n      p: { trigger: { timer: { rate: 10Hz } }, output: [o], miss: { tolerate: 1 / 5 } }\n".into(),
                "miss.tolerate",
                "max: N, in: W",
            ),
            (
                "nodes:\n  n:\n    pub:\n      o: {}\n    paths:\n      p: { trigger: { timer: { rate: 10Hz } }, output: [o], miss: { max: 1, in: 5, consecutive: 1 } }\n".into(),
                "miss.consecutive",
                "max_consecutive",
            ),
            (
                "nodes:\n  n:\n    pub:\n      o: {}\n    paths:\n      p: { trigger: { timer: { rate: 10Hz } }, output: [o], miss: { max: 1, in: 5, action: abort } }\n".into(),
                "miss.action",
                "deadline_policy",
            ),
            (
                "hazards:\n  h: { monitors: [/a], ftti: 1s, detection: 100ms, reaction: e }\n".into(),
                "hazards.h.detection",
                "fdti",
            ),
            (
                "independence:\n  - { of: [n, m], not_sharing: [process] }\n".into(),
                "not_sharing",
                "coupling_factors",
            ),
            (
                "modes:\n  m: { min_dwell: 2s }\n".into(),
                "modes.m.min_dwell",
                "dwell: { min, max, param, source }",
            ),
            (mode("exit: { holds: c, to: x }"), "modes.m.exit", "transitions"),
            (mode("advance: { holds: c }"), "modes.m.advance", "transitions"),
            (
                "modes:\n  m: { requires_lost: [c] }\n".into(),
                "modes.m.requires_lost",
                "{ lost: <capability> }",
            ),
            (
                sub("{ fault_reaction: { reaction: r, mechanism: diagnostics } }"),
                "fault_reaction.mechanism",
                "realization",
            ),
            (settle(", mechanism: timer"), "supervise.mechanism", "realization"),
            (
                settle(", early: { within: 1s, decrease: 1 m/s }"),
                "supervise.early",
                "platform file",
            ),
            (settle(", resume: { after: 1s }"), "supervise.resume", "platform file"),
        ];
        for (src, at, needle) in cases {
            let err = super::parse_manifest_str(&src).unwrap_err().to_string();
            assert!(err.contains(at), "{src}: {err}");
            assert!(err.contains("Refused since v0.3.36"), "{src}: {err}");
            assert!(err.contains(needle), "{src}: {err}");
            assert!(err.contains("migrate"), "{src}: {err}");
        }
    }

    /// play_launch phase 107 B: `arrival_curve:` holds `min_interarrival`,
    /// alone or beside a token bucket, on a subscriber and (alone) on a
    /// server; the old place is refused since v0.3.36.
    #[test]
    fn min_interarrival_is_part_of_the_arrival_curve() {
        let m = super::parse_manifest_str(
            "nodes:\n  n:\n    sub:\n      a: { arrival_curve: { min_interarrival: 50ms } }\n      b: { arrival_curve: { rate: 20Hz, burst: 2, min_interarrival: 10ms } }\n    srv:\n      s: { arrival_curve: { min_interarrival: 20ms } }\n",
        )
        .unwrap();
        let n = &m.nodes["n"];
        let ms = |d: Option<Duration>| d.map(|d| d.as_millis_f64());
        assert_eq!(ms(n.subscribers["a"].min_interarrival), Some(50.0));
        assert!(n.subscribers["a"].arrival_curve.is_none());
        assert_eq!(ms(n.subscribers["b"].min_interarrival), Some(10.0));
        assert_eq!(n.subscribers["b"].arrival_curve.unwrap().burst, 2);
        assert_eq!(ms(n.srv["s"].min_interarrival), Some(20.0));
        assert!(m.deprecated_spellings.is_empty());

        for (bad, needle) in [
            (
                "nodes:\n  n:\n    sub:\n      a: { min_interarrival: 5ms, arrival_curve: { min_interarrival: 5ms } }\n",
                "Refused since v0.3.36",
            ),
            (
                "nodes:\n  n:\n    sub:\n      a: { arrival_curve: {} }\n",
                "states nothing",
            ),
            (
                "nodes:\n  n:\n    srv:\n      s: { arrival_curve: { rate: 5Hz, burst: 1 } }\n",
                "a server's arrival curve is its `min_interarrival`",
            ),
            (
                "nodes:\n  n:\n    pub:\n      o: { arrival_curve: { min_interarrival: 5ms } }\n",
                "bounds the arrivals at an INPUT",
            ),
            (
                "nodes:\n  n:\n    sub:\n      a: { arrival_curve: { min_interarrival: 0ms } }\n",
                "must be a duration > 0",
            ),
        ] {
            let err = super::parse_manifest_str(bad).unwrap_err().to_string();
            assert!(err.contains(needle), "{bad}: {err}");
        }
    }

    /// play_launch phase 107 N1: a drop and a miss are `{ max, in,
    /// max_consecutive }`, and the form checks its window; the old keys
    /// are refused since v0.3.36.
    #[test]
    fn drop_and_miss_are_one_weakly_hard_shape() {
        let new = super::parse_manifest_str(
            "links:\n  l: { max_transport: 1ms, loss: { max: 5, in: 100 } }\nnodes:\n  n:\n    paths:\n      p:\n        trigger: { input: [a] }\n        output: [o]\n        miss: { max: 2, in: 100, max_consecutive: 1 }\n",
        )
        .unwrap();
        assert!(new.deprecated_spellings.is_empty());
        let at: Vec<_> = new.bounds().into_iter().map(|(k, _)| k).collect();
        assert_eq!(
            at,
            vec![
                "nodes.n.paths.p.miss.max",
                "nodes.n.paths.p.miss.max_consecutive",
                "links.l.loss.max",
            ]
        );
        for (bad, needle) in [
            (
                "links:\n  l: { max_transport: 1ms, loss: { max: 5 } }\n",
                "required beside `max`",
            ),
            (
                "links:\n  l: { max_transport: 1ms, loss: { in: 5 } }\n",
                "required beside `in`",
            ),
            (
                "links:\n  l: { max_transport: 1ms, loss: { max: 5, in: 0 } }\n",
                "must be >= 1",
            ),
            (
                "links:\n  l: { max_transport: 1ms, loss: { max: 6, in: 5 } }\n",
                "more than the 5 events",
            ),
        ] {
            let err = super::parse_manifest_str(bad).unwrap_err().to_string();
            assert!(err.contains(needle), "{bad}: {err}");
        }
    }

    /// play_launch phase 107 N2-N6: each new key reads (the old ones are
    /// refused since v0.3.36, `phase_107_every_old_spelling_is_refused...`).
    #[test]
    fn the_standard_names_read() {
        let m = super::parse_manifest_str(
            "deviations:\n  - { rule: r, at: p, reason: x }\nhazards:\n  h: { monitors: [/a], ftti: 1s, fdti: 100ms, reaction: e }\nindependence:\n  - { of: [n, m], coupling_factors: [process] }\nnodes:\n  n:\n    sub:\n      a: { sampled: true, fault_reaction: { on: [late], reaction: r } }\n    paths:\n      r:\n        trigger: { input: [a] }\n        output: [o]\n  m: {}\n",
        )
        .unwrap();
        assert!(m.deprecated_spellings.is_empty());
        assert_eq!(m.acknowledged.len(), 1);
        assert_eq!(m.independence.len(), 1);
        assert_eq!(m.hazards["h"].detection.ms(), Some(100.0));
        let a = &m.nodes["n"].subscribers["a"];
        assert_eq!(a.state, Some(true));
        assert!(a.on_violation.is_some());
    }
}
