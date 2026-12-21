# Proving "facts ⇒ requirements": literature study, property catalogue and direction

Date: 2026-12-19. Scope: the rlm, nano-ros and play_launch proof architecture the user
approved (a Lean 4 main theorem, a POET-style certificate checker, and three companion
theorems). Inputs read: rlm `docs/design/composition-proofs.md` (theorems 1 to 8) and
`contract-semantics.md` §2 and §4.3 (worktree `pa`), plus nano-ros RFC-0002 (the RT
execution model). Every citation was checked against a primary or bibliographic source
(DBLP, Dagstuhl DROPS, the publisher, or the authors' pages) unless it is marked
**[unverified]**. Section 7 lists the citations with their status.

---

## 0. Findings in brief

1. **There is no RT library in Lean.** Searches found no Lean 4 or Mathlib formalisation
   of schedulability, response-time analysis or network calculus. All of the mechanised RT
   theory is in Rocq/Coq: Prosa, POET, RefinedProsa, CertiCAN, NCCoq, RT-CertiKOS. Isabelle
   has only an incomplete network-calculus start (Mabille et al., ITP 2013). Choosing Lean
   means rebuilding the uniprocessor core.
2. **Prosa already covers much of the per-core model.** It provides uniprocessor FP
   analyses for four preemption models: fully preemptive, fully non-preemptive, floating
   non-preemptive sections and limited-preemptive segments. It supports arbitrary arrival
   curves and arbitrary deadlines. It also has a *restricted-supply* processor model (SBFs),
   plus scheduling overheads, execution-time exceedance, and the periodic and average
   resource models. Priority inversion enters as an abstract bound
   (`nonseq.bounded_pi`). **I found no lock-protocol (PCP/SRP) results and no
   multiprocessor RTA in its `results/rta` tree.** Prosa's FP README says its ideal FP RTAs
   exclude release jitter. A jitter readiness model exists (`model/readiness/jitter.v`),
   but I did not confirm which RTA uses it. Time is `nat`.
3. **POET's scaling caveat is that time is unary.** Prosa models time with unary `nat`, so
   POET needed CoqEAL refinements to reach practical sizes. Lean 4's kernel has
   GMP-accelerated `Nat` literals **[unverified here; standard Lean 4 kernel feature]**. That
   makes a *Lean* certificate checker on ns-scale integers practical with plain `decide`.
   This is a concrete advantage for Lean.
4. **Recommendation: Lean 4 as the single trusted stack.** Re-derive a *narrow* abstract RTA
   (after Bozhko & Brandenburg 2020) for exactly our per-core model. Use Prosa/POET only as
   an untrusted *differential oracle* and as a specification to copy. A Rocq↔Lean hybrid
   joins two trace semantics that nobody has proved equal, and that gap is where soundness
   would leak.
5. **Most bounds can be checked by certificate.** The RTA fixed point, the busy window, the
   chain sums, the backlog bounds and the arrival-propagation fixed point all reduce to
   inequality checks that a proved checker can verify. Arrival propagation needs only a
   *post-fixpoint* check, f(x) ≤ x (Park induction). The general theorems are the
   composition rules, monitor soundness, gap-report honesty and refusal soundness.
6. **Several of the listed theory gaps are not composable from today's keys.** Two examples
   are silence along a chain and availability along a chain. Without a fact that bounds
   *how often* outages occur, two hops can alternate their outages indefinitely. This is
   the same reason theorem 5 found `max_consecutive` non-composable. A per-link outage
   count or an (m,K) loss fact closes the gap (§4).
7. **The earliest route under loss has a sound and simple rule.** Under a fault hypothesis
   of at most f simultaneously failing routes, the bound is the (f+1)-th smallest route
   bound. With no route-independence fact it degrades to the latest route (§4), given that at
   least one route delivers.

---

## 1. What the existing hand proofs already fix, and what they hide

| Item | Observation | Consequence for mechanisation |
|---|---|---|
| A1 "bounds hold" | Every theorem *assumes* each path meets its L(P), with executor queueing included. | The main theorem splits in two. **(I)** The per-core RTA shows that the plan gives each path L(P) under the facts. **(II)** Theorems 1–8 compose the L(P) values. (II) is pure trace reasoning and is cheap; (I) is the RT theory. |
| A2 "no loss of the composed message" | Latency is stated per delivered message. | Loss composes separately (theorem 8 / outage). The two meet in the definition of data age, `max_publish_age + max_latency + max_outage`. |
| A3 causality via "reflects" | Defined over activations and cache reads. | Formalise it as a causal relation on trace events (take → activation → publish). This is the backbone of every chain theorem. |
| Thm 2 (timer boundary) | Uses P + J + L. J is a target fact, and no default is allowed. | Matches the "sampling" term of the cause-effect literature (Becker 2017; Dürr 2019). |
| Thm 3 (fan-in) | latest = max, earliest = min. | Sound only without loss. Under loss see §4 (earliest route). |
| Thm 6 (data age) | Adds "the producer's longest gap 1/f + tol" per sampled hop. | Matches the backward-chain view of data age (Dürr 2019; Günzel ECRTS 2023 shows that max reaction time and max data age are equivalent under mild assumptions, which is worth porting as a lemma). |
| Thm 8 (outage) | Stated as a *necessary* condition only. | The sufficient direction is open and needs a new fact (§4). |
| Thm 7 (FTTI) | A definition plus theorems 1 and 2. | Detection time (fdti) needs monitor soundness (companion (i)) to be a theorem rather than an assumption. |

---

## 2. Literature survey by area

Each row gives the canonical result, its model assumptions, the known pitfalls, and
existing mechanisations.

### 2.1 Mechanised RT theory and certificates

| Work | What it is | Assumptions / limits | Relevance |
|---|---|---|---|
| **Prosa** (Cerqueira, Stutz, Brandenburg, ECRTS 2016; current library on Rocq + MathComp) | A trace-based semantics (`behavior`), axiomatic models (`model`), basic facts (`analysis`) and high-level RTAs (`results`). It also has `implementation` modules that instantiate the axioms to show they are consistent. | Discrete time (`instant := nat`). Its RTAs are uniprocessor. Processor models: ideal, overheads (`ovh`), exceedance (`exc`, Zini et al. RTSS 2024), periodic resource model (`prm`), average resource model (`arm`), restricted supply via SBF (`rs`). FP covers fully preemptive, fully NP, floating NP and limited preemptive, with arbitrary arrival curves; EDF, FIFO, ELF and GEL also appear. FP on an ideal uniprocessor excludes release jitter and self-suspension; priority inversion enters as a bound (`nonseq.bounded_pi`). | The best template for our per-core model. Its `rs` + limited-preemptive combination is close to an *executor level that receives CPU from an OS-FP thread*. |
| **Abstract RTA** (Bozhko & Brandenburg, ECRTS 2020, LIPIcs 165:22) | The busy-window principle reduced to a few generic hypotheses: an interference bound, an interfering-workload bound and a run-to-completion threshold. Concrete RTAs are refinements of it. | Uniprocessor. It yields eight scheduler/workload instances (FP and EDF; fully, limited and non-preemptive). | **The theorem to port first.** It is small, policy-agnostic and covers non-preemptive tails. |
| **POET** (Maida, Bozhko, Brandenburg, ECRTS 2022, outstanding paper) | Takes a YAML workload and emits, per task, an RTA bound with a Rocq certificate. Only Rocq is trusted. | Uniprocessor sporadic/periodic tasks with arrival curves. Checking scales poorly in task count, arrival complexity and numeric magnitude (unary `nat`); mitigated with CoqEAL. | The model for our certificate checker. Lesson: choose a number representation that the kernel computes on quickly. |
| **RefinedProsa** (Bedarkar, Elbeheiry, Sammler, Gäher, Brandenburg, Dreyer, Garg; PLDI 2025, "Connecting Response-Time Analysis with C Verification for Interrupt-Free Schedulers") | Links RefinedC (C-code verification over timed traces) to Prosa, with overheads. Case study: **Rössl, an FP, non-preemptive, interrupt-free C scheduler**. | Single core, interrupt-free. | **The closest published analogue to a nano-ros executor level** (non-preemptive FP dispatch loop). It shows how "the built system" is tied to the model. |
| **RT-CertiKOS + Prosa** (Guo, Lesourd, Liu, Rieg, Shao; CAV 2019) | Extends the finite kernel traces of RT-CertiKOS to the infinite traces Prosa expects, preserving FP preemptive scheduling. | Single-core sequential kernel. | Shows the kernel-conformance link; the trace-extension idea is reusable. |
| **CertiCAN** (Fradet, Guo, Monin, Quinton, RTAS 2019 tool paper; Fradet, Guo, Quinton, Real-Time Systems 59(2), 2023) | Coq-*certifies the results* of an industrial CAN analyser (RTaW-Pegase). The analyser itself is not verified. | CAN frames under FP arbitration. | The same "untrusted analyser + verified checker" pattern; a direct basis for CAN transport bounds. |
| **NCCoq** (Roux, Boyer et al.); **Roux, Quinton, Boyer, ECRTS 2022** "A Formal Link Between Response Time Analysis and Network Calculus" | Network calculus in Coq/MathComp-Analysis. The 2022 paper proves RTA and NC notions equivalent and connects to Prosa traces. Separately, min-plus operations on ultimately pseudo-periodic functions are checked in Coq (Rakotomalala, Roux, Boyer). | Uses real-valued (MathComp Analysis) curves. | A model for arrival-curve representation and backlog/delay bounds, and for joining RTA with NC. |
| **Isabelle NC** (Mabille, Boyer, Fejoz, Merz, ITP 2013) | Start of a network-calculus formalisation. | Incomplete (theorems stated or partly proved). | Not reusable. |
| **Lean 4** | No RT, NC or schedulability library found. Tangential hits: "Leonides" (a DES performance calculus in Lean) and "Foundations of Machine-Checked Control Theory in Lean" (arXiv 2607.19727) **[found via search, not read]**. | — | We would build from scratch. Mathlib supplies order theory, `Finset` sums and fixpoints (`OrderHom.lfp`) for free. |

### 2.2 Uniprocessor FP: jitter, blocking, non-preemptive and limited-preemptive

| Topic | Canonical result | Assumptions | Pitfalls |
|---|---|---|---|
| FP RTA with jitter and blocking | R_i = J_i + w_i, where w_i = C_i + B_i + Σ_{j∈hp(i)} ⌈(w_i + J_j)/T_j⌉ C_j (Audsley/Tindell lineage **[classic; specific paper not re-verified]**). Prosa generalises this to arrival curves via abstract RTA. | Sporadic arrivals; independent tasks apart from B_i; uniprocessor. | Arbitrary deadlines need multiple jobs in the busy window. Jitter must enter the interferers' arrival curves, not only R_i. |
| Non-preemptive / CAN | **Davis, Burns, Bril, Lukkien, RTS 35(3) 2007** "CAN schedulability analysis: refuted, revisited and revised". The 1994 analysis was optimistic because it ignored self-pushing: the *busy period* has to cover several instances of the task under analysis. | NP fixed priority; frames have no preemption. | **Directly relevant to non-preemptive executor levels.** Analysing only the first job is unsound. Prosa's NP and limited-preemptive analyses handle this through the busy window. |
| Deferred preemption (FPDS) | **Bril, Lukkien, Verhaegh, RTS 42 (2009)**. Earlier FPDS analyses were both pessimistic and optimistic; the final non-preemptive subjob matters. | FP with a final NP segment. | The same "last segment" structure as an executor callback that runs to completion. |
| Preemption thresholds | **Wang & Saksena, RTCSA 1999**. ThreadX supports thresholds natively (nano-ros RFC-0002). Bril et al. 2017 (RTS) integrate thresholds with CRPD **[title not verified]**. | FP with thresholds. | A non-preemptive group inside a band = threshold scheduling. An *executor level* is analogous to a threshold group. |
| Self-suspension | **Chen et al., "Many suspensions, many problems", RTS 55(1) 2019**. Several published suspension analyses were flawed; the jitter-based ones in particular were wrong. | — | A pass-work tail, a blocking socket send and waiting on transport are all suspensions. **This is where hand analyses have gone wrong before.** |

### 2.3 Locking protocols and deadlock

| Protocol | Blocking bound (uniproc unless noted) | Deadlock | Notes / mechanisation |
|---|---|---|---|
| PIP (Sha, Rajkumar, Lehoczky, IEEE TC 39(9) 1990) | Up to min(#lower tasks, #semaphores) critical sections; chained blocking. | **Not prevented.** | Avoid for proofs; bounds are loose and nesting is hard. |
| PCP (same paper) | At most **one** outermost critical section of a lower-priority task whose ceiling ≥ prio(i). | Prevented. | The classic B_i term. |
| SRP (Baker, RTS 3(1) 1991) | One critical section; blocking happens at *release*, not at lock. Works for FP and EDF; allows a shared stack. | Prevented. | **Matches RTIC and NVIC/BASEPRI** (RFC-0002), and the non-preemptive-level semantics. Easiest to mechanise: blocking = max over lower-preemption-level critical sections with ceiling ≥ level. |
| MPCP (Rajkumar 1990 **[unverified venue]**) | Suspension-based, global ceilings. | — | Multicore; suspension-aware analysis is needed. |
| MSRP (Gai, Lipari, Di Natale, RTSS 2001 — paper verified; its MSRP content seen only in secondary sources) | Non-preemptive FIFO spinning on global resources. Spin time ≤ Σ over other cores of their critical-section length. | Prevented when global critical sections are non-nested. | Fits "non-preemptive within level". |
| FMLP (Block, Leontyev, Brandenburg, Anderson, RTCSA 2007) | Short (spin) / long (suspend) resources; FIFO queues. | Via group locks. | Multicore. |
| MrsP (Burns & Wellings, ECRTS 2013) | PCP-compatible: a waiting task can execute the holder's critical section, so blocking has the uniprocessor PCP form inflated by the number of cores. | Prevented when non-nested. | A later analysis (Zhao et al.) is less pessimistic. |
| Survey | **Brandenburg, "Multiprocessor Real-Time Locking Protocols: A Systematic Review", arXiv 1909.09600** (literature up to 2018). | | Sorts out suspension-oblivious vs suspension-aware definitions of priority inversion. |

Deadlock freedom has two proof routes: (a) ceiling protocols (PCP/SRP) prevent it
structurally, or (b) a global lock order (an acyclic lock graph) together with no lock held
across a blocking call. (b) can be checked by certificate as a topological order.

### 2.4 ROS 2 executor analysis

| Work | Model | Key fact for us |
|---|---|---|
| **Casini, Blaß, Lütkebohle, Brandenburg, ECRTS 2019** | Single-threaded executor (Crystal). Callbacks are non-preemptive. *Polling points*: the ready set is sampled and then processed in a fixed order, which is **not** FP. Reservation-based OS scheduling. | The first formal ROS 2 RTA. The polling-point semantics produces a round-robin-like bound. |
| **Blaß, Casini, Bozhko, Brandenburg, RTSS 2021** "A ROS 2 Response-Time Analysis Exploiting Starvation Freedom and Execution-Time Variance" **[seen only in a secondary citation]** | Refines Casini 2019. | Starvation freedom as a lemma: relevant to liveness for best-effort levels. |
| **Blaß, Hamann, Lange, Ziegenbein, Brandenburg, RTAS 2021** (ROS-Llama) | Automatic latency management. | Practice-oriented. |
| **Tang, Feng, Guan, Jiang, Lv, Deng, Yi, RTSS 2020** | Chains on executors. | The chain's response time depends only on the priority of its *last* callback (pipelined processing windows). |
| **Choi, Xiang, Kim, RTAS 2021** (PiCAS) | Priority-driven chain-aware executor on multi-core. | Callback-level OS priorities. RFC-0002 rejects them for Cortex-M0+ (4 NVIC levels). |
| **Arafat, Vaidhun, Wilson, Sun, Guo, DAC 2022** | Deadline-based (EDF) executor and chain analysis. | — |
| **Jiang et al., RTSS 2022** "Real-Time Scheduling and Analysis of Processing Chains on Multi-threaded Executor in ROS 2" **[co-authors not verified]** | Multi-threaded executor RTA. | The way into multicore executors. |
| **Teper, Günzel, Ueter, von der Brüggen, Chen, RTSS 2022** "End-To-End Timing Analysis in ROS2"; **Teper et al., RTAS 2024** (multi-executor) | End-to-end cause-effect latency on one ECU (2022) and across several executors (2024). | The closest prior work on ROS 2 data age and reaction time. |
| **Arafat et al., EMSOFT 2024** (dynamic priority, multithreaded executor, shared resources) **[venue from listing]** | Non-preemptive EDF plus resources. | Locks inside callbacks. |

**Model difference.** nano-ros RFC-0002 uses a *priority-bucketed ready set with
run-to-completion*, and levels map onto OS threads. That is closer to Prosa's FP
limited-preemptive analysis on a restricted supply than to Casini's polling points. **Fix
which one holds in the code before proving anything.** Polling-point snapshot semantics
changes the analysis.

### 2.5 Cause-effect chains, data age, LET

| Work | Result |
|---|---|
| **Becker, Dasari, Mubeen, Behnam, Nolte, JSA 80 (2017)** | Data-age analysis at several levels of available information (no schedule info → full schedule). Read-at-start/write-at-end (implicit) communication. |
| **Kloda, Bertout, Sorel, ETFA 2018** (journal version JSA 2020) | Latency of data chains of periodic tasks under partitioned FP on a multiprocessor. |
| **Dürr, von der Brüggen, Chen, Chen, TECS 18(5s) 2019** | Sporadic chains. Reaction time ↔ *immediate forward* job chains; data age ↔ *immediate backward* job chains. |
| **Günzel et al., TECS 22(4) 2023** (journal version of RTAS 2021) | Compositional analysis of *asynchronised distributed* chains (no global clock). |
| **Günzel, Teper, Chen, von der Brüggen, Chen, ECRTS 2023** | **Max reaction time = max data age** via partitioned job chains, under very weak assumptions. |
| **Günzel, Teper, von der Brüggen, Chen, TECS 24(1) 2024** "End-To-End Latency of Cause-Effect Chains: A Tutorial" | Organises the definitions (reaction time, data age; implicit, explicit and LET communication). **The checklist for our definitions.** |
| **LET**: Henzinger, Horowitz, Kirsch, Proc. IEEE 91(1) 2003 (Giotto); Kirsch & Sokolova 2012 (Springer chapter) | Under LET, I/O at fixed logical instants makes chain latency independent of response times (only periods and offsets matter). |

Pitfall: the literature's chains assume *periodic or sporadic tasks* with
read-at-start/write-at-end. ROS 2 adds **subscription queues (KEEP_LAST(d))**, take
semantics, `sync:` matchers and loss. Data age with a queue of depth > 1 and loss is not
covered (§6).

### 2.6 Weakly-hard and (m,k)

| Work | Result | Certificate? |
|---|---|---|
| **Bernat, Burns, Llamosí, IEEE TC 50(4) 2001** | Four constraints: (m,K) meet, ⟨m,K⟩ consecutive, and their miss duals. Partial order among them; FP tests. | Definitions: yes. |
| **Hamdaoui & Ramanathan, IEEE TC 44(12) 1995** | (m,k)-firm streams; DBP scheduling. | — |
| **Sun & Di Natale 2017** (FP periodic, unknown offsets, MILP over-approximation) **[venue: likely ACM TECS 16(5s) / EMSOFT 2017, not confirmed]** | Sound m-K bound by MILP. | Hard: the result is a MILP optimum, so a certificate would need a dual bound. |
| **Xu, Hammadeh, Kröller, Ernst, Quinton, ECRTS 2015** (TWCA) | Deadline-miss models from typical worst-case analysis: overload from sporadic sources breaks a "typical" schedulable system, and the misses are bounded combinatorially. | **Yes**: combinatorial, so inequality-checkable. Preferred for `miss {max,in}`. |

### 2.7 Mode changes, mixed criticality, overload

| Work | Result | Pitfall |
|---|---|---|
| **Real & Crespo, RTS 26 (2004)** survey + **Tindell, Burns, Wellings, RTSS 1992**; foundational Sha, Rajkumar, Lehoczky, Ramamritham, RTS 1989 | Synchronous/asynchronous protocols; *transient* RTA, where old-mode and new-mode tasks coexist and new-mode tasks may be released with offsets. | Steady-state schedulability of both modes does **not** imply schedulability across the transition. |
| **Vestal, RTSS 2007** | Several WCETs, one per assurance level. | — |
| **Burns & Davis, ACM CSUR 50(6) 2017** (MCS survey) | Mode switch on overrun; LO tasks are dropped or degraded. | MC "drop LO" is a degradation model; it maps to our `modes.fallback`. |
| Prosa `exc` (Zini et al., RTSS 2024) | RTA under execution-time *exceedance*. | Direct basis for "an overrun fact violated, but bounded by enforcement". |

### 2.8 Compositional analysis, RTC, contracts

| Work | Result | Relevance |
|---|---|---|
| **Thiele, Chakraborty, Naedele, ISCAS 2000** (RTC) | Arrival/service curves (upper and lower); greedy processing component; output curves. | Arrival propagation in curve form; needs **lower** curves too, i.e. best-case bounds. |
| **Henia, Hamann, Jersak, Racu, Richter, Ernst, IEE Proc. CDT 152(2) 2005** (SymTA/S / CPA) | Local analyses coupled by event models (period P, jitter J, min distance d). **Global fixed-point iteration**: J_out = J_in + (R⁺ − R⁻). | Our "arrival propagation fixed point". Convergence is not guaranteed in cyclic systems; the iteration is cut off as unschedulable. |
| **Le Boudec & Thiran, LNCS 2050 (2001)** | Network calculus: delay ≤ horizontal deviation h(α,β); backlog ≤ vertical deviation v(α,β); output α ⊘ β. | Pool and queue sizing (backlog), transport bounds. |
| **Zhao, Pop, Craciunas, IEEE Access 6 (2018)** | NC worst-case latency for TSN 802.1Qbv. | A transport fact for TSN-configured links (`measured.links.<n>.configured`). |
| **Benveniste et al., "Contracts for System Design", FnT EDA 12(2–3) 2018** | Assume/guarantee meta-theory: refinement, composition, quotient; AUTOSAR timing case study. | **Our main-theorem shape.** Circular A/G across images needs a causality or time-progress argument. |

### 2.9 Runtime verification, safety standards, WCET

| Work | Result | Relevance |
|---|---|---|
| **Bauer, Leucker, Schallhart, ACM TOSEM 20(4) 2011** | Three-valued LTL/TLTL monitors with the earliest possible verdict. | Monitor soundness *and* promptness: a bounded-future timed property gets a verdict at its deadline. |
| **Bartocci, Falcone, Francalanza, Reger, LNCS 10457 (2018)** "Introduction to Runtime Verification" | Monitorability, instrumentation. | The monitorability definitions to formalise. |
| ISO 26262-1:2018, FTTI / FDTI / FRTI **[standard not consulted; terms per common usage]** | FTTI ≥ fault detection time + fault reaction time, to reach a safe state. | rlm theorem 7 already uses this decomposition. |
| AUTOSAR TPS Timing Extensions (doc. 411; AgeConstraint added in 4.0.3) **[definitions not read]** | Event chains; age and reaction constraints. | rlm's `paths.max_latency` (reaction) vs data age matches the TIMEX split. |
| **Reineke et al., WCET 2006** "A Definition and Classification of Timing Anomalies" (also Lundqvist & Stenström 1999 **[unverified]**) | A locally faster step can make the whole run slower. Hence WCET is not compositional from measurements. | **WCET stays a Fact.** Measured maxima are not safe upper bounds, and nothing in the proof should pretend they are. |

---

## 3. Property catalogue

Notation: σ is the timed trace; F the set of target facts; Π the plan; ⟦Π⟧ the traces of
the built system; σ ⊨ F means the facts hold on σ. Every property P is meant as:

> **Main theorem**: Certify(C, Launch, F) = ok(Π, cert) ∧ σ ∈ ⟦Π⟧ ∧ σ ⊨ F ⇒ σ ⊨ G_C.

Columns: **Cert** = checkable by certificate (C), general theorem only (T), or both (C+T:
the theorem is proved once and each build is a certificate instance). Difficulty is
S/M/L. Risk: L/M/H means the chance that the theory does not exist or that the model must
change.

### 3.1 Summary table

| # | Property | Premises (facts) | Literature basis | Reuse / model after | Diff. | Risk | Cert |
|---|---|---|---|---|---|---|---|
| P1 | Per-core schedulability: every job of path P completes within R_P ≤ D_P | WCET C, arrival curves, kernel overheads, priorities, preemption model | Abstract RTA; FP RTA with jitter and blocking | Prosa aRTA + `ideal/fp/*`, `ovh`; POET | L | M | C+T |
| P1a | Executor level as limited-preemptive FP on restricted supply | P1 + OS priority of the level thread, higher-level interference | Prosa `rs` (SBF) + limited-preemptive; RefinedProsa (Rössl) | Prosa `rs/fp` | L | H | C+T |
| P1b | Schedulability across mode changes (transient) | P1 per mode + transition protocol, offsets, dwell | Real & Crespo 2004; Tindell et al. 1992 | None mechanised | M | M | C+T |
| P1c | Weakly-hard `miss {max,in,max_consecutive}` | P1 facts + overload (sporadic/typical split) | Bernat 2001; TWCA (Xu 2015); Sun & Di Natale 2017 | None mechanised | M–L | H | C (TWCA) |
| P2 | Bounded blocking per lock protocol | Critical-section lengths, protocol, ceilings | PCP/SRP (1990/1991); MSRP/MrsP for multicore | None in Prosa (input `bounded_pi`) | M | L | C+T |
| P2a | Deadlock freedom | Lock graph, protocol | PCP/SRP structural; lock order | — | S | L | C (topological order) |
| P2b | Transport/app priority bands (no inversion of a server below its client) | Task priorities, the dependency "app waits for transport" | Suspension and server analyses (Chen 2019) | — | M | M | C |
| P3 | Pools, queues and buffers never overflow (or overwrite only where allowed) | Arrival curves into each queue, service (drain) bound, pool sizes | NC backlog v(α,β) (Le Boudec & Thiran) | NCCoq ideas | M | L | C |
| P4a | Hop latency `sub.max_latency` | Transport bound per link, clock sync | rlm def. 4.3 | — | S | L | C |
| P4b | Event-chain latency (latest/earliest route) | P1 (L(P)), timer P+J, transport | rlm thms 1–3; Dürr 2019; Günzel 2023 | Port thms 1–3 | S–M | L | C+T |
| P4c | Data age = publish age + hop latency + outage | `source_latency`, P4b, P5a | rlm thm 6, 4.3; Becker 2017 | — | M | M | C+T |
| P4d | Rates and arrival curves of derived topics | Source curves, path R⁺/R⁻ | rlm thm 4; CPA (Henia 2005); RTC | Post-fixpoint check | M | M | C |
| P4e | Service `max_response` incl. retry | Server RTA, request/response transport, timeout, retry | rlm 4.3 retry formula | — | M | M | C+T |
| P5a | `max_outage` at a subscriber | Link loss/outage facts, publisher schedulability | rlm thm 8 (necessary only) | — | M | **H** | C+T |
| P5b | Availability over sliding windows | P5a + outage-count fact | Weakly-hard / (m,k) | — | M | H | C+T |
| P5c | `lossless` | Reliable QoS + finite retransmissions bound, or a lossless link fact; queues big enough (P3) | NC + link fault model | — | M | M | C |
| P5d | `depends_on` well-founded and respected | The relation; ordering guarantee | Graph acyclicity | — | S | L | C |
| P6 | Safety outside the hypothesis: fdti + frti ≤ ftti | Monitor detection bounds (P9), reaction route (P4b), settle | rlm thm 7; ISO 26262 | — | S given P9 | M | C+T |
| P7 | Overload and budget enforcement (temporal isolation) | Budgets/reservations enforced by the kernel; criticality | Vestal 2007; Burns & Davis 2017; Prosa `exc`, `prm`, `arm` | Prosa `exc`/`prm` | M | M | C+T |
| P8 | Clock, timer drift and tick granularity | Tick q, drift ρ, offset ε per clock | Folklore (clock models); CPA jitter | — | S–M | M | T |
| P9 | Monitor soundness: a violated fact or requirement is reported within its detection time Δ | Monitor period, timer jitter, clock model, instrumentation points | Bauer et al. 2011; Bartocci et al. 2018 | — | M | M | T |
| P10 | Gap-report honesty | Analysis code structure | (no RT literature; information-flow / parametricity style) | — | S–M | L | T |
| P11 | Static refusals are sound | Each refusal rule | Witness traces | — | S per rule | L | C (witness) |
| P12 | Startup and discovery transients | Discovery allowance, creation order (`created: init/deferred`) | rlm 4.3 (first-interval allowance) | — | M | M | T |
| P13 | Liveness/progress (no starvation of best-effort levels) | Utilisation < 1 per core, or explicit starvation-freedom policy | Blaß et al. RTSS 2021 [secondary] | — | M | M | T |
| P14 | Compositionality across images (A/G discharge over links) | Each image's certificate; link facts | Benveniste et al. 2018 | — | M | M | T (+C per link) |
| P15 | Multi-core (partitioned) | Partition, cross-core locks, cross-core chains | Kloda 2018; MSRP/MrsP; Brandenburg 2019 survey | Prosa is uniprocessor only | L | H | C+T |
| P16 | Plan conformance: the built image realises Π (priorities, pools, levels as planned) | Build artefacts | Translation validation; RefinedProsa / RT-CertiKOS for kernel conformance | — | S (config) / L (kernel) | M | C |
| P17 | Determinism and reproducibility of the analysis | — | — | Lean functions are pure | S | L | — |
| P18 | Analysis fact-monotonicity: adding facts never turns Bounded into Unbounded, and tighter facts never loosen bounds | Analysis code | Monotone frameworks | — | M | L | T |

### 3.2 Statements, pitfalls and notes per property

**P1 Per-core schedulability.**
(a) ∀ job j of path P released at r_j: finish_j − r_j ≤ R_P, where R_P is the certified
bound, and R_P ≤ D_P (L(P) in the contract).
(b) C_i (a WCET fact, never measured-as-safe), arrival curve α_i, OS overheads, the
priority map in Π, and the preemption model.
(c, d) Abstract RTA; port its hypotheses and the FP instances.
(e) L. The busy-window lemma is the hard core. Everything after it is algebra.
(f) Certificate: (busy-window length L*, the per-offset fixpoints F_A) with
L* ≥ total_rbf(L*) and A + F_A ≥ rbf_i(A+ε) + Σ_hp rbf_j(A + F_A) + B_i. The checker
evaluates these finitely many inequalities over the search space of A. POET checks
exactly this shape.
Pitfall: with arbitrary deadlines, several jobs per busy window must be covered (the Davis
2007 lesson).

**P1a Executor levels.**
The model: one OS thread per level at an OS-FP priority. Inside a level, callbacks run
under a bucketed policy to completion, and the level thread is preempted by higher levels
and by ISRs. Supply to a level is SBF_ℓ(Δ) = Δ − (interference of higher levels + ISRs +
overheads) in Δ. The within-level RTA is FP non-preemptive or limited-preemptive on a
restricted supply.
**Pitfalls.**
(1) Interference of higher levels depends on *their* arrival curves, which are the
propagated ones (P4d), so the analysis is recursive.
(2) If the dispatch loop samples a ready set (Casini-style polling points) rather than
choosing the highest-priority ready callback, FP non-preemptive analysis is **unsound**.
Confirm the nano-ros dispatch rule.
(3) A callback that blocks on transport is a self-suspension (Chen 2019).

**P1b Mode changes.**
∀ transition at t_mc: every job released in [t_mc − R_max, t_mc + Δ_transition] meets its
deadline in the transient task set (old mode tasks still finishing, new mode tasks with
offsets). Premises: the protocol (synchronous: wait for old jobs to drain; or asynchronous
with offsets) and `modes.dwell.min` ≥ the transition length, so that transitions do not
overlap. Certificate: a transient busy-window check like P1 on the union task set with
offsets.

**P1c Weakly-hard.**
∀ window of K consecutive activations of P: misses ≤ m, and no run of misses longer than
c. TWCA's bound is the sum over overload combinations, which is inequality-checkable. The
MILP route (Sun & Di Natale) is not readily certifiable. Risk H: TWCA assumes a split
between typical and sporadic overload. Our facts must state which sources are "overload".

**P2 / P2a Blocking and deadlock.**
∀ job j of P: the time during which j is pending while a lower-preemption-level job
executes is ≤ B_P. Under SRP: B_P = max{cs_k,r : level(k) < level(P) ≤ ceil(r)}.
Deadlock freedom under SRP follows as a lemma (a job that starts never blocks). Mechanising
SRP is M: we must model the stack discipline and ceilings in the trace semantics. Prosa
only consumes the bound.
**Pitfall (deferred writes under a socket lock, §6):** a critical section that contains a
blocking send is unbounded unless the send is bounded. The deadlock and blocking proofs
need "no suspension inside a critical section" as a checked fact.

**P2b Bands.**
For every app level ℓ that needs transport task τ to progress (RX drain): either
prio(τ) > prio(ℓ), or τ has a reservation whose SBF gives a bound. Formally this is a
blocking term charged to ℓ: B_ℓ ⊇ the response of τ. CLAUDE.md records both orderings as
legitimate (issue 0623), so the property is "the analysis charges whichever ordering was
chosen", not a fixed ordering.

**P3 Resource sufficiency.**
∀ t: occupancy_q(t) ≤ cap_q. The bound is backlog ≤ sup_Δ(α_q(Δ) − β_q(Δ)), where β_q is
the drain service (the consumer callback's rate under P1, as a lower service curve). For
KEEP_LAST(d) the "overflow" is an overwrite, which is a loss: it must feed P5c and P5a. For
pools sized by count (node and entity tables): a census, not a curve. The `count` /
`created` keys already enforce it. Certificate: the backlog sup over a finite horizon,
which is justified by an ultimately-periodic curve argument.

**P4a–P4c Data timing.**
Port theorems 1–3 and 6 as stated, then add (i) the stamp-convention lemma (an
input-triggered path copies the causal stamp) and (ii) `max_publish_age` composition: the
origin's `source_latency` + Σ(hop + path). These are general theorems (T). Each build's
numbers are sums and maxes (C).
Pitfall: theorem 2's P + J + L is a reaction-time bound. For data age, the backward chain
uses the producer's gap (theorem 6). Günzel ECRTS 2023 says the maxima coincide, but **the
per-instance terms differ**, so do not reuse one proof for the other.

**P4d Rates and arrival propagation.**
∀ s ≤ t: count_T(s,t) ≤ α_T(t − s), with α_T derived. The output curve of a path is
α_out(Δ) = α_in(Δ + R⁺ − R⁻) (jitter shift; the CPA/RTC output bound). With R⁻ = 0 this is
sound but loose (§5).

**P4e Service with retry.**
Success branch: ≤ max over k ≤ attempts of ((k−1)(timeout + backoff) + req + max_response
+ resp). Failure branch: attempts·timeout + (attempts−1)·backoff + reaction route.
**Pitfall:** retries *add arrivals at the server*. Its arrival curve must be the client
curve × attempts, or the server's `max_response` analysis is unsound under failure. A late
response to attempt k arriving during attempt k+1 needs request-ID matching, which is a
fact about the client.

**P5a–P5d Reliability.**
Outage composition is the main gap (§4). `lossless`: every publish is taken on time. This
needs the reliable-QoS retransmission bound (r retransmissions × RTT ≤ `max_latency`),
queues sized by P3, and a link fault hypothesis with at most r consecutive losses
(`links.<n>.loss {max,in}`). `depends_on`: acyclicity (already a static rule).

**P6 FTTI.**
□(fault(h) → ◇_{[0, ftti]} safe(h)). Premises: P9 for fdti, P4b over reaction edges for
frti, and settle as a plant fact. Once P9 exists this is a lemma.

**P7 Overload and isolation.**
If budget enforcement is a stated design (a reservation or sporadic server), then for every
σ where *only* task k violates C_k, every task i with crit(i) ≥ crit(k) still meets P1
under the reserved supply. This is the most valuable "outside the hypothesis" property
short of FTTI. Prosa's `exc`, `prm` and `arm` processor models are the templates.

**P8 Clocks and ticks.**
Model each node clock as c_n(t) with |c_n(t) − c_n(s) − (t − s)| ≤ ρ_n|t − s| + q_n (drift
plus tick granularity). Timer release jitter J ≥ q_n (tick) + kernel latency. Rates
observed on a drifting clock differ by (1 ± ρ). **Monitors run on local clocks**, so
`max_outage` judged locally vs globally differs by ρ·max_outage. That is negligible but
must be stated, so the proofs need it as a premise.

**P9 Monitor soundness.**
For every property φ with a bounded-future MTL form and a declared detection time Δ_φ: if
σ violates φ at t (the earliest t at which the prefix decides the violation), the monitor
emits `detect(φ)` by t + Δ_φ, where Δ_φ = monitor period + timer jitter + instrumentation
delay + clock error. **Also** no false alarm: detect ⇒ violation on the local clock, within
clock tolerance. Liveness-type properties such as `availability` are prefix-decidable by
their window, so they are monitorable. Non-monitorable: any property over unsynchronised
cross-node timestamps (4.3 already restricts `max_latency` to arrivals then).

**P10 Gap-report honesty.**
Let `analyse : Contract → Launch → PartialFacts → Result`, with
Result = Bounded b | Unbounded (missing : Finset FactId).
(i) **Soundness w.r.t. stated facts**: analyse F = Bounded b ⇒ ∀ σ, σ ⊨ F → b holds on σ.
"Never depends on an unstated fact" is exactly this quantification, because F is partial.
(ii) **Naming**: analyse F = Unbounded M ⇒ M ≠ ∅ ∧ M ∩ dom F = ∅.
(iii) **Relevance** (optional, stronger): every m ∈ M is read on the failing path. Prove it
by typing: each fact lookup returns `Option`, and `none` propagates its key.
In Lean, write the analysis in a reader monad over partial facts and prove (i) and (ii) once
for the combinators. S–M, low risk, high assurance per effort.

**P11 Refusal soundness.**
Two kinds. An *infeasible* or *misfit* finding claims ∃σ ⊨ F with σ ⊭ G. Certify it with a
**witness trace** (a critical-instant schedule) that a checker simulates. An *unverified*
finding claims nothing, so it is covered by P10. A static syntactic refusal (for example
`outage-aperiodic`) needs a lemma that the refused key has no well-defined meaning under
4.3.

**P12 Startup and discovery.**
From image boot, every subscription is created by t_create (count/created), and the first
on-time take arrives by t_create + `discovery.allowance` + max_latency. This is a separate
"init phase" property. P1 assumes a steady state, so the plan must show the init phase
finishes and that its blocking (allocation, discovery) is bounded or excluded from the RT
levels.

**P13 Liveness.**
Every released job eventually completes. For RT levels this follows from P1. For
best-effort levels it needs utilisation < 1 or a starvation-freedom argument (Blaß et al.
2021 [secondary]).

**P14 Cross-image composition.**
Image A guarantees `pub` timing on link ℓ, and image B assumes it. The theorem is a
circular A/G rule that is sound when every guarantee is *strictly causal* in time
(Benveniste et al. 2018; the Abadi–Lamport style). Per-link checks are certificate
inequalities.

**P15 Multi-core (partitioned only).**
Per-core P1 + spin/suspension blocking (MSRP or MrsP) + cross-core chains (Kloda 2018).
Global scheduling is out of scope.

**P16 Plan conformance.**
The emitted config (priorities, level membership, pool sizes, Kconfig knobs) equals Π.
Certificate: compare artefact facts against Π (translation validation). The kernel
conformance underneath stays a Fact, with RefinedProsa as the far horizon.

---

## 4. The named theory gaps: what is known and what we propose

| Gap | Status in literature | Proposal | Kind |
|---|---|---|---|
| **Silence along a chain (sufficient condition)** | Not covered by known chain results, which assume no loss. Analogous to the non-composability of `max_consecutive` (rlm thm 5). | **Claim: not composable from per-hop `max_outage` alone.** Hops can alternate outages: hop 1 is silent [0, O₁), hop 2 is silent [O₁, O₁+O₂), hop 1 is silent again, and so on, so E's silence is unbounded. (Correction: O₁ and O₂ are bounds each hop meets behind a healthy publisher. In the joined run E breaches its own `max_outage`.) A sufficient condition needs a fact that limits outage *frequency*: per hop at most n_j outages in any window W (an outage arrival curve), or a link (m,K) loss fact converted to time. Then E's silence X satisfies X ≤ Σ_j n_j(X')·O_j + (L⁺ − L⁻)(H→E), solved as a fixpoint in X. Worth proving the counterexample first (a cheap theorem that blocks unsound rules). | Engineering once the fact exists; the frequency fact is a design decision |
| **Availability composition** | (m,k)/weakly-hard availability results are per stream (Hamdaoui 1995; Bernat 2001). | Down-time(E, window) ≤ Σ_j down-time(H_j, window shifted by latency) + (#outages)·(L⁺ − L⁻). The same outage-count fact as above, so prove both together. | Engineering after the fact |
| **Earliest route under loss** | Not found. | With a fact "at most f of the n routes lose a given change" (independent or disjoint routes), earliest ≤ the (f+1)-th smallest route bound. With no fact, fall back to latest (max), given that at least one route delivers. Simple order-statistics lemma. | Engineering (S) |
| **Service response with retry** | — | §3 P4e, plus the server arrival curve ×attempts. | Engineering (M) |
| **Weakly-hard miss count** | TWCA, MILP, Bernat. | Adopt TWCA for certifiability; the MILP route only as an untrusted heuristic. | Engineering (M–L), H risk on the model fit |
| **Arrival propagation fixed point** | CPA global iteration (Henia 2005); RTC. | The checker verifies the analyser's answer x is a **post-fixpoint**, f(x) ≤ x, of the monotone propagation map. By Park induction, the least fixpoint (the true bound) is ≤ x. No convergence proof is needed. Divergence = Unbounded naming the cycle. | Engineering (M); one theorem (monotonicity of f) |
| **Publish age** | Composition is a sum (4.3 K38). | Port as a lemma with the stamp convention. Risk: `sync:` and multi-input stamping. Take the worst over the causal inputs, as the K38 text already says. | Engineering (S) |
| **Multi-core** | Partitioned FP + MSRP/MrsP; Kloda 2018 chains; multi-threaded executor (Jiang RTSS 2022). | Partitioned only, as P1 per core. Global remains Unanalysable. | M–L |
| **Best-case R⁻ = 0** | Exact BCRT for FP exists (Redell & Sanfridson, ECRTS 2002 **[unverified]**). | Immediate sound improvement: R⁻ ≥ BCET of the path (no interference assumed). It needs a BCET *fact* and is trivially sound. Tighter BCRT later. | Engineering (S) |
| **RTOS network transport bounds** | TSN NC (Zhao 2018), CAN (Davis 2007; CertiCAN), NC. Best-effort TCP/UDP over lwIP/smoltcp has no deterministic bound. | Keep transport a **Fact** (`measured.links` or `configured`). Prove bounds only for configured classes (CAN, TSN, serial frame time). The proof treats a link as a server with a service curve β_ℓ. | Fact, not theorem, for best-effort links |

---

## 5. Direction

### 5.1 Proof stack: Lean from scratch vs Prosa (Coq) vs hybrid

| Criterion | Lean 4 from scratch | Prosa/POET in Rocq | Hybrid (Rocq RTA certs + Lean composition) |
|---|---|---|---|
| Existing per-core RTA | None: port the aRTA plus FP limited-preemptive on restricted supply | **Done**: aRTA, FP fully, NP, floating and limited, `rs`, `ovh`, `exc` | Done (Rocq side) |
| Lock protocols | Build | Not found; build | Build in one of the two |
| Network calculus | Build (or a minimal curve algebra) | NCCoq exists and is linked to Prosa | Either |
| Chains, outage, modes, monitors, gap honesty | Build (no prior art anywhere) | Build | Build in Lean |
| Certificate checking speed | Kernel `Nat` literals are GMP-backed **[unverified here]**: `decide` on ns-scale integers is fine | Unary `nat`; POET needed CoqEAL | Mixed |
| Trusted base | Lean kernel | Rocq kernel + CoqEAL refinements (proof irrelevance axiom) | **Both kernels + an informal bridge** |
| Semantic gap | One trace semantics | One | **Two trace semantics with no proof that they agree.** Prosa's job/schedule model ≠ our σ (pub/recv/start/end). The bridge is unverified, and that is exactly where unsoundness hides |
| Team fit (user approved Lean) | Yes | Second language | Two languages |
| Estimated cost of the per-core core | **Rough estimate, [not measured]:** months, not weeks, for aRTA + FP limited-preemptive + `rs` + jitter + SRP blocking + checker. The aRTA paper's hypotheses make it a bounded job | Low for what exists; but our executor-level, jitter-in-arrival and lock pieces still need new Rocq work | Low for RTA, high for the bridge |

**Recommendation: Lean 4 as the only trusted stack, with Prosa as specification and
oracle.**
- Port a *narrow* aRTA. Use uniprocessor, an ideal processor plus restricted supply, FP
  limited-preemptive (which covers fully preemptive and fully NP as special cases),
  arrival curves with release jitter folded in, and a blocking input. Copy Prosa's
  hypotheses literally: they are the reviewed formulation.
- Run POET (untrusted) on a corpus of our plans as **differential testing** for the Lean
  checker. Disagreement is a bug in one of them.
- Re-evaluate only if the aRTA port stalls past a set milestone. Then the hybrid path with
  an explicit, *proved* bridge lemma about Prosa's schedule ↔ our σ projection is the
  fallback, not a CoqEAL-certificate import.

### 5.2 Milestones (ordered by assurance per effort)

| M | Deliverable | Why first | Size |
|---|---|---|---|
| M0 | **Semantics core in Lean**: time as `ℕ` ns; the event trace σ of contract-semantics 2.1; the 4.3 key definitions as predicates; the Fact/Requirement/Design split as types. | Every later theorem is stated against it. Writing the 4.3 definitions formally will surface ambiguities in them, which is cheap now. | M |
| M1 | **Gap-report honesty (P10) + refusal soundness skeleton (P11)**, over a toy analysis in the same reader-monad style the real one will use. | A small proof that fixes the *shape* of the analyser API early. | S–M |
| M2 | **Composition theorems 1–4, 6, 8 + publish age**, over the premise "each path meets L(P)", plus the earliest-route-under-loss lemma and the **counterexample** for silence composition. | Mechanises the existing hand proofs, which are most likely to contain an error found cheaply, and blocks unsound rules. | M |
| M3 | **Certificate checker v1** for chain sums, maxes and inequalities, and the post-fixpoint check for arrival propagation. | The first end-to-end certified build that is conditional on per-path L. | S–M |
| M4 | **aRTA port + FP fully preemptive with jitter + B_i input**, plus the fixpoint certificate checker. Differential tests vs POET. | Discharges A1 for the simplest plans. | L |
| M5 | **Executor levels**: limited-preemptive FP on a restricted supply derived from OS-level interference; **SRP blocking + deadlock freedom**. | nano-ros's distinctive model; the highest risk is here, so start it early. | L |
| M6 | **Monitor soundness (P9)** for `max_outage`, `max_latency` (arrival-only), `min_rate` and supervised bounds; then FTTI (P6) as a lemma. | Turns fdti from an assumption into a theorem. | M |
| M7 | **Resource sufficiency (P3)** with backlog certificates; `lossless`. | Cheap once curves exist. | M |
| M8 | Mode-change transients (P1b), overload/budget isolation (P7), weakly-hard via TWCA (P1c). | | M–L each |
| M9 | Outage/availability composition once the outage-frequency fact is decided (P5a/b). | Needs a contract decision first. | M |
| M10 | Partitioned multi-core (P15); cross-image A/G (P14). | | L |

### 5.3 Abstractions to fix early

1. **Time domain: `ℕ` in nanoseconds, discrete.**
   - Prosa's precedent is `nat`, so every integer schedule fact transfers.
   - With Lean's fast `Nat` arithmetic, ns resolution costs nothing in certificates.
   - Model tick granularity explicitly as a quantum q_n per clock (P8). Do **not** use reals:
     they break `decide` and give nothing the facts can supply.
   - Rates stay rationals derived from integer periods, or windows of the form 1/f + tol
     stored as integer ns.
   - Clock drift is an integer ppm bound applied with interval arithmetic.
2. **Arrival representation: the SymTA/S event model (P, J, d) plus an optional burst**, as
   the *syntax*, with the arrival curve α(Δ) = min(⌈(Δ+J)/P⌉, ⌈Δ/d⌉) (the CPA form) as its
   *semantics*.
   - Advantage: closed under the propagation J_out = J_in + R⁺ − R⁻, so the
     arrival-propagation fixpoint stays in a three-number lattice and the post-fixpoint
     check is trivial.
   - The rlm `arrival_curve {rate, burst, min_interarrival}` (token bucket ∧ min distance)
     embeds as a second constructor.
   - Keep general curves (piecewise or UPP, after Rakotomalala/Roux/Boyer) for later.
3. **Platform scheduler model:** per core, preemptive FP over OS threads with kernel
   overhead terms (Prosa `ovh`-like) and ISR interference as a highest-priority
   arrival-curve task. One OS thread per executor level, plus transport tasks as ordinary
   OS threads.
4. **Executor-level model:**
   - A level is a non-preemptive scheduler on the *restricted supply* SBF left by
     higher-priority threads.
   - The dispatch rule must be pinned to the code: highest-priority-ready
     (FP-NP / limited-preemptive), or a polling-point snapshot (Casini 2019). These need
     different theorems.
   - Callbacks are run-to-completion segments, and a "pass-work" continuation is a new job
     with a precedence edge.
5. **Trace semantics shared by the RTA and the contract layer.** A single σ with job-level
   events (release, start, end) refined into the contract events (take, publish). This
   single semantics is the reason not to go hybrid.

### 5.4 Open research questions (research, not engineering)

| # | Question | Why no known result fits |
|---|---|---|
| R1 | **Non-preemptive executor levels with pass-work tails**: a callback that hands remaining work to a later activation (same or another level). | It is a self-suspension or segmented-task pattern inside a non-preemptive level on a restricted supply. Suspension analyses have a history of flawed results (Chen et al. 2019), and none combines NP levels with SBF supply and precedence-linked segments. |
| R2 | **Deferred writes under a socket lock**: an app callback enqueues a write, and the transport thread later sends it while holding a per-socket lock (Zephyr zsock serialises send/recv per fd, CLAUDE.md issues 0129/0139). | The lock holder suspends inside its critical section (network I/O), across priority bands. PCP/SRP assume no suspension in a critical section; suspension-aware multicore protocols assume other structures. The bound depends on link transport, which is a fact, so the blocking term becomes *fact-dependent*. That is novel coupling. |
| R3 | **ROS-2-style sampled reads in data age**: KEEP_LAST(d) queues, takes of the newest vs oldest sample, timer-triggered reads of a cache filled by a subscription callback, and loss. | The cause-effect literature assumes register (last-value) communication with read-at-start/write-at-end, or LET. Queue depth > 1 changes which job is in the backward chain, and loss removes jobs from it. Günzel's equivalence may fail with queues **[open; not checked]**. |
| R4 | **Outage composition with frequency facts** (§4). | No per-stream weakly-hard result composes *time-domain* outages along forwarding chains with resampling nodes. |
| R5 | **Mode-change transients with non-preemptive levels and `dwell`-driven guards**. | Mode-change RTA (Real & Crespo) is for preemptive FP. NP levels lengthen the drain phase, and the guards are timed-automaton edges, not protocol events. |
| R6 | **Monitor soundness under monitor-induced interference**. | The monitor is itself a task on the analysed core, so its detection delay depends on the schedule it observes, which is circular. Bounded by putting the monitor in a reserved level. |
| R7 | **Cross-image A/G with clock-unsynchronised links**. | A/G circularity needs strict causality in a common time base; unsynchronised clocks give only arrival-side judgements (4.3). |

---

## 6. Risks and pitfalls to state up front

- **WCET is an assumption forever.** Timing anomalies (Reineke et al. 2006) mean a measured
  maximum is not a bound. The main theorem's "facts hold" premise is where WCET lives.
  Monitors (P9) catch violations; budget enforcement (P7) limits the damage.
- **A1 hides the analysis.** Proving the composition theorems first (M2) gives real
  assurance only once M4/M5 discharge A1. Report each certified build as "conditional on
  per-path L" until then.
- **Dispatch semantics.** If the nano-ros executor's real dispatch differs from the modelled
  one (snapshot vs highest-ready; the ready-set refresh point), P1a is unsound. Pin it with a
  RefinedProsa-style code-level check later, and with a monitor now.
- **Model consistency.** Prosa's `implementation` modules instantiate the axioms with
  concrete definitions to show the hypotheses are not contradictory. Do the same in Lean:
  a vacuous main theorem is the classic failure.
- **Discrete time.** Sound if every fact is an integer ns and scheduling decisions are
  modelled at ns granularity. Never derive a fact by rounding a real number *down*.

---

## 7. Citations and verification status

✔ = verified against DBLP, the publisher, DROPS or the authors' pages; ◐ = verified in part
(details noted); ✘ = [unverified].

| Citation | Status |
|---|---|
| Cerqueira, Stutz, Brandenburg — Prosa, ECRTS 2016 | ✔ (Prosa site lists the ECRTS'16 paper; PDF at mpi-sws) |
| Prosa repo README and `results/rta` (processor models, FP preemption models, `nonseq.bounded_pi`, `time.v` = nat) | ✔ read from gitlab.mpi-sws.org; the lock-protocol absence is based on the directory listing only |
| Bozhko & Brandenburg — Abstract RTA, ECRTS 2020, LIPIcs 165:22 | ✔ DROPS/DBLP |
| Maida, Bozhko, Brandenburg — POET, ECRTS 2022 (LIPIcs 231:19) | ✔ DROPS + POET page |
| Bedarkar et al. — RefinedProsa, "Connecting Response-Time Analysis with C Verification for Interrupt-Free Schedulers", PLDI 2025 | ◐ (venue from the paper filename `pldi25`) |
| Guo, Lesourd, Liu, Rieg, Shao — CAV 2019 (RT-CertiKOS + Prosa) | ✔ |
| Fradet, Guo, Monin, Quinton — CertiCAN, RTAS 2019; Fradet, Guo, Quinton, RTS 59(2) 2023 | ✔ (HAL, Springer DOI 10.1007/s11241-023-09393-2) |
| Roux, Quinton, Boyer — "A Formal Link Between Response Time Analysis and Network Calculus", ECRTS 2022 | ✔ DROPS |
| NCCoq repository; Rakotomalala/Roux/Boyer UPP min-plus checks | ◐ (repo and HAL listing seen) |
| Mabille, Boyer, Fejoz, Merz — ITP 2013 (Isabelle NC) | ◐ (via search summary) |
| Zini et al. — exceedance, RTSS 2024 | ◐ (cited by the Prosa README with a DOI) |
| Davis, Burns, Bril, Lukkien — RTS 35(3) 2007 | ✔ |
| Bril, Lukkien, Verhaegh — RTS 42 (2009) | ✔ |
| Wang & Saksena — RTCSA 1999 | ✔ DBLP |
| Bril et al. — RTS 2017 (preemption thresholds + CRPD) | ✘ title |
| Chen et al. — "Many suspensions, many problems", RTS 55(1) 2019 | ✔ |
| Sha, Rajkumar, Lehoczky — IEEE TC 39(9) 1990 | ✔ |
| Baker — SRP, RTS 3(1) 1991 | ✔ |
| Gai, Lipari, Di Natale — RTSS 2001 (MSRP) | ◐ (paper exists; MSRP content from secondary sources) |
| Rajkumar — MPCP 1990 | ✘ |
| Block, Leontyev, Brandenburg, Anderson — FMLP, RTCSA 2007 | ✔ |
| Burns & Wellings — MrsP, ECRTS 2013 | ✔ |
| Brandenburg — arXiv 1909.09600 | ✔ |
| Casini, Blaß, Lütkebohle, Brandenburg — ECRTS 2019 | ✔ |
| Blaß, Casini, Bozhko, Brandenburg — RTSS 2021 | ✘ (secondary citation only) |
| Blaß, Hamann, Lange, Ziegenbein, Brandenburg — RTAS 2021 | ◐ (secondary citation) |
| Tang, Feng, Guan, Jiang, Lv, Deng, Yi — RTSS 2020 | ✔ |
| Choi, Xiang, Kim — PiCAS, RTAS 2021 | ✔ |
| Arafat, Vaidhun, Wilson, Sun, Guo — DAC 2022 | ✔ |
| Arafat et al. — EMSOFT 2024 | ◐ |
| Jiang et al. — RTSS 2022 multi-threaded executor | ◐ (title, venue, pages; co-authors ✘) |
| Teper, Günzel, Ueter, von der Brüggen, Chen — RTSS 2022; Teper et al. RTAS 2024 | ✔ |
| Becker, Dasari, Mubeen, Behnam, Nolte — JSA 80 (2017) | ✔ DBLP |
| Kloda, Bertout, Sorel — ETFA 2018 | ✔ DBLP |
| Dürr, von der Brüggen, Chen, Chen — TECS 18(5s) 2019 | ✔ |
| Günzel et al. — TECS 22(4) 2023; ECRTS 2023 equivalence; TECS 24(1) 2024 tutorial | ✔ |
| Henzinger, Horowitz, Kirsch — Giotto, Proc. IEEE 2003; Kirsch & Sokolova LET 2012 | ✔ |
| Bernat, Burns, Llamosí — IEEE TC 50(4) 2001 | ✔ |
| Hamdaoui & Ramanathan — IEEE TC 44(12) 1995 | ✔ |
| Sun & Di Natale — 2017 weakly-hard MILP | ◐ (paper ✔; TECS 16(5s) venue ✘) |
| Xu, Hammadeh, Kröller, Ernst, Quinton — TWCA, ECRTS 2015 | ✔ |
| Real & Crespo — RTS 26 (2004) | ✔ |
| Tindell, Burns, Wellings — RTSS 1992 | ✔ |
| Sha, Rajkumar, Lehoczky, Ramamritham — mode change, RTS 1989 | ◐ (secondary summary) |
| Vestal — RTSS 2007 | ✔ |
| Burns & Davis — ACM CSUR 50(6) 2017 | ✔ |
| Thiele, Chakraborty, Naedele — RTC, ISCAS 2000 | ✔ |
| Henia et al. — SymTA/S, IEE Proc. CDT 152(2) 2005 | ✔ |
| Le Boudec & Thiran — LNCS 2050, 2001 | ✔ |
| Zhao, Pop, Craciunas — IEEE Access 6, 2018 | ✔ |
| Benveniste et al. — FnT EDA 12(2–3) 2018 | ✔ |
| Bauer, Leucker, Schallhart — TOSEM 20(4) 2011 | ✔ |
| Bartocci, Falcone, Francalanza, Reger — LNCS 10457, 2018 | ✔ |
| Reineke et al. — WCET 2006 timing anomalies | ✔ |
| Lundqvist & Stenström 1999 | ✘ |
| Redell & Sanfridson — exact BCRT, ECRTS 2002 | ✘ |
| ISO 26262-1:2018 FTTI/FDTI/FRTI | ✘ (standard not read) |
| AUTOSAR TPS Timing Extensions (doc 411) | ◐ (exists; definitions not read) |
| Lean 4 kernel GMP-accelerated `Nat` | ✘ (from background knowledge; check before relying on it) |
| "Foundations of Machine-Checked Control Theory in Lean", arXiv 2607.19727 | ✘ (search hit, not read) |
