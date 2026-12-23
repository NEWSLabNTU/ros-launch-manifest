//! `$(var ...)` substitution engine for manifest args.
//!
//! Resolves `$(var name)` references in all string fields of a manifest
//! using a provided args map. Runs before static checks and namespace resolution.

use crate::types::ArgDecl;
use std::collections::{BTreeMap, HashMap};

/// Error during substitution.
#[derive(Debug, thiserror::Error)]
pub enum SubstError {
    #[error("unresolved variable: $(var {name}) — not in args")]
    Unresolved { name: String },
    #[error("required arg '{name}' has no default and was not provided")]
    RequiredArgMissing { name: String },
    #[error("arg '{name}' has invalid value '{value}' — expected one of {expected}")]
    InvalidArgValue {
        name: String,
        value: String,
        expected: String,
    },
    #[error("malformed substitution: {expr}")]
    Malformed { expr: String },
    /// Two keys of one section name the same entity once their `$(var …)`
    /// are substituted (since v0.3.59): `topics./a/$(var x)` with `x` = `b`
    /// beside `topics./a/b`.
    #[error(
        "at '{path}': the key `{written}` substitutes to '{key}', which another key of the section already names"
    )]
    DuplicateKey {
        path: String,
        written: String,
        key: String,
    },
    /// A QoS enum's `$(var <arg>)` evaluated to a value outside the field's
    /// ROS 2 set (issue #0083). `path` is the key's dotted contract path.
    #[error(
        "at '{path}': `{written}` evaluated to '{value}', which is not a ROS 2 {field} value; accepted: {allowed}"
    )]
    InvalidQosValue {
        path: String,
        field: &'static str,
        written: String,
        value: String,
        allowed: String,
    },
}

impl SubstError {
    /// The dotted contract path the error is at, when it names one.
    pub fn path(&self) -> Option<&str> {
        match self {
            SubstError::InvalidQosValue { path, .. } | SubstError::DuplicateKey { path, .. } => {
                Some(path)
            }
            _ => None,
        }
    }
}

/// Evaluate the QoS enum values of one block and test what they produced
/// against the field's set (issue #0083).
fn substitute_qos(
    qos: &mut Option<crate::types::QosDecl>,
    path: &str,
    args: &HashMap<String, String>,
) -> Result<(), SubstError> {
    let Some(q) = qos else { return Ok(()) };
    for f in crate::qos::QosField::ALL {
        let slot = f.get_mut(q);
        let Some(written) = slot.clone() else {
            continue;
        };
        if !written.contains("$(") {
            continue;
        }
        let value = substitute_str(&written, args)?;
        if !f.is_allowed(&value) {
            return Err(SubstError::InvalidQosValue {
                path: format!("{path}.{}", f.key()),
                field: f.key(),
                written,
                value,
                allowed: f.allowed_list(),
            });
        }
        *slot = Some(value);
    }
    Ok(())
}

/// Resolve manifest args from caller-provided scope args.
///
/// All manifest args are mandatory. Errors if any declared arg is missing
/// from `caller_args`. Validates values against type constraints (bool, choices).
/// Caller args not declared in the manifest are passed through.
pub fn resolve_args(
    manifest_args: &BTreeMap<String, ArgDecl>,
    caller_args: &HashMap<String, String>,
) -> Result<HashMap<String, String>, SubstError> {
    let mut resolved = HashMap::new();

    for (name, decl) in manifest_args {
        if let Some(value) = caller_args.get(name) {
            // Validate against type constraint
            if let Some(valid) = decl.valid_values()
                && !valid.contains(&value.as_str())
            {
                return Err(SubstError::InvalidArgValue {
                    name: name.clone(),
                    value: value.clone(),
                    expected: format!("{:?}", valid),
                });
            }
            resolved.insert(name.clone(), value.clone());
        } else {
            return Err(SubstError::RequiredArgMissing { name: name.clone() });
        }
    }

    // Also include caller args not declared in manifest (pass-through)
    for (name, value) in caller_args {
        if !resolved.contains_key(name) {
            resolved.insert(name.clone(), value.clone());
        }
    }

    Ok(resolved)
}

/// A launch-configuration name, as stock `launch` reads the argument of
/// `$(var …)` (`launch/frontend/grammar.lark`, `UNQUOTED_RSTRING`): one or
/// more characters, none of them a quote, `\`, `$`, `(` or `)`, nor
/// whitespace (stock's grammar excludes only the space; a name with a tab
/// in it is refused here). So `use-lidar`, `a.b` and `ns/x` are names.
/// One rule for every position a contract names one in (D10 of
/// docs/design/lexical.md): string substitution, a QoS value, a condition
/// and a value expression.
pub fn is_config_name(name: &str) -> bool {
    !name.is_empty()
        && !name
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '\'' | '"' | '\\' | '$' | '(' | ')'))
}

/// Replace all `$(var name)` in a string with values from the args map.
pub fn substitute_str(s: &str, args: &HashMap<String, String>) -> Result<String, SubstError> {
    let mut result = String::with_capacity(s.len());
    let mut remaining = s;

    while let Some(start) = remaining.find("$(var ") {
        result.push_str(&remaining[..start]);
        let after_prefix = &remaining[start + 6..]; // skip "$(var "
        let end = after_prefix
            .find(')')
            .ok_or_else(|| SubstError::Malformed {
                expr: remaining[start..].to_string(),
            })?;
        // Exactly `$(var <name>)`, as stock `launch` reads it (D10).
        let var_name = &after_prefix[..end];
        if !is_config_name(var_name) {
            return Err(SubstError::Malformed {
                expr: remaining[start..start + 6 + end + 1].to_string(),
            });
        }
        let value = args.get(var_name).ok_or_else(|| SubstError::Unresolved {
            name: var_name.to_string(),
        })?;
        result.push_str(value);
        remaining = &after_prefix[end + 1..];
    }

    result.push_str(remaining);
    Ok(result)
}

/// Substitute all `$(var ...)` in a Vec<String>.
pub fn substitute_vec(
    v: &[String],
    args: &HashMap<String, String>,
) -> Result<Vec<String>, SubstError> {
    v.iter().map(|s| substitute_str(s, args)).collect()
}

/// Substitute in `trigger: { input: [...] }`, as in the legacy `input:` it
/// replaces (phase 90 G3), so the two spellings resolve alike.
fn substitute_trigger(
    path: &mut crate::types::PathDecl,
    args: &HashMap<String, String>,
) -> Result<(), SubstError> {
    if let Some(crate::types::Trigger::Input(eps)) = &mut path.trigger {
        *eps = substitute_vec(eps, args)?;
    }
    Ok(())
}

/// Substitute all `$(var ...)` in an Option<String>.
pub fn substitute_opt(
    o: &Option<String>,
    args: &HashMap<String, String>,
) -> Result<Option<String>, SubstError> {
    match o {
        Some(s) => Ok(Some(substitute_str(s, args)?)),
        None => Ok(None),
    }
}

/// Re-key one section whose keys may hold `$(var …)` (since v0.3.59,
/// autoware-contract #83): a topic, service or action key is the entity's
/// name, which a launch file builds from its arguments as often as any other
/// string (`/sensing/camera/$(var camera)/camera_info`). Each renamed key's
/// recorded value paths (`<section>.<key>.…`) follow it. Two keys that
/// substitute to one name are an error: the section would silently keep one.
fn substitute_keys<T>(
    section: &str,
    map: &mut BTreeMap<String, T>,
    value_refs: &mut [crate::values::ValueRef],
    args: &HashMap<String, String>,
) -> Result<(), SubstError> {
    if !map.keys().any(|k| k.contains("$(")) {
        return Ok(());
    }
    let old = std::mem::take(map);
    let mut origin: HashMap<String, String> = HashMap::new();
    for (written, v) in old {
        let key = substitute_str(&written, args)?;
        if let Some(earlier) = origin.get(&key) {
            // Name the key that substituted: the literal one is the name.
            let written = if written.contains("$(") {
                written
            } else {
                earlier.clone()
            };
            return Err(SubstError::DuplicateKey {
                path: format!("{section}.{written}"),
                written,
                key,
            });
        }
        origin.insert(key.clone(), written.clone());
        if key != written {
            let from = format!("{section}.{written}.");
            let to = format!("{section}.{key}.");
            for r in value_refs.iter_mut() {
                if let Some(rest) = r.path.strip_prefix(&from) {
                    r.path = format!("{to}{rest}");
                }
            }
        }
        map.insert(key, v);
    }
    Ok(())
}

/// Substitute all `$(var ...)` references in a manifest's string fields.
///
/// This walks all topics, services, imports, exports, and endpoint references.
/// Since v0.3.59 it also substitutes the keys of `topics:`, `services:` and
/// `actions:` (an entity's name, [`substitute_keys`]) and the `at:` of
/// each deviation, which names such a key. Since v0.3.61 (design issue 62,
/// autoware-contract #29) it substitutes node keys too: a launch file
/// included N times names its node from an argument
/// (`topic_state_monitor_$(var node_name_suffix)`), and its one contract
/// names the node the same way. The key stays the node's name relative to
/// the scope; a value's `node` (the node a one-argument `$(param)` reads)
/// follows its key.
pub fn substitute_manifest(
    manifest: &crate::Manifest,
    args: &HashMap<String, String>,
) -> Result<crate::Manifest, SubstError> {
    let mut m = manifest.clone();
    let node_renames: Vec<(String, String)> = m
        .nodes
        .keys()
        .filter(|k| k.contains("$("))
        .map(|k| Ok((k.clone(), substitute_str(k, args)?)))
        .collect::<Result<_, SubstError>>()?;
    substitute_keys("nodes", &mut m.nodes, &mut m.value_refs, args)?;
    for r in m.value_refs.iter_mut() {
        if let Some(n) = r.node.as_mut()
            && let Some((_, key)) = node_renames.iter().find(|(w, _)| w == n)
        {
            *n = key.clone();
        }
    }
    substitute_keys("topics", &mut m.topics, &mut m.value_refs, args)?;
    substitute_keys("services", &mut m.services, &mut m.value_refs, args)?;
    substitute_keys("actions", &mut m.actions, &mut m.value_refs, args)?;
    for a in m.acknowledged.iter_mut() {
        a.at = substitute_str(&a.at, args)?;
    }

    // Nodes: conditions
    for (node_name, node) in m.nodes.iter_mut() {
        for (kind, eps) in [
            ("pub", &mut node.publishers),
            ("sub", &mut node.subscribers),
            ("cli", &mut node.cli),
        ] {
            for (e, props) in eps.iter_mut() {
                substitute_qos(
                    &mut props.qos,
                    &format!("nodes.{node_name}.{kind}.{e}.qos"),
                    args,
                )?;
                props.if_condition = substitute_opt(&props.if_condition, args)?;
                props.unless_condition = substitute_opt(&props.unless_condition, args)?;
            }
        }
        for props in node.srv.values_mut() {
            props.if_condition = substitute_opt(&props.if_condition, args)?;
            props.unless_condition = substitute_opt(&props.unless_condition, args)?;
        }
        node.if_condition = substitute_opt(&node.if_condition, args)?;
        node.unless_condition = substitute_opt(&node.unless_condition, args)?;
        // Node-level paths: conditions + fields
        for path in node.paths.values_mut() {
            path.if_condition = substitute_opt(&path.if_condition, args)?;
            path.unless_condition = substitute_opt(&path.unless_condition, args)?;
            path.output = substitute_vec(&path.output, args)?;
            substitute_trigger(path, args)?;
        }
    }

    // Topics: conditions + fields
    for (topic_name, topic) in m.topics.iter_mut() {
        substitute_qos(&mut topic.qos, &format!("topics.{topic_name}.qos"), args)?;
        topic.if_condition = substitute_opt(&topic.if_condition, args)?;
        topic.unless_condition = substitute_opt(&topic.unless_condition, args)?;
        topic.msg_type = substitute_str(&topic.msg_type, args)?;
        topic.publishers = substitute_vec(&topic.publishers, args)?;
        topic.subscribers = substitute_vec(&topic.subscribers, args)?;
    }

    // Services: conditions + fields
    for svc in m.services.values_mut() {
        svc.if_condition = substitute_opt(&svc.if_condition, args)?;
        svc.unless_condition = substitute_opt(&svc.unless_condition, args)?;
        svc.srv_type = substitute_str(&svc.srv_type, args)?;
        svc.server = substitute_vec(&svc.server, args)?;
        svc.client = substitute_vec(&svc.client, args)?;
    }

    // Actions: conditions + fields
    for act in m.actions.values_mut() {
        act.if_condition = substitute_opt(&act.if_condition, args)?;
        act.unless_condition = substitute_opt(&act.unless_condition, args)?;
        act.action_type = substitute_str(&act.action_type, args)?;
        act.server = substitute_vec(&act.server, args)?;
        act.client = substitute_vec(&act.client, args)?;
    }

    // Scope paths: conditions + fields
    for path in m.paths.values_mut() {
        path.if_condition = substitute_opt(&path.if_condition, args)?;
        path.unless_condition = substitute_opt(&path.unless_condition, args)?;
        path.output = substitute_vec(&path.output, args)?;
        substitute_trigger(path, args)?;
    }

    // Functions and modes (phase 75): guard members and the names a mode
    // references.
    for f in m.functions.values_mut() {
        f.group.members = substitute_vec(&f.group.members, args)?;
    }
    for mode in m.modes.values_mut() {
        mode.requires = substitute_vec(&mode.requires, args)?;
        mode.fallback = substitute_vec(&mode.fallback, args)?;
        mode.reaction = substitute_opt(&mode.reaction, args)?;
    }

    // Hazards: guard topics and the reaction path name
    for h in m.hazards.values_mut() {
        for g in &mut h.monitors {
            g.members = substitute_vec(&g.members, args)?;
        }
        h.reaction = substitute_opt(&h.reaction, args)?;
    }

    // Includes (since v0.3.66): an include's own condition, and an inline
    // include's body, which is a nested scope (`<group>`) reading the same
    // launch configurations. Both were left unsubstituted, so a
    // `$(var x)` there evaluated as the bare word, never `true`, and
    // `filter_manifest` dropped what it guarded in silence.
    for inc in m.includes.values_mut() {
        inc.if_condition = substitute_opt(&inc.if_condition, args)?;
        inc.unless_condition = substitute_opt(&inc.unless_condition, args)?;
        let crate::types::IncludeKind::Inline(inner) = &mut inc.kind;
        **inner = substitute_manifest(inner, args)?;
    }

    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_substitute_str_basic() {
        let args = HashMap::from([("name".into(), "hello".into())]);
        assert_eq!(substitute_str("$(var name)", &args).unwrap(), "hello");
        assert_eq!(
            substitute_str("prefix_$(var name)_suffix", &args).unwrap(),
            "prefix_hello_suffix"
        );
    }

    #[test]
    fn test_substitute_str_multiple() {
        let args = HashMap::from([("a".into(), "X".into()), ("b".into(), "Y".into())]);
        assert_eq!(substitute_str("$(var a)/$(var b)", &args).unwrap(), "X/Y");
    }

    #[test]
    fn test_substitute_str_no_vars() {
        let args = HashMap::new();
        assert_eq!(
            substitute_str("plain string", &args).unwrap(),
            "plain string"
        );
    }

    #[test]
    fn test_substitute_str_unresolved() {
        let args = HashMap::new();
        let err = substitute_str("$(var missing)", &args).unwrap_err();
        assert!(matches!(err, SubstError::Unresolved { .. }));
    }

    #[test]
    fn test_substitute_str_malformed() {
        let args = HashMap::new();
        let err = substitute_str("$(var unclosed", &args).unwrap_err();
        assert!(matches!(err, SubstError::Malformed { .. }));
    }

    #[test]
    fn test_resolve_args_all_present() {
        let manifest_args =
            BTreeMap::from([("a".into(), ArgDecl::String), ("b".into(), ArgDecl::String)]);
        let caller_args =
            HashMap::from([("a".into(), "val_a".into()), ("b".into(), "val_b".into())]);
        let resolved = resolve_args(&manifest_args, &caller_args).unwrap();
        assert_eq!(resolved["a"], "val_a");
        assert_eq!(resolved["b"], "val_b");
    }

    #[test]
    fn test_resolve_args_missing() {
        let manifest_args = BTreeMap::from([("req".into(), ArgDecl::String)]);
        let caller_args = HashMap::new();
        let err = resolve_args(&manifest_args, &caller_args).unwrap_err();
        assert!(matches!(err, SubstError::RequiredArgMissing { .. }));
    }

    #[test]
    fn test_resolve_args_passthrough() {
        let manifest_args = BTreeMap::new();
        let caller_args = HashMap::from([("extra".into(), "val".into())]);
        let resolved = resolve_args(&manifest_args, &caller_args).unwrap();
        assert_eq!(resolved["extra"], "val");
    }

    #[test]
    fn test_resolve_args_bool_valid() {
        let manifest_args = BTreeMap::from([("flag".into(), ArgDecl::Bool)]);
        let caller_args = HashMap::from([("flag".into(), "true".into())]);
        let resolved = resolve_args(&manifest_args, &caller_args).unwrap();
        assert_eq!(resolved["flag"], "true");
    }

    #[test]
    fn test_resolve_args_bool_invalid() {
        let manifest_args = BTreeMap::from([("flag".into(), ArgDecl::Bool)]);
        let caller_args = HashMap::from([("flag".into(), "yes".into())]);
        let err = resolve_args(&manifest_args, &caller_args).unwrap_err();
        assert!(matches!(err, SubstError::InvalidArgValue { .. }));
    }

    #[test]
    fn test_resolve_args_choices_valid() {
        let manifest_args = BTreeMap::from([(
            "mode".into(),
            ArgDecl::Choices(vec!["ndt".into(), "eagleye".into()]),
        )]);
        let caller_args = HashMap::from([("mode".into(), "ndt".into())]);
        let resolved = resolve_args(&manifest_args, &caller_args).unwrap();
        assert_eq!(resolved["mode"], "ndt");
    }

    #[test]
    fn test_resolve_args_choices_invalid() {
        let manifest_args = BTreeMap::from([(
            "mode".into(),
            ArgDecl::Choices(vec!["ndt".into(), "eagleye".into()]),
        )]);
        let caller_args = HashMap::from([("mode".into(), "gnss".into())]);
        let err = resolve_args(&manifest_args, &caller_args).unwrap_err();
        assert!(matches!(err, SubstError::InvalidArgValue { .. }));
    }

    /// autoware-contract #83 (since v0.3.59): a topic, service or action key
    /// is the entity's name and takes `$(var …)` like any other string; the
    /// renamed key keeps its value paths and its deviations.
    #[test]
    fn a_key_takes_a_var() {
        let yaml = r#"
args:
  camera: {}
nodes:
  fusion:
    sub: { info: { max_outage: $(var camera_ms) ms } }
    srv: { reset: {} }
topics:
  /sensing/camera/$(var camera)/camera_info:
    type: sensor_msgs/msg/CameraInfo
    sub: [fusion/info]
    external: { side: pub, source_latency: $(var camera_ms) ms }
services:
  /sensing/camera/$(var camera)/reset:
    type: std_srvs/srv/Trigger
    server: [fusion/reset]
deviations:
  - rule: dangling-entity
    at: topics./sensing/camera/$(var camera)/camera_info
    reason: why
"#;
        let m = crate::parse_manifest_str(yaml).unwrap();
        let args = HashMap::from([
            ("camera".to_string(), "traffic_light".to_string()),
            ("camera_ms".to_string(), "50".to_string()),
        ]);
        let s = substitute_manifest(&m, &args).unwrap();
        let key = "/sensing/camera/traffic_light/camera_info";
        assert!(s.topics.contains_key(key), "{:?}", s.topics.keys());
        assert!(
            s.services
                .contains_key("/sensing/camera/traffic_light/reset")
        );
        assert_eq!(s.acknowledged[0].at, format!("topics.{key}"));
        assert!(
            s.value_refs
                .iter()
                .any(|r| r.path == format!("topics.{key}.external.source_latency")),
            "{:?}",
            s.value_refs.iter().map(|r| &r.path).collect::<Vec<_>>()
        );
    }

    #[test]
    fn two_keys_that_substitute_to_one_name_are_refused() {
        let yaml = r#"
args:
  camera: {}
topics:
  /c/$(var camera):
    type: std_msgs/msg/Empty
    external: pub
  /c/front:
    type: std_msgs/msg/Empty
    external: pub
"#;
        let m = crate::parse_manifest_str(yaml).unwrap();
        let args = HashMap::from([("camera".to_string(), "front".to_string())]);
        let e = substitute_manifest(&m, &args).unwrap_err();
        assert!(matches!(e, SubstError::DuplicateKey { .. }), "{e}");
        assert_eq!(e.path(), Some("topics./c/$(var camera)"));
    }

    /// Design issue 62 (v0.3.61, autoware-contract #29): one contract for a
    /// launch file included N times names its node from the include's
    /// argument; the key, the values under it and the references follow.
    #[test]
    fn node_keys_take_var() {
        let yaml = r#"
args:
  suffix: {}
nodes:
  mon_$(var suffix):
    params:
      update_rate: { type: double }
    sub:
      monitored: { sampled: true }
    pub:
      diagnostics: {}
    paths:
      diag_update:
        trigger: { timer: { rate: $(param update_rate) Hz } }
        output: [diagnostics]
topics:
  /in/$(var suffix):
    type: std_msgs/msg/Empty
    sub: [mon_$(var suffix)/monitored]
    external: pub
deviations:
  - rule: dangling-entity
    at: nodes.mon_$(var suffix).sub.monitored
    reason: test
"#;
        let m = crate::parse_manifest_str(yaml).unwrap();
        let args = HashMap::from([("suffix".to_string(), "map".to_string())]);
        let s = substitute_manifest(&m, &args).unwrap();
        assert!(s.nodes.contains_key("mon_map"), "{:?}", s.nodes.keys());
        assert_eq!(s.topics["/in/map"].subscribers, vec!["mon_map/monitored"]);
        assert_eq!(s.acknowledged[0].at, "nodes.mon_map.sub.monitored");
        let rate = s
            .value_refs
            .iter()
            .find(|r| r.path.ends_with("rate_hz") || r.path.contains("trigger.timer"))
            .expect("the timer's rate is a value");
        assert!(rate.path.starts_with("nodes.mon_map."), "{}", rate.path);
        assert_eq!(rate.node.as_deref(), Some("mon_map"));
    }

    #[test]
    fn test_substitute_manifest_topics() {
        // Parse manifest with args (map form — keys only)
        let yaml = r#"
args:
  topic_name:

version: 1
nodes:
  planner:
    sub: [objects]
topics:
  objects:
    type: autoware_perception_msgs/msg/PredictedObjects
    sub: [planner/objects]
"#;
        let manifest = crate::parse_manifest_str(yaml).unwrap();
        assert_eq!(manifest.args.len(), 1);
        assert!(manifest.args.contains_key("topic_name"));

        // Parse with list form
        let yaml_list = r#"
args: [topic_name, other_arg]
version: 1
"#;
        let m2 = crate::parse_manifest_str(yaml_list).unwrap();
        assert_eq!(m2.args.len(), 2);
        assert!(m2.args.contains_key("topic_name"));
        assert!(m2.args.contains_key("other_arg"));

        // Substitution on a manifest with $(var ...) in fields
        let yaml_with_var = r#"
args:
  topic_name:

version: 1
topics:
  input:
    type: $(var topic_name)
    pub: []
    sub: []
"#;
        let m = crate::parse_manifest_str(yaml_with_var).unwrap();
        let args = HashMap::from([("topic_name".into(), "/resolved/topic".into())]);
        let substituted = substitute_manifest(&m, &args).unwrap();
        assert_eq!(substituted.topics["input"].msg_type, "/resolved/topic");
    }

    #[test]
    fn test_parse_typed_args() {
        let yaml = r#"
args:
  free_arg:
  bool_arg:
    type: bool
  enum_arg:
    choices: [ndt, eagleye, gnss]
version: 1
"#;
        let m = crate::parse_manifest_str(yaml).unwrap();
        assert_eq!(m.args.len(), 3);
        assert!(matches!(m.args["free_arg"], ArgDecl::String));
        assert!(matches!(m.args["bool_arg"], ArgDecl::Bool));
        match &m.args["enum_arg"] {
            ArgDecl::Choices(v) => assert_eq!(v, &vec!["ndt", "eagleye", "gnss"]),
            _ => panic!("expected Choices"),
        }
    }

    const QOS_VAR: &str = r#"
version: 1
args:
  operation_mode_durability:
    choices: [volatile, transient_local]
nodes:
  controller:
    sub:
      operation_mode:
        qos: { durability: $(var operation_mode_durability) }
  bridge:
    pub: [operation_mode]
topics:
  /system/operation_mode/state:
    type: T
    pub: [bridge/operation_mode]
    sub: [controller/operation_mode]
    qos: { durability: $(var operation_mode_durability), reliability: reliable }
"#;

    #[test]
    fn a_qos_var_is_evaluated_per_arg_value() {
        // Issue #0083: the reference reached the match as the literal
        // `$(var ...)` and passed.
        let m = crate::parse_manifest_str(QOS_VAR).unwrap();
        for value in ["volatile", "transient_local"] {
            let mut caller = HashMap::new();
            caller.insert("operation_mode_durability".to_string(), value.to_string());
            let args = resolve_args(&m.args, &caller).unwrap();
            let s = substitute_manifest(&m, &args).unwrap();
            let t = &s.topics["/system/operation_mode/state"];
            assert_eq!(t.qos.as_ref().unwrap().durability.as_deref(), Some(value));
            assert_eq!(
                t.qos.as_ref().unwrap().reliability.as_deref(),
                Some("reliable")
            );
            let ep = &s.nodes["controller"].subscribers["operation_mode"];
            assert_eq!(ep.qos.as_ref().unwrap().durability.as_deref(), Some(value));
        }
        // A value outside `choices:` is refused before substitution.
        let mut caller = HashMap::new();
        caller.insert(
            "operation_mode_durability".to_string(),
            "transient".to_string(),
        );
        assert!(matches!(
            resolve_args(&m.args, &caller),
            Err(SubstError::InvalidArgValue { .. })
        ));
    }

    #[test]
    fn a_free_string_qos_var_is_tested_once_evaluated() {
        let yaml = QOS_VAR.replace("    choices: [volatile, transient_local]\n", "");
        let m = crate::parse_manifest_str(&yaml).unwrap();
        let mut caller = HashMap::new();
        caller.insert(
            "operation_mode_durability".to_string(),
            "transient-local".to_string(),
        );
        let args = resolve_args(&m.args, &caller).unwrap();
        let e = substitute_manifest(&m, &args).unwrap_err();
        let msg = e.to_string();
        assert_eq!(
            e.path(),
            Some("nodes.controller.sub.operation_mode.qos.durability"),
            "{msg}"
        );
        assert!(msg.contains("'transient-local'"), "{msg}");
        assert!(msg.contains("$(var operation_mode_durability)"), "{msg}");
        assert!(
            msg.contains("accepted: volatile, transient_local, system_default, best_available"),
            "{msg}"
        );
    }
}
