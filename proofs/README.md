# Proofs

The Lean 4 formalisation of the contract semantics, as planned in
[`docs/design/proof-plan.md`](../docs/design/proof-plan.md). Milestone M0
(issue #27) is the semantics core: time, the event trace σ, the value kinds,
and the 4.3 key definitions of
[`docs/design/contract-semantics.md`](../docs/design/contract-semantics.md)
as predicates over σ.

| Module | What it holds |
| --- | --- |
| `RlmProofs/Time.lean` | Time and durations as whole nanoseconds (`Nat`), windows |
| `RlmProofs/NatScale.lean` | Kernel-decided checks over week-scale values: large numbers stay cheap |
| `RlmProofs/Trace.lean` | The events of 2.1 and a trace σ as a set of timed events |
| `RlmProofs/Kinds.lean` | Fact, Requirement, Design and Consequence as distinct types |

Build and check (the toolchain version is pinned in `lean-toolchain`):

```sh
cd proofs
lake build
lake env lean AxiomCheck.lean   # fails if any declaration depends on sorryAx
```

No Mathlib at M0: the definitions need only Lean's core library.
