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
| `RlmProofs/Analysis/Premise.lean` | What an analysis is given: a fact environment, where absent is not zero |
| `RlmProofs/Analysis/Stated.lean` | A contract's stated facts as that environment, by fact key; what it gives holds on every admissible run |
| `RlmProofs/Analysis/Verdict.lean` | What it answers: bounded, unbounded with the missing facts named, or unanalysable |
| `RlmProofs/GapReports.lean` | C2, honest gap reports: the definition, and two silent defaults it refuses |
| `RlmProofs/Analysis/Toy.lean` | An executable toy analysis with the real one's shape, proved honest |
| `RlmProofs/Refusal.lean` | C3, sound refusals: a rule judges part of a contract, a theorem carries it to the whole; one rule end to end |
| `RlmProofs/Compose/Latency.lean` | theorems 1 and 2: the latency of a route of input-triggered and timer paths, and why a cached value that is overwritten by an older one breaks it |
| `RlmProofs/Compose/Routes.lean` | the earliest-route lemma: at most `f` routes lose a change, so an output comes within the (f + 1)-th smallest route bound |
| `RlmProofs/Compose/Silence.lean` | the counterexample: two hops that each meet a `max_outage` on their own, and a chain whose end never takes anything |
| `RlmProofs/Check/FixedPoint.lean` | the post-fixed-point check: `f x ≤ x` bounds the least fixed point and shows there is one |
| `RlmProofs/Check/Arrivals.lean` | the arrival propagation map, its monotonicity and its check; a cycle that passes and one that never does |
| `RlmProofs/Check/RouteArrivals.lean` | a run's arrivals along a route without a cycle meet the propagated ones: one hop from a checked bound, and every stream of a route whose arrivals pass the check (rlm #140) |
| `RlmProofs/Check/Chain.lean` | checks of a claimed end-to-end bound: one route, all routes, the first output when some routes lose the change |
| `RlmProofs/Check/Joins.lean` | the same where routes meet: two instants per point, the first output that reflects the change and the last that may not |
| `RlmProofs/Compose/Order.lean` | when a cache keeps the change: one route feeds it, and each path and hop keeps the order |
| `RlmProofs/Compose/Certified.lean` | a passing chain check bounds the run: the final statement for one route, each premise it rests on named |
| `RlmProofs/Compose/Settled.lean` | a cache any number of branches feed: old values stop coming, the last one taken may stay, and `max_outage` bounds how long |
| `RlmProofs/Rta/Abstract.lean` | the abstract response-time theorem, ported from Prosa: bounds on what delays a job, before and after it starts, bound its response |
| `RlmProofs/Rta/Arrivals.lean` | how many jobs of a periodic task with jitter a window can hold |
| `RlmProofs/Rta/Levels.lean` | the scheduler's rules on one core: levels, preemption thresholds, and rank order inside a level |
| `RlmProofs/Rta/{Counting,Busy,Demand}.lean` | busy intervals: at most one blocking job, and a bound on the length |
| `RlmProofs/Rta/Response.lean` | the response-time bound of nano-ros's analysis, from the actual and from the nominal release |
| `RlmProofs/Check/Response.lean` | the checker of a response-time bound: it tests an analysis's numbers, or names the premise that leaves a callback unanalysable |
| `RlmProofs/Check/OwnTail.lean` | each task's own tail charged to its jobs, and the check of a bound to the end of the callback, which charges the analysed job no tail of its own |
| `RlmProofs/Check/PlainLockExample.lean` | a plain lock whose takers share one level (rlm #138): answers equal to the same lock under a ceiling protocol at that level, and a run in which a more urgent callback preempts its holder, with the premises and `SingleLevelPlain` holding |
| `RlmProofs/Check/TailLockExample.lean` | a run of nano-ros's case d5 in which a less urgent level's tail, held under the executor's lock, really blocks a more urgent callback, and the premises hold |
| `RlmProofs/Check/OwnTailBursts.lean` | each task's own tail on a level whose callbacks burst (rlm #142): each burster's bound to the end of its job derived and asked below its period, which puts the level back in order under the whole-drain executor and option C alike |
| `RlmProofs/Check/OwnTailBurstExample.lean` | own-tail claims on a level with a bursting subscription, judged; runs of both executors in which the premises hold |
| `RlmProofs/Check/OwnTailExample.lean` | a run of nano-ros's case d2 in which the own-tail premises hold and a callback ends before its tail |
| `RtaCheck.lean` | `lake exe rta-check`: reads cases in the format of `docs/rta-check-format.md` and prints `Check.answer`'s answer per claim; no logic of its own |
| `simulate_rta.py` | random cores run by the same rules, each response compared with that bound; not part of CI |

Build and check (the toolchain version is pinned in `lean-toolchain`):

```sh
cd proofs
lake build
lake env lean AxiomCheck.lean   # fails if a file under RlmProofs/ is not imported, or a declaration uses an axiom beyond the standard three
lake build AxiomProbes && lake env lean AxiomProbe.lean   # the check's negative control
lake env lean LeanDecls.lean     # lists every declaration, for the guarantees ledger check
lake build rta-check && .lake/build/bin/rta-check < cases.jsonl   # check response-time claims
```

`AxiomAudit.lean` allows only `propext`, `Quot.sound` and `Classical.choice`.
So it refuses `sorry`, a user `axiom`, and `native_decide` (which trusts the
compiler, not the kernel). It selects declarations by the module that defines
them, so private declarations and ones outside the namespace are covered.
`AxiomProbes.lean` holds one probe per forbidden axiom, and `AxiomProbe.lean`
passes only if the audit flags every probe and nothing else.

No Mathlib at M0: the definitions need only Lean's core library.
