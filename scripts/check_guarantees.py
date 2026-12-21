#!/usr/bin/env python3
"""Check docs/design/guarantees.toml against the proof plan and this tree.

The ledger states, for every property in proof-plan.md section 4, how far each
of four kinds of evidence reaches: a Lean proof (`lean`), static analysis
(`static`), runtime enforcement (`runtime`) and runtime monitoring
(`monitor`). This check refuses:

  * a ledger whose property ids differ from the proof plan's, either way;
  * an unknown status, kind or repo, or a malformed pointer;
  * a `done` or `partial` cell with no evidence, or a `planned` or `n/a` cell
    with some;
  * an rlm pointer that does not resolve in this tree;
  * a `lean-decl` the Lean build did not produce, when `--lean-decls` names
    the build's declaration list.

Pointers into play_launch and nano-ros are checked for form only. Each of
those repositories resolves its own pointers against the ledger at the rlm
tag it pins.

Usage: scripts/check_guarantees.py [--lean-decls FILE] [--self-test]
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

try:
    import tomllib
except ModuleNotFoundError:  # Python < 3.11
    import tomli as tomllib

ROOT = Path(__file__).resolve().parent.parent
LEDGER = ROOT / "docs/design/guarantees.toml"
PLAN = ROOT / "docs/design/proof-plan.md"

COLUMNS = ("lean", "static", "runtime", "monitor")
STATUSES = ("done", "partial", "planned", "n/a")
NEEDS_EVIDENCE = ("done", "partial")
REPOS = ("rlm", "play_launch", "nano-ros")
KINDS = ("lean-decl", "rule", "symbol", "monitor-key", "test")

ID_RE = re.compile(r"^[a-z0-9]+(-[a-z0-9]+)*$")
SYMBOL_RE = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*(::[A-Za-z_][A-Za-z0-9_]*)*$")
TEST_RE = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*$")
LEAN_RE = re.compile(r"^[A-Za-z_][A-Za-z0-9_']*(\.[A-Za-z_][A-Za-z0-9_']*)*$")
PLAN_ROW_RE = re.compile(r"^\|\s*(P\d+[a-z]?)\s*\|")

# Rust crates of this workspace; their non-test sources are what an rlm
# `rule` or `symbol` pointer resolves against.
CRATE_DIRS = ("types", "check", "sched", "model", "derive", "conformance", "oracle", "rlx")


def plan_ids(text: str) -> list[str]:
    """The property ids of section 4's table, in order."""
    ids, inside = [], False
    for line in text.splitlines():
        if line.startswith("## "):
            inside = line.startswith("## 4.")
            continue
        if inside:
            m = PLAN_ROW_RE.match(line)
            if m:
                ids.append(m.group(1))
    return ids


TEST_MOD_RE = re.compile(r"#\[cfg\(test\)\]\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*\{")


def strip_test_modules(text: str) -> str:
    """`text` without its `#[cfg(test)] mod … { … }` blocks.

    Only whole test modules go: a `#[cfg(test)]` on a single item early in a
    file must not hide the file's later non-test items. Braces are counted
    without parsing strings or comments, which is enough for rustfmt'd code.
    """
    out, pos = [], 0
    while (m := TEST_MOD_RE.search(text, pos)) is not None:
        out.append(text[pos:m.start()])
        depth, i = 1, m.end()
        while i < len(text) and depth:
            depth += {"{": 1, "}": -1}.get(text[i], 0)
            i += 1
        pos = i
    out.append(text[pos:])
    return "".join(out)


def rust_sources(root: Path) -> dict[Path, str]:
    """Non-test Rust text per file: tests/ dirs dropped, and each file's
    `#[cfg(test)]` modules removed."""
    out = {}
    for crate in CRATE_DIRS:
        base = root / crate
        if not base.is_dir():
            continue
        for path in sorted(base.rglob("*.rs")):
            rel = path.relative_to(root)
            if "tests" in rel.parts or "target" in rel.parts:
                continue
            out[rel] = strip_test_modules(path.read_text(encoding="utf-8", errors="replace"))
    return out


ITEM_RE = r"\b(?:fn|struct|enum|const|static|trait|mod|type)\s+{name}\b"


def resolve_rule(ref: str, sources: dict[Path, str]) -> str | None:
    lit = f'"{ref}"'
    if any(lit in text for text in sources.values()):
        return None
    return f"no non-test source spells the rule id {lit}"


def resolve_symbol(ref: str, sources: dict[Path, str]) -> str | None:
    segs = ref.split("::")
    last, quals = segs[-1], segs[:-1]
    item = re.compile(ITEM_RE.format(name=re.escape(last)))
    hits = [p for p, text in sources.items() if item.search(text)]
    if quals:
        def qualifies(p: Path) -> bool:
            text = sources[p]
            stems = {part.removesuffix(".rs") for part in p.parts}
            for q in quals:
                if q in stems:
                    continue
                if re.search(rf"\bimpl\b[^{{;]*\b{re.escape(q)}\b", text):
                    continue
                return False
            return True

        hits = [p for p in hits if qualifies(p)]
    if not hits:
        return f"no item `{last}` defined where `{ref}` says"
    if len(hits) > 1:
        where = ", ".join(str(p) for p in hits[:4])
        return f"`{ref}` names {len(hits)} definitions ({where}); qualify it"
    return None


def check(ledger: dict, plan: list[str], sources: dict[Path, str] | None,
          lean_decls: set[str] | None) -> tuple[list[str], list[str]]:
    errors, notes = [], []
    rows = ledger.get("property", [])
    seen: dict[str, int] = {}
    for row in rows:
        pid = row.get("id", "<missing id>")
        seen[pid] = seen.get(pid, 0) + 1
    for pid, n in seen.items():
        if n > 1:
            errors.append(f"{pid}: {n} rows")
    for pid in plan:
        if pid not in seen:
            errors.append(f"{pid}: in proof-plan section 4 but has no ledger row")
    for pid in seen:
        if pid not in plan:
            errors.append(f"{pid}: has a ledger row but is not in proof-plan section 4")

    unchecked_lean = 0
    for row in rows:
        pid = row.get("id", "<missing id>")
        if not row.get("title"):
            errors.append(f"{pid}: no title")
        extra = set(row) - {"id", "title", *COLUMNS}
        if extra:
            errors.append(f"{pid}: unknown key(s) {sorted(extra)}")
        for col in COLUMNS:
            cell = row.get(col)
            where = f"{pid}.{col}"
            if not isinstance(cell, dict):
                errors.append(f"{where}: missing")
                continue
            extra = set(cell) - {"status", "evidence", "note"}
            if extra:
                errors.append(f"{where}: unknown key(s) {sorted(extra)}")
            status = cell.get("status")
            if status not in STATUSES:
                errors.append(f"{where}: status {status!r} is not one of {STATUSES}")
                continue
            evidence = cell.get("evidence", [])
            if status in NEEDS_EVIDENCE and not evidence:
                errors.append(f"{where}: {status} with no evidence")
            if status not in NEEDS_EVIDENCE and evidence:
                errors.append(f"{where}: {status} but names evidence")
            if status == "partial" and not cell.get("note"):
                errors.append(f"{where}: partial with no note saying what is missing")
            for ev in evidence:
                repo, kind, ref = ev.get("repo"), ev.get("kind"), ev.get("ref", "")
                tag = f"{where} {repo}:{kind}:{ref}"
                if set(ev) - {"repo", "kind", "ref"}:
                    errors.append(f"{tag}: unknown key(s) {sorted(set(ev) - {'repo', 'kind', 'ref'})}")
                if repo not in REPOS:
                    errors.append(f"{tag}: repo is not one of {REPOS}")
                    continue
                if kind not in KINDS:
                    errors.append(f"{tag}: kind is not one of {KINDS}")
                    continue
                if (col == "lean") != (kind == "lean-decl"):
                    errors.append(f"{tag}: the lean column takes lean-decl pointers, and only it does")
                    continue
                if kind == "lean-decl" and repo != "rlm":
                    errors.append(f"{tag}: the Lean proofs live in rlm")
                    continue
                if kind == "monitor-key" and repo == "rlm":
                    errors.append(f"{tag}: rlm runs no monitors")
                    continue
                if kind == "test" and repo == "rlm":
                    errors.append(f"{tag}: cite rlm's own evidence as a rule, symbol or lean-decl")
                    continue
                form = {"lean-decl": LEAN_RE, "symbol": SYMBOL_RE, "test": TEST_RE}.get(kind, ID_RE)
                if not form.match(ref):
                    errors.append(f"{tag}: malformed {kind}")
                    continue
                if repo != "rlm":
                    continue
                if kind == "lean-decl":
                    if lean_decls is None:
                        unchecked_lean += 1
                    elif ref not in lean_decls:
                        errors.append(f"{tag}: the Lean build has no such declaration")
                    continue
                if sources is None:
                    continue
                why = (resolve_rule if kind == "rule" else resolve_symbol)(ref, sources)
                if why:
                    errors.append(f"{tag}: {why}")
    if unchecked_lean:
        notes.append(f"{unchecked_lean} lean-decl pointer(s) not resolved: no --lean-decls given "
                     "(the proofs job resolves them)")
    return errors, notes


def self_test() -> int:
    plan = plan_ids("## 4. Catalogue\n| P1 | a |\n| P2a | b |\n## 5. Next\n| P9 | not here |\n")
    assert plan == ["P1", "P2a"], plan
    planned = {c: {"status": "planned"} for c in COLUMNS}
    good = {"property": [{"id": "P1", "title": "t", **planned},
                         {"id": "P2a", "title": "t", **planned}]}
    src = {Path("check/src/rules/x.rs"): 'impl Rule for X { fn id(&self) -> &str { "x-rule" } }\nfn judge() {}\n',
           Path("check/src/graph.rs"): "pub fn judge() {}\n"}
    cases = []

    def run(ledger, lean=None):
        return check(ledger, plan, src, lean)[0]

    cases.append(("clean", run(good), 0))
    missing = {"property": good["property"][:1]}
    cases.append(("row missing", run(missing), 1))
    extra = {"property": good["property"] + [{"id": "P7", "title": "t", **planned}]}
    cases.append(("row not in plan", run(extra), 1))
    bare = {"property": [dict(good["property"][0], static={"status": "done"}), good["property"][1]]}
    cases.append(("done without evidence", run(bare), 1))
    ok_rule = {"property": [dict(good["property"][0], static={"status": "done", "evidence": [
        {"repo": "rlm", "kind": "rule", "ref": "x-rule"}]}), good["property"][1]]}
    cases.append(("rule resolves", run(ok_rule), 0))
    bad_rule = {"property": [dict(good["property"][0], static={"status": "done", "evidence": [
        {"repo": "rlm", "kind": "rule", "ref": "no-such-rule"}]}), good["property"][1]]}
    cases.append(("rule missing", run(bad_rule), 1))
    amb = {"property": [dict(good["property"][0], static={"status": "done", "evidence": [
        {"repo": "rlm", "kind": "symbol", "ref": "judge"}]}), good["property"][1]]}
    cases.append(("ambiguous symbol", run(amb), 1))
    qual = {"property": [dict(good["property"][0], static={"status": "done", "evidence": [
        {"repo": "rlm", "kind": "symbol", "ref": "graph::judge"}]}), good["property"][1]]}
    cases.append(("qualified symbol", run(qual), 0))
    ext = {"property": [dict(good["property"][0], runtime={"status": "done", "evidence": [
        {"repo": "nano-ros", "kind": "symbol", "ref": "anything::here"}]}), good["property"][1]]}
    cases.append(("external pointer: form only", run(ext), 0))
    ext_test = {"property": [dict(good["property"][0], monitor={"status": "partial", "note": "n", "evidence": [
        {"repo": "play_launch", "kind": "test", "ref": "a_test_name"}]}), good["property"][1]]}
    cases.append(("external test pointer", run(ext_test), 0))
    rlm_test = {"property": [dict(good["property"][0], monitor={"status": "partial", "note": "n", "evidence": [
        {"repo": "rlm", "kind": "test", "ref": "a_test_name"}]}), good["property"][1]]}
    cases.append(("test pointer into rlm", run(rlm_test), 1))
    bad_test = {"property": [dict(good["property"][0], monitor={"status": "partial", "note": "n", "evidence": [
        {"repo": "nano-ros", "kind": "test", "ref": "mod::name"}]}), good["property"][1]]}
    cases.append(("test pointer is a bare name", run(bad_test), 1))
    lean = {"property": [dict(good["property"][0], lean={"status": "done", "evidence": [
        {"repo": "rlm", "kind": "lean-decl", "ref": "RlmProofs.thm"}]}), good["property"][1]]}
    cases.append(("lean decl present", run(lean, {"RlmProofs.thm"}), 0))
    cases.append(("lean decl absent", run(lean, {"RlmProofs.other"}), 1))
    wrongcol = {"property": [dict(good["property"][0], static={"status": "done", "evidence": [
        {"repo": "rlm", "kind": "lean-decl", "ref": "RlmProofs.thm"}]}), good["property"][1]]}
    cases.append(("lean-decl outside lean column", run(wrongcol), 1))
    stripped = strip_test_modules(
        "#[cfg(test)]\nfn helper() {}\nfn kept() {}\n#[cfg(test)]\nmod tests {\n fn gone() { if x { } }\n}\nfn after() {}\n")
    cases.append(("item cfg(test) keeps later items",
                  [] if "fn kept" in stripped and "fn after" in stripped else ["lost"], 0))
    cases.append(("test module dropped", ["kept"] if "fn gone" in stripped else [], 0))
    failed = [(name, errs) for name, errs, want in cases if len(errs) != want]
    for name, errs in failed:
        print(f"self-test FAILED: {name}: {errs}")
    if not failed:
        print(f"check_guarantees: self-test OK ({len(cases)} cases)")
    return 1 if failed else 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--lean-decls", type=Path,
                    help="file listing the Lean build's declaration names, one per line")
    ap.add_argument("--self-test", action="store_true")
    args = ap.parse_args()
    if args.self_test:
        return self_test()
    if self_test():
        return 1
    with LEDGER.open("rb") as f:
        ledger = tomllib.load(f)
    plan = plan_ids(PLAN.read_text(encoding="utf-8"))
    lean = None
    if args.lean_decls:
        lean = {l.strip() for l in args.lean_decls.read_text().splitlines() if l.strip()}
    errors, notes = check(ledger, plan, rust_sources(ROOT), lean)
    for n in notes:
        print(f"note: {n}")
    if errors:
        print(f"check_guarantees: {len(errors)} problem(s) in {LEDGER.relative_to(ROOT)}:")
        for e in errors:
            print(f"  {e}")
        return 1
    rows = ledger.get("property", [])
    counts = {c: {s: 0 for s in STATUSES} for c in COLUMNS}
    for row in rows:
        for c in COLUMNS:
            counts[c][row[c]["status"]] += 1
    summary = "; ".join(f"{c} " + " ".join(f"{s}={n}" for s, n in counts[c].items() if n)
                        for c in COLUMNS)
    print(f"check_guarantees: OK, {len(rows)} properties ({summary})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
