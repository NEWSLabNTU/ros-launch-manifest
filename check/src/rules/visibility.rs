//! Rules on topic visibility (since v0.3.68, register K55,
//! `docs/design/visibility-and-exports.md`). The judgment is one function,
//! `ros_launch_manifest_types::visibility::findings`; each rule reports its
//! share of it.
//!
//! - `export-violated` (error): an endpoint outside a closed scope uses a
//!   topic, service or action declared inside it that the scope does not
//!   export on that side; or a `visibility: private` topic has an endpoint
//!   outside its declaring scope.
//! - `external-not-exported` (error): a topic marked `external:` inside a
//!   closed scope is not exported on the matching side, or is private.
//! - `visibility-and-exports` (error): a topic states `visibility` in a scope
//!   whose `exports:` already governs it.
//! - `closure-unknown` (warning): a non-public name in a scope whose names
//!   are not all resolved (`$(...)` left in a node, endpoint or key), so
//!   whether every endpoint lies inside cannot be said.
//! - `export-unused` (info): an include's export names nothing declared in
//!   it, or nothing outside it in this contract uses it on that side. The
//!   root's exports are not judged: its outside is other trees.
//!
//! One manifest, resolved against the root namespace `/`: a consumer that
//! merges a launch tree re-judges on its merged view.

use super::ValidationRule;
use crate::{CheckContext, check::Severity, graph::DataflowGraph};
use ros_launch_manifest_types::{Manifest, visibility::findings};

fn report(id: &str, severity: Severity, manifest: &Manifest, ctx: &mut CheckContext) {
    for f in findings(manifest).into_iter().filter(|f| f.rule == id) {
        ctx.emit(id, severity, &f.at, f.message);
    }
}

macro_rules! visibility_rule {
    ($name:ident, $id:literal, $sev:expr) => {
        pub struct $name;
        impl ValidationRule for $name {
            fn id(&self) -> &str {
                $id
            }
            fn check(&self, manifest: &Manifest, _graph: &DataflowGraph, ctx: &mut CheckContext) {
                report($id, $sev, manifest, ctx);
            }
        }
    };
}

visibility_rule!(ExportViolatedRule, "export-violated", Severity::Error);
visibility_rule!(
    ExternalNotExportedRule,
    "external-not-exported",
    Severity::Error
);
visibility_rule!(
    VisibilityAndExportsRule,
    "visibility-and-exports",
    Severity::Error
);
visibility_rule!(ClosureUnknownRule, "closure-unknown", Severity::Warning);
visibility_rule!(ExportUnusedRule, "export-unused", Severity::Info);
