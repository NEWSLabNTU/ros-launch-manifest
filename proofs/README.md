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
| `RlmProofs/Kinds.lean` | Fact, Requirement and Design as closed types, one constructor per 4.3 key with its stated values, each with its meaning over a whole run; `Obligations.Assumed` and `Guaranteed` |
| `RlmProofs/Finite.lean` | A finite trace prefix, the executable model's input |
| `RlmProofs/Keys/*.lean` | The 4.3 keys: each a predicate over σ, a `Bool` checker over a finite trace, and a theorem that the two agree |
| `RlmProofs/Examples.lean` | The checkers run by `decide` on small traces, with the verdict carried to the predicate |

Build and check (the toolchain version is pinned in `lean-toolchain`):

```sh
cd proofs
lake build
lake env lean AxiomCheck.lean   # fails if a file under RlmProofs/ is not imported, or a declaration uses an axiom beyond the standard three
lake build AxiomProbes && lake env lean AxiomProbe.lean   # the check's negative control
```

`AxiomAudit.lean` allows only `propext`, `Quot.sound` and `Classical.choice`.
So it refuses `sorry`, a user `axiom`, and `native_decide` (which trusts the
compiler, not the kernel). It selects declarations by the module that defines
them, so private declarations and ones outside the namespace are covered.
`AxiomProbes.lean` holds one probe per forbidden axiom, and `AxiomProbe.lean`
passes only if the audit flags every probe and nothing else.

No Mathlib at M0: the definitions need only Lean's core library.
