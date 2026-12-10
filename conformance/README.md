# Conformance suite

contract-semantics.md section 5.2: one directory per case, each holding a
`contract.yaml` and a `case.json` that names the register entry, the rules it
judges and the findings they must produce. `check::conformance::run_all()`
runs them; rlm's tests do, and so do play_launch's and nano-ros's at the tag
they pin. A change that alters a verdict changes a case here in the same
commit.
