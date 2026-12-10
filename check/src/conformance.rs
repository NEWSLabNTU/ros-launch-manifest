//! The conformance suite of contract-semantics.md section 5.2, as data.
//!
//! Each case is a directory under `conformance/` holding `contract.yaml` and
//! `case.json`. The case names the register entry it holds, the rules it
//! judges, and the findings those rules must produce (rule id and contract
//! path), or the parse error the contract must fail with. Findings of other
//! rules are ignored, so a case states one meaning and nothing else.
//!
//! rlm runs every case in its own tests. A consumer runs them at the tag it
//! pins (`run_all`), so a semantic change reaching it fails loudly instead of
//! compiling and meaning something else:
//!
//! ```ignore
//! #[test]
//! fn rlm_conformance() {
//!     ros_launch_manifest_check::conformance::run_all().unwrap();
//! }
//! ```

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::{judge_links_on_target, run_checks};
use ros_launch_manifest_types::{measured::Measured, parse::parse_manifest_str};

/// The suite's directory, in whatever checkout cargo produced.
pub fn conformance_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../conformance")
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    /// The register entry (or decision) the case holds, for the report.
    register: String,
    /// The rules whose findings are compared.
    #[serde(default)]
    rules: Vec<String>,
    /// The findings expected from those rules, as (rule, path).
    #[serde(default)]
    expect: Vec<Expected>,
    /// The contract must fail to parse with an error containing this.
    #[serde(default)]
    parse_error_contains: Option<String>,
    /// Judge links on this target (`judge_links_on_target`).
    #[serde(default)]
    target: Option<Target>,
}

#[derive(Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord, Clone)]
#[serde(deny_unknown_fields)]
struct Expected {
    rule: String,
    path: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    name: String,
    #[serde(default)]
    measured: Measured,
}

/// Run one case directory. `Err` names what differed.
pub fn run_case(dir: &Path) -> Result<(), String> {
    let read = |f: &str| {
        std::fs::read_to_string(dir.join(f)).map_err(|e| format!("{}: {e}", dir.join(f).display()))
    };
    let case: Case =
        serde_json::from_str(&read("case.json")?).map_err(|e| format!("case.json: {e}"))?;
    let text = read("contract.yaml")?;
    let parsed = parse_manifest_str(&text);
    if let Some(want) = &case.parse_error_contains {
        return match parsed {
            Err(e) if e.to_string().contains(want.as_str()) => Ok(()),
            Err(e) => Err(format!(
                "[{}] parse error did not contain {want:?}: {e}",
                case.register
            )),
            Ok(_) => Err(format!(
                "[{}] parsed, expected an error containing {want:?}",
                case.register
            )),
        };
    }
    let manifest = parsed.map_err(|e| format!("[{}] does not parse: {e}", case.register))?;
    let mut found: Vec<Expected> = run_checks(&manifest)
        .diagnostics
        .into_iter()
        .chain(
            case.target
                .as_ref()
                .map(|t| judge_links_on_target(&manifest, &t.name, &t.measured))
                .unwrap_or_default(),
        )
        .filter(|d| case.rules.contains(&d.rule_id))
        .map(|d| Expected {
            rule: d.rule_id,
            path: d.path,
        })
        .collect();
    found.sort();
    found.dedup();
    let mut want = case.expect.clone();
    want.sort();
    if found != want {
        return Err(format!(
            "[{}] {}: expected {want:?}, found {found:?}",
            case.register,
            dir.display()
        ));
    }
    Ok(())
}

/// Run every case; `Err` lists every case that failed.
pub fn run_all() -> Result<usize, String> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(conformance_dir())
        .map_err(|e| format!("{}: {e}", conformance_dir().display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join("case.json").exists())
        .collect();
    dirs.sort();
    let failures: Vec<String> = dirs.iter().filter_map(|d| run_case(d).err()).collect();
    if failures.is_empty() {
        Ok(dirs.len())
    } else {
        Err(failures.join("\n"))
    }
}
