//! L1 conformance (contract-semantics stage F1): every small language the
//! contract grammar accepts inside a YAML scalar, fuzzed against the
//! normative grammar in `docs/design/lexical.md`.
//!
//! Each language has three parts here, all written from that document and
//! not from the parser:
//!
//! - a generator that walks the EBNF and produces valid strings together
//!   with the value or structure they must parse to;
//! - a reference recognizer for the EBNF, which classifies any string;
//! - near-misses: each valid string mutated a few characters at a time
//!   over an alphabet chosen to hit the language's edges.
//!
//! The assertion is that the real parser accepts exactly what the
//! recognizer accepts, with the same value. A parser behaviour that
//! `lexical.md` lists under "Disagreements" is an expected deviation: it is
//! named, counted, and must still be observed (a seed case per deviation
//! guarantees it), so fixing the parser fails this test until the deviation
//! is removed from here and from the document.
//!
//! Deterministic: a fixed seed per language.

use ros_launch_manifest_types::{
    CompareOp, DropCount, PredicateValue, VersionReq, duration::Duration, evaluate_condition,
    parse::parse_grammar_version, parse_manifest_str, substitute_str, values,
};
use std::{
    cell::Cell,
    collections::{BTreeMap, HashMap},
    panic::{self, AssertUnwindSafe},
    sync::Once,
};

// ---------------------------------------------------------------------------
// Harness
// ---------------------------------------------------------------------------

/// xorshift64*: small, deterministic, good enough to walk a grammar.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed.max(1))
    }
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    /// True with probability `num / den`.
    fn chance(&mut self, num: usize, den: usize) -> bool {
        self.below(den) < num
    }
    fn pick<'a, T>(&mut self, xs: &'a [T]) -> &'a T {
        &xs[self.below(xs.len())]
    }
    fn digits(&mut self, min: usize, max: usize) -> String {
        let n = min + self.below(max - min + 1);
        (0..n)
            .map(|_| char::from(b'0' + self.below(10) as u8))
            .collect()
    }
}

/// A near-miss: one to three edits (delete, insert, replace, swap, or
/// duplicate a short span) over `alphabet`.
fn mutate(rng: &mut Rng, s: &str, alphabet: &[char]) -> String {
    let mut c: Vec<char> = s.chars().collect();
    for _ in 0..1 + rng.below(3) {
        match rng.below(5) {
            0 if !c.is_empty() => {
                let i = rng.below(c.len());
                c.remove(i);
            }
            1 => {
                let i = rng.below(c.len() + 1);
                c.insert(i, *rng.pick(alphabet));
            }
            2 if !c.is_empty() => {
                let i = rng.below(c.len());
                c[i] = *rng.pick(alphabet);
            }
            3 if c.len() > 1 => {
                let i = rng.below(c.len() - 1);
                c.swap(i, i + 1);
            }
            _ if !c.is_empty() => {
                let i = rng.below(c.len());
                let j = i + 1 + rng.below((c.len() - i).min(4));
                let span: Vec<char> = c[i..j].to_vec();
                let k = rng.below(c.len() + 1);
                for (o, ch) in span.into_iter().enumerate() {
                    c.insert(k + o, ch);
                }
            }
            _ => c.push(*rng.pick(alphabet)),
        }
    }
    c.into_iter().collect()
}

thread_local! {
    static QUIET: Cell<bool> = const { Cell::new(false) };
}

/// Run `f`, turning a panic into `Err(message)`. The panic hook stays
/// silent only inside, so a failing assertion elsewhere still prints.
fn guarded<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let prev = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            if !QUIET.with(Cell::get) {
                prev(info)
            }
        }));
    });
    QUIET.with(|q| q.set(true));
    let r = panic::catch_unwind(AssertUnwindSafe(f));
    QUIET.with(|q| q.set(false));
    r.map_err(|e| {
        e.downcast_ref::<String>()
            .cloned()
            .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_else(|| "panic".to_string())
    })
}

/// What the real parser did with one input.
#[derive(Debug, Clone, PartialEq)]
enum Got<T> {
    Accepted(T),
    Refused,
    Panicked(String),
}

/// One language's tally.
struct Tally {
    lang: &'static str,
    cases: usize,
    accepted: usize,
    deviations: BTreeMap<&'static str, usize>,
    failures: Vec<String>,
}

impl Tally {
    fn new(lang: &'static str) -> Self {
        Tally {
            lang,
            cases: 0,
            accepted: 0,
            deviations: BTreeMap::new(),
            failures: Vec::new(),
        }
    }

    /// Compare the parser with the grammar on `input`. `deviation` names
    /// the recorded disagreement (lexical.md) that explains a difference,
    /// if any does.
    fn check<T: PartialEq + std::fmt::Debug>(
        &mut self,
        input: &str,
        want: Option<T>,
        got: Got<T>,
        deviation: impl FnOnce(&Option<T>, &Got<T>) -> Option<&'static str>,
    ) {
        self.cases += 1;
        let agree = match (&want, &got) {
            (Some(w), Got::Accepted(g)) => w == g,
            (None, Got::Refused) => true,
            _ => false,
        };
        if matches!(got, Got::Accepted(_)) {
            self.accepted += 1;
        }
        if agree {
            return;
        }
        match deviation(&want, &got) {
            Some(d) => *self.deviations.entry(d).or_default() += 1,
            None => {
                if self.failures.len() < 25 {
                    self.failures
                        .push(format!("{input:?}: grammar {want:?}, parser {got:?}",));
                }
            }
        }
    }

    /// Every failure is a disagreement nobody recorded; every expected
    /// deviation must still happen.
    fn finish(self, expected: &[&str]) {
        eprintln!(
            "{}: {} cases, {} accepted, deviations {:?}",
            self.lang, self.cases, self.accepted, self.deviations
        );
        assert!(
            self.failures.is_empty(),
            "{}: the parser and lexical.md disagree:\n  {}",
            self.lang,
            self.failures.join("\n  ")
        );
        for d in expected {
            assert!(
                self.deviations.contains_key(d),
                "{}: deviation {d} is no longer observed; the parser may have been fixed. \
                 Remove it from lexical.md's Disagreements and from this test",
                self.lang
            );
        }
        for d in self.deviations.keys() {
            assert!(
                expected.contains(d),
                "{}: unexpected deviation {d}",
                self.lang
            );
        }
        assert!(self.accepted > 0, "{}: nothing was accepted", self.lang);
    }
}

/// Unicode White_Space, the `ows` of lexical.md where Rust's `trim` applies.
fn uws(c: char) -> bool {
    c.is_whitespace()
}

const CASES: usize = 3000;
const MUTANTS: usize = 3;

// ---------------------------------------------------------------------------
// Shared lexical pieces (lexical.md section 2)
// ---------------------------------------------------------------------------

/// `decimal = digit {digit} ["." {digit}] | "." digit {digit}` at `i`,
/// optionally preceded by a sign and followed by an exponent. Returns the
/// end index, or `None` when no number starts here.
fn scan_number(b: &[char], mut i: usize, sign: bool, exponent: bool) -> Option<usize> {
    if sign && i < b.len() && (b[i] == '+' || b[i] == '-') {
        i += 1;
    }
    let int0 = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let int = i - int0;
    let mut frac = 0;
    if i < b.len() && b[i] == '.' {
        i += 1;
        let f0 = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        frac = i - f0;
    }
    if int == 0 && frac == 0 {
        return None;
    }
    if exponent && i < b.len() && (b[i] == 'e' || b[i] == 'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == '+' || b[j] == '-') {
            j += 1;
        }
        let d0 = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j > d0 {
            i = j;
        }
    }
    Some(i)
}

fn gen_decimal(rng: &mut Rng) -> String {
    match rng.below(5) {
        0 => format!("{}.{}", rng.digits(1, 3), rng.digits(0, 3)),
        1 => format!(".{}", rng.digits(1, 3)),
        _ => rng.digits(1, 4),
    }
}

const WS: &[&str] = &["", "", "", " ", "  ", "\t", "\u{a0}"];

// ---------------------------------------------------------------------------
// 3.1 Duration literal
// ---------------------------------------------------------------------------

const DUR_UNITS: &[(&str, f64)] = &[
    ("ns", 1.0),
    ("us", 1e3),
    ("ms", 1e6),
    ("s", 1e9),
    ("min", 60e9),
    ("h", 3600e9),
];

/// Section 2.3's literal quantity: `ows [sign] number {aws} unit ows`,
/// ASCII inside the surrounding whitespace. The number and the unit.
fn quantity_ref(s: &str) -> Option<(f64, String)> {
    let t = s.trim_matches(uws);
    if !t.is_ascii() {
        return None;
    }
    let b: Vec<char> = t.chars().collect();
    let end = scan_number(&b, 0, true, true)?;
    let num: String = b[..end].iter().collect();
    let rest: String = b[end..].iter().collect();
    let unit = rest.trim_start_matches(|c: char| c.is_ascii_whitespace());
    Some((num.parse::<f64>().ok()?, unit.to_string()))
}

fn dur_ref(s: &str) -> Option<i64> {
    let (num, unit) = quantity_ref(s)?;
    let scale = DUR_UNITS.iter().find(|(u, _)| *u == unit)?.1;
    let v = num * scale;
    (v.is_finite() && v.abs() < i64::MAX as f64).then(|| v.round() as i64)
}

#[test]
fn duration_literal() {
    let mut rng = Rng::new(0xD0D0);
    let mut t = Tally::new("duration");
    let alphabet = [
        '0', '5', '.', '+', '-', 'e', 'E', ' ', '\t', '\u{a0}', '\u{b5}', 'm', 's', 'n', 'u', 'H',
        'z', 'x', '/', '_', 'i', 'h',
    ];
    let parse = |s: &str| match guarded(|| s.parse::<Duration>()) {
        Ok(Ok(d)) => Got::Accepted(d.as_nanos()),
        Ok(Err(_)) => Got::Refused,
        Err(p) => Got::Panicked(p),
    };
    let seeds = [
        "99999999999s",
        "-5ms",
        "+.5ms",
        "5.ms",
        "1e3ms",
        " 5 ms ",
        "5 m s",
        "5\u{a0}ms",
        "800\u{b5}s",
        "2min",
        ".5h",
    ];
    for s in seeds {
        t.check(s, dur_ref(s), parse(s), |_, _| None);
    }
    for _ in 0..CASES {
        let s = format!(
            "{}{}{}{}{}{}",
            rng.pick(WS),
            rng.pick(&["", "", "+", "-"]),
            gen_decimal(&mut rng),
            rng.pick(WS_ASCII),
            rng.pick(DUR_UNITS).0,
            rng.pick(WS),
        );
        let want = dur_ref(&s);
        assert!(want.is_some(), "generator left the grammar: {s:?}");
        t.check(&s, want, parse(&s), |_, _| None);
        for _ in 0..MUTANTS {
            let m = mutate(&mut rng, &s, &alphabet);
            t.check(&m, dur_ref(&m), parse(&m), |_, _| None);
        }
    }
    t.finish(&[]);
}

// ---------------------------------------------------------------------------
// 3.2 Rate literal
// ---------------------------------------------------------------------------

/// A rate key's literal, through the real path (`topics.<t>.rate`).
fn parse_rate(s: &str) -> Got<f64> {
    let y = format!(
        "topics:\n  t:\n    type: std_msgs/msg/String\n    rate: '{}'\n",
        s.replace('\'', "''")
    );
    match guarded(|| parse_manifest_str(&y).map(|m| m.topics["t"].rate_hz)) {
        Ok(Ok(Some(v))) => Got::Accepted(v),
        Ok(Ok(None)) => Got::Panicked("rate parsed to absent".into()),
        Ok(Err(_)) => Got::Refused,
        Err(p) => Got::Panicked(p),
    }
}

fn rate_ref(s: &str) -> Option<f64> {
    let (num, unit) = quantity_ref(s)?;
    let scale = match unit.as_str() {
        "Hz" => 1.0,
        "kHz" => 1e3,
        _ => return None,
    };
    Some(num * scale).filter(|v| v.is_finite())
}

/// A rate key's range (D7, fixed): positive, as through a reference.
fn rate_in_range(s: &str) -> Option<f64> {
    rate_ref(s).filter(|v| *v > 0.0)
}

#[test]
fn rate_literal() {
    let mut rng = Rng::new(0x4A7E);
    let mut t = Tally::new("rate");
    let alphabet = [
        '0', '7', '.', '+', '-', 'e', 'E', ' ', '\t', '\u{a0}', '\u{b5}', 'H', 'z', 'k', 'h', 'i',
        'n', 'f', 'a', 'N', 's', '/',
    ];
    let seeds = [
        "5\u{a0}Hz",
        "5\u{b5}Hz",
        "\u{a0}5Hz\u{a0}",
        "1e999 Hz",
        "infinity Hz",
        "inf Hz",
        "NaN kHz",
        "1e3Hz",
        "1.e2 Hz",
        "-5Hz",
        "5 hz",
        "Hz",
    ];
    for s in seeds {
        t.check(s, rate_in_range(s), parse_rate(s), |_, _| None);
    }
    for _ in 0..CASES / 3 {
        let exp = if rng.chance(1, 4) {
            format!(
                "{}{}{}",
                rng.pick(&["e", "E"]),
                rng.pick(&["", "+", "-"]),
                rng.digits(1, 2)
            )
        } else {
            String::new()
        };
        let s = format!(
            "{}{}{}{exp}{}{}{}",
            rng.pick(WS),
            rng.pick(&["", "", "+", "-"]),
            gen_decimal(&mut rng),
            rng.pick(WS_ASCII),
            rng.pick(&["Hz", "kHz"]),
            rng.pick(WS),
        );
        assert!(rate_ref(&s).is_some(), "generator left the grammar: {s:?}");
        let want = rate_in_range(&s);
        let got = parse_rate(&s);
        t.check(&s, want, got, |_, _| None);
        for _ in 0..MUTANTS {
            let m = mutate(&mut rng, &s, &alphabet);
            let got = parse_rate(&m);
            t.check(&m, rate_in_range(&m), got, |_, _| None);
        }
    }
    t.finish(&[]);
}

// ---------------------------------------------------------------------------
// 3.3 Ratio (`drop:` / `miss:` shorthand)
// ---------------------------------------------------------------------------

fn count_ref(s: &str) -> Option<u32> {
    let t = s.trim_matches(uws);
    let d = t.strip_prefix('+').unwrap_or(t);
    if d.is_empty() || !d.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    d.parse().ok()
}

fn ratio_ref(s: &str) -> Option<(u32, u32)> {
    let parts: Vec<&str> = s.split('/').collect();
    let [n, w] = parts.as_slice() else {
        return None;
    };
    let (n, w) = (count_ref(n)?, count_ref(w)?);
    (w >= 1).then_some((n, w))
}

#[test]
fn ratio() {
    let mut rng = Rng::new(0x2A71);
    let mut t = Tally::new("ratio");
    let alphabet = ['0', '3', '9', '/', ' ', '\t', '\u{a0}', '+', '-', '.', 'x'];
    let parse = |s: &str| match guarded(|| s.parse::<DropCount>()) {
        Ok(Ok(d)) => Got::Accepted((d.n, d.w)),
        Ok(Err(_)) => Got::Refused,
        Err(p) => Got::Panicked(p),
    };
    for s in ["5 / 3", "+2/10", "0 / 0", "4294967296 / 1"] {
        t.check(s, ratio_ref(s), parse(s), |_, _| None);
    }
    for _ in 0..CASES {
        let s = format!(
            "{}{}{}{}/{}{}{}{}",
            rng.pick(WS),
            rng.pick(&["", "", "+"]),
            rng.digits(1, 3),
            rng.pick(WS),
            rng.pick(WS),
            rng.pick(&["", "", "+"]),
            1 + rng.below(999),
            rng.pick(WS),
        );
        assert!(ratio_ref(&s).is_some(), "generator left the grammar: {s:?}");
        t.check(&s, ratio_ref(&s), parse(&s), |_, _| None);
        for _ in 0..MUTANTS {
            let m = mutate(&mut rng, &s, &alphabet);
            t.check(&m, ratio_ref(&m), parse(&m), |_, _| None);
        }
    }
    t.finish(&[]);
}

// ---------------------------------------------------------------------------
// 3.4 Grammar header (`rlm:`) and version requirement (`use:`)
// ---------------------------------------------------------------------------

fn digits_u64(s: &str) -> Option<u64> {
    (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
}

fn header_ref(s: &str) -> Option<(u64, u64, u64)> {
    let t = s.trim_matches(uws);
    let t = match t.strip_prefix(">=") {
        Some(r) => r.trim_start_matches(uws),
        None => t,
    };
    let t = t.strip_prefix('v').unwrap_or(t);
    let p: Vec<&str> = t.split('.').collect();
    let [a, b, c] = p.as_slice() else {
        return None;
    };
    Some((digits_u64(a)?, digits_u64(b)?, digits_u64(c)?))
}

fn req_ref(s: &str) -> Option<String> {
    let t = s.trim_matches(uws);
    let (op, rest) = if let Some(r) = t.strip_prefix(">=") {
        ("AtLeast", r)
    } else if let Some(r) = t.strip_prefix('^') {
        ("Caret", r)
    } else if let Some(r) = t.strip_prefix('~') {
        ("Tilde", r)
    } else {
        ("Exact", t.strip_prefix('=')?)
    };
    let parts: Vec<&str> = rest.trim_matches(uws).split('.').collect();
    if parts.len() > 3 {
        return None;
    }
    let nums: Vec<u64> = parts.iter().map(|p| digits_u64(p)).collect::<Option<_>>()?;
    if op == "Exact" && nums.len() < 3 {
        return None;
    }
    Some(format!(
        "{op} {} {:?} {:?}",
        nums[0],
        nums.get(1),
        nums.get(2)
    ))
}

#[test]
fn versions() {
    let mut rng = Rng::new(0x7E55);
    let mut h = Tally::new("rlm header");
    let mut r = Tally::new("use requirement");
    let alphabet = [
        '0', '1', '9', '.', 'v', '>', '=', '^', '~', ' ', '+', '-', 'x',
    ];
    let header = |s: &str| match guarded(|| parse_grammar_version(s)) {
        Ok(Some(v)) => Got::Accepted(v),
        Ok(None) => Got::Refused,
        Err(p) => Got::Panicked(p),
    };
    let req = |s: &str| match guarded(|| VersionReq::parse(s)) {
        Ok(Some(v)) => Got::Accepted(format!(
            "{:?} {} {:?} {:?}",
            v.op, v.major, v.minor, v.patch
        )),
        Ok(None) => Got::Refused,
        Err(p) => Got::Panicked(p),
    };
    for s in ["v+1.2.3", ">= v0.3.36", "0.3.36", "v 1.2.3"] {
        h.check(s, header_ref(s), header(s), |_, _| None);
    }
    for _ in 0..CASES {
        let v = format!(
            "{}.{}.{}",
            rng.digits(1, 2),
            rng.digits(1, 2),
            rng.digits(1, 2)
        );
        let s = format!(
            "{}{}{}{v}{}",
            rng.pick(WS),
            rng.pick(&["", ">=", ">= "]),
            rng.pick(&["", "v"]),
            rng.pick(WS)
        );
        assert!(header_ref(&s).is_some(), "{s:?}");
        h.check(&s, header_ref(&s), header(&s), |_, _| None);
        for _ in 0..MUTANTS {
            let m = mutate(&mut rng, &s, &alphabet);
            h.check(&m, header_ref(&m), header(&m), |_, _| None);
        }

        let parts = 1 + rng.below(3);
        let ver = (0..parts)
            .map(|_| rng.digits(1, 2))
            .collect::<Vec<_>>()
            .join(".");
        let op = if parts == 3 {
            *rng.pick(&[">=", "^", "~", "="])
        } else {
            *rng.pick(&[">=", "^", "~"])
        };
        let s = format!("{}{op}{}{ver}{}", rng.pick(WS), rng.pick(WS), rng.pick(WS));
        assert!(req_ref(&s).is_some(), "{s:?}");
        r.check(&s, req_ref(&s), req(&s), |_, _| None);
        for _ in 0..MUTANTS {
            let m = mutate(&mut rng, &s, &alphabet);
            r.check(&m, req_ref(&m), req(&m), |_, _| None);
        }
    }
    h.finish(&[]);
    r.finish(&[]);
}

// ---------------------------------------------------------------------------
// 3.5 Launch-configuration substitution in strings
// ---------------------------------------------------------------------------

/// Section 3.5's `config-name` (D10): stock `launch`'s unquoted argument,
/// no whitespace, quote, backslash, `$` or parenthesis.
fn config_name(s: &str) -> bool {
    !s.is_empty()
        && !s
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '\'' | '"' | '\\' | '$' | '(' | ')'))
}

fn subst_ref(s: &str, args: &HashMap<String, String>) -> Option<String> {
    let mut out = String::new();
    let mut rest = s;
    loop {
        let Some(at) = rest.find("$(var ") else {
            out.push_str(rest);
            return Some(out);
        };
        out.push_str(&rest[..at]);
        let after = &rest[at + "$(var ".len()..];
        let close = after.find(')')?;
        let name = &after[..close];
        if !config_name(name) {
            return None;
        }
        out.push_str(args.get(name)?);
        rest = &after[close + 1..];
    }
}

#[test]
fn var_substitution() {
    let mut rng = Rng::new(0x5B57);
    let mut t = Tally::new("$(var) substitution");
    let args: HashMap<String, String> = [
        ("a", "A"),
        ("use_lidar", "true"),
        ("x.y", "XY"),
        ("use-lidar", "on"),
        ("ns/x", "NX"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    let alphabet = ['$', '(', ')', ' ', 'v', 'a', 'r', 'x', '.', 'y', '\t'];
    let run = |s: &str| match guarded(|| substitute_str(s, &args)) {
        Ok(Ok(v)) => Got::Accepted(v),
        Ok(Err(_)) => Got::Refused,
        Err(p) => Got::Panicked(p),
    };
    // Exactly `$(var <name>)`, as stock `launch` reads it (D10).
    for s in ["$(var  a)", "$(var a )", "$(var \u{a0}a)", "$(var a\tb)"] {
        assert!(subst_ref(s, &args).is_none(), "{s:?}");
        t.check(s, None, run(s), |_, _| None);
    }
    for _ in 0..CASES / 2 {
        let mut s = String::new();
        for _ in 0..1 + rng.below(3) {
            s.push_str(rng.pick(&["/ns/", "topic_", "", " "]));
            let name = *rng.pick(&["a", "use_lidar", "x.y", "use-lidar", "ns/x"]);
            s.push_str(&format!("$(var {name})"));
        }
        let want = subst_ref(&s, &args);
        assert!(want.is_some(), "{s:?}");
        t.check(&s, want, run(&s), |_, _| None);
        for _ in 0..MUTANTS {
            let m = mutate(&mut rng, &s, &alphabet);
            t.check(&m, subst_ref(&m, &args), run(&m), |_, _| None);
        }
    }
    t.finish(&[]);
}

// ---------------------------------------------------------------------------
// 3.6 Conditions (`if:` / `unless:`)
// ---------------------------------------------------------------------------

/// The reference reading of section 3.6: `Some(value, rest)` or `None`.
mod cond_ref {
    fn word_char(c: char) -> bool {
        c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/')
    }
    fn ident_char(c: char) -> bool {
        c.is_alphanumeric() || c == '_'
    }
    fn keyword<'a>(s: &'a str, kw: &str) -> Option<&'a str> {
        let after = s.trim_start().strip_prefix(kw)?;
        (!after.starts_with(ident_char)).then_some(after)
    }
    pub fn or_expr(s: &str) -> Option<(bool, &str)> {
        let (mut v, mut rest) = and_expr(s)?;
        while let Some(after) = keyword(rest, "or") {
            let (r, n) = and_expr(after)?;
            v = v || r;
            rest = n;
        }
        Some((v, rest))
    }
    fn and_expr(s: &str) -> Option<(bool, &str)> {
        let (mut v, mut rest) = atom(s)?;
        while let Some(after) = keyword(rest, "and") {
            let (r, n) = atom(after)?;
            v = v && r;
            rest = n;
        }
        Some((v, rest))
    }
    fn atom(s: &str) -> Option<(bool, &str)> {
        let s = s.trim_start();
        if let Some(inner) = s.strip_prefix('(') {
            let (v, rest) = or_expr(inner)?;
            return Some((v, rest.trim_start().strip_prefix(')')?));
        }
        let (lhs, rest) = value(s)?;
        let t = rest.trim_start();
        if let Some(a) = t.strip_prefix("==") {
            let (rhs, r) = value(a)?;
            Some((lhs == rhs, r))
        } else if let Some(a) = t.strip_prefix("!=") {
            let (rhs, r) = value(a)?;
            Some((lhs != rhs, r))
        } else {
            Some((lhs == "true", rest))
        }
    }
    fn value(s: &str) -> Option<(&str, &str)> {
        let s = s.trim_start();
        for q in ['\'', '"'] {
            if let Some(inner) = s.strip_prefix(q) {
                let end = inner.find(q)?;
                return Some((&inner[..end], &inner[end + 1..]));
            }
        }
        let end = s.find(|c: char| !word_char(c)).unwrap_or(s.len());
        (end > 0).then(|| (&s[..end], &s[end..]))
    }
    pub fn evaluate(s: &str) -> bool {
        let t = s.trim();
        match or_expr(t) {
            Some((v, rest)) if rest.trim().is_empty() && !t.is_empty() => v,
            _ => t == "true",
        }
    }
}

enum Cond {
    Val(String, bool),
    Cmp(String, String, bool),
    And(Box<Cond>, Box<Cond>),
    Or(Box<Cond>, Box<Cond>),
    Paren(Box<Cond>),
}

impl Cond {
    fn eval(&self) -> bool {
        match self {
            Cond::Val(v, _) => v == "true",
            Cond::Cmp(a, b, eq) => (a == b) == *eq,
            Cond::And(a, b) => a.eval() && b.eval(),
            Cond::Or(a, b) => a.eval() || b.eval(),
            Cond::Paren(a) => a.eval(),
        }
    }
    fn render(&self, rng: &mut Rng) -> String {
        let quote = |rng: &mut Rng, v: &str, q: bool| {
            if q {
                let c = *rng.pick(&['\'', '"']);
                format!("{c}{v}{c}")
            } else {
                v.to_string()
            }
        };
        match self {
            Cond::Val(v, q) => quote(rng, v, *q),
            Cond::Cmp(a, b, eq) => {
                let (qa, qb) = (rng.chance(1, 3), rng.chance(1, 3));
                format!(
                    "{}{}{}{}{}",
                    quote(rng, a, qa),
                    rng.pick(&["", " "]),
                    if *eq { "==" } else { "!=" },
                    rng.pick(&["", " "]),
                    quote(rng, b, qb)
                )
            }
            Cond::And(a, b) => format!("{} and {}", a.render(rng), b.render(rng)),
            Cond::Or(a, b) => format!("{} or {}", a.render(rng), b.render(rng)),
            Cond::Paren(a) => format!(
                "({}{}{})",
                rng.pick(&["", " "]),
                a.render(rng),
                rng.pick(&["", " "])
            ),
        }
    }
}

const WORDS: &[&str] = &[
    "true", "false", "lidar", "x-1", "a.b", "/ns", "orange", "android", "TRUE",
];

/// A condition whose precedence is explicit in its shape: `or` over `and`
/// over atoms, so `render` needs parentheses only where `Paren` stands.
fn gen_or(rng: &mut Rng, depth: usize, words: &[&str]) -> Cond {
    let a = gen_and(rng, depth, words);
    if depth > 0 && rng.chance(1, 3) {
        Cond::Or(Box::new(a), Box::new(gen_or(rng, depth - 1, words)))
    } else {
        a
    }
}

fn gen_and(rng: &mut Rng, depth: usize, words: &[&str]) -> Cond {
    let a = gen_atom(rng, depth, words);
    if depth > 0 && rng.chance(1, 3) {
        Cond::And(Box::new(a), Box::new(gen_and(rng, depth - 1, words)))
    } else {
        a
    }
}

fn gen_atom(rng: &mut Rng, depth: usize, words: &[&str]) -> Cond {
    match rng.below(5) {
        0 if depth > 0 => Cond::Paren(Box::new(gen_or(rng, depth - 1, words))),
        1 | 2 => Cond::Cmp(
            rng.pick(words).to_string(),
            rng.pick(words).to_string(),
            rng.chance(1, 2),
        ),
        _ => {
            let w = *rng.pick(words);
            // A bare `or`/`and` word would be read as a keyword; quoted, it
            // is a value.
            Cond::Val(w.to_string(), rng.chance(1, 4))
        }
    }
}

#[test]
fn conditions() {
    let mut rng = Rng::new(0xC0D1);
    let mut t = Tally::new("condition");
    let alphabet = [
        '(', ')', '\'', '"', '=', '!', ' ', 'a', 'n', 'd', 'o', 'r', 't', 'u', 'e', '-', '.',
        '\u{a0}', '_',
    ];
    let run = |s: &str| match guarded(|| evaluate_condition(s).expect("the alphabet has no `$`")) {
        Ok(v) => Got::Accepted(v),
        Err(p) => Got::Panicked(p),
    };
    for s in [
        "a or b and c",
        "true or or",
        "true and",
        "(true",
        "'true'",
        "x==x",
    ] {
        t.check(s, Some(cond_ref::evaluate(s)), run(s), |_, _| None);
    }
    for _ in 0..CASES {
        let c = gen_or(&mut rng, 3, WORDS);
        let s = c.render(&mut rng);
        let s = format!("{}{s}{}", rng.pick(WS), rng.pick(WS));
        // A rendered condition is in the expression language, and its value
        // is the tree's.
        let parsed = cond_ref::or_expr(s.trim());
        assert!(
            matches!(parsed, Some((_, r)) if r.trim().is_empty()),
            "generator left the grammar: {s:?}"
        );
        assert_eq!(cond_ref::evaluate(&s), c.eval(), "reference vs tree: {s:?}");
        t.check(&s, Some(c.eval()), run(&s), |_, _| None);
        for _ in 0..MUTANTS {
            let m = mutate(&mut rng, &s, &alphabet);
            t.check(&m, Some(cond_ref::evaluate(&m)), run(&m), |_, _| None);
        }
    }
    t.finish(&[]);
}

// ---------------------------------------------------------------------------
// 3.7 Predicate leaves (`when:`, a mode's `commands`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Leaf {
    Bool(bool),
    Int(i64),
    Float(String),
    Constant(String),
    Str(String),
}

fn leaf_of(v: &PredicateValue) -> Leaf {
    match v {
        PredicateValue::Bool(b) => Leaf::Bool(*b),
        PredicateValue::Int(i) => Leaf::Int(*i),
        PredicateValue::Float(f) => Leaf::Float(format!("{f}")),
        PredicateValue::Constant(c) => Leaf::Constant(c.clone()),
        PredicateValue::Str(s) | PredicateValue::Read(s) => Leaf::Str(s.clone()),
    }
}

fn parse_when(field: &str, op: &str, value_yaml: &str) -> Got<(String, Leaf)> {
    let y = format!(
        "capabilities:\n  c:\n    of: [/t]\n    when: {{ field: '{}', {op}: {value_yaml} }}\n",
        field.replace('\'', "''")
    );
    match guarded(|| parse_manifest_str(&y)) {
        Ok(Ok(m)) => {
            let w = m.functions["c"].when.clone().expect("a when");
            Got::Accepted((w.field, leaf_of(&w.value)))
        }
        Ok(Err(_)) => Got::Refused,
        Err(p) => Got::Panicked(p),
    }
}

fn field_ref(f: &str) -> bool {
    !f.is_empty() && f.split('.').all(|s| !s.is_empty())
}

fn constant_ref(s: &str) -> bool {
    let mut c = s.chars();
    c.next().is_some_and(|f| f.is_ascii_uppercase())
        && c.all(|x| x.is_ascii_uppercase() || x.is_ascii_digit() || x == '_')
}

#[test]
fn predicate_leaves() {
    let mut rng = Rng::new(0x9DE7);
    let mut t = Tally::new("predicate leaf");
    let alphabet = ['.', 'a', 'Z', '_', '0', ' ', '-', 'x', '\u{a0}'];
    let ops = CompareOp::ALL.map(CompareOp::key);
    for _ in 0..CASES / 6 {
        let seg = |rng: &mut Rng| {
            (0..1 + rng.below(6))
                .map(|_| *rng.pick(&['a', 'z', '_', '1', 'm', 'o', 'd', 'e']))
                .collect::<String>()
        };
        let field = (0..1 + rng.below(3))
            .map(|_| seg(&mut rng))
            .collect::<Vec<_>>()
            .join(".");
        let op = *rng.pick(&ops);
        let ordering = matches!(op, "lt" | "le" | "gt" | "ge");
        // The value, as YAML writes it, and the leaf it must read as.
        let (yaml, leaf, number) = match rng.below(5) {
            0 => {
                let b = rng.chance(1, 2);
                (b.to_string(), Leaf::Bool(b), false)
            }
            1 => {
                let i = rng.below(1000) as i64 - 500;
                (i.to_string(), Leaf::Int(i), true)
            }
            2 => {
                let f = format!("{}.{}", rng.digits(1, 2), rng.digits(1, 2));
                let v: f64 = f.parse().unwrap();
                (f, Leaf::Float(format!("{v}")), true)
            }
            _ => {
                let base = *rng.pick(&["MANUAL", "AUTO_2", "manual", "Mode", "X", "a b"]);
                let text = if rng.chance(1, 2) {
                    mutate(&mut rng, base, &['A', 'z', '_', '9', ' ', '-'])
                } else {
                    base.to_string()
                };
                let leaf = if constant_ref(&text) {
                    Leaf::Constant(text.clone())
                } else {
                    Leaf::Str(text.clone())
                };
                (format!("'{}'", text.replace('\'', "''")), leaf, false)
            }
        };
        let want = |f: &str| {
            (field_ref(f) && !(ordering && !number)).then(|| (f.to_string(), leaf.clone()))
        };
        t.check(
            &field,
            want(&field),
            parse_when(&field, op, &yaml),
            |_, _| None,
        );
        for _ in 0..MUTANTS {
            let m = mutate(&mut rng, &field, &alphabet);
            t.check(&m, want(&m), parse_when(&m, op, &yaml), |_, _| None);
        }
    }
    t.finish(&[]);
}

// ---------------------------------------------------------------------------
// 4 Value expressions (`$(param)`, `$(var)`, `$(let)`, `let:` entries)
// ---------------------------------------------------------------------------

/// The structure a value expression parses to, written the same way from
/// the parser's tree and from the reference: an s-expression with each
/// unit as `text|dim|scale`.
fn unit_sx(text: &str, dim: [i32; 7], scale: f64) -> String {
    format!("{text}|{dim:?}|{scale:.9e}")
}

fn sx(e: &values::Expr) -> String {
    let unit = |u: &Option<values::UnitText>| {
        u.as_ref()
            .map(|u| format!(" {}", unit_sx(&u.text, u.dim.0, u.scale)))
            .unwrap_or_default()
    };
    match e {
        values::Expr::Num { value, unit: u } => format!("{value:e}{}", unit(u)),
        values::Expr::Param {
            node,
            name,
            unit: u,
            ..
        } => {
            let n = match node {
                values::ParamNode::Here(_) => "here".to_string(),
                values::ParamNode::Key(k) => format!("key:{k}"),
                values::ParamNode::Fqn(f) => format!("fqn:{f}"),
            };
            format!("(param {n} {name}){}", unit(u))
        }
        values::Expr::Var {
            name, at, unit: u, ..
        } => format!("(var {name} {at:?}){}", unit(u)),
        values::Expr::Let(n) => format!("(let {n})"),
        values::Expr::Bin { op, lhs, rhs } => {
            let o = match op {
                values::Op::Add => "+",
                values::Op::Sub => "-",
                values::Op::Mul => "*",
                values::Op::Div => "/",
            };
            format!("({o} {} {})", sx(lhs), sx(rhs))
        }
        // Not generated (the alphabet spells no function name): a call is
        // never accepted from a mutant, so the reference need not read one.
        values::Expr::Call { func, args } => format!(
            "({} {})",
            func.name(),
            args.iter().map(sx).collect::<Vec<_>>().join(" ")
        ),
    }
}

/// The reference recognizer of section 4.
mod value_ref {
    use super::unit_sx;

    #[derive(Debug, Clone, PartialEq)]
    pub enum Tok {
        /// A number, and whether it is digits alone (a power must be, D6).
        Num(f64, bool),
        Ident(String),
        Ref(Vec<String>, String),
        Op(char),
        LParen,
        RParen,
    }

    /// `ws` of section 4.1: ASCII White_Space only.
    fn ws(c: char) -> bool {
        matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{b}' | '\u{c}')
    }

    pub fn lex(s: &str) -> Option<Vec<Tok>> {
        let b: Vec<char> = s.chars().collect();
        let mut i = 0;
        let mut out = Vec::new();
        while i < b.len() {
            let c = b[i];
            if ws(c) {
                i += 1;
            } else if c == '$' {
                if b.get(i + 1) != Some(&'(') {
                    return None;
                }
                let close = (i + 2..b.len()).find(|&j| b[j] == ')')?;
                let inner: String = b[i + 2..close].iter().collect();
                out.push(Tok::Ref(
                    inner.split_whitespace().map(str::to_string).collect(),
                    b[i..=close].iter().collect(),
                ));
                i = close + 1;
            } else if c.is_ascii_digit()
                || (c == '.' && b.get(i + 1).is_some_and(|d| d.is_ascii_digit()))
            {
                // Section 2.1's number, through the reference scanner.
                let start = i;
                i = super::scan_number(&b, i, false, true)?;
                let text: String = b[start..i].iter().collect();
                let int = text.bytes().all(|c| c.is_ascii_digit());
                out.push(Tok::Num(text.parse().ok()?, int));
            } else if c.is_ascii_alphabetic() || c == '_' {
                let start = i;
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == '_') {
                    i += 1;
                }
                out.push(Tok::Ident(b[start..i].iter().collect()));
            } else if matches!(c, '+' | '-' | '*' | '/' | '^') {
                out.push(Tok::Op(c));
                i += 1;
            } else if c == '(' {
                out.push(Tok::LParen);
                i += 1;
            } else if c == ')' {
                out.push(Tok::RParen);
                i += 1;
            } else {
                return None;
            }
        }
        Some(out)
    }

    pub fn is_name(s: &str) -> bool {
        let mut c = s.chars();
        c.next()
            .is_some_and(|f| f.is_ascii_alphabetic() || f == '_')
            && c.all(|x| x.is_ascii_alphanumeric() || x == '_' || x == '.')
    }

    pub fn is_node(s: &str) -> bool {
        !s.is_empty()
            && s.chars()
                .all(|x| x.is_ascii_alphanumeric() || matches!(x, '_' | '/' | '-' | '.'))
    }

    struct P {
        t: Vec<Tok>,
        at: usize,
    }

    impl P {
        fn peek(&self) -> Option<&Tok> {
            self.t.get(self.at)
        }
        fn next(&mut self) -> Option<Tok> {
            let t = self.t.get(self.at).cloned();
            self.at += 1;
            t
        }
        fn value(&mut self) -> Option<String> {
            let mut l = self.term()?;
            while let Some(Tok::Op(c @ ('+' | '-'))) = self.peek().cloned() {
                self.at += 1;
                let r = self.term()?;
                l = format!("({c} {l} {r})");
            }
            Some(l)
        }
        fn term(&mut self) -> Option<String> {
            let mut l = self.factor()?;
            while let Some(Tok::Op(c @ ('*' | '/'))) = self.peek().cloned() {
                self.at += 1;
                let r = self.factor()?;
                l = format!("({c} {l} {r})");
            }
            Some(l)
        }
        /// `power = "^" ["-"] number`, the number a whole number >= 1
        /// that fits a 32-bit exponent (section 4.2).
        fn power(&mut self, text: &mut String) -> Option<i32> {
            if self.peek() != Some(&Tok::Op('^')) {
                return Some(1);
            }
            self.at += 1;
            let neg = self.peek() == Some(&Tok::Op('-'));
            if neg {
                self.at += 1;
            }
            match self.next()? {
                Tok::Num(n, true) if n >= 1.0 && n <= i32::MAX as f64 => {
                    let n = n as i32;
                    text.push_str(&format!("^{}{n}", if neg { "-" } else { "" }));
                    Some(if neg { -n } else { n })
                }
                _ => None,
            }
        }
        /// A unit when an identifier follows; `Err(())` for one that is not
        /// a unit symbol (refused).
        fn unit(&mut self) -> Result<Option<String>, ()> {
            let Some(Tok::Ident(first)) = self.peek().cloned() else {
                return Ok(None);
            };
            let u = rlx::units::lookup(&first).ok_or(())?;
            self.at += 1;
            let mut text = first;
            let p = self.power(&mut text).ok_or(())?;
            let mut dim = u.dim.map(|e| e.checked_mul(p).ok_or(()));
            let mut scale = u.scale.powi(p);
            while let (Some(Tok::Op(c @ ('/' | '*'))), Some(Tok::Ident(n))) = (
                self.t.get(self.at).cloned(),
                self.t.get(self.at + 1).cloned(),
            ) {
                let Some(u2) = rlx::units::lookup(&n) else {
                    break;
                };
                text.push(c);
                text.push_str(&n);
                self.at += 2;
                let mut p2 = self.power(&mut text).ok_or(())?;
                if c == '/' {
                    p2 = -p2;
                }
                for (d, e) in dim.iter_mut().zip(u2.dim) {
                    *d = (*d)
                        .and_then(|d| e.checked_mul(p2).and_then(|x| d.checked_add(x)).ok_or(()));
                }
                scale *= u2.scale.powi(p2);
            }
            let mut out = [0; 7];
            for (o, d) in out.iter_mut().zip(dim) {
                *o = d?;
            }
            Ok(Some(unit_sx(&text, out, scale)))
        }
        fn with_unit(&mut self, head: String) -> Option<String> {
            match self.unit() {
                Ok(Some(u)) => Some(format!("{head} {u}")),
                Ok(None) => Some(head),
                Err(()) => None,
            }
        }
        fn factor(&mut self) -> Option<String> {
            match self.next()? {
                Tok::Op('-') => match self.next()? {
                    Tok::Num(v, _) => self.with_unit(format!("{:e}", -v)),
                    _ => None,
                },
                Tok::Num(v, _) => self.with_unit(format!("{v:e}")),
                Tok::LParen => {
                    let e = self.value()?;
                    (self.next()? == Tok::RParen).then_some(e)
                }
                Tok::Ref(w, raw) => self.reference(w, &raw),
                _ => None,
            }
        }
        fn reference(&mut self, w: Vec<String>, raw: &str) -> Option<String> {
            let w: Vec<&str> = w.iter().map(String::as_str).collect();
            match w.as_slice() {
                ["param", name] if is_name(name) => self.with_unit(format!("(param here {name})")),
                ["param", node, name] if is_name(name) && is_node(node) => {
                    let n = if node.starts_with('/') {
                        format!("fqn:{node}")
                    } else {
                        format!("key:{node}")
                    };
                    self.with_unit(format!("(param {n} {name})"))
                }
                // Section 3.5's `config-name`, and exactly one space
                // between words (D10).
                ["var", name] if super::config_name(name) && raw == format!("$(var {name})") => {
                    self.with_unit(format!("(var {name} None)"))
                }
                ["var", name, at]
                    if super::config_name(name) && raw == format!("$(var {name} {at})") =>
                {
                    let node = at.strip_prefix('@').filter(|n| is_node(n))?;
                    self.with_unit(format!("(var {name} Some({node:?}))"))
                }
                // No unit after a `$(let)`: an identifier there is refused,
                // whether or not it is a unit symbol.
                ["let", name] if is_name(name) => Some(format!("(let {name})")),
                _ => None,
            }
        }
    }

    pub fn parse(s: &str) -> Option<String> {
        let t = lex(s)?;
        if t.is_empty() {
            return None;
        }
        let mut p = P { t, at: 0 };
        let e = p.value()?;
        p.peek().is_none().then_some(e)
    }
}

/// A generated value expression: its text and its s-expression.
struct Gen {
    text: String,
    sx: String,
}

/// `level`: 0 value, 1 term, 2 factor. Minimal parentheses.
fn gen_value(rng: &mut Rng, depth: usize) -> (Gen, usize) {
    if depth == 0 || rng.chance(1, 2) {
        return (gen_factor(rng, depth), 2);
    }
    let (op, lvl) = *rng.pick(&[('+', 0), ('-', 0), ('*', 1), ('/', 1)]);
    let (l, ll) = gen_value(rng, depth - 1);
    let (r, rl) = gen_value(rng, depth - 1);
    // Left-associative: the left operand may share the level, the right
    // one must bind tighter.
    let wrap = |g: Gen, need: bool, rng: &mut Rng| {
        if need {
            Gen {
                text: format!("({}{}{})", rng.pick(WS_ASCII), g.text, rng.pick(WS_ASCII)),
                sx: g.sx,
            }
        } else {
            g
        }
    };
    let l = wrap(l, ll < lvl, rng);
    let r = wrap(r, rl <= lvl, rng);
    let sp = |rng: &mut Rng| *rng.pick(WS_ASCII);
    (
        Gen {
            text: format!("{}{}{op}{}{}", l.text, sp(rng), sp(rng), r.text),
            sx: format!("({op} {} {})", l.sx, r.sx),
        },
        lvl,
    )
}

const WS_ASCII: &[&str] = &["", " ", " ", "  ", "\t"];
const REF_WS: &[&str] = &[" ", " ", "  ", "\t", "\u{a0}"];

fn gen_unit(rng: &mut Rng) -> (String, String) {
    let syms: Vec<&str> = rlx::units::symbols().collect();
    let mut written = String::new();
    let mut text = String::new();
    let mut dim = [0i32; 7];
    let mut scale = 1.0f64;
    for k in 0..1 + rng.below(3) {
        let s = *rng.pick(&syms);
        let u = rlx::units::lookup(s).unwrap();
        let div = k > 0 && rng.chance(1, 2);
        if k > 0 {
            let c = if div { '/' } else { '*' };
            written.push_str(&format!("{}{c}{}", rng.pick(WS_ASCII), rng.pick(WS_ASCII)));
            text.push(c);
        }
        written.push_str(s);
        text.push_str(s);
        let mut p = 1;
        if rng.chance(1, 4) {
            let n = 1 + rng.below(3) as i32;
            let neg = rng.chance(1, 3);
            // A power is a whole number written as digits (D6): `^2.0`
            // and `^2e0` are refused, as rlx refuses them.
            written.push_str(&format!("^{}{n}", if neg { "-" } else { "" }));
            text.push_str(&format!("^{}{n}", if neg { "-" } else { "" }));
            p = if neg { -n } else { n };
        }
        let p = if div { -p } else { p };
        for (d, e) in dim.iter_mut().zip(u.dim) {
            *d += e * p;
        }
        scale *= u.scale.powi(p);
    }
    let sx = unit_sx(&text, dim, scale);
    (written, sx)
}

fn gen_name(rng: &mut Rng) -> String {
    rng.pick(&["timeout", "a", "_x", "rate_hz", "ns.sub.p", "v0"])
        .to_string()
}

fn gen_factor(rng: &mut Rng, depth: usize) -> Gen {
    let maybe_unit = |rng: &mut Rng, text: String, sx: String, need: bool| {
        if need || rng.chance(2, 3) {
            let (u, usx) = gen_unit(rng);
            Gen {
                text: format!("{text}{}{u}", rng.pick(WS_ASCII)),
                sx: format!("{sx} {usx}"),
            }
        } else {
            Gen { text, sx }
        }
    };
    match rng.below(7) {
        0 if depth > 0 => {
            let (g, _) = gen_value(rng, depth - 1);
            Gen {
                text: format!("({}{}{})", rng.pick(WS_ASCII), g.text, rng.pick(WS_ASCII)),
                sx: g.sx,
            }
        }
        1 => {
            let name = gen_name(rng);
            let (node, tag) = match rng.below(3) {
                0 => (String::new(), "here".to_string()),
                1 => ("gate".to_string(), "key:gate".to_string()),
                _ => (
                    "/system/mrm-handler".to_string(),
                    "fqn:/system/mrm-handler".to_string(),
                ),
            };
            let ws = |rng: &mut Rng| *rng.pick(REF_WS);
            let inner = if node.is_empty() {
                format!("param{}{name}", ws(rng))
            } else {
                format!("param{}{node}{}{name}", ws(rng), ws(rng))
            };
            let text = format!("$({}{inner}{})", rng.pick(&["", " "]), rng.pick(&["", " "]));
            maybe_unit(rng, text, format!("(param {tag} {name})"), false)
        }
        2 => {
            let name = gen_name(rng);
            let at = rng.chance(1, 2).then(|| "gate".to_string());
            let inner = match &at {
                Some(n) => format!("var {name} @{n}"),
                None => format!("var {name}"),
            };
            maybe_unit(
                rng,
                format!("$({inner})"),
                format!("(var {name} {at:?})"),
                false,
            )
        }
        3 => {
            let name = gen_name(rng);
            Gen {
                text: format!("$(let{}{name})", rng.pick(REF_WS)),
                sx: format!("(let {name})"),
            }
        }
        _ => {
            let neg = rng.chance(1, 5);
            let mut num = gen_decimal(rng);
            if rng.chance(1, 5) {
                num.push_str(&format!(
                    "e{}{}",
                    rng.pick(&["", "-", "+"]),
                    rng.digits(1, 2)
                ));
            }
            let v: f64 = num.parse().unwrap();
            let v = if neg { -v } else { v };
            let text = if neg {
                format!("-{}{num}", rng.pick(WS_ASCII))
            } else {
                num
            };
            maybe_unit(rng, text, format!("{v:e}"), false)
        }
    }
}

#[test]
fn value_expressions() {
    let mut rng = Rng::new(0x7A1E);
    let mut t = Tally::new("value expression");
    let alphabet = [
        '$', '(', ')', ' ', '\t', '\u{a0}', 'm', 's', 'H', 'z', 'k', 'x', 'e', '0', '2', '.', '+',
        '-', '*', '/', '^', '@', '_', '\u{b5}',
    ];
    let run = |s: &str| match guarded(|| values::parse_expr(s)) {
        Ok(Ok(e)) => Got::Accepted(sx(&e)),
        Ok(Err(_)) => Got::Refused,
        Err(p) => Got::Panicked(p),
    };
    let seeds = [
        "5 m^9999999999*m",
        "5 m^3000000000",
        "5 m^2147483647*m",
        "$(var x@n) s",
        "5 m^2.0",
        "$(var use-lidar) s",
        "$(var  a) s",
        "$(let x) ms",
        "1.2.3 s",
        "5 ms 2",
        "-$(param p) s",
        "$(env HOME)",
    ];
    for s in seeds {
        t.check(s, value_ref::parse(s), run(s), |_, _| None);
    }
    for _ in 0..CASES {
        let (g, _) = gen_value(&mut rng, 3);
        let want = value_ref::parse(&g.text);
        assert_eq!(
            want.as_deref(),
            Some(g.sx.as_str()),
            "reference vs generator: {:?}",
            g.text
        );
        t.check(&g.text, want, run(&g.text), |_, _| None);
        for _ in 0..MUTANTS {
            let m = mutate(&mut rng, &g.text, &alphabet);
            t.check(&m, value_ref::parse(&m), run(&m), |_, _| None);
        }
    }
    t.finish(&[]);
}

// ---------------------------------------------------------------------------
// 5 Routing: which language a scalar is read in
// ---------------------------------------------------------------------------

/// A few fixed cases of section 5's table, through the real parser: the
/// same text is a literal or an expression by the `$(` rule, and the
/// expression's static check depends on the key's dimension.
#[test]
fn routing() {
    let path = |v: &str| {
        format!("let:\n  t: 5 ms\nnodes:\n  n:\n    paths:\n      p:\n        max_latency: '{v}'\n")
    };
    let accepts = |y: &str| parse_manifest_str(y).is_ok();
    // A literal duration: no arithmetic without `$(`.
    assert!(accepts(&path("12ms")));
    assert!(!accepts(&path("2 * 6ms")));
    // With `$(`, the value expression: arithmetic, `$(let)`, and a unit on
    // every `$(param)` of a Time key.
    assert!(accepts(&path("2 * $(let t)")));
    assert!(accepts(&path("$(param timeout) s")));
    assert!(!accepts(&path("$(param timeout)")));
    assert!(!accepts(&path("$(let undeclared)")));
    // A count key takes a reference without a unit.
    let count = |v: &str| {
        format!("links:\n  l: {{ max_transport: 1ms, loss: {{ max: '{v}', in: 10 }} }}\n")
    };
    assert!(accepts(&count("$(param k)")));
    // `let:` entries are always expressions, `$(` or not.
    assert!(accepts("let:\n  a: 2 * 5 ms\n"));
    assert!(!accepts("let:\n  a: $(param p)\n"));
}

/// D9 of lexical.md, fixed: a condition read before substitution
/// (`cond::parse` with its `$(var)` operands, as the `satisfiability` rule
/// reads it) has the truth value the evaluator gives the substituted text.
#[test]
fn conditions_before_substitution() {
    use ros_launch_manifest_types::cond::{Parsed, parse};
    let mut rng = Rng::new(0xD9D9);
    let words = [
        "true",
        "on",
        "off",
        "lidar",
        "x-1",
        "$(var a)",
        "$(var b)",
        "$(var b.c)",
    ];
    let mut cases = 0;
    for _ in 0..CASES {
        let s = gen_or(&mut rng, 3, &words).render(&mut rng);
        for (a, b) in [
            ("on", "off"),
            ("true", "on"),
            ("off", "off"),
            ("lidar", "true"),
        ] {
            let args: HashMap<String, String> = [("a", a), ("b", b), ("b.c", b)]
                .into_iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            let substituted = substitute_str(&s, &args).expect("every name has a value");
            let Parsed::Expr(c) = parse(&s, true) else {
                panic!("{s:?} is in the language before substitution");
            };
            let before = c.eval(&|n| args.get(n).cloned());
            assert_eq!(
                before,
                Some(evaluate_condition(&substituted).expect("substituted")),
                "{s:?} with a={a}, b={b}: {substituted:?}"
            );
            cases += 1;
        }
    }
    eprintln!("conditions before substitution: {cases} cases");
}

/// D8 of lexical.md, fixed: `max` more than its window is refused in the
/// `N / W` shorthand as in the map form, with the same message, for
/// `miss:`; within its window both spellings read the same count. (`drop:`
/// shared the shape until v0.3.48.)
#[test]
fn ratio_within_its_window() {
    let miss = |v: &str| {
        parse_manifest_str(&format!(
            "nodes:\n  n:\n    paths:\n      p:\n        max_latency: 5ms\n        miss: {v}\n"
        ))
    };
    let message = |r: Result<_, ros_launch_manifest_types::parse::ParseError>| {
        let e = r.expect_err("refused").to_string();
        e[e.find(": ").unwrap() + 2..].to_string()
    };
    let mut rng = Rng::new(0xD8D8);
    for _ in 0..200 {
        let w = 1 + rng.below(50) as u32;
        let over = w + 1 + rng.below(5) as u32;
        let under = rng.below(w as usize + 1) as u32;
        let parse = &miss;
        let short = message(parse(&format!("'{over} / {w}'")));
        let map = message(parse(&format!("{{ max: {over}, in: {w} }}")));
        assert_eq!(short, map, "{over} / {w}");
        assert!(short.contains("more than the"), "{short}");
        assert!(parse(&format!("'{under} / {w}'")).is_ok(), "{under} / {w}");
        assert!(parse(&format!("{{ max: {under}, in: {w} }}")).is_ok());
    }
}

/// D7 of lexical.md, fixed: one range per key whatever the spelling. A
/// literal and the same value read through `$(let)` are refused together,
/// both as `value-range`, for a duration bound and for a rate.
#[test]
fn one_range_per_key() {
    let mut rng = Rng::new(0xD7D7);
    let verdicts = |key_yaml: &dyn Fn(&str) -> String, value: &str| {
        let literal = parse_manifest_str(&key_yaml(&format!("'{value}'")));
        let read = values::resolve_manifest_str(
            &format!("let:\n  x: {value}\n{}", key_yaml("'$(let x)'")),
            &values::NoLaunchTree,
        )
        .expect("the reference spelling parses");
        let read_range = read.1.errors.iter().find(|e| e.code == "value-range");
        let literal_range = literal
            .as_ref()
            .err()
            .map(|e| e.to_string())
            .filter(|e| e.contains("value-range: "));
        // The same verdict, and the same reason after "which".
        assert_eq!(
            literal_range.is_some(),
            read_range.is_some(),
            "{value}: literal {literal:?}, read {:?}",
            read.1.errors
        );
        if let (Some(l), Some(r)) = (&literal_range, read_range) {
            let why = |m: &str| m[m.find("which").unwrap()..].to_string();
            assert!(why(l).starts_with(&why(&r.message)), "{l} / {}", r.message);
        }
        if literal_range.is_none() {
            assert!(literal.is_ok(), "{value}: {literal:?}");
        }
        literal_range.is_some()
    };
    let bound = |v: &str| format!("nodes:\n  n:\n    paths:\n      p:\n        max_latency: {v}\n");
    let age = |v: &str| format!("nodes:\n  n:\n    sub:\n      s: {{ max_outage: {v} }}\n");
    let rate = |v: &str| format!("topics:\n  /a: {{ type: std_msgs/msg/Empty, rate: {v} }}\n");
    for _ in 0..300 {
        // No `+`: a value expression has no unary plus (D6).
        let sign = *rng.pick(&["", "-"]);
        let n = format!("{}{}", rng.digits(1, 3), rng.pick(&["", ".5"]));
        let zero = n.trim_matches(|c| c == '0' || c == '.').is_empty();
        let negative = sign == "-" && !zero;
        let d = format!("{sign}{n} {}", rng.pick(&["ms", "s", "us"]));
        assert_eq!(verdicts(&bound, &d), negative, "max_latency {d}");
        assert_eq!(verdicts(&age, &d), negative, "max_outage {d}");
        let r = format!("{sign}{n} {}", rng.pick(&["Hz", "kHz"]));
        assert_eq!(verdicts(&rate, &r), sign == "-" || zero, "rate {r}");
    }
}
