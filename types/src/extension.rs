//! Extensions bundled with the checker (phase 91 E8), and the vehicle keys
//! that moved out of the core grammar into one of them.
//!
//! `hazards.<h>.entry_speed` and `settle: { decel, jerk }` were core keys
//! from v0.1.46 to v0.1.71, with the braking arithmetic in the consumer.
//! From v0.2.0 they are keys of the bundled `vehicle.braking` extension,
//! and the arithmetic is its rlx `derive settle.duration`. For one minor
//! release a contract may still write them without `use:`: the parser
//! collects them as extension keys ([`LEGACY_KEYS`]), and the consumer
//! loads `vehicle.braking` implicitly with a `deprecated-implicit-extension`
//! warning. The release after requires the `use:` line, which `migrate`
//! adds.

use crate::field_table::Context;

/// The extensions bundled with the checker: (file name, source). A
/// consumer offers each as a candidate for a `use:` entry, after any file
/// on disk of the same name and version.
///
/// Deprecated since v0.3.31 (play_launch phase 107 A3): no domain is
/// privileged by being compiled into the checker. A consumer that resolves a
/// `use:` entry to a bundled extension, because no file of that name and
/// version is beside the contract or in a package registered under
/// `rlm_extensions`, warns with [`bundled_deprecation`]. The list empties
/// in a later release; the file itself is unchanged (every `rlm.lock` pins
/// its hash).
pub const BUNDLED: [(&str, &str); 1] = [(
    "vehicle.braking.rlx",
    include_str!("../extensions/vehicle.braking.rlx"),
)];

/// The warning a consumer gives when it resolves `name` from [`BUNDLED`]
/// (play_launch phase 107 A3), under the rule id [`BUNDLED_RULE`]: it
/// names how to ship the file instead.
pub fn bundled_deprecation(name: &str) -> String {
    format!(
        "`{name}` was resolved from the checker's bundle, which is deprecated (rlm v0.3.31): \
         an extension is shipped as a file. Copy `{name}.rlx` into the `rlm/` directory beside \
         the contract, or install it to `share/<package>/rlm/` of a package that registers the \
         ament resource `rlm_extensions`; the file is the same, so `rlm.lock` does not change"
    )
}

/// The rule id of [`bundled_deprecation`]'s warning.
pub const BUNDLED_RULE: &str = "deprecated-bundled-extension";

/// The reference extensions (phase 91 E9): the worked examples of
/// `docs/design/extension-examples.md` as files, (file name, source). They
/// are not bundled: a contract that wants one ships a copy in its package's
/// `rlm/` directory. Each is marked illustrative in its header.
pub const REFERENCE: [(&str, &str); 6] = [
    (
        "iso13855.rlx",
        include_str!("../extensions/reference/iso13855.rlx"),
    ),
    (
        "occlusion.rlx",
        include_str!("../extensions/reference/occlusion.rlx"),
    ),
    (
        "descent.rlx",
        include_str!("../extensions/reference/descent.rlx"),
    ),
    ("ebd.rlx", include_str!("../extensions/reference/ebd.rlx")),
    ("pst.rlx", include_str!("../extensions/reference/pst.rlx")),
    (
        "protective_stop.rlx",
        include_str!("../extensions/reference/protective_stop.rlx"),
    ),
];

/// The bundled extension the legacy keys belong to.
pub const VEHICLE_BRAKING: &str = "vehicle.braking";

/// The keys a contract may write without `use:` for one release, each the
/// key of [`VEHICLE_BRAKING`] in that context.
pub const LEGACY_KEYS: [(Context, &str); 3] = [
    (Context::Hazard, "entry_speed"),
    (Context::Settle, "decel"),
    (Context::Settle, "jerk"),
];

/// Whether `key` (bare) is a legacy vehicle key of `context`.
pub fn is_legacy_key(context: Context, key: &str) -> bool {
    LEGACY_KEYS.iter().any(|(c, k)| *c == context && *k == key)
}
