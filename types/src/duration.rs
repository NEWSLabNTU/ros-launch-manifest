//! A duration that carries its unit in the value.
//!
//! Phase 59. `budget_us: 8` when the author meant 8 ms is off by three orders
//! of magnitude, it flows into a scheduling parameter the kernel admits or
//! rejects, and nothing in the schema can catch it — both are valid integers.
//! `budget: 8ms` makes that mistake unrepresentable rather than merely
//! discouraged.
//!
//! This is the same species of defect as a deadline used as a cost, or a
//! `SCHED_OTHER` task clamped into an RT band: in each case a WRONG value was
//! structurally representable. The fix is the same shape — make the type
//! refuse it.
//!
//! # Grammar
//!
//! A number, optional ASCII space, and a time unit of rlx's unit table:
//! `ns | us | ms | s | min | h` (`rlx::units::split_quantity`, the one
//! quantity grammar, D6 of docs/design/lexical.md). Decimals are accepted
//! (`1.5ms`), because forcing `1500us` is unit gymnastics that authors get
//! wrong in the other direction. Micro is `u`, as UCUM writes it; the micro
//! sign is refused with that hint.
//!
//! **A bare number is an error, not a default.** Guessing a unit reintroduces
//! exactly the ambiguity this type exists to remove, and it would guess wrong
//! silently — which is worse than the status quo, where at least the field
//! name says what was meant.
//!
//! # Representation
//!
//! Nanoseconds in an `i64`: exact for every value these schemas carry, unifies
//! the contract side's `f64` milliseconds with the platform side's `u64`
//! microseconds, and keeps arithmetic away from floats. ~292 years of range.

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use std::fmt;

/// A duration with an explicit unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Duration {
    nanos: i64,
}

/// Why a duration string could not be parsed. Each variant names what the
/// author should write instead — these reach a human editing a contract.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DurationParseError {
    #[error(
        "`{0}` has no unit — write it with one of ns, us, ms, s, min, h (for example `{0}ms`). \
         A bare number is rejected on purpose: guessing the unit is how a value ends up \
         1000x wrong"
    )]
    MissingUnit(String),
    #[error("`{0}` is not a number followed by a unit (expected e.g. `12ms`, `1.5s`, `800us`)")]
    Malformed(String),
    #[error("`{unit}` is not a duration unit — use ns, us, ms, s, min or h")]
    UnknownUnit { unit: String },
    #[error("`{text}`: {hint}")]
    NonAscii { text: String, hint: String },
    #[error("`{0}` does not fit in the supported range (about 292 years)")]
    OutOfRange(String),
}

const NS: i64 = 1;
const US: i64 = 1_000;
const MS: i64 = 1_000_000;
const S: i64 = 1_000_000_000;

impl Duration {
    pub const fn from_nanos(nanos: i64) -> Self {
        Self { nanos }
    }
    pub const fn as_nanos(self) -> i64 {
        self.nanos
    }
    /// Whole microseconds, for the platform boundary that still speaks them.
    pub fn as_micros(self) -> u64 {
        (self.nanos / 1_000).max(0) as u64
    }
    pub fn as_micros_f64(self) -> f64 {
        self.nanos as f64 / US as f64
    }
    pub fn as_millis_f64(self) -> f64 {
        self.nanos as f64 / MS as f64
    }
    pub fn as_secs_f64(self) -> f64 {
        self.nanos as f64 / S as f64
    }

    /// Build from milliseconds, for migrating call sites that held `f64` ms.
    pub fn from_millis_f64(ms: f64) -> Self {
        Self {
            nanos: (ms * MS as f64).round() as i64,
        }
    }
    /// Build from microseconds, for the platform side's `u64` us.
    pub fn from_micros(us: i64) -> Self {
        Self {
            nanos: us.saturating_mul(US),
        }
    }

    /// Canonical text: the COARSEST unit that keeps the value an integer.
    ///
    /// `12ms` not `12000us`, `1500us` not `1.5ms`. Two reasons: a
    /// `system_model.yaml` re-emitted from an unchanged input must diff
    /// empty, which a float cannot guarantee; and no float should reach a
    /// scheduling parameter, where rounding is a real error rather than a
    /// display concern.
    pub fn canonical(self) -> String {
        let n = self.nanos;
        if n == 0 {
            return "0s".to_string();
        }
        for (div, suffix) in [(S, "s"), (MS, "ms"), (US, "us")] {
            if n % div == 0 {
                return format!("{}{}", n / div, suffix);
            }
        }
        format!("{n}ns")
    }
}

impl std::str::FromStr for Duration {
    type Err = DurationParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        use rlx::units::QuantityError;
        let t = s.trim();
        let (value, unit) = rlx::units::split_quantity(t).map_err(|e| match e {
            QuantityError::NoUnit => DurationParseError::MissingUnit(t.to_string()),
            QuantityError::NonAscii(c) => DurationParseError::NonAscii {
                text: t.to_string(),
                hint: rlx::units::non_ascii_hint(c),
            },
            QuantityError::BadUnit(unit) => DurationParseError::UnknownUnit { unit },
            QuantityError::NoNumber => DurationParseError::Malformed(s.to_string()),
        })?;
        // The time symbols of rlx's table, each an exact number of
        // nanoseconds.
        let scale = match unit {
            "ns" => NS,
            "us" => US,
            "ms" => MS,
            "s" => S,
            "min" => 60 * S,
            "h" => 3600 * S,
            other => {
                return Err(DurationParseError::UnknownUnit {
                    unit: other.to_string(),
                });
            }
        };
        let nanos = value * scale as f64;
        if !nanos.is_finite() || nanos.abs() >= i64::MAX as f64 {
            return Err(DurationParseError::OutOfRange(s.to_string()));
        }
        Ok(Self {
            nanos: nanos.round() as i64,
        })
    }
}

impl fmt::Display for Duration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.canonical())
    }
}

impl Serialize for Duration {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.canonical())
    }
}

impl<'de> Deserialize<'de> for Duration {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl de::Visitor<'_> for V {
            type Value = Duration;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a duration with a unit, e.g. `12ms`, `800us`, `1.5s`")
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Duration, E> {
                v.parse().map_err(E::custom)
            }
            // A YAML scalar without quotes still arrives as a string when it
            // has a unit suffix. A NUMBER arriving here means the author wrote
            // a bare value, which is the mistake this type exists to catch.
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Duration, E> {
                Err(E::custom(DurationParseError::MissingUnit(v.to_string())))
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Duration, E> {
                Err(E::custom(DurationParseError::MissingUnit(v.to_string())))
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Duration, E> {
                Err(E::custom(DurationParseError::MissingUnit(v.to_string())))
            }
        }
        d.deserialize_any(V)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_every_unit_in_the_grammar() {
        for (text, nanos) in [
            ("5ns", 5),
            ("800us", 800_000),
            ("12ms", 12_000_000),
            ("1.5s", 1_500_000_000),
            ("1.5ms", 1_500_000),
        ] {
            assert_eq!(
                text.parse::<Duration>().unwrap().as_nanos(),
                nanos,
                "{text}"
            );
        }
    }

    /// The whole point of the phase. A bare number must not parse — not to
    /// milliseconds, not to anything.
    #[test]
    fn a_bare_number_is_rejected_not_guessed() {
        let err = "8".parse::<Duration>().unwrap_err();
        assert!(matches!(err, DurationParseError::MissingUnit(_)), "{err:?}");
        // And the message tells the author what to write.
        assert!(err.to_string().contains("8ms"), "{err}");
        assert!(err.to_string().contains("1000x"), "{err}");
    }

    #[test]
    fn an_unknown_unit_names_the_ones_that_work() {
        let err = "12d".parse::<Duration>().unwrap_err();
        assert!(err.to_string().contains("ns, us, ms, s, min or h"), "{err}");
    }

    /// D6: one number and one unit grammar for every quantity.
    #[test]
    fn the_quantity_grammar_is_the_one_every_key_reads() {
        for (text, nanos) in [
            ("1e3ms", 1_000_000_000),
            (".5ms", 500_000),
            ("5.ms", 5_000_000),
            ("+5 ms", 5_000_000),
            ("2min", 120_000_000_000),
            ("1h", 3_600_000_000_000),
            ("2.5E-3 s", 2_500_000),
        ] {
            assert_eq!(
                text.parse::<Duration>().unwrap().as_nanos(),
                nanos,
                "{text}"
            );
        }
        for bad in ["5\u{00A0}ms", "5µs", "5μs", "5 m s", "."] {
            assert!(bad.parse::<Duration>().is_err(), "{bad}");
        }
        let err = "800µs".parse::<Duration>().unwrap_err().to_string();
        assert!(err.contains("`us`"), "{err}");
    }

    /// Canonical form is the COARSEST unit that stays integral, so a
    /// round-trip of an unchanged file diffs empty.
    #[test]
    fn canonical_form_is_stable_and_integral() {
        for (text, canon) in [
            ("12ms", "12ms"),
            ("12000us", "12ms"),
            ("1.5ms", "1500us"),
            ("1500000ns", "1500us"),
            ("2s", "2s"),
            ("0ms", "0s"),
        ] {
            let d: Duration = text.parse().unwrap();
            assert_eq!(d.canonical(), canon, "{text}");
            // And canonical text must itself re-parse to the same value.
            assert_eq!(canon.parse::<Duration>().unwrap(), d, "{canon} round-trip");
        }
    }

    #[test]
    fn serde_round_trips_through_the_canonical_string() {
        let d: Duration = "1.5ms".parse().unwrap();
        let json = serde_json::to_string(&d).unwrap();
        assert_eq!(json, "\"1500us\"");
        assert_eq!(serde_json::from_str::<Duration>(&json).unwrap(), d);
    }

    /// A bare number in a document is the 1000x error. serde must refuse it
    /// with a message an author can act on, not coerce it.
    #[test]
    fn serde_refuses_a_bare_number_in_a_document() {
        let err = serde_json::from_str::<Duration>("8")
            .unwrap_err()
            .to_string();
        assert!(err.contains("no unit"), "{err}");
    }

    #[test]
    fn conversions_match_the_units_they_replace() {
        let d: Duration = "12ms".parse().unwrap();
        assert_eq!(d.as_millis_f64(), 12.0);
        assert_eq!(d.as_micros_f64(), 12_000.0);
        assert_eq!(Duration::from_millis_f64(12.0), d);
        assert_eq!(Duration::from_micros(12_000), d);
    }
}

#[cfg(test)]
mod sunset_tests {
    use super::*;

    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Holder {
        #[serde(default)]
        budget: Option<Duration>,
    }

    /// Phase 63 W6 (v0.3.0): the `_us`/`_ms` aliases and the bare-number
    /// leniency are gone from every serde path. A bare number asks for a
    /// unit, and a legacy spelling is an unknown field.
    #[test]
    fn a_bare_number_and_a_legacy_spelling_are_refused() {
        let ok: Holder = serde_json::from_str(r#"{"budget":"8ms"}"#).unwrap();
        assert_eq!(ok.budget.unwrap().as_micros(), 8_000);
        let bare = serde_json::from_str::<Holder>(r#"{"budget":8000}"#)
            .err()
            .expect("a bare number is refused")
            .to_string();
        assert!(bare.contains("unit"), "{bare}");
        let old = serde_json::from_str::<Holder>(r#"{"budget_us":"8ms"}"#)
            .err()
            .expect("a legacy spelling is refused")
            .to_string();
        assert!(old.contains("budget_us"), "{old}");
    }
}

#[cfg(test)]
mod emission_tests {
    use crate::parse_manifest_str;

    /// Phase 63 W3 made both spellings emit identical bytes so that a file
    /// could be migrated by re-emitting it. Phase 70 finished the migration:
    /// the `_ms` spelling no longer parses, and what a contract carries is
    /// always the canonical form, so what is emitted is too.
    #[test]
    fn the_canonical_spelling_is_what_is_emitted() {
        let m = parse_manifest_str(
            "nodes:\n  a:\n    paths:\n      main:\n        max_latency: 12ms\n",
        )
        .unwrap();
        let out = serde_json::to_string(&m).expect("serialize");
        assert!(out.contains("\"max_latency\":\"12ms\""), "{out}");
        assert!(!out.contains("max_latency_ms"), "{out}");
    }
}
