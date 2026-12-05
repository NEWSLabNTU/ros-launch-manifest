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

/// The extension once bundled with the checker: (file name, source). Kept
/// as data (`migrate` reads its parameter keys, the tests check it), never
/// as a source a `use:` entry resolves to.
///
/// Deprecated in v0.3.31 and refused since v0.3.36 (play_launch phase 107
/// A3): no domain is privileged by being compiled into the checker. A
/// consumer that finds no file for a `use:` entry naming one of these, beside
/// the contract or in a package registered under `rlm_extensions`, refuses it
/// with [`bundled_refusal`]. The file itself is unchanged (every `rlm.lock`
/// pins its hash), so shipping a copy changes no lock.
pub const BUNDLED: [(&str, &str); 1] = [(
    "vehicle.braking.rlx",
    include_str!("../extensions/vehicle.braking.rlx"),
)];

/// The error a consumer gives when a `use:` entry would resolve only from
/// [`BUNDLED`] (play_launch phase 107 A3, refused since v0.3.36), under the
/// rule id [`BUNDLED_RULE`]: it names how to ship the file instead.
pub fn bundled_refusal(name: &str) -> String {
    format!(
        "`{name}` is not shipped beside the contract: since rlm v0.3.36 the checker resolves \
         no extension from its own bundle (deprecated in v0.3.31). Copy `{name}.rlx` into the \
         `rlm/` directory beside the contract (the file is the one the checker carried, so \
         `rlm.lock` does not change), or install it to `share/<package>/rlm/` of a package \
         that registers the ament resource `rlm_extensions`"
    )
}

/// The rule id of [`bundled_refusal`]'s error.
pub const BUNDLED_RULE: &str = "bundled-extension-refused";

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
