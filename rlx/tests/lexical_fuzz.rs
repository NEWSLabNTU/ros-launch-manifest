//! L1 conformance for rlx (contract-semantics stage F1): the extension
//! language's grammar and a contract's quantity literal, fuzzed against
//! `docs/design/lexical.md` section 6.
//!
//! - Expressions: a generator walks the expression grammar and renders each
//!   tree with the fewest parentheses the precedence table allows (Unicode
//!   twins and whitespace chosen at random); the parser must return the
//!   tree's s-expression.
//! - Files: a generator walks the item grammar; `parse_source` must accept
//!   each file with the items in order.
//! - Near-misses: each valid string broken in a way the grammar refuses
//!   (a token removed, a clause moved, a refused character inserted, a
//!   chained comparison, a juxtaposition the grammar has no rule for), which
//!   the parser must refuse; and random edits, which must never panic.
//! - The contract quantity literal (`value::quantity_literal`) has a
//!   reference recognizer, so random edits are classified exactly.
//!
//! An expected deviation is named after its entry in lexical.md's
//! "Disagreements" and must still be observed.

use rlx::{lexer, parser, value};
use std::{
    cell::Cell,
    collections::BTreeMap,
    panic::{self, AssertUnwindSafe},
    sync::Once,
};

// ---------------------------------------------------------------------------
// Harness (the same shape as types/tests/lexical_fuzz.rs)
// ---------------------------------------------------------------------------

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

fn mutate(rng: &mut Rng, s: &str, alphabet: &[char]) -> String {
    let mut c: Vec<char> = s.chars().collect();
    for _ in 0..1 + rng.below(3) {
        match rng.below(4) {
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
            _ if c.len() > 1 => {
                let i = rng.below(c.len() - 1);
                c.swap(i, i + 1);
            }
            _ => c.push(*rng.pick(alphabet)),
        }
    }
    c.into_iter().collect()
}

/// Insert one of `set` at a random char boundary.
fn insert_at(rng: &mut Rng, s: &str, set: &[char]) -> String {
    let ch = *rng.pick(set);
    let mut c: Vec<char> = s.chars().collect();
    let i = rng.below(c.len() + 1);
    c.insert(i, ch);
    c.into_iter().collect()
}

thread_local! {
    static QUIET: Cell<bool> = const { Cell::new(false) };
}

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
    fn fail(&mut self, msg: String) {
        if self.failures.len() < 25 {
            self.failures.push(msg);
        }
    }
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
    }
}

const CASES: usize = 2500;

/// Characters refused anywhere in an rlx file, comments and strings
/// included (section 6.1): a bidi control, an invisible character, a
/// carriage return, a C0 control.
const REFUSED_ANYWHERE: &[char] = &['\u{202e}', '\u{200b}', '\r', '\u{7}', '\u{feff}'];

/// ASCII characters with no meaning outside a comment or a string.
const NO_MEANING: &[char] = &['@', '#', '$', '?', '`', '&', '|', '~', '%', '{', '\\'];

// ---------------------------------------------------------------------------
// 6.4 Expressions
// ---------------------------------------------------------------------------

/// Names that are neither reserved words nor unit symbols.
const NAMES: &[&str] = &[
    "a",
    "b",
    "v0",
    "x1",
    "speed",
    "decel_max",
    "t_r",
    "θ",
    "α2",
    "b.hi",
    "s.lo",
    "x'",
];
const CALLEES: &[&str] = &["min", "max", "sqrt", "h_of", "s.bands"];
const UNITS: &[&str] = &[
    "m", "s", "ms", "km", "h", "Hz", "kg", "N", "mmHg", "kPa", "Wh", "deg", "rad",
];

#[derive(Clone)]
enum E {
    Num(String),
    Qty(String, Vec<(String, i32)>, String),
    Path(String),
    Call(String, Vec<E>),
    Neg(Box<E>),
    Not(Box<E>),
    Bin(&'static str, Box<E>, Box<E>),
    Juxt(String, Box<E>),
    Pow(Box<E>, Box<E>),
    If(Box<E>, Box<E>, Box<E>),
    Sum(String, Box<E>, Box<E>),
}

impl E {
    /// Precedence level, lowest 0 (section 6.4's table).
    fn level(&self) -> u8 {
        match self {
            E::If(..) | E::Sum(..) => 0,
            E::Bin("or", ..) => 1,
            E::Bin("and", ..) => 2,
            E::Not(_) => 3,
            E::Bin("<" | "<=" | ">" | ">=" | "==" | "!=", ..) => 4,
            E::Bin("+" | "-", ..) => 5,
            E::Bin(..) => 6,
            E::Neg(_) => 7,
            E::Juxt(..) | E::Qty(..) => 8,
            E::Pow(..) => 9,
            E::Num(_) | E::Path(_) | E::Call(..) => 10,
        }
    }

    fn sx(&self) -> String {
        match self {
            E::Num(t) | E::Path(t) => t.clone(),
            E::Qty(t, factors, _) => {
                let u: Vec<String> = factors
                    .iter()
                    .map(|(n, p)| {
                        if *p == 1 {
                            n.clone()
                        } else {
                            format!("{n}^{p}")
                        }
                    })
                    .collect();
                format!("[{t} {}]", u.join(" "))
            }
            E::Call(c, args) => {
                let mut s = format!("({c}");
                for a in args {
                    s.push(' ');
                    s.push_str(&a.sx());
                }
                s + ")"
            }
            E::Neg(x) => format!("(neg {})", x.sx()),
            E::Not(x) => format!("(not {})", x.sx()),
            E::Bin(op, l, r) => format!("({op} {} {})", l.sx(), r.sx()),
            E::Juxt(n, r) => format!("(juxt {n} {})", r.sx()),
            E::Pow(b, e) => format!("(^ {} {})", b.sx(), e.sx()),
            E::If(c, t, e) => format!("(if {} {} {})", c.sx(), t.sx(), e.sx()),
            E::Sum(v, o, b) => format!("(sum {v} {} {})", o.sx(), b.sx()),
        }
    }

    /// Does the rendering start with an identifier or `(`? (A juxtaposed
    /// factor must.)
    fn starts_with_name_or_paren(&self) -> bool {
        match self {
            E::Path(_) | E::Call(..) => true,
            E::Pow(b, _) => b.starts_with_name_or_paren(),
            _ => false,
        }
    }
}

fn sp(rng: &mut Rng) -> &'static str {
    rng.pick(&[" ", " ", " ", "  ", "\t", "\n"])
}

/// Render with the fewest parentheses the grammar allows, so precedence and
/// associativity are what the parser must recover.
fn render(e: &E, rng: &mut Rng) -> String {
    let wrap = |x: &E, need: bool, rng: &mut Rng| {
        let s = render(x, rng);
        if need { format!("({s})") } else { s }
    };
    let minus = |rng: &mut Rng| *rng.pick(&["-", "-", "\u{2212}"]);
    match e {
        E::Num(t) => t.clone(),
        E::Qty(_, _, written) => written.clone(),
        E::Path(p) => p.clone(),
        E::Call(c, args) => {
            let callee = if c == "sqrt" && rng.chance(1, 3) {
                "\u{221a}".to_string()
            } else {
                c.clone()
            };
            let args: Vec<String> = args.iter().map(|a| render(a, rng)).collect();
            format!("{callee}({})", args.join(", "))
        }
        E::Neg(x) => {
            let inner = wrap(x, x.level() < 7, rng);
            let m = minus(rng);
            // Two ASCII minus signs in a row start a comment.
            let gap = if inner.starts_with('-') { " " } else { "" };
            format!("{m}{gap}{inner}")
        }
        E::Not(x) => format!("not {}", wrap(x, x.level() < 3, rng)),
        E::Bin(op, l, r) => {
            let (ll, rl) = match *op {
                "or" => (1, 2),
                "and" => (2, 3),
                "+" | "-" => (5, 6),
                "*" | "/" => (6, 7),
                _ => (5, 5), // comparisons: operands are additive
            };
            let ls = wrap(l, l.level() < ll, rng);
            let rs = wrap(r, r.level() < rl, rng);
            let o = match *op {
                "*" if rng.chance(1, 4) => "\u{b7}",
                "/" if rng.chance(1, 4) => "\u{f7}",
                "-" if rng.chance(1, 4) => "\u{2212}",
                "<=" if rng.chance(1, 4) => "\u{2264}",
                ">=" if rng.chance(1, 4) => "\u{2265}",
                "!=" if rng.chance(1, 4) => "\u{2260}",
                o => o,
            };
            format!("{ls}{}{o}{}{rs}", sp(rng), sp(rng))
        }
        E::Juxt(n, r) => {
            let need = r.level() < 9 || !r.starts_with_name_or_paren();
            format!("{n}{}{}", sp(rng), wrap(r, need, rng))
        }
        E::Pow(b, x) => {
            let bs = wrap(b, b.level() < 10, rng);
            if let E::Num(t) = &**x
                && (t == "2" || t == "3")
                && rng.chance(1, 3)
            {
                return format!("{bs}{}", if t == "2" { "\u{b2}" } else { "\u{b3}" });
            }
            format!("{bs}^{}", render_exponent(x, rng))
        }
        E::If(c, t, x) => format!(
            "if {} then {} else {}",
            render(c, rng),
            render(t, rng),
            render(x, rng)
        ),
        E::Sum(v, o, b) => {
            let (kw, inn) = if rng.chance(1, 3) {
                ("\u{3a3}", "\u{2208}")
            } else {
                ("sum", "in")
            };
            format!(
                "{kw} over {v} {inn} {} : {}",
                render(o, rng),
                render(b, rng)
            )
        }
    }
}

/// `exponent = "-" exponent | power`.
fn render_exponent(x: &E, rng: &mut Rng) -> String {
    match x {
        E::Neg(inner) => {
            let s = render_exponent(inner, rng);
            let gap = if s.starts_with('-') { " " } else { "" };
            format!("-{gap}{s}")
        }
        _ if x.level() >= 9 => render(x, rng),
        _ => format!("({})", render(x, rng)),
    }
}

fn gen_number(rng: &mut Rng) -> String {
    // Every form of section 2.1: `5`, `5.25`, `.5`, `5.`.
    let mut t = match rng.below(8) {
        0 => format!(".{}", rng.digits(1, 2)),
        1 => format!("{}.", rng.digits(1, 3)),
        _ => rng.digits(1, 3),
    };
    if !t.contains('.') && rng.chance(1, 3) {
        t.push('.');
        t.push_str(&rng.digits(1, 2));
    }
    if rng.chance(1, 6) {
        t.push_str(&format!(
            "{}{}{}",
            rng.pick(&["e", "E"]),
            rng.pick(&["", "-", "+"]),
            rng.digits(1, 2)
        ));
    }
    t
}

/// A unit product as written, its factors, and the rendering spelled
/// with Unicode where the grammar allows.
fn gen_unit(rng: &mut Rng) -> (String, Vec<(String, i32)>) {
    let mut written = String::new();
    let mut factors = Vec::new();
    for k in 0..1 + rng.below(3) {
        let u = *rng.pick(UNITS);
        let div = k > 0 && rng.chance(1, 2);
        if k > 0 {
            let op = if div {
                *rng.pick(&["/", "/", "\u{f7}"])
            } else {
                *rng.pick(&["*", "*", "\u{b7}"])
            };
            written.push_str(&format!(
                "{}{op}{}",
                rng.pick(&["", " "]),
                rng.pick(&["", " "])
            ));
        }
        written.push_str(u);
        let mut p = 1;
        if rng.chance(1, 4) {
            let n = 1 + rng.below(3) as i32;
            let neg = rng.chance(1, 3);
            if !neg && (n == 2 || n == 3) && rng.chance(1, 2) {
                written.push(if n == 2 { '\u{b2}' } else { '\u{b3}' });
            } else {
                written.push_str(&format!("^{}{n}", if neg { "-" } else { "" }));
            }
            p = if neg { -n } else { n };
        }
        factors.push((u.to_string(), if div { -p } else { p }));
    }
    (written, factors)
}

fn gen_expr(rng: &mut Rng, depth: usize) -> E {
    if depth == 0 {
        return match rng.below(3) {
            0 => E::Num(gen_number(rng)),
            _ => E::Path(rng.pick(NAMES).to_string()),
        };
    }
    let d = depth - 1;
    let sub = |rng: &mut Rng| Box::new(gen_expr(rng, d));
    match rng.below(16) {
        0 => E::Num(gen_number(rng)),
        1 => E::Path(rng.pick(NAMES).to_string()),
        2 => {
            let n = gen_number(rng);
            let (u, f) = gen_unit(rng);
            E::Qty(n.clone(), f, format!("{n}{}{u}", rng.pick(&["", " "])))
        }
        3 => {
            let args = (0..rng.below(3)).map(|_| gen_expr(rng, d)).collect();
            E::Call(rng.pick(CALLEES).to_string(), args)
        }
        4 => E::Neg(sub(rng)),
        5 => E::Not(sub(rng)),
        6 => E::Bin(rng.pick(&["or", "and"]), sub(rng), sub(rng)),
        7 => E::Bin(
            rng.pick(&["<", "<=", ">", ">=", "==", "!="]),
            sub(rng),
            sub(rng),
        ),
        8 | 9 => E::Bin(rng.pick(&["+", "-"]), sub(rng), sub(rng)),
        10 | 11 => E::Bin(rng.pick(&["*", "/"]), sub(rng), sub(rng)),
        12 => E::Juxt(gen_number(rng), sub(rng)),
        13 => {
            let e = if rng.chance(1, 3) {
                E::Neg(sub(rng))
            } else {
                gen_expr(rng, d)
            };
            E::Pow(sub(rng), Box::new(e))
        }
        14 => E::If(sub(rng), sub(rng), sub(rng)),
        _ => E::Sum(rng.pick(&["b", "k", "i"]).to_string(), sub(rng), sub(rng)),
    }
}

/// Lex and parse a lone expression, the character rules first.
fn parse_expr(src: &str) -> Result<String, String> {
    let text = rlx::chars::prepass(src.as_bytes()).map_err(|d| d[0].message.clone())?;
    let (toks, d) = lexer::lex(text);
    if let Some(d) = d.first() {
        return Err(d.message.clone());
    }
    parser::parse_expr(&toks)
        .map(|e| e.sexpr())
        .map_err(|d| d.message)
}

#[test]
fn expressions() {
    let mut rng = Rng::new(0xE4A2);
    let mut t = Tally::new("rlx expression");
    let alphabet = [
        'a', '2', '.', ' ', '-', '+', '*', '/', '^', '(', ')', ',', '<', '=', 'm', 's', 'e',
        '\u{b2}', '\u{2212}',
    ];
    for _ in 0..CASES {
        let e = gen_expr(&mut rng, 4);
        let s = render(&e, &mut rng);
        t.cases += 1;
        match guarded(|| parse_expr(&s)) {
            Ok(Ok(got)) if got == e.sx() => t.accepted += 1,
            other => t.fail(format!("{s:?}: grammar {}, parser {other:?}", e.sx())),
        }

        // Near-misses the grammar refuses, each built from the valid string.
        let a = render(&gen_expr(&mut rng, 2), &mut rng);
        let b = render(&gen_expr(&mut rng, 2), &mut rng);
        let refused = [
            // A juxtaposition the grammar has no rule for: a name or a
            // number after a complete expression.
            format!("({s}) {}", rng.pick(NAMES)),
            format!("({s}) {}", gen_number(&mut rng)),
            // Comparisons do not chain.
            format!("({a}) < ({b}) <= x1"),
            // Unclosed, and a missing operand.
            format!("({s}"),
            format!("{s} +"),
            // A refused character, anywhere.
            insert_at(&mut rng, &s, NO_MEANING),
            insert_at(&mut rng, &s, REFUSED_ANYWHERE),
            // A version where a number belongs; a second point.
            format!("{s} + 1.0.0"),
            format!("{s} + 5.5."),
            // An exponent is an atom: no quantity, no juxtaposition.
            format!("({s})^2 m"),
            // `√` is the twin of `sqrt(`, never a prefix operator.
            format!("\u{221a}a + ({s})"),
        ];
        for m in refused {
            t.cases += 1;
            match guarded(|| parse_expr(&m)) {
                Ok(Err(_)) => {}
                other => t.fail(format!("{m:?}: the grammar refuses it, parser {other:?}")),
            }
        }
        // Random edits: never a panic.
        for _ in 0..2 {
            let m = mutate(&mut rng, &s, &alphabet);
            t.cases += 1;
            if let Err(p) = guarded(|| parse_expr(&m)) {
                t.fail(format!("{m:?}: panicked: {p}"));
            }
        }
    }
    t.finish(&[]);
}

// ---------------------------------------------------------------------------
// 6.3 Files
// ---------------------------------------------------------------------------

const DIMS: &[&str] = &[
    "Time",
    "Velocity",
    "Length / Time^2",
    "1 / Time",
    "Length * Mass",
    "Fraction",
    "Velocity^-1",
];
const KEY_PATHS: &[&str] = &[
    "hazard.entry_speed",
    "settle.decel",
    "speed_limit",
    "settle.a_ebd",
];

/// One item: its text, and the variant it must parse to.
fn gen_item(rng: &mut Rng, plain: bool, fn_no: &mut usize) -> (String, &'static str) {
    let expr = |rng: &mut Rng| render(&gen_expr(rng, 2), rng);
    let doc = |rng: &mut Rng| {
        if plain || rng.chance(1, 2) {
            String::new()
        } else {
            format!(
                " \"{}\"",
                rng.pick(&[
                    "entry speed",
                    "say \\\"hi\\\"",
                    "μ ≤ 1 -- not a comment",
                    "a \\\\ b"
                ])
            )
        }
    };
    let dim = |rng: &mut Rng| rng.pick(DIMS).to_string();
    let where_ = |rng: &mut Rng| {
        if rng.chance(1, 2) {
            return String::new();
        }
        let n = 1 + rng.below(2);
        let bs: Vec<String> = (0..n)
            .map(|i| format!("{} = {}", ["w_a", "w_b"][i], expr(rng)))
            .collect();
        format!(" where {}", bs.join(" and "))
    };
    let body = |rng: &mut Rng| {
        let mut s = expr(rng);
        s.push_str(&where_(rng));
        if rng.chance(1, 2) {
            let g1 = "increasing in a, b.hi";
            let g2 = "decreasing in v0";
            s.push_str(&format!(
                " worst_case: {g1}{}{g2}",
                rng.pick(&["; ", "\n  "])
            ));
        }
        if rng.chance(1, 2) {
            let lo = rng.pick(&["(", "["]);
            let hi = rng.pick(&[")", "]"]);
            s.push_str(&format!(
                " domain: v0 {} {lo}0 m/s, 5 m/s{hi}, {} > 0",
                rng.pick(&["in", "\u{2208}"]),
                rng.pick(NAMES)
            ));
        }
        s
    };
    match rng.below(9) {
        0 => (
            format!(
                "requires vehicle.base >= 1.0.0{}",
                if rng.chance(1, 2) { ", < 2.0.0" } else { "" }
            ),
            "Requires",
        ),
        1 => (
            format!("dimension Flow{} = {}", rng.below(9), dim(rng)),
            "Dimension",
        ),
        2 => {
            let ty = match rng.below(3) {
                0 => format!("param {} magnitude unit m/s^2", dim(rng)),
                1 => format!(
                    "table Velocity {} Acceleration",
                    rng.pick(&["->", "\u{2192}"])
                ),
                _ => dim(rng),
            };
            let default = if rng.chance(1, 2) {
                format!(" = {}", expr(rng))
            } else {
                String::new()
            };
            (
                format!("key {} : {ty}{default}{}", rng.pick(KEY_PATHS), doc(rng)),
                "Key",
            )
        }
        3 => {
            let default = if rng.chance(1, 2) {
                format!(" = {}", expr(rng))
            } else {
                String::new()
            };
            (
                format!(
                    "input in_{} : {}{default}{}",
                    rng.below(9),
                    dim(rng),
                    doc(rng)
                ),
                "Input",
            )
        }
        4 => (
            format!("derive settle.time : Time = {}", body(rng)),
            "Derive",
        ),
        5 => (
            format!("check fits_{} : {}", rng.below(9), body(rng)),
            "Check",
        ),
        6 => (
            format!(
                "report r_{} : {} = {}{}",
                rng.below(9),
                dim(rng),
                expr(rng),
                where_(rng)
            ),
            "Report",
        ),
        _ => {
            *fn_no += 1;
            let params = ["", "a: Time", "a: Time, b: Velocity"][rng.below(3)];
            (
                format!(
                    "fn g{fn_no}({params}) {} Time = {}{}",
                    rng.pick(&["->", "\u{2192}"]),
                    expr(rng),
                    where_(rng)
                ),
                "Fn",
            )
        }
    }
}

fn gen_file(rng: &mut Rng, plain: bool) -> (String, Vec<&'static str>) {
    let mut text = format!(
        "extension vehicle.t{} {}.{}.{}\n",
        rng.below(9),
        rng.digits(1, 1),
        rng.digits(1, 1),
        rng.digits(1, 2)
    );
    let mut kinds = vec!["Extension"];
    let mut fn_no = 0;
    for _ in 0..1 + rng.below(5) {
        if !plain && rng.chance(1, 4) {
            text.push_str("-- a comment: ≤ \"not a string\n");
        }
        let (item, kind) = gen_item(rng, plain, &mut fn_no);
        text.push_str(&item);
        text.push('\n');
        kinds.push(kind);
    }
    (text, kinds)
}

fn item_kind(i: &rlx::ast::Item) -> &'static str {
    use rlx::ast::Item;
    match i {
        Item::Extension(_) => "Extension",
        Item::Requires(_) => "Requires",
        Item::Dimension(_) => "Dimension",
        Item::Key(_) => "Key",
        Item::Input(_) => "Input",
        Item::Derive(_) => "Derive",
        Item::Check(_) => "Check",
        Item::Report(_) => "Report",
        Item::Fn(_) => "Fn",
    }
}

fn parse_file(src: &str) -> Result<Vec<&'static str>, String> {
    rlx::parse_source(src.as_bytes())
        .map(|s| s.file.items.iter().map(item_kind).collect())
        .map_err(|d| d[0].message.clone())
}

/// Replace the first occurrence of `from` after the header line.
fn break_body(s: &str, from: &str, to: &str) -> Option<String> {
    let nl = s.find('\n')?;
    let at = s[nl..].find(from)? + nl;
    Some(format!("{}{to}{}", &s[..at], &s[at + from.len()..]))
}

#[test]
fn files() {
    let mut rng = Rng::new(0xF11E);
    let mut t = Tally::new("rlx file");
    let alphabet = [
        'a', '1', '.', ' ', '\n', ':', '=', '-', '>', '"', '(', ')', ',', ';', 'k', 'e', 'y',
    ];
    for _ in 0..CASES / 2 {
        let plain = rng.chance(1, 3);
        let (s, kinds) = gen_file(&mut rng, plain);
        t.cases += 1;
        match guarded(|| parse_file(&s)) {
            Ok(Ok(got)) if got == kinds => t.accepted += 1,
            other => t.fail(format!("{s:?}: grammar {kinds:?}, parser {other:?}")),
        }

        let mut refused: Vec<String> = Vec::new();
        // A required token removed. The header's version; an item's `:`;
        // `=` before a body; `->` in a table or fn type.
        refused.push(s.replacen(
            s.lines().next().unwrap(),
            s.lines().next().unwrap().rsplit_once(' ').unwrap().0,
            1,
        ));
        for (from, to) in [
            (" : ", " "),
            (" = ", " "),
            ("->", " "),
            ("\u{2192}", " "),
            (" then ", " "),
        ] {
            refused.extend(break_body(&s, from, to));
        }
        // A second header; a clause out of order; an item word that is not
        // one; a reserved word as a name; a lone `1` as a dimension.
        refused.push(format!("{s}extension other.x 1.0.0\n"));
        refused.push(format!(
            "{s}check c : a > 0 domain: v0 in (0 s, 1 s] where q = 1\n"
        ));
        refused.push(format!("{s}item x : Time\n"));
        refused.push(format!("{s}key in : Time\n"));
        refused.push(format!("{s}input z : 1\n"));
        refused.push(format!("{s}check c : a < b < x1\n"));
        refused.push(format!("{s}input z : Time \"unterminated\n"));
        // A refused character: anywhere for the character layer; outside
        // strings and comments for an ASCII one with no meaning.
        refused.push(insert_at(&mut rng, &s, REFUSED_ANYWHERE));
        if plain {
            let body_at = s.find('\n').unwrap();
            let (head, rest) = s.split_at(body_at);
            refused.push(format!("{head}{}", insert_at(&mut rng, rest, NO_MEANING)));
        }
        for m in refused {
            t.cases += 1;
            match guarded(|| parse_file(&m)) {
                Ok(Err(_)) => {}
                other => t.fail(format!("{m:?}: the grammar refuses it, parser {other:?}")),
            }
        }
        for _ in 0..2 {
            let m = mutate(&mut rng, &s, &alphabet);
            t.cases += 1;
            if let Err(p) = guarded(|| parse_file(&m)) {
                t.fail(format!("{m:?}: panicked: {p}"));
            }
        }
    }
    t.finish(&[]);
}

// ---------------------------------------------------------------------------
// 6.5 A contract's quantity literal
// ---------------------------------------------------------------------------

/// The reference recognizer: `Some((si, dim))` for a string in the
/// language of section 6.5, `None` otherwise.
mod quantity_ref {
    #[derive(Debug, Clone, PartialEq)]
    enum Tok {
        Num(String),
        Ident(String),
        Minus,
        Star,
        Slash,
        Caret,
        LParen,
        RParen,
        Other,
    }

    fn lex(s: &str) -> Option<Vec<Tok>> {
        let b: Vec<char> = s.chars().collect();
        // The character layer: refused anywhere.
        if b.iter().any(|&c| {
            super::REFUSED_ANYWHERE.contains(&c) || (c.is_control() && c != '\n' && c != '\t')
        }) {
            return None;
        }
        let mut i = 0;
        let mut out = Vec::new();
        while i < b.len() {
            let c = b[i];
            if matches!(c, ' ' | '\t' | '\n') {
                i += 1;
            } else if c == '-' && b.get(i + 1) == Some(&'-') {
                while i < b.len() && b[i] != '\n' {
                    i += 1;
                }
            } else if c.is_ascii_digit()
                || (c == '.' && b.get(i + 1).is_some_and(char::is_ascii_digit))
            {
                // Section 2.1's number: YAML 1.2's float without a sign.
                let start = i;
                let digits = |i: &mut usize| {
                    while *i < b.len() && b[*i].is_ascii_digit() {
                        *i += 1;
                    }
                };
                digits(&mut i);
                let dot_digit = |i: usize| {
                    b.get(i) == Some(&'.') && b.get(i + 1).is_some_and(char::is_ascii_digit)
                };
                if b.get(i) == Some(&'.') {
                    let whole = i > start;
                    i += 1;
                    let f0 = i;
                    digits(&mut i);
                    if whole && i > f0 && dot_digit(i) {
                        return None; // a version, never a quantity
                    }
                }
                if matches!(b.get(i), Some('e' | 'E')) {
                    let mut j = i + 1;
                    if matches!(b.get(j), Some('+' | '-')) {
                        j += 1;
                    }
                    if b.get(j).is_some_and(char::is_ascii_digit) {
                        i = j;
                        digits(&mut i);
                    }
                }
                out.push(Tok::Num(b[start..i].iter().collect()));
            } else if c.is_ascii_alphabetic()
                || c == '_'
                || (!c.is_ascii() && c.is_alphabetic() && c != '\u{3a3}')
            {
                let start = i;
                while i < b.len()
                    && (b[i].is_ascii_alphanumeric()
                        || b[i] == '_'
                        || b[i] == '\''
                        || (!b[i].is_ascii() && b[i].is_alphabetic()))
                {
                    i += 1;
                }
                let w: String = b[start..i].iter().collect();
                // Only unit symbols can stand here, and they are ASCII; a
                // non-ASCII letter is refused by the identifier rules or is
                // not a unit, either way refused.
                out.push(if w.is_ascii() {
                    Tok::Ident(w)
                } else {
                    Tok::Other
                });
            } else {
                i += 1;
                let tok = match c {
                    '-' | '\u{2212}' => Tok::Minus,
                    '*' | '\u{b7}' => Tok::Star,
                    '/' | '\u{f7}' => Tok::Slash,
                    '^' => Tok::Caret,
                    '\u{b2}' | '\u{b3}' => {
                        out.push(Tok::Caret);
                        Tok::Num(if c == '\u{b2}' { "2" } else { "3" }.into())
                    }
                    '(' => Tok::LParen,
                    ')' => Tok::RParen,
                    _ => Tok::Other,
                };
                out.push(tok);
            }
        }
        if out.contains(&Tok::Other) {
            return None;
        }
        Some(out)
    }

    struct P {
        t: Vec<Tok>,
        at: usize,
    }

    impl P {
        fn peek(&self, n: usize) -> Option<&Tok> {
            self.t.get(self.at + n)
        }
        fn unit_at(&self, n: usize) -> bool {
            matches!(self.peek(n), Some(Tok::Ident(s)) if rlx::units::is_unit(s))
        }
        fn power(&mut self) -> Option<i32> {
            if self.peek(0) != Some(&Tok::Caret) {
                return Some(1);
            }
            self.at += 1;
            let neg = self.peek(0) == Some(&Tok::Minus);
            if neg {
                self.at += 1;
            }
            let Some(Tok::Num(t)) = self.peek(0).cloned() else {
                return None;
            };
            if !t.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            self.at += 1;
            let n: i32 = t.parse().ok()?;
            Some(if neg { -n } else { n })
        }
        /// `q = "-" q | "(" q ")" | NUMBER unit`.
        fn q(&mut self) -> Option<(f64, [i32; 7], f64)> {
            match self.peek(0)?.clone() {
                Tok::Minus => {
                    self.at += 1;
                    let (v, d, s) = self.q()?;
                    Some((-v, d, s))
                }
                Tok::LParen => {
                    self.at += 1;
                    let r = self.q()?;
                    (self.peek(0) == Some(&Tok::RParen)).then(|| self.at += 1)?;
                    Some(r)
                }
                Tok::Num(t) => {
                    self.at += 1;
                    let v: f64 = t.parse().ok().filter(|v: &f64| v.is_finite())?;
                    if !self.unit_at(0) {
                        return None; // a bare number, or a juxtaposition
                    }
                    let mut dim = [0i32; 7];
                    let mut scale = 1.0;
                    let mut div = false;
                    loop {
                        let Some(Tok::Ident(n)) = self.peek(0).cloned() else {
                            return None;
                        };
                        self.at += 1;
                        let p = self.power()?;
                        let p = if div { -p } else { p };
                        let u = rlx::units::lookup(&n)?;
                        for (d, e) in dim.iter_mut().zip(u.dim) {
                            *d = d.checked_add(e.checked_mul(p)?)?;
                        }
                        scale *= u.scale.powi(p);
                        if matches!(self.peek(0), Some(Tok::Star | Tok::Slash)) && self.unit_at(1) {
                            div = self.peek(0) == Some(&Tok::Slash);
                            self.at += 1;
                        } else {
                            break;
                        }
                    }
                    Some((v, dim, scale))
                }
                _ => None,
            }
        }
    }

    pub fn parse(s: &str) -> Option<(f64, [i32; 7])> {
        let t = lex(s.trim())?;
        let mut p = P { t, at: 0 };
        let (v, d, scale) = p.q()?;
        (p.at == p.t.len()).then_some((v * scale, d))
    }
}

fn close(a: f64, b: f64) -> bool {
    a == b || (a - b).abs() <= 1e-12 * a.abs().max(b.abs())
}

#[test]
fn quantity_literal() {
    let mut rng = Rng::new(0x9A7);
    let mut t = Tally::new("contract quantity");
    let alphabet = [
        '0', '5', '.', 'e', '-', '\u{2212}', ' ', '\t', 'm', 's', 'k', 'W', 'h', '/', '*',
        '\u{b7}', '^', '\u{b2}', '(', ')', '\u{a0}', '\u{b5}', '\r', '\u{200b}', '2', 'E', '+',
        'x',
    ];
    let check = |t: &mut Tally, s: &str| {
        t.cases += 1;
        let want = quantity_ref::parse(s);
        let got = guarded(|| value::quantity_literal(s));
        match (&want, &got) {
            (Some((v, d)), Ok(Ok(q))) if close(*v, q.si) && *d == q.dim.0 => t.accepted += 1,
            (None, Ok(Err(_))) => {}
            _ => t.fail(format!(
                "{s:?}: grammar {want:?}, parser {:?}",
                got.map(|r| r.map(|q| (q.si, q.dim.0)).map_err(|d| d.message))
            )),
        }
    };
    for s in [
        "5 Wh^2147483647",
        "(5 m)",
        "- (\u{2212}5 m)",
        "5",
        "5 m s",
        "1.0.0 m",
        "5. m",
        ".5 m",
        "5 m^2.0",
        "--5 m",
        "5 m\r",
        "5\u{a0}m",
    ] {
        check(&mut t, s);
    }
    for _ in 0..CASES * 2 {
        let n = gen_number(&mut rng);
        let (u, _) = gen_unit(&mut rng);
        let sign = ["", "", "-", "- ", "\u{2212}", "- -"][rng.below(6)];
        let s = format!(
            "{}{sign}{n}{}{u}{}",
            rng.pick(&["", " "]),
            rng.pick(&["", " ", "\t"]),
            rng.pick(&["", " ", "\n"])
        );
        assert!(
            quantity_ref::parse(&s).is_some(),
            "generator left the grammar: {s:?}"
        );
        check(&mut t, &s);
        for _ in 0..3 {
            let m = mutate(&mut rng, &s, &alphabet);
            check(&mut t, &m);
        }
    }
    t.finish(&[]);
}
