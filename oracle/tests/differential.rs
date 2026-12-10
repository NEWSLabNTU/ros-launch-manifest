//! contract-semantics.md 4.2 and 5.2, stage F2: the checker and the Datalog
//! oracle agree, rule by rule, on which `(rule, path)` findings a contract
//! has. Run over the fixture corpus, the conformance cases and seeded random
//! manifests; any disagreement is a defect in one of the two.

use std::collections::BTreeSet;

use ros_launch_manifest_oracle::{COVERED, findings};
use ros_launch_manifest_types::parse::parse_manifest_str;

fn checker(text: &str) -> Option<BTreeSet<(String, String)>> {
    let m = parse_manifest_str(text).ok()?;
    Some(
        ros_launch_manifest_check::run_checks(&m)
            .diagnostics
            .into_iter()
            .filter(|d| COVERED.contains(&d.rule_id.as_str()))
            .map(|d| (d.rule_id, d.path))
            .collect(),
    )
}

fn agree(label: &str, text: &str) -> Result<bool, String> {
    let Some(want) = checker(text) else {
        return Ok(false);
    };
    let got = findings(&parse_manifest_str(text).unwrap());
    if got == want {
        Ok(true)
    } else {
        let only_checker: Vec<_> = want.difference(&got).collect();
        let only_oracle: Vec<_> = got.difference(&want).collect();
        Err(format!(
            "{label}: checker only {only_checker:?}, oracle only {only_oracle:?}\n{text}"
        ))
    }
}

fn corpus() -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut out = Vec::new();
    for dir in ["tests/fixtures", "conformance"] {
        let Ok(entries) = std::fs::read_dir(root.join(dir)) else {
            continue;
        };
        for e in entries.flatten() {
            for name in ["manifest.yaml", "contract.yaml"] {
                let p = e.path().join(name);
                if let Ok(t) = std::fs::read_to_string(&p) {
                    out.push((p.display().to_string(), t));
                }
            }
        }
    }
    out.sort();
    out
}

#[test]
fn the_oracle_agrees_with_the_checker_on_the_corpus() {
    let mut checked = 0;
    let mut failures = Vec::new();
    for (label, text) in corpus() {
        match agree(&label, &text) {
            Ok(true) => checked += 1,
            Ok(false) => {}
            Err(e) => failures.push(e),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
    assert!(checked >= 20, "only {checked} corpus contracts parsed");
}

/// A small deterministic generator (xorshift), so a failure reproduces.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn coin(&mut self) -> bool {
        self.below(2) == 0
    }
    fn pick<'a>(&mut self, xs: &'a [&'a str]) -> &'a str {
        xs[self.below(xs.len() as u64) as usize]
    }
}

const NODES: &[&str] = &["n1", "n2", "n3"];
const EPS: &[&str] = &["a", "b", "c"];

fn random_manifest(rng: &mut Rng) -> String {
    let mut y = String::from("version: 1\nnodes:\n");
    let mut any = false;
    for (i, n) in NODES.iter().enumerate() {
        if i > 0 && rng.below(4) == 0 {
            continue;
        }
        any = true;
        y.push_str(&format!("  {n}:\n"));
        // Each endpoint name in at most one kind: the parser refuses a
        // duplicate (so `endpoint-unique` never sees one).
        let mut by_kind: std::collections::BTreeMap<&str, Vec<String>> = Default::default();
        for e in EPS {
            let kind = match rng.below(5) {
                0 => continue,
                1 => "pub",
                2 => "sub",
                3 => "srv",
                _ => "cli",
            };
            let props = match kind {
                "sub" if rng.below(3) == 0 => "{ sampled: true }",
                "pub" if rng.below(4) == 0 => "{ qos: { durability: transient_local } }",
                "pub" if rng.below(4) == 0 => "{ qos: { durability: volatile } }",
                _ => "{}",
            };
            by_kind
                .entry(kind)
                .or_default()
                .push(format!("{e}: {props}"));
        }
        for (kind, items) in &by_kind {
            y.push_str(&format!("    {kind}: {{ {} }}\n", items.join(", ")));
        }
        let mut paths = String::new();
        for p in ["p1", "p2"] {
            if rng.coin() {
                continue;
            }
            let trigger = match rng.below(6) {
                0 => String::new(),
                1 => "trigger: { timer: { rate: 10Hz } }, ".into(),
                2 => "trigger: once, ".into(),
                3 => "trigger: aperiodic, ".into(),
                _ => format!("trigger: {{ input: [{}] }}, ", rng.pick(EPS)),
            };
            let out = if rng.coin() { rng.pick(EPS) } else { "" };
            paths.push_str(&format!("      {p}: {{ {trigger}output: [{out}] }}\n"));
        }
        if !paths.is_empty() {
            y.push_str("    paths:\n");
            y.push_str(&paths);
        }
        if by_kind.is_empty() && paths.is_empty() {
            y.push_str("    pub: { z: {} }\n");
        }
    }
    assert!(any);
    let refs = |rng: &mut Rng| -> String {
        let k = rng.below(3);
        (0..k)
            .map(|_| format!("{}/{}", rng.pick(NODES), rng.pick(EPS)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    y.push_str("topics:\n");
    for t in ["t1", "t2", "t3"] {
        let ext = match rng.below(5) {
            0 => ", external: pub",
            1 => ", external: sub",
            2 => ", external: both",
            _ => "",
        };
        let qos = if rng.below(4) == 0 {
            ", qos: { durability: transient_local }"
        } else {
            ""
        };
        y.push_str(&format!(
            "  {t}: {{ type: T, pub: [{}], sub: [{}]{ext}{qos} }}\n",
            refs(rng),
            refs(rng)
        ));
    }
    y.push_str("services:\n");
    for s in ["s1", "a"] {
        let ty = if rng.below(5) == 0 { "\"\"" } else { "T" };
        let ext = match rng.below(5) {
            0 => ", external: server",
            1 => ", external: client",
            _ => "",
        };
        y.push_str(&format!(
            "  {s}: {{ type: {ty}, server: [{}], client: [{}]{ext} }}\n",
            refs(rng),
            refs(rng)
        ));
    }
    if rng.coin() {
        let trig = if rng.coin() {
            "trigger: { input: [t1] }, "
        } else {
            ""
        };
        y.push_str(&format!(
            "event_chains:\n  c1: {{ {trig}output: [t2], max_latency: 10ms }}\n"
        ));
    }
    y
}

#[test]
fn the_oracle_agrees_with_the_checker_on_random_manifests() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let (mut parsed, mut failures) = (0, Vec::new());
    for i in 0..3000 {
        let text = random_manifest(&mut rng);
        match agree(&format!("random #{i}"), &text) {
            Ok(true) => parsed += 1,
            Ok(false) => {}
            Err(e) => {
                failures.push(e);
                if failures.len() >= 3 {
                    break;
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
    assert!(
        parsed >= 1500,
        "only {parsed} of 3000 random manifests parsed"
    );
}
