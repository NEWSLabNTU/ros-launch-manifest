# Conformance suite

contract-semantics.md section 5.2: one directory per case, each holding a
`contract.yaml` and a `case.json` that names the register entry, the rules it
judges and the findings they must produce. `check::conformance::run_all()`
runs them; rlm's tests do, and so do play_launch's and nano-ros's at the tag
they pin. A change that alters a verdict changes a case here in the same
commit.

A run-time case (since v0.3.40) gives a `trace` and the `verdict` the key's
definition gives on it (`holds`, `violated` or `unverified`): a topic's
`drop`, a publisher's or a subscriber's `min_rate`, or an event chain's
`miss`. rlm resolves the bound and its tolerance from the contract and the
case's `target` (its `measured:` folded in) and judges the trace with
`judge_trace`, the definition written as code. A realizer runs its own
monitor on the same traces through `trace_cases()` and maps what the monitor
reports onto the three verdicts. A static case may also list `deprecated`,
the contract paths that must read with a deprecation.
