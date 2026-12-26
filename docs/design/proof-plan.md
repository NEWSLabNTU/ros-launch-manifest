# Proof plan: what the contract's guarantee means, and how it is proved

**Status (2026-12-19): decided by the maintainer. Nothing is mechanised yet.** Tracking: #22 (the umbrella
issue). Each milestone below has its own issue, listed in section 8.

Origin:
- The maintainer asked, on 2026-12-14, for mathematical guarantees of end-to-end timing whenever the
  contract states enough, and for the missing information to be named when it does not. Proofs are to
  be in Lean.
- On 2026-12-19, the maintainer approved:
  - two parts: a Lean theory for all inputs, and a Rust analysis that the theory checks per build;
  - the main theorem and its companion theorems (sections 2 and 3);
  - the two decisions of section 6.
- The literature study behind sections 4 to 7 was done on 2026-12-19:
  [proof-plan-study.md](proof-plan-study.md), with per-property statements and pitfalls. Its citations
  are listed in section 9.

Related:
- [composition-proofs.md](composition-proofs.md) (theorems 1 to 8, by hand);
- [contract-semantics.md](contract-semantics.md) 4.3 (the definitions);
- [shared-timing-analysis.md](shared-timing-analysis.md) section 12 (who implements what).

## 1. Architecture

Two parts, joined by a certificate:

| Part | Where | Trusted? | What it does |
| --- | --- | --- | --- |
| Theory | rlm, Lean 4 | yes (the Lean kernel) | Semantics, the theorems below for all inputs, and a certificate checker proved against them |
| Analysis | play_launch's analysis library (Rust), called by both realizers | **no** | Computes every bound for a build, fast and incrementally, and emits a certificate with the values it found |
| Link 1: differential testing | CI | — | The executable Lean model and the Rust analysis agree on generated contracts (play_launch 0127). Finds bugs; proves nothing about one build |
| Link 2: certificate | each build | yes | The Lean-proved checker verifies that the certificate's values satisfy the proven inequalities. A wrong analyser result is refused, so no bound depends on the analyser being correct |

The checker does not repeat the analysis; it checks inequalities. For a fixed point (a response
time, a busy window, arrival propagation), the certificate gives a value x, and the checker verifies
f(x) ≤ x. By Park induction the least fixed point, which is the true bound, is at most x. So no
proof that the iteration converges is needed.

**Verdict levels** (what a report may call a bound):

| Level | Meaning |
| --- | --- |
| Certified | Bounded, and the Lean checker accepted the certificate. Only this level may be called *guaranteed*. |
| Analysed | Bounded by the Rust analysis, not checked. This is the default for development builds. |
| Unbounded | A fact is missing; each one is named. |

Where the check is required is the realizers' choice. The recommended default is that a
safety-relevant hazard's bound must be Certified, checked on the build host or in CI, never on
the target.

**Proof stack: Lean 4 only** (decision 1, section 6). Prosa and POET (Rocq) serve as the
reference formulation and as an untrusted cross-check, not as a trusted dependency.

## 2. The main theorem

> **Guarantee.** If `Certify(contract, launch, facts) = ok(plan, cert)`, then for every trace σ of the
> system built from `plan` on which `facts` hold, σ satisfies every requirement of `contract`.

- **Certify:** every bound is Bounded and the checker accepted `cert`. "Enough information" means
  exactly this: no premise is Absent.
- **facts:** stated explicitly and never hidden. They are:
  - execution times (WCET, and BCET where used);
  - arrival curves of inputs and external producers;
  - kernel overheads, tick and clock models;
  - link transport bounds and the link loss and outage model;
  - `source_latency`;
  - write semantics, such as `deferral_us`.
- **plan:** what the compiler emits: priorities, executor levels, lock protocols, placement and
  pool sizes. The theorem is about that plan, not an idealised one.

"σ satisfies the contract" is the conjunction of the properties in section 4.

## 3. Companion theorems

| | Theorem | Why it is needed |
| --- | --- | --- |
| C1 | **Monitor soundness.** If a fact or requirement is violated on σ, its run-time monitor reports it within its detection time Δ. A fact no monitor can observe is labelled an *assumption* in every report. | Without it, the guarantee covers only the traces that happen to satisfy the facts. |
| C2 | **Honest gap reports.** Every Unbounded result names at least one missing fact, and no Bounded result depends on a fact that was never stated. | The maintainer's rule: name what is missing, never pass silently. |
| C3 | **Sound refusals.** A rule refuses a contract with an error of one of two kinds, and says which (section 3.1). *Infeasible*: no trace on which the facts hold and the designs are realised meets the requirements. *Design misfit*: one such trace, with the designs at whichever stated limits it reaches together, misses a requirement. Rules that are merely conservative are warnings, and a rule that lacks a fact reports the contract *unverified* (C2). | Errors must never refuse a feasible system, nor pass a design that does not reach its goal. |
| C4 | **Fact monotonicity.** Stating more facts never turns Bounded into Unbounded, and tighter facts never loosen a bound. | Lets users refine a contract without surprises. |

### 3.1 The two kinds of error

The contract semantics already keeps two failures apart (contract-semantics.md, section 2.3):
the goal no design within the facts can reach, and a design that does not reach a goal the facts
allow. C3 gives each its own error and its own certificate.

| | Infeasible | Design misfit |
| --- | --- | --- |
| Claim | every run allowed by the facts and the designs misses the requirement | the designs do not guarantee the requirement |
| Certificate | what a proved checker accepts, such as the numbers of a violated inequality; no single trace can show it, as the claim is about all runs | one run allowed by the facts and the designs, with the designs at whichever stated limits that run reaches together, that misses the requirement; two designs that cannot reach their limits at once, such as a shared link and its loss budget, are not both taken at their limits |
| Not vacuous because | the part of the contract the rule reads has a run that satisfies its facts and designs | the run itself satisfies the facts and designs |
| The user's move | change the goal, or the system so that the facts move | change a design choice; the finding gives the choice and the amount |

A design misfit is not a claim that the system is infeasible. A link designed for up to 20 ms on
a topic that needs 10 ms is a misfit even though a run where the link takes 5 ms meets the
requirement, because the design allows the run where it takes 20 ms.

Two requirements that can hold together are neither kind. A `max_latency` further above the least
latency than `max_jitter` is a bound, not a design a run must reach: every run whose latencies
stay within `max_jitter` of each other, and under `max_latency`, meets both. Such a rule gives a
warning.

A missing fact is neither kind either. Where a rule needs a fact nobody stated, such as a loss
bound for a link carrying a `lossless` topic, or a rate for an external publisher under a
`max_outage`, the contract is *unverified* (C2), not refused. Rules that refuse today for a missing
fact therefore stop refusing.

Outside the proof, and what covers each instead:

| Outside the proof | Covered by |
| --- | --- |
| The RTOS really behaves like the Lean scheduler model | measurement on targets, and the monitors |
| The fact values themselves (WCET is a fact, because of timing anomalies) | measurement, plus C1 |
| The built image matches the plan | P16, checked by reading back what the build configured |
| Hardware faults beyond the fault hypothesis | P6 (safety) |

## 4. Property catalogue

"Cert" says how each property is checked: **C** means by a per-build certificate (an inequality
check), **T** means by a general theorem only, and **C+T** means a theorem proved once, with each
build as a certificate instance. Difficulty is S, M or L. The risk column (L, M or H) is the chance
that the theory does not yet exist or that the model has to change.

How far each property is covered today, by a Lean proof, static analysis, run-time enforcement
or run-time monitoring, is recorded in [guarantees.toml](guarantees.toml), one entry per row of
this table. `scripts/check_guarantees.py` fails when the two disagree on the set of ids, so a row
added here or removed from here also needs its ledger entry added or removed.

| # | Property | Literature basis | Cert | Diff. | Risk |
| --- | --- | --- | --- | --- | --- |
| P1 | Per-core schedulability: every job of a path completes within R ≤ D | abstract RTA (Bozhko & Brandenburg 2020); FP RTA with jitter and blocking | C+T | L | M |
| P1a | An executor level as limited-preemptive FP on the processor supply the higher levels leave | Prosa's restricted-supply and limited-preemptive analyses; Casini et al. 2019 for ROS 2 executors | C+T | L | **H** |
| P1b | Schedulability across mode changes (the transient) | Real & Crespo 2004; Tindell, Burns & Wellings 1992 | C+T | M | M |
| P1c | Weakly-hard `miss` (m, K) | Bernat, Burns & Llamosí 2001; TWCA (Xu et al. 2015) | C | M–L | H |
| P2 | Bounded blocking under each lock protocol (one critical section per lock under a ceiling protocol, RMW locks included) | PCP (Sha, Rajkumar & Lehoczky 1990); SRP (Baker 1991) | C+T | M | L |
| P2a | Deadlock freedom | lock order acyclic | C | S | L |
| P2b | Priority bands: no server below its client (transport and application) | suspension-aware analysis | C | M | M |
| P3 | Resource sufficiency: pools, tables and queues (deferral included) never overflow | network-calculus backlog (Le Boudec & Thiran) | C | M | L |
| P4a | Hop latency `max_latency` | 4.3 | C | S | L |
| P4b | Event-chain latency, latest and earliest route | theorems 1–3; Dürr et al. 2019; Günzel et al. 2023 | C+T | S–M | L |
| P4c | Data age = publish age + `max_latency` + `max_outage` (K38) | theorem 6; Becker et al. 2017 | C+T | M | M |
| P4d | Rates and arrival curves of derived topics | theorem 4; compositional performance analysis (Henia et al. 2005); real-time calculus | C | M | M |
| P4e | Service `max_response`, with timeout and retry | 4.3 | C+T | M | M |
| P5a | `max_outage` along a chain | theorem 8 (necessary only); needs decision 2 | C+T | M | H |
| P5b | `availability` over sliding windows | (m,k) / weakly-hard; needs decision 2 | C+T | M | H |
| P5c | `lossless` | reliable QoS with a retransmission bound, or a lossless link fact; P3 | C | M | M |
| P5d | `depends_on` is well-founded and respected | graph acyclicity | C | S | L |
| P6 | Safety outside the fault hypothesis: detection + reaction ≤ FTTI | theorem 7; ISO 26262 | C+T | S given C1 | M |
| P7 | Overload and budget enforcement (temporal isolation between criticalities) | Vestal 2007; Burns & Davis survey | C+T | M | M |
| P8 | Clock drift, timer jitter and tick granularity | clock models | T | S–M | M |
| P9 | = C1, monitor soundness | Bauer, Leucker & Schallhart 2011; Bartocci et al. 2018 | T | M | M |
| P10 | = C2, honest gap reports | — | T | S–M | L |
| P11 | = C3, sound refusals | witness traces | C | S per rule | L |
| P12 | Startup and discovery transients (`discovery.allowance`, `created`) | 4.3 | T | M | M |
| P13 | Liveness: best-effort levels are not starved | per-core utilisation < 1, or a stated starvation policy | T | M | M |
| P14 | Composition across images: assume-guarantee over links | Benveniste et al. 2018 (contracts for system design) | T (+C per link) | M | M |
| P15 | Multi-core: partitioned, then clustered and affinity-mask fixed priority and global EDF under a dispatch-lag premise | partitioned FP with MSRP/MrsP; Kloda et al. 2018; Bertogna and Cirinei 2007; Gujarati, Cerqueira and Brandenburg 2013 | C+T | L | H |
| P16 | Plan conformance: the image realises the plan | translation validation | C | S (configuration) / L (kernel) | M |
| P17 | Determinism of the analysis | Lean functions are pure | — | S | L |
| P18 | = C4, fact monotonicity | monotone frameworks | T | M | L |
| P19 | Applied scheduling: each thread or task runs with its planned policy, priority and CPU set | translation validation, read back from the kernel | C | S–M | L |
| P20 | Host premises: preemption model, real-time throttling, interrupts, CPU frequency and memory residency meet the hypotheses of P1, P1a, P7 and P13 | platform assumptions as contract premises (assume-guarantee) | C | M | M |
| P21 | E2E receive: a receiver detects a corrupted, lost, repeated or misrouted message on a protected topic | AUTOSAR E2E profiles; IEC 61784-3 | C+T | M | M |
| P22 | Monitor coverage: a monitor sees every event it judges, or reports that it did not (the observation premise of P9) | trace completeness in runtime verification (Bartocci et al. 2018) | T | M | M |

## 5. Known theory gaps and how each is closed

| Gap | Resolution | Kind |
| --- | --- | --- |
| Silence along a chain | **Not composable from per-hop `max_outage` alone.** Two hops that each meet a bound behind a healthy publisher can, once joined, take turns being silent, so the end of the chain stays silent indefinitely (and breaches its own `max_outage`, which bounds its silence by definition). The premise about a hop has to hold under any traffic. This is the same reason theorem 5 found `max_consecutive` non-composable. Prove this counterexample first, then the sufficient condition under decision 2. | decision 2, then engineering |
| `availability` composition | Down-time at the end ≤ the sum of upstream down-times, each shifted by its latency, plus the number of outage episodes × the latency's spread. Uses the same fact as the row above. | decision 2, then engineering |
| Earliest route under loss | If at most f of the routes can lose a given change, the bound is the (f + 1)-th smallest route bound. With no such fact, use the latest route, which needs a premise of its own: at least one route delivers the change. If every route may lose it, no bound holds, so an analysis that uses the latest route reports that premise. | engineering (S) |
| Service response with retry | Each retry adds load at the server, so the server's arrival curve grows by the number of attempts. Then the charge in 4.3 follows. | engineering (M) |
| Weakly-hard miss count | TWCA, for certifiability. A MILP formulation only as an untrusted heuristic. | engineering, H risk on the model fit |
| Arrival propagation | The post-fixed-point check of section 1. One theorem: the propagation map is monotone. Divergence is Unbounded, naming the cycle. | engineering (M) |
| Publish age (K38) | Theorem 6 restated with `source_latency` origins; `sync:` takes the worst causal input. | engineering (S) |
| Best-case response times (R⁻ = 0 today) | R⁻ is at least the path's BCET, stated as a fact. This is trivially sound. Exact best-case analysis comes later. | engineering (S) |
| Multi-core | **Partitioned is proved and is the guaranteed path**: P1 per core plus cross-core locks, exact on every platform once each thread is pinned. Then, in this order: clustered fixed priority (global is one cluster of all CPUs; Bertogna and Cirinei, #151), per-thread affinity masks (what Linux push/pull implements; Gujarati, Cerqueira and Brandenburg 2013), and global EDF for reservations (#146, #148, #152). These are proved under a stated **dispatch-lag** premise in place of an ideal scheduler: the m most urgent ready threads allowed on a cluster run, except within Δ after a scheduling event on it. Δ = 0 is the ideal case, which no kernel meets across CPUs. Δ is a platform fact: argued from the kernel's IPI path on an RTOS SMP scheduler, measured on Linux. A bound is guaranteed only where Δ is argued, and Certified with Δ listed as a premise where it is measured. Semi-partitioned scheduling is not planned. (User decision 2026-12-26.) | L |
| RTOS network transport | Transport stays a fact (measured or configured). Proofs only for configured classes (CAN, TSN, serial frame time), each a link with a service curve. | fact, not theorem |

## 6. Decisions (2026-12-19)

1. **Lean 4 is the only trusted stack.** No real-time theory exists in Lean, so port a narrow
   abstract response-time analysis:
   - uniprocessor, an ideal processor plus restricted supply;
   - FP limited-preemptive, which covers fully preemptive and fully non-preemptive as special cases;
   - arrival curves with release jitter folded in;
   - a blocking input.

   Copy Prosa's hypotheses literally. Run POET on the same plans as an untrusted cross-check:
   disagreement is a bug in one of them. A Rocq–Lean hybrid is rejected, because it joins two
   trace semantics that nobody has proved equal, and that bridge is where soundness would leak. If
   the port stalls past milestone M4, the fallback is the hybrid with a *proved* bridge lemma, not
   an imported certificate.
2. **A fact bounding how often outages occur.** Per hop, at most n outage episodes start in any
   window W. This is what lets silence and availability compose along a chain. The key's name and
   its exact definition of an episode are part of its issue, #38. The proposed episode is a gap between
   on-time takes longer than the topic's nominal gap, meaning the fastest producing timer's period plus its jitter, plus the subscriber's `max_latency` (settled in review of #40). It
   pairs with a link's `loss` model stated in time. Open (#36): an episode defined on the takes
   at the subscriber depends on what its publisher sends, so the composition needs a per-hop
   premise that holds under any traffic, probably on the link.

## 7. Abstractions fixed now

- **Time:** whole nanoseconds (`ℕ`). The Lean kernel's natural-number arithmetic keeps certificates
  over large values cheap. POET's unary time was its scaling problem. (To confirm at M0.)
- **Arrivals:** (period, jitter, minimum distance), which stays closed under propagation. A
  general curve is used only where a contract states one.
- **Platform:** fixed-priority OS threads per core.
- **Executor:** each level is a non-preemptive scheduler on the CPU time the higher threads leave.
- **Executor dispatch rule (settled 2026-12-19, nano-ros #7191).** This was the biggest modelling
  risk, and the code answers it. A level scans readiness once at the start of a pass, then
  repeatedly runs the most urgent queued job: priority bucket, then EDF, then rank, then
  registration order. After each callback it merges what became ready while that callback ran. So
  the model is priority dispatch with a re-pick after each callback, not a snapshot. An arrival
  waits one more pass of its level in these cases:
  - a timer that comes due after the pass has looked at it: a pass looks at each timer once, at
    its rank, and the merge skips timers (nano-ros #7428, missed when this was settled);
  - a slot already run in this pass (each entry runs at most once per pass);
  - logical-execution-time semantics, or a trigger narrower than "any";
  - a slot whose backend cannot attribute an arrival (XRCE, uORB, unless re-probing is on);
  - a gated slot (a sporadic budget, or a time-triggered window).

  Where the analysis charges that pass, it does so before the job starts, beside its blocking
  term. It does not charge it for a timer, nor for a slot already run (nano-ros #7428). Until it
  does, a checker built on this model answers *unanalysable* for a level that has either. Sources:
  nano-ros RFC-0150 "Executor read points" and RFC-0108 D2; the executor's phase-509 P3 tests pin
  the rule. M5 models exactly this.
- **Counting windows (nano-ros #7192, #7177, #7154).** Two counts of a stream's releases, used for
  different questions:
  - half-open, η(Δ) = ⌈(Δ + J)/T⌉, for interference and busy periods;
  - closed, ⌊(t + J)/T⌋ + 1, for start times and occupancy at an instant.

  η may stand in for occupancy only beside a proof that the item leaves before the window ends.
  For a queue drained by a callback's take, this holds when C ≥ 1: for integers,
  ⌈(x + 1)/T⌉ = ⌊x/T⌋ + 1. So an execution time of 0 is refused. The deferral queue uses the
  closed count, which over-counts by at most one. M4 and M7 state each count's window explicitly.

**Research, not engineering** (no known result fits; each is a deliverable in its own right):
- pass-work tails inside non-preemptive levels;
- deferred writes under a socket-writing lock, where the holder waits on the network;
- data age with KEEP_LAST queues and loss;
- outage composition beyond decision 2;
- mode transitions with non-preemptive levels;
- monitors that disturb what they observe.

## 8. Milestones

Ordered by assurance per effort. Each has an issue.

| M | Deliverable | Size | Issue |
| --- | --- | --- | --- |
| M0 | Semantics core: time, traces σ, the 4.3 definitions as predicates, Fact / Requirement / Design as types. Writing it surfaces ambiguities in 4.3. | M | #27 |
| M1 | C2 honest gap reports, plus the C3 skeleton, over a toy analysis with the same API shape as the real one | S–M | #28 |
| M2 | Theorems 1–4, 6 and 8, plus publish age, the earliest-route lemma and the silence counterexample | M | #29 |
| M3 | Certificate checker v1: chain sums and maxima, and the post-fixed-point check for arrival propagation. The first certified build, conditional on per-path bounds | S–M | #30 |
| M4 | Abstract RTA port: FP fully preemptive with jitter and a blocking input, plus its certificate checker; differential tests against POET | L | #31 |
| M5 | Executor levels: limited-preemptive FP on restricted supply; SRP blocking; deadlock freedom (P1a, P2, P2a) | L | #32 |
| M6 | C1 monitor soundness for `max_outage`, `max_latency`, `min_rate` and supervised bounds; then FTTI (P6) | M | #33 |
| M7 | Resource sufficiency (P3) with backlog certificates; `lossless` | M | #34 |
| M8 | Mode-change transients (P1b), overload and budgets (P7), weakly-hard via TWCA (P1c) | M–L each | #35 |
| M9 | Outage and availability composition (P5a, P5b), after decision 2's key exists | M | #36 |
| M10 | Multi-core (P15): partitioned (P1 per core), then clustered fixed priority with the dispatch-lag premise (#151), then affinity masks, then the reservation set (#146, #148, #152); assume-guarantee across images (P14) | L | #37 |

## 9. Citations

All verified (DBLP, DROPS, the publisher or the Prosa repository) during the study, except where
marked. Anything marked *unverified* must be checked before a proof cites it.
- Cerqueira, Stutz & Brandenburg: Prosa, ECRTS 2016. The Prosa repository was read for what it covers.
- Bozhko & Brandenburg: abstract response-time analysis, ECRTS 2020 (LIPIcs 165:22).
- Maida, Bozhko & Brandenburg: POET, ECRTS 2022 (LIPIcs 231:19).
- Fradet, Guo, Monin & Quinton: CertiCAN, RTAS 2019.
- Guo, Lesourd, Liu, Rieg & Shao: RT-CertiKOS with Prosa, CAV 2019.
- Roux, Quinton & Boyer: response-time analysis and network calculus, ECRTS 2022.
- Davis, Burns, Bril & Lukkien: CAN schedulability, Real-Time Systems 35(3), 2007.
- Bril, Lukkien & Verhaegh: limited preemption, Real-Time Systems 42, 2009.
- Sha, Rajkumar & Lehoczky: PCP, IEEE TC 39(9), 1990.
- Baker: SRP, Real-Time Systems 3(1), 1991.
- Burns & Wellings: MrsP, ECRTS 2013.
- Chen et al.: self-suspension, Real-Time Systems 55(1), 2019.
- Casini, Blaß, Lütkebohle & Brandenburg: ROS 2 processing chains, ECRTS 2019.
- Tang et al.: ROS 2 executor analysis, RTSS 2020.
- Teper et al.: RTSS 2022.
- Becker et al.: end-to-end timing of cause-effect chains, JSA 80, 2017.
- Kloda, Bertout & Sorel: ETFA 2018.
- Dürr et al.: TECS 18(5s), 2019.
- Günzel et al.: TECS 22(4), 2023, and TECS 24(1), 2024.
- Bernat, Burns & Llamosí: weakly hard, IEEE TC 50(4), 2001.
- Hamdaoui & Ramanathan: (m,k)-firm, IEEE TC 44(12), 1995.
- Xu, Hammadeh, Kröller, Ernst & Quinton: TWCA, ECRTS 2015.
- Real & Crespo: mode changes, Real-Time Systems 26, 2004.
- Tindell, Burns & Wellings: RTSS 1992.
- Vestal: mixed criticality, RTSS 2007.
- Burns & Davis: ACM CSUR 50(6), 2017.
- Thiele, Chakraborty & Naedele: real-time calculus, ISCAS 2000.
- Henia et al.: SymTA/S, IEE Proc. CDT 152(2), 2005.
- Le Boudec & Thiran: *Network Calculus*, LNCS 2050, 2001.
- Zhao, Pop & Craciunas: TSN, IEEE Access 6, 2018.
- Benveniste et al.: contracts for system design, FnT EDA 12(2–3), 2018.
- Bauer, Leucker & Schallhart: runtime verification, TOSEM 20(4), 2011.
- Bartocci, Falcone, Francalanza & Reger: runtime verification, LNCS 10457, 2018.
- Reineke et al.: timing anomalies, WCET 2006.
- *Unverified:* Redell & Sanfridson, exact best-case response times, ECRTS 2002; ISO 26262-1:2018's
  FTTI wording (standard not read); Lean 4's GMP-backed `Nat` (confirm at M0).
