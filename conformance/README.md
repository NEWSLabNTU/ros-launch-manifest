# Conformance suite

contract-semantics.md section 5.2: one directory per case, each holding a
`contract.yaml` and a `case.json` that names the register entry, the rules it
judges and the findings they must produce, each by rule and path. A finding
may also state its `severity` (`error`, `warning`, `info`) and, for a
run-based rule, its `kind` (`infeasible`, `design misfit` or `unverified`,
proof-plan.md C2 and C3); each is compared only where the case states it.
A realizer that maps these rules onto its own diagnostics must give the same
severity and kind. `check::conformance::run_all()`
runs them; rlm's tests do, and so do play_launch's and nano-ros's at the tag
they pin. A change that alters a verdict changes a case here in the same
commit.

A run-time case (since v0.3.40) gives a `trace` and the `verdict` the key's
definition gives on it (`holds`, `violated` or `unverified`): a
subscriber's `max_outage`, `availability` or `outages` (since v0.3.55) and a topic's `lossless`
(since v0.3.48: publish times and each sample's latency to the take, or
`null` for a sample never taken; optionally `active_ms`, the intervals the
mode has a path publishing the topic, and `synced: false`; the target may
state `discovery: { allowance }`), a publisher's or a subscriber's
`min_rate`, or an event chain's `miss`. A topic's `drop` was judged here
until v0.3.48. rlm resolves the bound and its tolerance from the contract and the
case's `target` (its `measured:` folded in) and judges the trace with
`judge_trace`, the definition written as code. A realizer runs its own
monitor on the same traces through `trace_cases()` and maps what the monitor
reports onto the three verdicts. A static case may also list `deprecated`,
the contract paths that must read with a deprecation, and (since v0.3.57)
`configurations`, a launch tree setting these launch configurations: the
contract's values are evaluated against it before the rules run (a `$(var)`
it does not name is unset, every `$(param)` is `param-unset`), and the
evaluation's errors are findings by their code and path.
