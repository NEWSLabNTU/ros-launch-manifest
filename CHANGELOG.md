# Changelog

Release notes for `ros-launch-manifest`, newest first. The tag is the
release: play_launch and nano-ros pin this repository by tag, and the
workspace's Cargo version moves only when a crate's API breaks. Tags before
`v0.1.37` are lightweight and their notes are their commit messages
(`git show v0.1.36`).

## v0.3.72 (unreleased)

- **Partial models, schema 8** (rlm #154, play_launch #386, for rosup's
  `check --launch`). `meta.partial` and `meta.unresolved_packages` (each a
  package with every reference: its `SourceOrigin`, the scope, and whether
  an `include` or a `value` was skipped) let a resolve collect every missing
  package instead of stopping at the first. A partial model must not be
  built or spawned: `SystemModel::ensure_complete` refuses it, naming the
  packages, and a consumer that builds or spawns calls it first.
  `SCHEMA_VERSION` is 8, but a model is written as the lowest version that
  can express it: a partial model as 8, a complete one as 7
  (`COMPLETE_SCHEMA_VERSION`). So a reader before this version refuses a
  partial model by its version instead of taking it for a complete one, and
  still reads every complete model. A model that says `partial` below
  version 8 is refused on read. **API:** `Meta::partial`,
  `Meta::unresolved_packages`, `UnresolvedPackage`, `PackageReference`,
  `Skipped`, `ModelError::{Partial, PartialBelowV8}` (an exhaustive match
  on `ModelError` needs the arms).

- **The model carries an execution figure per path** (rlm #153, play_launch
  #291). `execution.path_exec_ms: { "<node FQN>/<path>": <ms> }`: the
  longest CPU time of the callback the path runs in, the executor's work
  around it included. The resolver fills it from the platform file's
  `overrides.<node>.budgets` (v0.3.70), and from the node's `budget` for a
  path with no entry, so a reader needs no fallback rule. A run-time check
  can then compare each callback with its own figure, not its node's
  longest. Optional: no schema bump, and an older model still reads.
  **API:** `Execution::path_exec_ms` (struct literals need it or
  `..Default::default()`).

- **Proof plan: multi-core beyond partitioned** (user decision, rlm #151).
  `proof-plan.md` section 5 no longer says global scheduling stays
  unanalysable. Partitioned stays the guaranteed path. Clustered fixed
  priority (global is one cluster), per-thread affinity masks and global EDF
  for reservations are to be proved under a stated dispatch-lag premise Δ,
  in that order after the cross-core certificate (#30). A bound is
  guaranteed only where Δ is argued from the kernel, and Certified with Δ
  listed where it is measured. Semi-partitioned is not planned. M10 and P15
  say the same. Docs only.

- **New rule `ceiling-caller-untimed`** (warning). A server whose platform
  file enforces its arrival curve (`arrival_ceiling: { enforce: drop |
  defer }`) gives a dropped request no reply, so its client's call ends only
  at the client's own `timeout`. A client of it in the same contract that
  states no `timeout` would wait forever, and is reported. Run after
  `apply_realization`, which is what fills the server's ceiling.

- **A polled input is a hop, not a new term** (`Check.poll_within`, nano-ros
  scheduling capabilities). A poll on a grid of period P, each release at
  most its jitter late, sees an arrival within `P + jitter`. So a callback
  a poll releases is a hop of `meets_downstream` whose delivery takes
  between 0 and `P + jitter + the poll's response`: its releases keep the
  input's period, with that much more jitter. Where that reaches the input's
  least distance, one poll can release two arrivals, which is a burst.
  Proof only.

- **`realization.nodes.<node>.arrival_ceiling` in the platform file**
  (nano-ros #7859). Whether a node monitors or enforces an input's declared
  `arrival_curve` is how a target runs it, so it lives beside
  `reservations`:
  `arrival_ceiling: { <sub|srv>.<endpoint>: monitor | { enforce: defer | drop } }`.
  - `monitor`: the node counts arrivals per window against the curve and
    reports and reacts. Its releases are not proved by this; it is a
    monitored rate.
  - `{ enforce: defer }`: a message beyond the curve waits, and is counted,
    so the callback's releases keep the curve, with the enforcing mechanism
    as the premise. A deferred message waits at most q/ρ behind a token
    bucket of rate ρ, or q·m behind a `min_interarrival` m, where q is the
    deferral queue's depth (the subscription's QoS depth); the wait adds to
    the input's latency. An arrival that finds the queue full is dropped
    and counted: that is loss, against `max_outage`. So `defer` is lossless
    only where the input's own arrival curve is known to fit.
  - `{ enforce: drop }`: beyond the curve, the arrival is dropped and
    counted (loss, against `max_outage`).

  `Manifest::apply_realization` folds an entry into the endpoint's new
  `arrival_ceiling` field, and reports as `Unusable` an entry for an
  endpoint with no `arrival_curve`, an undeclared endpoint, a kind other
  than `sub`/`srv`, and an enforced one (`defer` or `drop`) on a subscriber
  of a `lossless: true` topic declared in the same contract. Written in a
  contract, `arrival_ceiling` is refused with a pointer to the platform
  file. **API:** `NodeRealization`, `EndpointProps` and `SrvEndpointProps`
  gain an `arrival_ceiling` field, so a struct literal of any of them needs
  it or `..Default::default()`; new `ArrivalCeiling` and `BeyondCurve`
  enums.

  The same mode covers interrupt sources: each row of
  `measured.<target>.interrupts[]` takes an optional `ceiling` with the
  same three forms. `monitor`: the image counts the interrupt's arrivals at
  run time against the row's stated rate. `{ enforce: defer }`: throttling;
  the line is held until the rate allows. `{ enforce: drop }`: coalescing
  or dropping beyond the rate, counted. Absent: the stated rate is not
  checked. **API:** `InterruptSource` gains `ceiling:
  Option<ArrivalCeiling>`.

## v0.3.71 - 2026-12-26

GRAMMAR_VERSION moves to 0.3.71 and the workspace version to 0.43.1. No
grammar, checker, format or API change: a guarantees ledger fix that
nano-ros's guarantees page needs, and a proof.

- **Guarantees ledger: P2b's run-time pointer names both boards.** v0.3.70
  pointed at `report_sched_tasks_above_transport`, which nano-ros defines in
  two boards (FreeRTOS and Zephyr), so nano-ros's guarantees page refused it
  as ambiguous. It is now two pointers, one per board.

- **A run's arrivals along a route keep the propagated ones** (rlm #140).
  **Proof only; no checker or format change.** `Check/RouteArrivals.lean`:
  a task whose releases keep a period, a jitter and a least distance, and
  whose job emits each message between a best case after its release and a
  checked bound, releases a downstream callback whose releases keep the same
  period. The jitter grows by the spread of response and delivery,
  `(R + dmax) - (best + dmin)`, and the least distance shrinks by the same
  spread (`meets_downstream`, `meets_of_bound`). From a bound counted from
  the nominal release, the jitter is that spread alone. A job that emits
  nothing costs nothing: downstream job k may be released by any upstream
  job, as long as they stay in order. For a route whose streams feed forward,
  arrivals that pass `Streams.check` are kept by every stream of the run
  (`meets_of_check`). So a timer's proved releases give its subscriber
  proved releases, which is what lets a message-released callback be stated
  `releases: "proved"`. Not proved: a cycle (a subscriber more urgent than
  its publisher on one core), and a job that emits several messages.

## v0.3.70 - 2026-12-26

GRAMMAR_VERSION moves to 0.3.70 and the workspace version to 0.43.0, for the
API breaks below (new fields on `PosixOverride`, `NodeInstance`, `ScopeInfo`
and the run metadata; `Trigger::E2eVerdict`). Grammar additions: the
`e2e_verdict` trigger, `realization.e2e.carrier`, `meta.middleware_env`,
`measured.discovery`, and the platform file's `overrides.<node>.budgets` and
`sleep_setup`. rta-check reads format 5 (`facts.tasks[m].releases`), and the
case format is stable from this version.

- **A platform file may state when an executor's timer sleep starts late**
  (play_launch #336). `overrides.<node>.sleep_setup: <duration>` is the CPU
  time the node's executor spends from reading the clock to starting its
  sleep. An executor that sleeps for a length (`rcl_wait`'s timeout) makes a
  timer fire late by that time plus any more urgent work in between, which
  a consumer charges as release jitter on the node's timers. `0us` states an
  executor that sleeps until a point in time; absent means not stated. Per
  node, since the setup grows with what the executor holds. **API:**
  `PosixOverride::sleep_setup` (struct literals need it or
  `..Default::default()`).

- **The `rta-check` case format is stable from this version, at format 5.**
  A released format number never changes meaning; new facts get a new number.
  nano-ros builds will run the checker on their response-time claims, and
  this is the version they pin. Certificates for chain bounds are not covered:
  that checker (rlm #30) is still open.

- **`max_outage` detects a loss only where the node evaluates it.**
  `consequence::detection_ms(Loss, ..)` read `max_outage` under every
  `fault_reaction.mechanism`; it is now gated as `omission` is, counting only
  under `diagnostics` or `application`. Under `qos` only middleware events
  fire, and nothing in the node checks whether an on-time sample arrived
  within `max_outage`, so it is a requirement there, not a detector. A `qos`
  subscriber stating only `max_outage` now has no `loss` detector. play_launch's
  resolver has always gated it this way, so the two now agree.
  contract-theory.md's detector table says so.

- **A platform file may state an execution cost per path** (rlm #143,
  play_launch #291). `overrides.<node>.budgets: { <path>: <duration> }`
  beside the node's `budget`: the longest CPU time of the callback the path
  runs in, the executor's work around it included. A path with no entry
  takes the node's `budget`, so a file without `budgets` means what it did;
  `SCHED_DEADLINE` keeps reading `budget`. A node with two 8 ms callbacks
  was charged its 16 ms budget for each; now each is charged 8 ms. A zero
  entry is refused; a key naming a path the contract lacks is the
  consumer's to refuse. **API:** `PosixOverride::budgets` (struct literals
  need it or `..Default::default()`), `PosixOverride::path_budget`.
- **Each task's own tail on a level whose callbacks burst** (rlm #142).
  **Proof change.** A format 4 or 5 case with `r_ends: "callback"` used to
  answer `unanalysable burst` for every claim on a level where a callback may
  take several messages in one dispatch, and every nano-ros subscription
  does. Under `"check": "answerAll"` such a level is now judged. A burst
  breaks rank order only while two jobs of one bursting task wait together,
  and a job still running its tail is still waiting, so the check derives
  each bursting task's bound to the end of its whole job, tail included, from
  that task's own numbers (each end raised until the finish holds with the
  tail charged), and asks it strictly below the task's period. Every bursting
  job is then done before its next message arrives, the level is back in
  rank order (or keeps the pass rules with no exception where a task of it
  waits one more pass), and each claim is checked as on such a level, from
  its own origin (`Rta.bursters_rank_order`, `Rta.bursters_passes`). The
  single-claim form still answers `burst`, as `answer` does: it does not read
  the bursting tasks' numbers. One statement serves both executors: option
  C's starts out of turn are bursts in the model's sense, so its premises
  imply whole drain's (`Rta.burstAt_of_optionCAt`,
  `Check.RunsAllCut.of_optionC`). It judges no backlog, which only option C's
  window bound could. `Check/OwnTailBurstExample.lean` judges a subscription
  whose callback ends within its period while its tail does not (`not_shown`),
  and meets the premises with a run of each executor. Every existing answer is
  unchanged; the `otb-` cases pin the new ones.
- **API (Lean):** `Check.answerAllUpTo`, `answerAllUpTo_sound_cut`,
  `answerAllUpTo_sound`, `answerAllUpTo_of_noneOn`, `burstersDone`,
  `tailFound`, `tailBound`, `tailEnd`, `finishAt`, `settle`,
  `answerAllOwnTail_of_noneOn`, `answerAllOwnTail_sound_optionC`,
  `RunsAllCut.of_optionC`, `excluded_eq_all` (in `Check/OwnTailBursts.lean`;
  `answerAllOwnTail` and its soundness theorems moved there, statements
  unchanged); `Rta.bursters_rank_order`, `bursters_passes`, `Passes.weaken`,
  `burstAt_of_optionCAt`, `passes_burst_of_optionC`, `RankOrderUnlessOptionC`,
  `rankOrderUnlessBurst_of_optionC`; `Rta.no_burst_of`, `no_two_waiting_of`,
  `passes_drop_of`, `bounded_by_due_on` (`Rta/Bursts.lean`, reading only the
  jobs of a bursting task; the old names are their corollaries).
- **Equal ranks on one level mean any order** (rlm #139, play_launch #234).
  A plain ROS 2 node with its own `main()` and several periodic callbacks
  under stock rclcpp states no order between them, and play_launch refused
  such a node because nothing said what equal ranks mean. The model already
  had no rule between two tasks of one level and one rank, and the check
  already charged each such task as one ranked ahead; this states it and
  proves what it amounts to. The executor may serve tasks of equal rank in
  any order, a different one in each pass, and every soundness theorem holds
  for each such order (`Rta.not_ahead_of_equal_rank`: `InRankOrder` asks no
  order between them). A claim about a task is charged every other task of
  its level and rank up to each of its starts and never as a blocking, so it
  is answered exactly as with the task ranked last among them, the bound of
  the worst order (`Check.answer_congr_behind`). `Check/EqualRankExample.lean`
  serves two such tasks in both orders across passes, with the premises
  holding and the bound of 2 tight for both. `rta-check` reads no new field
  and every answer is unchanged: equal ranks were judged before, and the
  `eqrank-` cases now pin how.
- **API (Lean):** `Rta.not_ahead_of_equal_rank`, `not_blocks_of_equal_rank`,
  `not_lockBlocks_of_equal_rank`, `before_of_equal_rank`,
  `behindTask_of_equal_rank`; `Check.SameButRanks`, `solves_congr_behind`,
  `passCountMin_congr_behind`, `CoreFacts.withRanks`, `behindIn`,
  `answer_congr_behind` (in `Check/EqualRanks.lean`).
- **A plain lock whose takers all share one level is judged** (rlm #138,
  play_launch #244). **Proof change.** The response check used to refuse
  any `plain` lock (no ceiling, no inheritance) with `unanalysable lock`.
  It now judges one whose takers are all on one level `l`, as a ceiling lock
  with ceiling `l`: a more urgent level never takes it, so never waits for
  it, and its stated ceiling is not read. A plain lock with takers on two
  levels or more, or with none, is still refused. The premise is
  `Rta.SingleLevelPlain`: a job holds the lock only while it is released and
  not done, from its first instant on; under the scheduler's rules no job of
  level `l` then runs while another holds it, so no taker ever waits for it
  (`answer_sound_plain`). A real run meets that only on one CPU, with no
  critical section that suspends, no yield to a job of the same level while
  holding, and no mutex shared with another process, so the realizer
  monitors it and the bound covers only runs where the monitor saw it kept.
  play_launch measured Fast DDS's shared-memory transport taking
  interprocess mutexes without priority inheritance, and holders that slept
  under graph changes; `meta.middleware_env` is the evidence for the
  no-interprocess-mutex premise. `rta-check` reads no new field: a format 3
  to 5 case with such a lock, `unanalysable lock` before, is now judged, and
  every other answer is unchanged. A tail lock (`tail_lock`) that is such a
  plain lock is held to the same ceiling.
- **API (Lean):** `Rta.SingleLevelPlain`, `SingleLevelPlain.runs_more_urgent`,
  `SingleLevelPlain.never_waits`, `ceiling_at_own_level`;
  `Check.LockFacts.oneLevel`, `LockFacts.ceilingIn`, `LockFacts.oneLevel_spec`,
  `locksJudged_plain`, `PlainTaken`, `PlainTaken.single_level`,
  `answer_rules`, `answer_sound_plain`. `locksJudged`, `criticalOf` and
  `tailLockOk` read a lock's ceiling through `LockFacts.ceilingIn`, the
  stated one for every protocol but such a plain lock.
- **`measured.<target>.overheads.pass_chores` is deprecated** (play_launch
  #284). The executor's work between two callbacks depends on what it holds
  (measured 45, 69 and 118 µs at p50 for 1, 4 and 10 nodes on one host), so a
  per-host number has no correct reading. A measured callback cost includes
  the chores, and the bound then runs to their end, as the task-tail check
  does; or they are stated per task as the response check's `tail_cost`. The
  key still parses.
- **The guarantees ledger states two nano-ros run-time checks it missed.**
  P2b's run-time cell is partial: FreeRTOS and Zephyr images report at boot a
  sched task at or above the transport band. P16's run-time note now says
  that nano-ros refuses, at registration, a subscription whose QoS history
  depth differs from the declared one (it still refuses no undeclared
  endpoint). Docs only.
- **A bound needs proved releases only up to its own level** (rlm #137,
  play_launch #234). **Proof change and `rta-check` format 5.** A bound for a callback now rests
  on the period and jitter of the tasks of its level and the more urgent ones
  only (`ObeysCut`, `RunsCut`, `answer_sound_cut` and its siblings for the
  tails, the bursts and `answerAll`, which states each claim with its own
  cut): a less urgent task holds it up only by blocking, through its cost and
  its sections. So a timer more urgent than every message-released callback
  gets a proved bound whatever those callbacks' periods. The all-tasks
  theorems (`answer_sound`, `answerAll_sound`, ...) keep their names and
  statements, as corollaries. Format 5 is format 4 with an optional
  `facts.tasks[m].releases`, `"proved"` or `"unproved"`, absent meaning
  proved and any other value a decode error (as is the field in formats 1 to
  4, which keep their answers). A claim about task `k` is
  `unanalysable releases` when some task of `k`'s level or a more urgent one
  is unproved; the cut is by level, so a task on `k`'s level ranked behind it
  counts, and a less urgent one refuses nothing. Precedence: `invalid` first,
  then `releases`, then every other refusal in its order. The checks are
  `answerTaskTailRel`, `answerOwnTailRel` and their `answerAll` forms
  (`Check/Releases.lean`).
- **API (Lean):** `Rta.ObeysCut`, `Obeys.cut`, `ObeysCut.mono`,
  `ObeysCut.obeys`; `Check.RunsCut`, `RunsAllCut`, `Runs.cut`, `RunsAll.cut`;
  `Why.releases`. The `Rta` response theorems (`response_from_*`) and
  `Bursts`, `Passes`, `PassesLevel` and `Workload` lemmas now take
  `ObeysCut` at the bounded task's level, with a level premise where a lemma
  reads another task's releases; an `Obeys` passes as `h.cut _`.
- **A path can be released by E2E verdicts** (nano-ros #7776). **Grammar
  addition.** `trigger: { event: { e2e_verdict: { topics: all | [/t, ...],
  depth: N } } }`, a third alternative under `event:`: the path runs on the
  E2E verdict (a refused or reported frame) of the listed protected topics,
  never on a take, and for rates and data age it is like `aperiodic`; the
  scheduling mapper ranks it by its `max_latency`, as an input path.
  `depth`, the verdict queue depth, is required and at least 1; `topics` is
  `all` or a non-empty list of absolute names, and `reads:` is refused on
  such a path. The new error `e2e-verdict-unprotected` refuses a listed
  topic the contract declares without `e2e: { data_id }`; a topic it does
  not declare is judged where the tree is merged. `all` is
  every protected topic a subscriber receives in the node's unit (process or
  image), which one contract cannot see: the consumer resolves it with
  `consequence::resolve_e2e_verdict_topics`, and `all` naming none is
  `e2e-verdict-empty`. The arrival bound is the sum over the topics of the
  topic's rate times its checking subscriptions in the unit, unknown when a
  rate is (`consequence::e2e_verdict_arrival`). Which fault classes a
  verdict serves is undecided, so a `fault_reaction.reaction` naming such a
  path starts no reaction (`reaction-unreachable`).
- **API:** `Trigger::E2eVerdict`, `EffectiveTrigger::E2eVerdict` (in types
  and in sched, where the model carries it as `kind: e2e_verdict`; a sibling
  of `Event`, not a `QosEvent`, so an exhaustive match on either enum gains
  an arm), `E2eVerdictTrigger`, `VerdictTopics`,
  `field_table::Context::TriggerE2eVerdict`;
  `consequence::{e2e_verdict_arrival, VerdictTopicArrival,
  resolve_e2e_verdict_topics, unit_protected_topics, VerdictTopicsError,
  E2E_VERDICT_EMPTY}`.
- **A target-wide E2E carrier** (L4 via nano-ros). A platform file may state
  `realization: { e2e: { carrier: companion | native } }` once, for every
  E2E-protected topic that has no `realization.topics.<t>.e2e` of its own; a
  topic's own entry wins. A launch tree with many protected topics no longer
  repeats one line per topic in every top launch's platform file. The
  platform file still follows the top launch only: an included launch
  file's platform file is not read, since a target's realization is a
  decision of the deployment. **API:** `Realization::e2e_carrier`.
- **A target's measured time to match, against its discovery allowance**
  (play_launch #264). `measured.discovery.<node>/<subscriber>` in a
  platform file is a fifth reserved section of `measured:`, an `Observed`
  like `ages` (`max`, `n`, `run`, optionally `min`): how long the
  subscription took to match its publishers on this target, as an upper
  bound with no margin (play_launch's `measure` is the first producer). The
  new rule `discovery-measured-exceeds` (warning, `judge_discovery_on_target`)
  reports a subscriber whose measured `max` is over the target's
  `discovery.allowance`; with no allowance stated it reports nothing. A
  target named `discovery` is now refused, as the other reserved names are.
- **With `miss` stated, a single late job is a counted miss, not a breach**
  (play_launch #278). A path's or chain's `max_latency` is then a weakly-hard
  deadline for run-time monitors: a late job is counted and reported at
  info, and only `miss-window-runtime` and `miss-consecutive-runtime` are
  errors, as `k13-miss-window-holds` already expected. Without `miss` every
  late job is still an error. Static checks are unchanged. Docs only.
- **The model records the middleware environment it was resolved under**
  (play_launch #249). New optional `meta.middleware_env`, by variable name
  (`RMW_IMPLEMENTATION`, `FASTDDS_BUILTIN_TRANSPORTS`): each the value, absent
  when unset, and its `source`, `shell` or `launch`. A plan may depend on
  these (a Fast DDS shared-memory transport shares mutexes between
  processes), so a realizer compares them with its own environment and
  reports a difference. Schema 7 stays; an older model reads as not
  recorded. **API:** `Meta::middleware_env`, `EnvSetting`, `EnvSource`.
- **The model records where a node, an include and an arg were written**
  (nano-ros #7730, rlm #14). `SourceOrigin { file, line, key }` is the
  canonical file (symlinks resolved, as play_launch's `ScopeOrigin.path`;
  relative to the workspace when under it), plus an optional 1-based line, or
  for a contract entry its key path. `NodeInstance::origin` points at the
  node's declaration, `ScopeInfo::origin` at the include in the parent file,
  and `ScopeInfo::arg_origins` at each of the include's args. A line is
  optional for every frontend and an absent one is unknown, never a guess: a
  Python launch file is executed, and a resolver that runs stock `launch`
  records no lines at all. Additive for the serialized model (schema 7 stays);
  in Rust the new pub fields break struct literals of `NodeInstance` and
  `ScopeInfo` that do not end in `..Default::default()`.

## v0.3.69 - 2026-12-25

GRAMMAR_VERSION moves to 0.3.69 and the workspace version to 0.42.0, for the
API breaks below (`ReactionStart::Event` gains `wait_ms`; `ReactionFacts`
gains `omission_detection_ms` and `late_detection_ms`). No grammar change:
rta-check reads format 4 (`facts.tail_cost`, `facts.tail_lock`, `r_ends`).

- **An event-triggered reaction hop no longer charges the detection time
  twice** (rlm #135). A path released by `deadline_missed` or
  `liveliness_lost` (K54) was charged the deadline or the lease on top of its
  `max_latency`, although the hazard's detection interval already holds that
  time; a `fault_reaction.within` below the deadline could never hold. The
  hop is now the path's `max_latency` plus the part of the event's detection
  time that falls after the subscriber's own fastest detector for the
  classes the reaction covers: 0 when the event is that detector, the rest
  when another detector notices first (a lease that fires after the deadline,
  or a `max_outage` under `application`). Hops and FTTI totals through such
  paths shrink. **API:** `ReactionStart::Event` gains `wait_ms`;
  `ReactionFacts` gains `omission_detection_ms` and `late_detection_ms` (a
  struct literal needs them or `..Default::default()`); new `Detectors`,
  `detection_ms` (the FDTI table as one function, for the consumer's
  detector interval) and `event_wait_ms`.
- **A QoS deadline detects omission** (FDTI, `hazard-unguarded`). A
  subscriber's effective `qos.deadline` now counts as a detector for
  `on: omission`, with the deadline as its detection time, as well as for
  `on: late`. The deadline bounds the gap between samples, so its
  `deadline_missed` event fires when the topic goes silent; a path released
  by that event could already react to `omission`. A hazard `on: omission`
  whose reacting subscribers state only a deadline was refused as unguarded
  before and is accepted now. Semantics change in the checker
  (`detector_interval_ms`); no grammar change.
- **The response check can bound a callback to its own end, with each task's
  own tail** (rlm #129, D1 and D2). A tail is now also stated per task: the
  work a job of that task causes after its callback, its component's tick plus
  the executor's hold work. Each task's jobs carry their own tail instead of
  the longest tail of their level. A new check, `answerOwnTail` (and
  `answerAllOwnTail`), bounds the end of the callback, the event nano-ros
  reports deadlines on: every job that can delay it carries its tail, earlier
  jobs of the same task included, and the callback's own job is charged its
  callback only. `answerOwnTail_sound` states the premises it adds: a job is
  its callback followed by the tail it causes, of at most the task's tail cost,
  on one worker at the task's level. `answerTaskTail` keeps the bound to the
  end of the tail, with costs per task; `answerTail` is the case where each
  task's cost is its level's. A level whose callbacks take several messages
  in one dispatch is refused by the new check. A run of nano-ros's case d2
  meets the premises (`Check.OwnTailExample`).
- **rta-check format 4.** `facts.tail_cost` lists `{ "task", "cost" }` per
  task, and the required `r_ends` picks `"tail"` or `"callback"`. Formats 1
  to 3 read and answer as before. Goldens: nano-ros's cases d1 and d2 of
  rlm #129 with its own bounds (10; 90, 60 and 70), both bounded, and one
  below each least bound, not shown.
- **A tail under the executor's lock blocks more urgent levels** (rlm #129,
  D5). Format 4's `facts.tail_lock` names one of `lock_facts` as the lock an
  executor's tails run under, with its ceiling at the most urgent level that
  shares the executor, and states whether the lock is held per piece or over
  the whole tail and whether letting it go hands it to the most urgent
  waiter; either left unstated is refused. Its blocking is charged once per
  busy period by the existing lock rules: the hold work plus one piece with a
  handoff, otherwise the callback in progress plus the whole tail, which the
  check asks the stated section to cover. Such a tail may hold a threshold
  other than its task's level. Both `r_ends` values take it. **Premise
  change:** `Obeys.sections` is now asked only while a job of the section's
  level or a more urgent one waits, which a lock let go per piece with a
  handoff meets; every earlier theorem keeps its statement with this weaker
  premise. Goldens: nano-ros's case d5, held whole (`/h/h` 80, `/l/l` 30 to
  its callback's end and 80 to its tail's), per piece with a handoff
  (`/h/h` 60), one below the least bound, and two refusals. A run of d5 meets
  the premises (`Check.TailLockExample`).
- **Premises:** request pieces of set-parameter and lifecycle services are
  ordinary sporadic tasks at their level (rlm #129, D3); `premises.md` says so.

## v0.3.68 - 2026-12-25

GRAMMAR_VERSION moves to 0.3.68 and the workspace version to 0.41.0, for the
API breaks below (`topic_timer_producers` takes the measured paths;
`OnTimeoutContract` gains `route_ms`; new `Trigger::Event` and visibility
fields on the model's wirings).

- **A `min_rate` gap bound charges the publishing path's response spread**
  (K53, rlm #127, play_launch #185). **Semantics change.** Two publishes of a
  healthy timer are at most `1/f + J + spread` apart: the release jitter J,
  plus how much the time from the callback's start to its publish varies,
  over the callbacks that publish (`measured.paths` is defined that way:
  with several outputs, the latest publish for `max` and the earliest for
  `min`; never the callback's whole run time). The `min_rate`
  tolerance (K9, K13) and the outage nominal gap (K39) now add the spread:
  `measured.paths` max minus min, else the path's `max_latency` over a floor
  of 0, else the bound is unverified, never judged with a spread of 0. A
  target that measures its timers but neither its paths nor states their
  `max_latency` now gets `unverified` where it got a verdict.
  `measured.timers.<p>.jitter` is the release jitter only.
- **API:** `consequence::response_spread_ms`, `path_response_spread_ms`,
  `publisher_timer_producers` and `max_publish_slack_ms`;
  `TimerProducer::spread_ms` and `publish_slack_ms`; `topic_timer_producers`
  takes the target's `measured:`.
- **Conformance:** three cases `k53-*`; the `k9-*`, `k12-*`, `k13-*` and
  `k39-*` cases state the producing path's response.
- **A path can be released by a QoS event** (K54, rlm #128,
  autoware-contract GAP-CTL-009). **Grammar addition.**
  `trigger: { event: { deadline_missed: [ep] } }` and
  `trigger: { event: { liveliness_lost: [ep] } }`, where `ep` are subscribers
  of the node: a release is the QoS event callback, never a take, so a
  watchdog stop is no longer declared as triggered by the data it watches.
  Each subscriber states the matching QoS key, `qos.deadline` or
  `qos.lease_duration`, on itself or its topic; otherwise the new errors
  `event-trigger-qos-unstated` and `event-trigger-unknown` refuse it, since
  the event could never fire. A `fault_reaction.reaction` may name such a
  path (`deadline_missed` for `late` and `omission`, `liveliness_lost` for
  `omission`); its hop is the detection time plus the path's `max_latency`.
  For rates and data age the path is like `aperiodic`; the scheduling mapper
  ranks it by its `max_latency`, as an input path. A realizer that cannot
  observe QoS events reports the path unverified.
- **API:** `Trigger::Event`, `EffectiveTrigger::Event` (in types and in
  sched, where the model carries it as `kind: event`), `QosEvent`,
  `ReactionStart::Event`, `consequence::event_serves`,
  `NodeDecl::reaction_facts_in`; `ReactionFacts` gains `deadline_ms`,
  `lease_ms`, `covers_late` and `covers_omission`, and derives `Default`.
- **Conformance:** cases `k54-*`.
- **Which consumers a topic may have** (K55,
  `docs/design/visibility-and-exports.md`, nano-ros RFC-0125). **Grammar
  addition.** A scope (a contract's root or an inline include) with
  `exports: { out, in, services: { server, client }, actions: { server,
  client } }` is closed: what is declared inside may be used from outside
  only as exported, by direction. `topics.<t>.visibility: private | public`
  is the one-topic form. New rules: `export-violated`,
  `external-not-exported` and `visibility-and-exports` (errors),
  `closure-unknown` (warning) and `export-unused` (info). The model carries
  `visibility` (the widest scope) and `closed` (`true`, `false` or
  `{ unknown_endpoints }`) per topic, service and action, both absent on an
  older model, and `model::locality` derives `local`, `host`,
  `bounded(<scope>)` or `open` from them, placement and a realizer's
  grouping. An unannotated contract means what it meant.
- **API:** `Manifest::exports`, `ExportsDecl`, `ExportSides`,
  `TopicDecl::visibility`, `Visibility`, the module `types::visibility`
  (`findings`, `scopes`, `resolve_name`); in the model,
  `TopicWiring`/`ServiceWiring` gain `visibility` and `closed`, plus
  `Closure`, `Locality`, `Localities` and `locality`.
- **Conformance:** cases `k55-*`.
- **A sampled read may select rather than carry** (K56, rlm #130,
  autoware-contract system.emergency_stop). **Grammar addition; route
  change.** A `reads:` entry may be `{ ep: <sampled sub>, selects:
  [<subscriber>...] }`: the read decides which stored value of those
  subscribers of the node the output is computed from, and carries none of
  its own content to it. No route, earliest or latest, passes from it to the
  path's output; it is still read for every other purpose, and no hop is
  added from a selected subscriber. New rule `reads-selects-unknown` (a name
  that is no subscriber of the node, or the entry itself). A contract
  without the map form routes as before.
- **API:** `PathDecl::selects`; the model's `PathContract::selector_reads`;
  derive's `NodeView::paths_reading_content`.
- **Conformance:** cases `k56-*`.

- **The response check judges a core whose tasks share a lock under a
  ceiling protocol** (rlm #124). A job is blocked at most once: by a job
  behind it whose task blocks by its threshold, for its cost, or else for one
  critical section on a lock whose ceiling is the job's level or more urgent.
  The model gains the level a job holds inside a section (`CoreRun.elevated`,
  `held`) and two rules, `Obeys.frozen` (the held level changes only while the
  job runs) and `Obeys.sections` (a stretch at a raised level is one section,
  at most `Core.critical`); `one_early_behind` is re-proved over them and
  `Busy.early_behind_count` replaces `early_behind_blocks`. A run with no lock
  meets both rules, so every earlier result stands. The blocking term is
  `Blocking c i B`.
- **`rta-check` format 3**: `facts.lock_facts` (protocol, ceiling, each
  taker's section) and `facts.nested`. `locks: true` is judged when every lock
  is under a ceiling protocol with a ceiling at least as urgent as its takers,
  every section is stated and none nests; priority inheritance and plain
  locks stay `unanalysable lock` for now. Formats 1 and 2 answer as before and
  refuse the new keys. Twelve golden cases, including nros wtf's d5 written
  with its executor lock, where it was refused: held from the lower
  callback in progress through its whole tail (20 + 50), the urgent callback
  is bounded at 80, as nano-ros charges; held for one tail piece at a time
  (50), at 60.
- **Priority inheritance is judged too** (rlm #124). With an inheriting lock
  (`Core.inherit`), several jobs behind can block, one per task
  (`Busy.one_early_of_task`), each for its task's `share`: its cost if it
  blocks by its threshold, else its longest section on a lock whose ceiling
  (the most urgent taker's level) is the job's level or more urgent
  (`Busy.early_behind_share`). The blocking term covers the sum over tasks
  (`Blocking`'s third part); the tighter per-lock sum is not proved.
  `Obeys.frozen` is asked only of a core with no inheriting lock, and
  `Busy.one_early_behind` takes `c.inherit = false`. rta-check format 3's
  `"inherit"` is answered instead of refused; nested sections stay refused.
  New golden cases: chained blocking through two locks bounded at the sum
  and not shown at one section, the same locks under a ceiling protocol
  bounded at one section, inheritance with nesting refused, and d5 under
  inheritance (nano-ros's POSIX executor lock), bounded at 80.
- **The lock premises are not vacuous**: `Check.LockExample` is a run in
  which a callback waits for another's section, meeting `Obeys` with its lock
  rules and `Runs` for the core the check builds.
- **API: visibility over a merged launch tree** (rlm #133).
  `types::visibility::findings_merged` judges a `MergedView` (`ScopeNode`,
  `NameDecl`, `NameUse`; a scope may list `unstated_endpoints`), and
  `findings` is now `findings_merged(&view_of(m))`, with the same answers.
  `wiring_facts` gives each name's `visibility` and `closed`
  (`ClosureFact`, which converts into the model's `Closure`), so a realizer
  merging a tree calls rlm instead of re-implementing the rules.

- **The model carries a timeout reaction's charged route** (play_launch
  #187). `OnTimeoutContract::route_ms` is R, the route the static walk
  charged the client's `reaction` after its last attempt (the largest over
  the hazards whose walk crosses the client). With it a realizer's
  `on-timeout-runtime` can report a reaction violated on a real run, which
  `call_timeout_verdict` already defines given R; absent means unknown and
  keeps the verdict unverified. Additive for the serialized model only: a
  model written before reads, with no route. In Rust it is an API break,
  because a new pub field breaks struct literals of `OnTimeoutContract`.

## v0.3.67 - 2026-12-24

GRAMMAR_VERSION moves to 0.3.67 and the workspace version to 0.40.0, for the
API breaks below (`LinkContract` gains `clock_offset_ms`; `TraceCheck` gains
`CallTimeout`).

- **The response check judges a core whose passes do work after their
  callbacks, when that work's cost is stated** (rlm #123). `answerTail` and
  `answerAllTail` (`Check/Tail.lean`) charge each level's tail cost to every
  job of the level and check the charged core; `answerTail_sound` and
  `answerAllTail_sound` say what `bounded` then means. The new premises: a tail
  runs on its pass's worker right after the pass's last callback, at the level
  that job held, within its stated cost, and a pass that ran no callback has
  none. A tail with no stated cost, or on a level where a task's threshold is
  above its level, is still `unanalysable tail`.
- **`rta-check` format 2**: `facts.tail_cost`, each level's tail cost. Every
  format 1 case answers as before, and a format 1 case that names `tail_cost`
  is a decode error. Seven golden cases and two decode errors are added.
  nano-ros's Rust port (`nros_orchestration_ir::rta_check`, format 1) reads
  format 1 only until it ports `answerTail`.
- **What a client's timeout means at run time** (K52, play_launch #139;
  nros 241's ruling). `cli.<e>.timeout` and `on_timeout` gain a run-time
  definition in contract-semantics.md 4.3, and a trace kind,
  `call_timeout` (`TraceCheck::CallTimeout`), for a realizer's monitor to
  run. Each attempt's timeout is an observed `CallTimeout` at `send +
  timeout`; a response within it ends the call, one after it is counted,
  not judged. A retry is the next send in `[T_k + backoff, T_k + backoff +
  ε]` (ε the client path's stated release jitter, else unverified); earlier
  or later is violated. After the last attempt, `{ reaction: <chain> }`
  holds when an output of the chain within `[T_last, T_last + R]` is linked
  back to that timeout, is violated when none comes, and is unverified when
  outputs come with no such link. `{ enters: <mode> }` is unverified.
  `call_static_bound_ms` gives the static bound, reported beside a verdict.
  Nine cases `k52-*`.
- **A route crosses a service call** (K51, autoware-contract #144).
  **Semantics change.** derive's route search adds the hops of a service
  call, from one shared definition, `types::services::service_hops`, which
  a consumer's searches call too. A client endpoint named in a path's
  `output` reaches the path the request triggers; where the request
  triggers none it is latched, and the server's readers act on it as on a
  sampled subscription (`reads:` may now name such a server; else the
  node's timer paths that state no `reads:`), a polled hop charged one
  period. A response returns only to a client path triggered by it. With
  more hops an earliest route can only get earlier and a latest route only
  later: a `route: latest` chain that crosses a service may newly fail.
  Autoware's MRM operator is attributed by the default (its timer states no
  `reads:`).
- **`reads-unknown`** accepts a server of the node whose request triggers no
  path, and refuses one whose request triggers a path.
- **Conformance:** two cases on the grammar; four derive tests on the route
  (an earliest route through a request, a response with and without a
  waiting callback, a latched request read by default and by `reads:`, and
  one no path reads).
- **New rule `outage-below-take-period`** (error, K50, autoware-contract
  #161). A `max_outage` on a `sampled: true` subscription is refused when it
  is shorter than the longest gap its readers' takes must leave: a polled
  cache is taken only when a path that reads it runs (`reads:`, else the
  node's timer paths, the same `paths_reading` every consumer uses), and
  timer readers of periods P_i leave some gap of at least 1 / Σ(1/P_i), their
  mean. Judged only where every take is a reader's and every reader has a
  period, in a contract with no `modes:`, on a topic the contract says is
  sent; otherwise silent. Release jitter is left out of the error; with one
  reader, a `max_outage` under its period plus its stated jitter is a
  warning, `outage-within-take-jitter`. Autoware's planners stated a data-age
  requirement as `max_outage` 90ms on caches read at 10 Hz; the requirement
  belongs in `max_publish_age`.
- **Conformance:** two cases, one reader refused, and two offset readers not
  refused at the same bound (the readers' rates add up).
- **The model carries a link's clock offset** (play_launch #99).
  `LinkContract::clock_offset_ms` is the resolve target's ε for the link
  (`measured.<target>.clock_offset.<link>`), so a realizer judging
  `max_latency` from the model alone applies the same three-way reading the
  conformance traces do. Additive: absent reads as before, and an older
  reader ignores it.

## v0.3.66 - 2026-12-24

GRAMMAR_VERSION moves to 0.3.66 and the workspace version to 0.39.0, for the
API breaks below (`cond::evaluate`, `should_include` and
`filter_manifest` return a `Result`; several public structs gain fields).

- **Each timing error says which kind of refusal it is** (proof plan C3,
  rlm #92). A run-based error is either *infeasible* (no run meets the
  requirement) or a *design misfit* (the run with each design at its stated
  limit misses it). A rule that lacks a fact now reports the requirement
  *unverified*, a warning, instead of refusing it. Rule ids are unchanged.
  - Now warnings, not errors: `outage-aperiodic` when an external publisher
    states no rate; `lossless-unbounded-link`; a `jitter-range` wider than
    `max_jitter` (a run inside one `max_jitter`-wide window meets all
    three). A contract refused for one of these alone is now accepted with a
    warning.
  - Infeasible: `outage-zero`, a `jitter-range` floor above its ceiling, and
    a subscriber's `min_rate` or a `max_rate` ceiling against the topic rate.
    Design misfit: `link-exceeds-latency`, `outage-aperiodic` when every
    publisher is declared here, and a publisher's `min_rate` below the topic
    rate.
  - API: `Refusal` (exported from the crate root),
    `CheckContext::refuse(kind)` and `CheckContext::unverified`.
  - Conformance `expect` entries may state `severity` and `kind`, compared
    only where a case states them (rlm #98); the demoted cases and one
    refusal of each kind state both.
  - Proofs: `Refusal.lean` proves the misfit form beside the infeasible
    one (`Obligations.Misfit`, `Refusal.MisfitRule`), and a misfit of a part
    carries to the whole contract only when the run respects the contract's
    own facts. `guarantees.toml` P5c, P8 and P11 say so.
- **`lake exe rta-check`, the decoder of the response-time case format**
  (`proofs/docs/rta-check-format.md`, format 1). It reads one case per line,
  calls the proved checker per claim and prints one answer per claim keyed
  by `(id, task)`; it adds no logic of its own. A case that does not decode
  gives an error line, and the exit status is 1 when any case failed to
  decode. At most one claim per task: a second one is a decode error. CI
  diffs it against golden cases.
- **Response-time proofs for the option C executor** (the premises page,
  `proofs/docs/premises.md`). The checker states each task's queue
  (`CoreFacts.slot`): unstated, a level where two tasks may share a queue is
  `unanalysable queue`; stated, tasks of one queue must share a level and a
  rank, and a shared queue costs a job one more pass. The pass count is
  tightened by the analysed callback's own level, a task's work in a window
  is bounded from its own response bound, and an example shows the option C
  premises can hold. Ledger notes for P1, P1a, P4b, P13 and P21 follow.

- **derive routes an event chain across a sampled read mid-route** (rlm #20
  part 1; autoware-contract #144). `critical_path` searched triggering hops
  only, so a chain whose data a timer reads from a cache past its first hop
  (a tracker's publish timer, an EKF's predict timer) was `NoRoute` and went
  unranked, while play_launch's `chain-latency` routed it. Where the
  triggering hops reach no end, derive now searches again with the reads,
  keeping the routes that cross the fewest (play_launch's second search),
  and each crossed timer is a boundary of the chain, charged its period as
  the definition says. A chain that was `NoRoute` this way now resolves, and
  may then be reported infeasible instead.
  A triggering cycle off the chain's route (a diagnostics round elsewhere
  in the scope) no longer makes the chain `Cycle`: only the edges on some
  walk from a start to an end are searched, as play_launch's `between_ends`
  does (autoware-contract #46/#47); a cycle on the route is still `Cycle`.
- **A hazard may name a reaction chain of an enclosing scope; an event
  chain routes within its scope's subtree** (K48, K49; autoware-contract
  #144). A reaction route that leaves the hazard's scope (an emergency stop
  ending at the control command) is declared at the scope holding its whole
  route, where the scheduling derivation ranks it, and the hazard names it
  from its own scope, found nearest first. A chain that shadows an enclosing
  one of the same name is reported (`reaction-chain-shadowed`, info). The
  subtree reach the derivation already implements is the definition, so a
  realizer's `chain-latency` routes within it too, and a chain needing a node
  outside it has no route. Definition only in rlm: the lookup and the routing
  are the realizers'.

- **A condition reads only declared arguments, and is never read as false
  while it holds a substitution** (K47; play_launch #114). The parser
  refuses an `if:`/`unless:` that reads a launch argument `args:` does not
  declare, naming it; an inline include reads the arguments of the scopes
  around it too. `cond::evaluate` (`evaluate_condition`), `should_include`
  and `filter_manifest` now return `Result`, with
  `CondError::Unsubstituted` for a condition still holding `$(`: before, a
  leftover `$(var main)` evaluated false and dropped its entity in silence.
  `substitute_manifest` now substitutes an include's own condition and an
  inline include's body, which it skipped.

- **A global parameter is its own kind in the model** (SystemModel schema
  7). `SetParameter` / `<set_parameter>` is `ParamSource::Global { name,
  value }`, no longer `ParamSource::Inline`, so a reader can tell a broadcast
  to every node in scope from a node's own `<param>`. It keeps its place in
  `param_sources` (globals ahead of the node's own sources, a later `<param>`
  overriding one), and `resolved_params` folds it as it folds `Inline`, so a
  bake is unchanged. A schema-6 model still loads, its globals read as
  `Inline` as before; a reader older than this refuses a schema-7 model by
  its version.

- **A priority tie runs under `SCHED_FIFO`; no mapper derives `SCHED_RR`.**
  `rate_monotonic`, `deadline_monotonic` and `chain_aware` used to give a tie
  `SCHED_RR` when the host's `rr_timeslice` was shorter than the tied nodes'
  shortest period. RR's slice expiry preempts a job in favour of an equal,
  which the response-time proof does not model, so a certificate for such a
  tie proved nothing about the run. Every tie is now `SCHED_FIFO` and still
  reported as `UnmitigatedPriorityTie`, now also where the slice would fit.
  The report is a fact, not a defect, and consumers should show it as
  information; the variant is to be renamed `PriorityTie` at the next schema
  bump.
  An explicit `SCHED_RR` override is honoured as before. The proof's premises
  are collected in `proofs/docs/premises.md`.

- **Clock agreement is a bound, and an external producer's `source_latency`
  is judged at the take** (rlm #108; play_launch #36; registers K19, K35,
  K38). `measured.<target>.clock_offset.<link>` is a cost term
  (`M.clock_offset`): the most this target's clock and the far end of the
  link can differ (ε).
  - With it, `max_latency`'s on-time test has three bands: surely on time
    (`<= max_latency - ε`), surely late (`> max_latency + ε`), and undecided
    between them. A verdict that depends on an undecided take is
    unverified; the reference judges both ways (`conformance::undecided`).
  - An external producer's `source_latency` is judged at each in-tree take:
    `take - stamp <= source_latency + max_latency + ε`
    (`source-latency-external`). It is unverified with no stamp, no
    `max_latency`, no link or no ε, and a breach names both spans.
  - With ε unstated, the clocks are not known to agree, as before.
  - `links.<l>.clock` stays deprecated. `migrate` reports `clock: synced`
    with the platform-file entry to write (`link-clock-offset`).
  - Six cases: `k38-source-latency-external-{held, breached,
    held-by-offset, no-clock-offset}` and `k35-clock-offset-{surely-late,
    undecided}`.
  - API: `HostTerms` gains `clock_offset` and `clock_offset_ms`, `SubTrace`
    gains `clock_offset_ms`, and `TraceCheck` gains `SourceLatencyExternal`,
    so a realizer's match over it needs an arm.

- **Host facts in the platform file** (`docs/design/host-facts.md`;
  `types::host_facts`). Two optional sections keyed by target:
  `requires.<target>`, the premises a platform must meet (cores, `rt_cores`,
  priority levels, the tick, preemption, executor capabilities, and Linux's
  kernel, PREEMPT_RT, governor, memlock, swap, interrupts and RT throttle),
  and `measured.<target>`, the terms an analysis charges (blocking and
  release latency, interrupt rows, middleware threads and parameter
  services, overheads with `included_in`, the reservation partition and a
  level's supply). Every key has a stable id (`HOST_FACTS`, which also gives
  each term its role) and an unknown key is refused at every level. A term
  states its `source` and run; a cost states `max` and a spacing `min`, and
  the opposite alone is refused. `links`, `timers`, `paths` and `ages`
  cannot name a target, and rlm adds no other direct child of `measured:` or
  `requires:`. The format reference gains a platform part, generated from
  the same field table. API: `Observed` gains the optional `source` and
  `conditions`, `Measured` gains `targets`, `PlatformFile` gains `requires`,
  so struct literals of these types need the new fields.

- **A task's placement carries what a platform file's overrides say**
  (play_launch #0137, GitHub #39). `TaskPlatformSpec` gains `nice`, `cpus`
  (several CPUs; `core` stays the one-CPU form, and both is refused) and
  `uclamp: { min, max }`, and `priority` takes `default`, the scheduler's
  default policy (`SCHED_OTHER` on Linux), so a nice-only or `SCHED_BATCH`
  task needs no priority 0. The typed `posix` placement reads all four, and
  refuses what Linux cannot run (`default` on `SCHED_FIFO`, `nice` on an RT
  policy). A response-time analysis does not analyse a `default` task, and
  every level sorts above it. API: `TaskPlatformSpec::priority` and
  `ResolvedTask::priority` are `Priority` (`Level(i64)` or `Default`; it
  compares equal to an `i64` level, `level()` gives the number), and
  `PosixError` gains `Spec`.
- **The synthesized default task is `priority: default`** (nros 241,
  review of #103). The task the mappers make for the nodes no task claims
  is the background `SCHED_OTHER` task, so it carries `Priority::Default`
  (now `Priority::default()`), no longer `Level(0)`, which read as an
  analysable fixed-priority level to anything that sorts by priority.

- **Run-time traces for K36** (`conformance/k36-*`, play_launch #66).
  A trace case names `creations: <node>/<endpoint>` with the instances'
  `created_at_ms` and the node's `first_spin_ms` (absent: it never spins),
  and `check::conformance::TraceCheck::Creations` judges it: more than
  `count` is violated either way; for `created: init`, fewer than `count`
  by the first spin, or one after it, is violated (an instance at the
  spin's own instant counts as before it), and a node that never spins is
  unverified. Nine cases (`k36-init-over-count` added in review). API: `TraceCheck` gains `Creations`, so a
  realizer's exhaustive match on it needs the arm.

- **Breach instants in the run-time cases** (play_launch #32, decided on
  play_launch PR 86). `check::conformance::breach` gives a violated trace's
  first breach instant, the earliest instant at which the trace decides the
  violation, on the judging monitor's clock, `± ε` (`Breach::within_ms`)
  where it depends on a link's far end. A case may state `breach_ms`, and
  `run_case` checks it; every violated case states one, and
  `k35-outage-first-breach-of-two` checks that a second breach does not move
  the first. `dynamic.md` gives `t_b`, one rule id per key (other ids aliases
  for one release), and the split of a detection delay: `D` (to the monitor
  knowing, the realizer's formula per rule id, host terms from
  `measured.<target>`) and `R` (to the report). API: `TraceCase` gains
  `breach_ms`.
- **No breach instant across an unsynced link** (nros 241, review of #110).
  A loss's instant is on the far end's clock; across a link with neither
  shared clocks nor a stated ε, `breach()` gives `None`, so an adapter cannot
  fail a realizer on clock skew. Case `k35-lossless-unsynced-no-breach-instant`;
  the conformance test checks that every violated case states its instant
  exactly where `breach()` has one.

## v0.3.65 - 2026-12-22

GRAMMAR_VERSION moves to 0.3.65 and the workspace version to 0.38.0, for the
API break below.

- **New rule `outage-zero`** (error). A `max_outage` of zero is refused on a
  subscription created before its node's first spin, when the contract has no
  `modes:` and one of its publishers, or a stated rate, says the topic is
  sent. Two on-time samples are always some time apart, so no run can meet
  it, whatever the target's discovery allowance. Until now it was accepted
  without a word. A zero bound in a contract with `modes:` is not judged.
- **Fix: `route: earliest` bounds that were too short** (derived routes; a
  chain that passed may now be refused).
  - A value read from a cache now counts from the slowest branch that leads to
    it, also when the branches met earlier. The slow one can overwrite the new
    value with one made from an older input, so the fastest branch bounded
    nothing. A hop no declared path accounts for is treated as such a read.
  - An input published inside the chain's scope is charged its own link. Its
    subscriber counted as a second start, which an earliest chain took.
  - `route: latest`, the default, changes in one case: a cached input
    published inside the scope is charged its link too.

- **Fix: a fault reaction that no fault starts is refused** (#79, register
  K46). `fault_reaction.reaction` accepted two paths that nothing would run.
  Both are now `reaction-unreachable`, so a contract that passed may be
  refused:
  - **A path triggered by the monitored input, for its silence.** Where the
    platform file's mechanism is `application`, no message arrives and nothing
    else releases the path. Name the path that evaluates the timeout: a timer
    path, or one that `reads:` the input. The timer's wait is then counted, so
    a hazard may also exceed its `ftti`. If the old path's `max_latency`
    already had the tick folded into it, take the tick out when you change the
    trigger to a timer, or it is counted twice. This covers `omission` and `loss`;
    the other classes and mechanisms are judged as before.
  - **A timer path that never reads the input.** Where the subscription is
    `sampled: true`, the path must name it in `reads:`, or write no `reads:`
    while no other path names it. A subscription that is not sampled is judged
    as before, because `reads:` cannot name it.
  - **API break:** `consequence::reaction_start`, `reaction_hop_ms` and
    `reaction_hop_reading_ms` take a `ReactionFacts`. Compute it with
    `NodeDecl::reaction_facts` after the platform file is applied, or with
    `timer_polls` and `silence_is_noticed_by_the_node`.

- **Fix: the reference judge of `lossless` without `max_latency`.** A
  subscriber that states no `max_latency` has no instant at which a sample is
  settled, so section 4.3 does not judge it. `judge_trace` gave `violated`
  for a sample never taken; it now gives `unverified`, as written. A consumer
  that runs the trace cases sees one new case, and its monitor must report
  such a subscriber as unverified too.
- **Conformance:** four new cases, three for `outage-zero` (refused; created
  after the first spin; with `modes:`) and the one above. The `earliest`
  fix has no case, because the suite does not derive routes; `derive`'s
  tests hold it.
- **Proofs** (no API change): the response-time bound, proved for one core
  under fixed priority with preemption thresholds, jitter and blocking, and
  the check `answerAll` that confirms a level's numbers. It covers a level a
  timer shares, by counting passes, and a level where one dispatch can take
  several messages, when each such callback responds within strictly less
  than its period. The guarantees ledger says what each property still
  lacks.

## v0.3.64 - 2026-12-21

No grammar or API change: GRAMMAR_VERSION moves to 0.3.64 at the tag and
the workspace version stays 0.37.0.

- **Four new proof-plan properties**, proposed from play_launch's Linux
  ledger: P19 applied scheduling (each thread or task runs with its planned
  policy, priority and CPU set), P20 host premises (the platform facts that
  P1, P1a, P7 and P13 assume), P21 E2E receive (a receiver detects a
  corrupted, lost, repeated or misrouted message on a protected topic) and
  P22 monitor coverage (a monitor sees every event it judges, or reports
  that it did not). Each has a ledger row; nano-ros's side of them is not
  yet assessed, and the notes say so.
- **A `test` evidence kind** for the guarantees ledger: a test function's
  bare name in play_launch or nano-ros. rlm's own evidence stays a rule,
  symbol or lean-decl.
- **Ledger corrections.** P4b static is partial: on Linux an unknown read
  wait is charged 0 ms and the chain is still judged. P7 runtime cites
  play_launch's `sched::apply_reservation`, which is off by default and
  covers one thread per process. P9 static cites play_launch's
  `rlm_trace_conformance`, which runs every rlm trace case. P16 runtime is
  partial: play_launch can refuse an undeclared topic's endpoint when it is
  created, with `--block-unauthorized-endpoints` (off by default).

## v0.3.63 - 2026-12-20

GRAMMAR_VERSION 0.3.63 (E2E protection). The workspace version moves to
0.37.0: `TopicDecl` and `EndpointProps` gain `e2e`, `Realization` gains
`topics`, `RealizationNote` gains `CarrierUnstated`, and the model's
`TopicContract` and `SubContract` gain fields.

- **E2E protection** (nano-ros #7325, split ruled 2026-12-20). The contract
  states WHAT is protected, once per topic: `topics.<t>.e2e: { data_id }`,
  the Data ID an integer 0..=0xFFFF in decimal or hex, required when the
  key is present. A subscriber may state `e2e: required` (refused on a
  publisher or client). HOW a target carries the protection is its
  realization: `realization.topics.<t>.e2e: { carrier: companion |
  native }` in the platform file, a closed set, folded into the contract by
  `apply_realization`; a `carrier:` in a contract is refused naming the
  platform file. `companion` is a framed copy of each sample on
  `/si/e2e<topic>` (`std_msgs/msg/UInt8MultiArray`, play_launch's E2E
  library); `native` is the transport's own header (nano-ros RFC-0028).
  Rules: `e2e-data-id-duplicate` (two topics with one Data ID) and
  `e2e-required-undeclared` (a required subscriber on a topic with no Data
  ID), both errors and both per manifest; a consumer that merges the tree
  re-judges them there, since a topic may be protected in the contract that
  publishes it. A protected topic whose carrier the platform file does not
  state is `RealizationNote::CarrierUnstated`. A platform entry for a topic
  this contract does not protect does not match, and is the consumer's to
  report when no contract of the tree matches it. The model carries
  `TopicContract::e2e` (`data_id`, `carrier`) and `SubContract::e2e_required`.
  A realizer refuses a carrier it cannot realize; play_launch refuses
  `native`.
- **`reads: []` reads nothing** (#46, from L4). A sampled subscription no
  path names is read by the node's timer paths, as before, but now only by
  those that write no `reads:`: a timer path that writes `reads: []` reads
  nothing, where it used to be read as the absent key and put on every
  route through the node's unclaimed caches. A contract that wrote
  `reads: []` meaning "the default" changes meaning; delete the key to keep
  it. `PathDecl::reads_stated` and the model's `PathContract::reads_stated`
  carry the difference; `NodeDecl::paths_reading` and the derive view's
  `paths_reading` honour it.

## v0.3.62 - 2026-12-20

No grammar or API change: GRAMMAR_VERSION moves to 0.3.62 at the tag and
the workspace version stays 0.36.0.

- **A guarantees ledger** (#45, decided 2026-12-20).
  `docs/design/guarantees.toml` records, for each property of the proof
  plan's section 4, how far it is proved in Lean, checked statically,
  enforced at run time and monitored at run time, each with evidence
  pointers (`lean-decl`, `rule`, `symbol`, `monitor-key`) into rlm,
  play_launch or nano-ros. `done` means covered on every runtime the
  property applies to, so a cell one runtime covers is `partial`, with a
  note naming the missing side. `scripts/check_guarantees.py` and the
  `guarantees` workflow keep the ledger's ids equal to the proof plan's and
  resolve every rlm pointer in this tree; play_launch and nano-ros resolve
  their own pointers against the ledger of the tag they pin. A pointer
  that does not resolve fails the check.

## v0.3.61 - 2026-12-20

GRAMMAR_VERSION 0.3.61 (a fault reaction may read its input; an exact join
is not judged by a window; node keys take `$(var …)`; `args.<n>` is
closed). The workspace version moves to 0.36.0:
`consequence::ReactionStart` gains a variant.

- **A fault reaction may be a path that reads the input**
  (autoware-contract #123, register K42). A node may check a polled input
  when another input releases it: Autoware's distortion corrector drains
  its twist and IMU queues in the cloud callback. That callback could not
  be named as the reaction (it is neither triggered by the subscription nor
  a timer), and a second path reading the queue is `reads-queue-shared`, so
  the contract had to make the queues trigger a path of their own
  (`sampled-triggering`). An input-triggered path whose `reads:` names the
  subscription is now a reaction: `consequence::reaction_start` returns
  `ReactionStart::Read`, and `reaction_hop_reading_ms` adds the read wait
  of design issue 65 (the triggering input's `max_outage`, else its period
  plus jitter), which the consumer computes from the topics' rates.
  `reaction_hop_ms` returns `None` for such a path. No conformance case:
  the rules that judge a reaction are the consumers'.
- **An exact join is not judged by a window** (autoware-contract #124,
  register K43). `sync-feasibility` compared an exact join's 0 ms window
  with the slowest input's period, so Autoware's laserscan-based grid, which
  joins a scan with the cloud it was cut from, was reported as a window
  that can never span a 10 Hz input, while it matches every period by
  construction. An exact join is feasible iff its inputs carry one source
  message's stamp; whether they do is a fact of the whole graph, so rlm's
  per-manifest rule leaves it to the consumer that holds the launch tree.
  The window test stays the approximate and timeout policies'. Cases
  `k43-exact-join-of-one-source-accepted`,
  `k43-approximate-join-window-too-narrow`.
- **Node keys take `$(var …)`** (autoware-contract #29, design issue 62
  decided A, register K45). A launch file included N times names its node
  from an argument (`topic_state_monitor_$(var node_name_suffix)`), and its
  one contract, bound to every include, could not: the 14 Autoware topic
  monitors were declared in the parent's contract with absolute keys.
  `substitute_manifest` re-keys `nodes:` as it does `topics:` since
  v0.3.59; a value's `node` follows its key, and two keys that substitute
  to one name are `SubstError::DuplicateKey`. A consumer that looks a node
  key up before substitution substitutes it with the scope's arguments.
- **`args.<n>` is closed** (autoware-contract #34, register K44).
  `default:` was accepted in silence and applied nowhere; it is refused,
  naming the launch file's argument as the value. Case
  `k44-args-default-refused`.

## v0.3.60 - 2026-12-20

GRAMMAR_VERSION 0.3.60 (a dropped endpoint leaves its node's paths). The
workspace version stays 0.35.0: no type changes.

- **A dropped endpoint leaves the node's own paths** (autoware-contract
  #85). In v0.3.59 a path that named an endpoint dropped by its `if:` had
  to carry the same condition, or the endpoint was reported unknown
  (`reads-unknown`). A path that reads two optional subscriptions (the
  Autoware pose initializer reads the GNSS pose and the stop-check twist,
  each created only when its module is enabled) then had to be written once
  per combination of conditions. `filter_manifest` now removes the dropped
  endpoint from the node's paths' `reads`, `output` and `trigger.input`;
  a path whose every trigger input is dropped can never run and is dropped
  too, recorded in `undeclared` like the endpoint. A name no endpoint
  declares, under any condition, is still reported unknown. Test
  `a_dropped_endpoint_leaves_the_node_paths_that_name_it`; no conformance
  case, since the conformance runner judges one contract without a launch
  tree's conditions (`filter_manifest` is the launch tree's step).

## v0.3.59 - 2026-12-20

GRAMMAR_VERSION 0.3.59 (topic, service and action keys take `$(var …)`;
`if:`/`unless:` on an endpoint; `in_mode:`; an event chain may start at a
service request). The workspace version moves to 0.35.0:
`EndpointProps`, `SrvEndpointProps` and `PathDecl` gain fields and
`SubstError` a variant.

Four statements an Autoware 2.1.0 contract could not make
(autoware-contract #83, #85, #121, #122).

- **A topic, service or action key takes `$(var …)`** (#83). The key is the
  entity's name, which a launch file builds from its arguments as often as
  any other string (`/sensing/camera/$(var camera)/camera_info`); it was
  read literally, so the topic dangled under its unsubstituted name.
  `substitute_manifest` now substitutes the keys of `topics:`, `services:`
  and `actions:` (the values recorded under a renamed key follow it) and
  each deviation's `at:`. Two keys that substitute to one name are
  `SubstError::DuplicateKey`, naming the key that substituted. Node keys
  stay local identifiers.
- **`if:` / `unless:` on an endpoint** (#85, design issue 61): an endpoint
  the code creates only under some launch arguments while its node always
  runs (a tracker input left `none`, a subscription made only when a
  feature is on). `EndpointProps` and `SrvEndpointProps` gain
  `if_condition` / `unless_condition`. Where the condition is false,
  `filter_manifest` drops the endpoint, every `node/endpoint` reference to
  it, and an entity left with no endpoint and no `external:` side; each is
  recorded in `Manifest::undeclared`, so no deviation under it is judged. A
  path that names a dropped endpoint carries the same condition.
- **`in_mode:` on a node path and an event chain** (#122, register K40). A
  node may run a path only in one of its internal modes: Autoware's command
  gate forwards the operator's command only in EXTERNAL gate mode, and a
  chain stated for autonomous driving was judged on that route (992 ms
  through the operator command's 990 ms outage, against 40 ms). On a node
  path, `in_mode: { <mode>: <value> }` is a fact: the path runs only while
  each named mode has the value. On an event chain it names the modes the
  chain is judged at: a node path whose `in_mode` gives one of them another
  value is not on the chain's routes. A mode the chain does not name
  excludes nothing, so a chain without the key keeps every mode's routes.
  `PathDecl::in_mode` and `PathDecl::runs_in` are new; `in_mode: {}` is
  refused. Hazard reaction routes and the scheduling derivation (`derive`)
  still take every mode's paths, an over-approximation recorded in
  contract-semantics 4.3.
- **An event chain may start at a service request** (#121, register K41).
  Its input may name a service: the stimulus is the server's take of a
  request, and the route continues from the server paths the request
  triggers, else the server node's timer paths. The definition only; the
  route is the consumer's (play_launch starts its chain walk at the
  server).

Docs: launch-manifest.md (Args, Conditions, "Which mode", "A chain that
starts at a service request"), contract-semantics 4.3 and the register (K40,
K41), the regenerated format reference. Conformance:
`k40-in-mode-empty-refused`, `k40-in-mode-on-a-path-and-a-chain-accepted`.

## v0.3.58 - 2026-12-20

GRAMMAR_VERSION 0.3.58 (`max(…)` and `min(…)` in a value). The workspace
version moves to 0.34.0: `values::Expr` gains the variant `Call`, and
`values::Func` is new.

`max(…)` and `min(…)` in a value. A subscriber reached by two routes (an
Autoware controller takes the trajectory from lane driving or from parking)
has a bound that is the larger of the two routes', and the grammar could
state only one: a bound written as one route was wrong in every deployment
where the other route is slower.
- `factor := … | ('max' | 'min') '(' value (',' value)+ ')'`: two values or
  more, each a full value, of one dimension; the call carries it, so no unit
  follows the `)` (refused, naming the call). `max(a)`, `max()`, another
  function name and a `,` outside a call are refused. `values::Expr::Call
  { func, args }` and `values::Func` are new; `dim_of` refuses arguments
  of different dimensions (`param-dimension`, "`max(…)` cannot apply to a
  Time and a Frequency").
- Evaluation takes every argument: an error in one is the call's (as for
  `+`); otherwise one unknown argument makes the call unknown, even where
  the known ones would decide it, so a bound is never taken from part of its
  inputs. The rule for an unset configuration is unchanged: in
  `topics.<t>.external.source_latency` it makes the call unknown and is
  recorded in `Resolution::unset`, elsewhere it is `var-unset`. The reads of
  every argument are the value's provenance; `value-range` is judged on the
  result.
- `min` is also the minute: a unit continues over `*` or `/` only into a
  unit symbol not followed by `(`, so in `2 s * min(1 s, 3 s)` the unit is
  `s`; `2 min` is still two minutes.
- Routing is unchanged: a value is an expression only when it contains `$(`,
  so a call of literals alone at a key is refused by the literal grammar
  (write the larger literal); every `let:` entry is an expression and takes
  one. In a YAML flow mapping the call's `,` ends the entry: quote the value.

Conformance: `k38-publish-age-max-of-two-routes-meets`,
`k38-publish-age-max-of-two-routes-exceeds`,
`k38-external-source-latency-max-with-an-unset-argument-is-unbounded`,
`k38-max-of-one-value-refused`.

## v0.3.57 - 2026-12-19

GRAMMAR_VERSION 0.3.57 (an unset configuration in
`external.source_latency` is unknown, not `var-unset`). The workspace
version moves to 0.33.0: `publish_age::Topic`, `values::ValueRef`,
`values::Resolution` and the model's `TopicContract` gain fields, and
`publish_age::Missing` a variant.

An unset launch configuration in an external producer's source latency is
unknown, not an error (register K38). Until now a `$(var x)` no launch file
sets was `error[var-unset]` wherever it was read. For
`topics.<t>.external.source_latency`, a fact about a producer outside the
launch tree, that broke the check of every deployment without that producer
(a sensor kit with no traffic-light camera has no exposure-to-publication
time to give): the honest outcome is that the publish age is unbounded, not
a broken check.
- `values::unset_makes_unknown(path)`: true only for
  `topics.<t>.external.source_latency` (and its map form's `.duration`).
  There `Manifest::resolve_values` reads `var-unset` as an unknown value,
  also through a `let:` entry that only such values read, and records the
  unset configurations in `Resolution::unset` (by path);
  `Resolution::annotate` copies them, with the number, onto
  `ValueRef::unset` / `ValueRef::resolved` (`resolve_manifest_str` calls
  it; a realizer that evaluates per scope should too). Everywhere else
  `var-unset` stays an error.
- The walk: `publish_age::Topic::external_source_latency_unset` and
  `Missing::ExternalSourceLatencyUnset(topic, configurations)` make the
  topic's publish age unbounded, so a subscriber's `max_publish_age` gets
  `publish-age-unbounded` (a warning) naming the configuration:
  "`topics.<t>.external.source_latency` (it reads the launch configuration
  `camera_source_latency`, which no launch file sets)". A reference with no
  value for another reason (no launch tree) stays `PublishAge::Unknown`, as
  in v0.3.56. `check` fills it from `ValueRef::unset`,
  `derive::publish_age_graph` from the model's new
  `TopicContract::source_latency_unset`.
- A publisher endpoint's `source_latency` keeps `var-unset` an error. It
  describes the node's own code, which the launch tree starts: the producer
  is in this deployment, so the number exists and an unset configuration is
  a mistake of the deployment, not an absent sensor. A driver the deployment
  does not run is not in the launch tree, so its endpoint's value is never
  evaluated.
- The conformance runner takes `configurations` in `case.json`: a launch
  tree setting those launch configurations, the contract evaluated against
  it, and the evaluation's errors compared as findings.

Conformance: `k38-external-source-latency-unset-is-unbounded`,
`k38-external-source-latency-unset-through-let`,
`k38-external-source-latency-set-is-judged`,
`k38-source-latency-unset-on-a-publisher-is-an-error`.

## v0.3.56 - 2026-12-19

GRAMMAR_VERSION 0.3.56 (`external.source_latency` read from the launch
tree). The workspace version moves to 0.32.0: `TopicDecl::source_latency`
changes type, and `publish_age::{Publisher, Topic}` and the model's
`PubContract` and `TopicContract` gain fields.

An external producer's source latency read from the launch tree (register
K38). `topics.<t>.external: { side: pub, source_latency }` accepted only a
literal, while a publisher's `source_latency` takes the bound syntax: a
deployment whose external driver's latency depends on the vehicle or the
sensor kit (a LiDAR's scan period) had to write a number in the contract.
It is now the same bound as the endpoint's:
- `TopicDecl::source_latency` is an `Option<Bound>` (was a `Duration`):
  a literal, the map `{ duration, source }`, or a value read from the
  launch tree (`$(var|param|let)` and expressions over them, such as
  `60 s / $(var rotation_speed) + 5ms`), its `ValueRef` kept at
  `topics.<t>.external.source_latency`; `source:` beside a reference is
  refused (`source-on-reference`), as on every bound. `BOUND_KEYS` gains
  its row and `Manifest::bounds` lists it, so its provenance is recorded
  as the endpoint's;
- a source latency read from the launch tree that has no value in a scope
  is unknown there, never 0 and never a missing fact: the walk's
  `publish_age::Publisher::source_latency_unknown` and
  `Topic::external_source_latency_unknown` make the publish age through it
  `PublishAge::Unknown` (no `publish-age-*` finding), for the endpoint
  form and the external one alike. `check` sets them from the manifest's
  value references, `derive::publish_age_graph` from the model;
- `model`: `PubContract::source_latency_unknown`,
  `TopicContract::source_latency_unknown`; a realizer sets them where every
  declaring scope's reference resolved to nothing, and records the reads of
  `external.source_latency` in `TopicContract::sources` under
  `source_latency_ms`.

Conformance: `k38-external-source-latency-read-from-launch-tree`,
`k38-external-source-latency-map-form`,
`k38-external-source-latency-source-on-reference-refused`.

## v0.3.55 - 2026-12-19

GRAMMAR_VERSION 0.3.55 (`max_publish_age`, `source_latency`, `outages`).
The workspace version moves to 0.31.0: `EndpointProps`, `TopicDecl` and the
model's `SubContract`, `PubContract` and `TopicContract` gain fields.

A subscriber's publish age (rlm #23, the maintainer's decision of
2026-12-19; register K38). A consumer states how fresh its input must be
without naming its source: an EKF's IMU topic differs per vehicle. The data
age at the take splits into three disjoint spans, `max_publish_age` (capture
to publish), `max_latency` (publish to take) and `max_outage` (silence
between on-time takes), so each key stays primitive and the age stays
derived. GRAMMAR_VERSION moves to 0.3.55 at the tag, and the workspace
version too, since public structs gain fields:
- `EndpointProps` gains `max_publish_age` and `source_latency`;
  `TopicDecl` gains `source_latency` (`external: { side: pub,
  source_latency }`); `BoundKind::Age` is new;
- `check`: rules `publish-age-unbounded`, `publish-age-exceeds` (warnings)
  and `source-latency-forwarder` (error), filling the one walk in
  `types::publish_age` from a manifest;
- `derive`: `publish_ages` (and `publish_age_graph`) fill the same walk from
  a resolved `SystemModel`, the whole launch tree, so a subscriber whose
  topic a remap binds in another launch file is judged in rlm;
  `SubscriberPublishAge::finding` gives the rule id and message;
- `model`: `SubContract::max_publish_age_ms`,
  `PubContract::source_latency_ms`, `TopicContract::source_latency_ms`.

Where an age starts is not a key: the stamp convention decides it (an
input-triggered path copies its causal input's stamp; a timer, once or
aperiodic path stamps its own output). An origin states `source_latency`;
without it a timer or once origin's publish age is its path's
`max_latency`, and an aperiodic or external one's is unbounded, named.

A named missing fact outranks a publisher the walk's graph does not hold,
so `publish-age-unbounded` still names a gap the author can fill when
another publisher of the topic is declared elsewhere. A stamp copied around
a cycle is named by the cycle's least topic, whichever topic was queried
first.

What each consumer does at its bump:
- play_launch: build the model's new fields; call `derive::publish_ages`
  on the resolved model and report each `finding()` (its timing engine may
  refine the hop and path terms with computed response times, through the
  same `publish_age_graph`); monitor `source_latency` at an origin;
- nano-ros: read the model's new fields; monitor `source_latency` at an
  on-target origin.

How often outage episodes begin (rlm #38, the maintainer's decision of
2026-12-19; register K39). Per-hop `max_outage` bounds how long a silence
lasts but not how often silences begin, so two hops can take turns being
silent and a chain's end stays silent without bound: `outage-tightness` is a
necessary check only. `sub.<e>.outages: { max, in }` states that at most
`max` outage episodes start in any window `in`, an episode being a gap
between on-time takes longer than the topic's nominal gap, the longest gap a
healthy topic shows: the fastest producing timer's period plus its release
jitter, plus the subscriber's `max_latency`
(`consequence::outage_nominal_gap_ms`). With a jitter or the `max_latency`
unstated the bound is not judged (`outages-unverified`), never defaulted. With both keys a chain's silence
and availability compose; the theorem is rlm #36.
- `EndpointProps` gains `outages` (`Outages { max, within }`, written
  `in`), refused under `pub:`/`cli:`, `max` >= 1 and `in` > 0;
  `model::SubContract` gains `outages` (`OutagesContract { max, in_ms }`);
- `check`: `outage-aperiodic` also refuses `outages` on a topic with no
  nominal gap; `outages-unproven` (info) reports it monitored, not proven;
- `types::consequence`: `topic_timer_producers` and `outage_nominal_gap_ms`,
  the one definition the reference judge and each realizer's monitor call;
- conformance: `k39-*`, static and run time (`trace.outages`, judged by
  `judge_trace`; two timers in phase, the faster of two rates, an unstated
  jitter), for each realizer's monitor at its bump.

## v0.3.54 - 2026-12-19

GRAMMAR_VERSION 0.3.54 (`route:` on an event chain). The workspace version
moves to 0.30.0: `PathDecl` and the model's `PathContract` gain a field,
`route`, so a consumer that builds one literally adds `route: None`.

- **An event chain states which route it is judged on** (autoware-contract
  #119, register K37). `route: latest` (the default, the reading before the
  key) bounds the time until every route from the input has delivered: the
  longest route, `max` at every join and over the ends. `route: earliest`
  bounds the first output that reflects the input: `min` where routes are
  alternatives and over the ends, while a `sync:` path still waits for its
  slowest input. The route set is the same under both; only the choice
  among its routes differs. Refused on a node path; any other word is
  refused naming the two. `PathDecl::route`, `PathDecl::chain_route()`,
  `ChainRoute` (types and model).
- **The derivation routes by it.** `derive`'s `critical_path` and
  `loop_path` take the route, so `resolve_chains` ranks the selected
  route's paths: an earliest chain shapes only the first route's members
  for its deadline.
- **Spec.** contract-semantics 4.3 amends the event chain's `max_latency`
  (t₁ per `route`) and defines `event_chains.route`; K37 records that the
  definition said "first output" while the derivation charged the latest
  route at an unsynchronised fan-in (composition-proofs theorem 3(b), now
  tight under either reading). contract-theory "Which route: `route:`";
  the consumer's rule tables name `chain-latest-route` (info: the latest
  route and its total beside an earliest chain it judges). Conformance
  cases `k8-route-*`.

## v0.3.53 - 2026-12-19

GRAMMAR_VERSION 0.3.53 (a link's bound may read the launch tree). The
workspace version moves to 0.29.0: `LinkDecl::max_transport` is an
`Option<Bound>` (`None`: read from the launch tree, no value yet),
`Manifest` gains `undeclared` and `Resolution` gains `let_readers`.

- **`links.<l>.max_transport` reads the launch tree** like every other
  duration: `max_transport: $(var hop_same_host) ms` (or `$(param …)`,
  `$(let …)`, and the `duration:` of the braces form). It was refused on
  the first pass as "required", so a contract whose link bound is the
  deployment's could not be written. The reference is the provenance
  (recorded automatically, `source:` beside it stays
  `source-on-reference`); until a consumer evaluates it the link stands
  with no number, and a subscriber that names it has no transport (unknown,
  never 0). A link with no `max_transport` at all is still refused.
  Conformance case `k11-link-read-from-launch-tree`.
- **`let:` entries are evaluated lazily.** `Manifest::resolve_values`
  reports an entry the launch tree cannot answer (`param-node-unknown`,
  `param-unset`, `var-unset`, ...) only when a value reads it, directly or
  through a later entry; one no value reads is unknown, with no error.
  `Resolution::let_readers` names each entry's readers, and
  `Resolution::errors_where(read)` gives the errors to report when only
  some values are read: a consumer that drops items by their `if:` passes
  the kept ones, so an entry read only by a dropped event chain (a LiDAR
  driver's parameter in a configuration that launches no sensing) is no
  error. An entry's `param-dimension` stays an error everywhere.
  `Manifest::evaluate_text` returns the error of an entry the text reads.
- **What a condition drops is recorded.** `filter_manifest` records each
  item an `if:`/`unless:` removes in `Manifest::undeclared`, by the path
  a diagnostic names it with (`nodes.<n>`, `nodes.<n>.paths.<p>`,
  `topics.<t>`, `services.<s>`, `actions.<a>`, `event_chains.<c>`,
  `includes.<i>`, an include's own under `includes.<i>.`; a topic, service or
  action left with no endpoint because each was a dropped node's), and
  `Manifest::undeclared_at(at)` says whether a path lies under one. The
  deviation rule is amended: an entry whose `at` lies under such an item
  is not judged in that launch configuration (not `deviation-stale`),
  since the finding cannot occur where the item is not declared.

## v0.3.52 - 2026-12-19

GRAMMAR_VERSION 0.3.52 (the meaning of an event chain with equal ends). The
workspace version stays 0.28.0. `derive::SkippedChain` gains a field,
`cycles`, so a consumer that builds one adds `cycles: Vec::new()`;
`ChainSkip` gains `LoopEnds`.

- **Feedback loops** (docs/design/feedback-loops.md, reviewed with nano-ros
  as RFC-0155's owner). An event chain whose one input topic is its one
  output is a feedback loop. `max_latency` bounds the time from a
  publication of the topic to the first later one that depends on it or on
  a newer one (the immediate-forward reading, which holds under a `latest`
  read's overwrite). `derive` routes it with `loop_path`: the paths that
  publish the topic are split into a start (the stimulus, charged 0) and an
  end, so the route traverses the loop once; sampled reads are hops of that
  route, the fewest kept. The chain's elements name the publishing path once,
  as the last. No new key: `max_jitter`, `max_outage`, `miss` apply as to
  any chain.
- **An algebraic loop is named.** A chain whose route meets a release cycle
  (triggering hops with no sampled read) is still `ChainSkip::Cycle`, and
  `SkippedChain::cycles` now names each cycle's `node/path` members, so a
  consumer reports it instead of dropping the chain in silence. The
  per-manifest `causal-dag` rule names each cycle's nodes and topics and
  calls it an algebraic loop.
- **`loop-ends`** (error): input and output topics that overlap without
  being one and the same topic have no meaning; `derive` skips such a chain
  as `ChainSkip::LoopEnds`.

## v0.3.51 - 2026-12-18

No grammar or API change: GRAMMAR_VERSION moves to 0.3.51 at the tag and
the workspace version stays 0.28.0.

- **A storing callback is a triggered hop** (RFC-0155 D3 as amended
  2026-12-18). A path triggered by a sampled subscription (an rclcpp
  callback that stores the message, and may publish) is an ordinary
  triggering hop of the nominal route in `derive`'s `build_path_graph`, and
  a route from such an input may start there as well as at the cache's
  readers. Only the reads through the cache wait for a release. A
  consequence: `sampled: true` on a subscription that also triggers a path
  no longer breaks a route's feedback loop through that path, so a chain
  over such a loop is now `ChainSkip::Cycle` (the `causal-dag` rules are
  unchanged); name the cache in the reader's `reads:`
  instead of in its trigger. `sampled-triggering`'s message says this.

## v0.3.50 - 2026-12-18

GRAMMAR_VERSION 0.3.50 (`reads:`). The workspace version moves to 0.28.0:
`ChainElement::Boundary` gained a field, so a consumer that builds one
adds `role: None` (or the stimulus role).

- **A path names the sampled inputs it reads** (design issue 65, decided
  with nano-ros RFC-0155 D15 item 2): `paths.<p>.reads: [<sub>]`, a fact.
  A route from a sampled input lands on the paths that read it
  (`NodeDecl::paths_reading`, and `NodeView::paths_reading` over the
  model), and the read costs the wait for the reader's next release,
  `consequence::read_wait_ms`: a timer reader's period plus jitter, an
  input-triggered reader's trigger gap (its `max_outage`, else its derived
  period plus jitter). A sampled subscription no path names is read by the
  node's timer paths, as before. The model carries `PathContract::reads`.
  New rules: `reads-unknown` and `reads-queue-shared` (errors),
  `sampled-triggering` and `sampled-unread` (warnings). Fixes
  autoware-contract #31 (a timer charged for an input it never reads) and
  #120 (a read by an input-triggered path charged nothing) once the
  contracts state `reads:`.
- **A chain's stimulus costs nothing** (ros-launch-manifest#18, the port of
  play_launch's fix for autoware-contract #86): the path that publishes a
  chain's input stays a chain element, with `role: stimulus`
  (`ChainElement::Boundary::role`, `ElementRole`), so `chain_aware_rank` is
  unchanged, but `chain_feasibility` skips it and does not report its
  absent WCET. `derive`'s critical path charges it nothing and takes
  nothing upstream of it. The derived-chain snapshot loses its
  `ChainFeasibleWithoutWcet` and keeps its ranking byte for byte.
  `ChainElement::Boundary` gains a field: a consumer that builds one
  writes `role: None`.

## v0.3.49 - 2026-12-18

No grammar or API change: GRAMMAR_VERSION moves to 0.3.49 at the tag and
the workspace version stays 0.27.0.

- `migrate`'s `max-age-outage` rewrite now handles a `max_age` read from
  the launch tree (`max_age: $(param x) s`). A read cannot be split by the
  link's transport, so the key is renamed and `max_outage` keeps the read
  whole: `max_outage: $(param x) s`. When the subscriber names a link with
  a literal `max_transport` L, `max_latency: L` is still written, and a
  warning says the outage is looser than the old age by L. Before, such a
  row was left for a hand edit, and the migrated file was still refused.
  The maintainer's decision of 2026-12-18.
- `consequence::derive_topic_rates` derives each topic once. It kept a
  topic's rate only in its top-level loop, so a topic reached through
  another was derived again for every route reaching it: a ladder of K
  fan-in diamonds cost 2^K (play_launch, autoware-contract #78). No rate
  changes; a result that met a cycle is `Unknown` from any entry into it.

## v0.3.48 - 2026-12-17

Transmission quality stated in time (nano-ros #6880, the maintainer's
decisions of 2026-12-16 and 2026-12-17; register K35). Principle: every
key the contract defines is enforced at build time or monitored at run
time. GRAMMAR_VERSION moves to 0.3.48 at the tag. The API changes, so the
workspace version moves to 0.27.0:
- `EndpointProps`: `max_age` is gone; `max_latency`, `max_outage`,
  `availability` (`types::Availability`) and `link_loss` come;
- `TopicDecl`: `drop` is gone; `lossless`, `depends_on` come;
- `PathDecl`: `drop` is gone; `DropSpec` is gone (`DropCount` stays, the
  (m, k) count `miss` and a link's `loss` use);
- `LinkDecl` gains `loss`; `field_table::Context::Drop` is
  `Context::Loss`, and `Context::Availability` is new;
- `BoundKind::Age` is `BoundKind::Outage`;
- `check`: `judge_drop_route`, `drop_tightness` and `losses_in` are gone;
  `judge_outage_hop` comes;
- `model`: `SubContract::max_age_ms` and `TopicContract::drop`,
  `PathContract::drop` and `DropContract` are gone (an old model's fields
  are dropped on read, as `max_drop_rate` was); `SubContract` gains
  `max_latency_ms`, `max_outage_ms`, `availability`
  (`AvailabilityContract { min, over_ms }`), `TopicContract` gains
  `lossless`, `depends_on`, `LinkContract` gains `loss`
  (`LossContract { max, window }`), `Meta` gains `discovery_allowance_ms`;
  `sources` keys name `max_outage_ms`;
- `sched::platform::PlatformFile` gains `discovery`;
- `check::conformance::TraceCheck::Drop` is gone; `Outage`,
  `Availability` and `Lossless` come, over `SubTrace`.

What each consumer does at its bump:
- play_launch: build the model's new fields; run the new rules
  (`judge_outage_hop` on the merged route in place of the loss-count
  route); replace `drop-rate-runtime`, `drop-consecutive-runtime` and the
  age monitor by the outage, availability and lossless monitors of
  contract-semantics.md 4.3, fed to the `k35-*` trace cases through
  `trace_cases()`; read `discovery.allowance` from the platform file;
  rename `max-age-param` to `max-outage-param`; run `migrate` over its
  contracts;
- nano-ros: rename its run-time `max_age` enforcement (the executor
  monitor in nros-node, the safety E2E timeout in nros-rmw, the C/C++
  subscription option) to `max_outage` in one change, with no alias; read
  the model's new fields; run `migrate` over its contracts.

- **`max_latency` and `max_outage` on a subscriber.** `max_latency` is
  one hop, publish to take: a sample later than it counts as lost.
  `max_outage` is the longest interval, on the receiver's monotonic
  clock, with no on-time take. Run time (4.3): a take is **on time** when
  publish to take is within `max_latency`; where the link's clocks are not
  synchronised only arrivals can be timed, every take counts as on time,
  and `max_latency` is judged statically only. `max_outage`'s clock starts
  when the subscription is **created**, not at its first take, so a
  missing first sample counts; the target's platform file may state
  `discovery: { allowance: <duration> }`, added to the FIRST interval only,
  and with none the first interval is judged strictly from creation (a
  publisher that never appears is still charged). Outage accrues only
  while the publisher is expected to send, which is the **contract's
  mode**, not liveness: while the current mode has a path publishing the
  topic. A dead or hung publisher still accrues outage. `max_outage` is a
  silence bound by definition and a breach is always a finding; a fault
  reaction still happens only where `fault_reaction` is stated (K16).
  The map form takes `param` as `max_age` did (`max-outage-param`).
- **`availability: { min, over }`.** In every sliding window of `over`
  from the subscription's creation, the **down-time** (the time each gap
  spends past `max_outage`) is at most `(1 - min) × over`; a breach can be
  reported once a window's budget is spent. It needs `max_outage` (a parse
  error otherwise) and is reported `availability-unproven` (info):
  monitored, not proven.
- **`lossless: true` on a topic, `loss: { max, in }` on a link.** A
  lossless topic is checked against the (m, k) loss bound of each
  subscriber's link, and refused without one (`lossless-unbounded-link`).
  At run time any sample settled as lost (never taken, or taken past
  `max_latency`) is a violation.
- **`depends_on: <topic>`.** A topic's samples are usable only after the
  latest sample of the named one (delta frames on key frames).
  `depends-on-unknown`, `depends-on-cycle`.
- **New rules.** `link-exceeds-latency` (error: the named link's
  `max_transport` above `max_latency`); `outage-aperiodic` (error:
  `max_outage` on a topic whose every publisher is `aperiodic`, `once`, or
  external with no rate); `outage-tightness` (warning, `drop-tightness`'s
  successor: on an event chain, each hop subscriber's `max_outage` plus
  its latency to the chain's last subscriber, the node paths'
  `max_latency` and the hops' transport, must fit the end's
  `max_outage`). `drop-sanity` is gone with the key it checked.
- **Retired: `sub.<e>.max_age`, `topics.<t>.drop`, an event chain's
  `drop`.** Each is **removed**, its error naming the replacement, and
  `migrate` rewrites it: `max-age-outage` writes `max_latency: L` and
  `max_outage: max_age - L` (L the named link's `max_transport`; with L at
  or above the age, `max_outage: max_age` and a warning), and with no link
  `max_outage: max_age` and a warning that the latency is now
  unbudgeted, `param` and `source` carried; `topic-drop-max-outage` writes
  `max_outage: (max_consecutive + 1) / rate` on the topic's subscribers in
  the same file when both are known, and otherwise deletes the block
  naming the subscribers that need one; `chain-drop-removed` deletes an
  event chain's, naming its last subscribers. A target's measured age
  (`age-measured-exceeds`) is now judged against `max_latency`.
- **Conformance.** The `k1-*`, `k2-*`, `k5-*` and `k18-*` cases are
  retired with `drop`, and the `k33-*` cases judge the age against
  `max_latency`. New `k35-*` cases: static (link over latency, outage
  tightness, lossless without a link bound, availability without
  `max_outage`, outage on an aperiodic topic, `depends_on` unknown and
  cyclic, `max_age` refused) and run time (outage held, breached between
  takes and before the first take, a first take inside the discovery
  allowance, a dead publisher in an active mode, silence outside the mode,
  a late take opening an outage, availability under and over budget, a
  lossless topic losing one sample, and one losing a sample inside the
  discovery allowance, which is not charged).
- **Single-manifest view.** `depends-on-unknown`, `depends-on-cycle` and
  `outage-aperiodic` see one manifest; a consumer that merges the tree
  re-judges them on its merged index, as it does `dangling-entity`.

**A creation count on an endpoint** (nano-ros #7030, register K36). An
endpoint entry may state how many times the node's code creates it and
when: `count: <n>` (at least 1; absent means 1; `count: 0` is refused) and
`created: init | deferred` (absent means `init`), on `pub`/`sub`/`cli` and
`srv` endpoints. Upstream Autoware's `control_command_gate` subscribes one
topic from two helpers; that is one entry with `count: 2`, not two entries
(a duplicate (kind, type, name)). `init` means exactly `count` exist at the
first spin; `deferred` means at most `count`, created later. A consumer
that counts the code's creations refuses an over-count and, for `init`, an
under-count. API: `EndpointProps` and `SrvEndpointProps` gain `count` and
`created` (`types::Created`); `model::{PubContract, SubContract,
SrvContract, CliContract}` gain `count: Option<u32>` and `created:
Option<CreatedContract>`, skipped when absent, so an entry stating neither
serialises as before. Consumers: play_launch's resolver copies both into
the model; nano-ros's `contract_join` reads them in place of its interim
(init, 1). Cases `k36-*`.

## v0.3.47 - 2026-12-17

Found porting Autoware's `autoware_control_command_gate` unmodified to
nano-ros (nano-ros #6937). GRAMMAR_VERSION 0.3.47; no grammar change, the
version moves with the tag. Workspace version unchanged: no public API
changes.

What each consumer does at its bump:
- play_launch: its parser's own `flatten_params` serves only a composable
  node's LoadNode request, where launch_ros's `normalize_parameter_dict`
  raises `TypeError` on an integer, float, boolean or null key, so stock
  `ros2 launch` fails on such a file. The parser therefore refuses the file
  there, naming the node and the dotted key and saying to quote it, instead
  of flattening (play_launch ba157499). A plain node's `--params-file` is
  read by rcl and takes such a key as its text, as above. (This line said
  "gets the same fix" when the tag was cut; corrected after the tag.)
- nano-ros: nothing beyond the bump.

- **A parameter file's integer and boolean mapping keys are name segments.**
  rcl's YAML parser takes a key as its scalar text, so
  `inputs_names: {11: stop, 12: main}` declares `inputs_names.11` and
  `inputs_names.12`. serde reads those keys as numbers (a `true` key as a
  boolean), and `param_file_values` kept only string keys, so it dropped
  them silently and a node declaring `inputs_names.11` got its default.
  They are now spelled back as text. A non-scalar key still names no
  parameter.
  Known gap: serde normalises a key's spelling before it is read back
  (`0x1F` as 31, `1.50` as 1.5), where rcl keeps the literal text. Plain
  decimal integers and lowercase `true`/`false` agree. Tracked as nano-ros
  #6960; quoting such a key gives the literal name.

## v0.3.46 - 2026-12-16

Found authoring the Autoware 2.1.0 contracts. GRAMMAR_VERSION 0.3.46.
Workspace version unchanged: no public API changes (`rlx` gains a
`libc` dependency under its `smt` feature).

What each consumer does at its bump:
- play_launch: nothing beyond the bump for the settle (it evaluates every
  `value_refs` entry, the settle's included, and reparses); its
  extension check gets the prover's timeout for free;
- nano-ros: nothing beyond the bump.

- **A settle's duration may be read from the launch tree.**
  `settle: { duration: $(let odd_speed) / $(let gate_decel), response:
  100ms }` was refused "required: a settle states its duration": the read
  value is unknown on the first pass, which the requirement took for
  absent. It parses, the reference kept (`safe_state.settle.duration`),
  and the second pass puts the evaluated number in place, charged as a
  written settle; `source:` beside it is `source-on-reference`. The bare
  `settle: <reference>` behaves the same. A Velocity over an Acceleration
  is a Time through the dimension rules; another dimension is
  `param-dimension`.
- **`rlx prove` keeps its timeout.** Z3 4.8's nonlinear engine ignores
  its interrupt in some loops (a jerk-limited stopping distance, a cube
  and a square root, ran for minutes past a five-second budget; `rlimit`
  did not stop it either), so `rlx prove` and every consumer's worst-case
  check could hang. Each claim is now proved in a forked child (Unix) that
  reports each query to the parent, which kills it when a query runs half
  its budget again (at least 3 s) past its timeout; the claim is
  `worst-case-unknown`, a warning. The default timeout (5000 ms) applies
  without `--timeout-ms`. A thread could not be stopped, and one left
  running slowed every later query of the process.

## v0.3.45 - 2026-12-16

Found authoring the Autoware 2.1.0 contracts. GRAMMAR_VERSION 0.3.45.
Workspace version unchanged: no public API changes.

What each consumer does at its bump:
- play_launch: drop its own keep-external-services workaround (#0119), now
  that the cleanup keeps them; its `manifest_graph.rs` already starts and
  ends routes at paths (#0116), and its fallback takes the same reading as
  `derive` (below);
- nano-ros: nothing beyond the bump (it calls `derive`).

- **An external service or action survives the condition cleanup.**
  `filter_manifest` dropped a service or action left with no client and
  no server even when it marked an external side (`external: server` in the
  scope owning a boundary, the clients in other scopes), so the clients
  read `dangling-entity` "0 servers". It is kept, as an external topic
  always was.
- **A chain's route starts and ends at paths (design issue 52, the port
  of play_launch #0116).** `derive`'s critical path started at any path of
  a node that subscribes to an input, and ended at any path of a node that
  publishes an output: a command gate's 10 Hz status timer was a
  one-vertex 200 ms route of the odometry-to-command chain. A route now
  starts at a path that publishes an input, one the input triggers, or (a
  `sampled` input) one of the node's timer paths, and ends at a path that
  publishes an output; where no declared path accounts for an end, every
  path of the node may be it. contract-theory.md "Cross-Scope Chains".
- **Open.** Issue 65: a path-level `reads:`, so an event-triggered path
  can say it reads a sampled input and the route pays the wait for its next
  trigger. Issue 66: a subscription that is not data flow for criticality
  (`/diagnostics` into the diagnostic graph, play_launch #0120).

## v0.3.44 - 2026-12-16

Found authoring the Autoware 2.1.0 contracts. GRAMMAR_VERSION 0.3.44.
Workspace version unchanged: the API only grows
(`values::check_static_with`, `values::dim_of` made public,
`consequence::ReactionStart`, `reaction_start`, `reaction_hop_ms`).

What each consumer does at its bump:
- take a timer path as a fault reaction (register K34, design issue 60):
  `reaction-unreachable` only on `ReactionStart::Unreachable`;
  `reaction-within` against `reaction_hop_ms`; the reaction walk's first
  hop at the guard is a sampling hop when the reaction is a timer; the
  run-time `reaction-within-runtime` allows the same period;
- nano-ros: the same in its FTTI budget's reaction hop.

- **A timer path is a fault reaction (K34, issue 60).** A watchdog that
  judges a subscription's age on its timer (Autoware's `vehicle_cmd_gate`
  heartbeat, `mrm_handler`'s availability timeout) names that timer path
  as `fault_reaction.reaction`. The violation releases it at the next tick,
  so the hop costs one period plus the timer's jitter on top of its
  `max_latency`, and `within` covers it. contract-semantics.md 4.3 defines
  `fault_reaction.reaction`.
- **A count reads without a unit.** A `$(param)` or `$(var)` without a
  unit reads a dimensionless number, accepted where the rest of the
  expression gives the value the key's dimension: `max_age:
  $(param steps) / ($(param rate) Hz)` is a Time. A lone reference,
  `3 / $(param rate)` and `$(param t) + 1 s` still need a unit.
- **A `sync` window read from the launch tree is written.**
  `sync.max_interval` and `sync.timeout` given as a reference were
  refused as "required" before the consumer resolved them; they are
  unknown until then, as every other reference-bearing key is.
- **Decided without change, and open.** Issue 64 confirms that a
  `max_age` detector's mechanism is the platform file's (phase 107 C).
  Issues 61 (endpoint conditions, reading parameters), 62 (one contract
  for a launch file included N times: `$(var)` in keys) and 63 (what an
  external side must do) are open, each with options and a recommendation.

## v0.3.43 - 2026-12-14

F6, register K26 and K16: every key a rule or monitor judges has a
definition. GRAMMAR_VERSION 0.3.43. Workspace version unchanged: the API
only grows (`qos::period_mismatches`, `qos::PeriodMismatch`).

What each consumer does at its bump:
- match `deadline` and `lease_duration` across scopes with
  `qos::period_mismatches`, as `qos-match` now does;
- judge a `max_rate` against the topic's derived rate where its merged graph
  has one.

- **Definitions (K26).** contract-semantics.md 4.3 defines a node path's
  `max_latency`, `max_rate`, a server's `max_response`, a client's
  `timeout` and `on_timeout` (with `retry`), both `sync:` forms, the QoS
  `deadline` and `lease_duration`, a mode's `within` and a bound's
  `supervise`, and the safety model's relations: the fault classes of
  `on:`, the predicates of `when:` and `commands:`, a mode's availability
  (`requires:`) and its `fallback:`. Cases `k26-*`.
- **`qos-match` matches `deadline`.** DDS refuses a pair whose publisher
  offers a longer deadline than its subscriber requests, as it does for the
  lease; the rule checked only the lease. Both now go through one function,
  `qos::period_mismatches`.
- **`rate-hierarchy` judges `max_rate` against a derived rate.** A ceiling
  was compared only with a written topic rate, so a 50 Hz timer feeding a
  subscriber declared `max_rate: 20Hz` passed. Unlike a lower bound, a
  derived rate never makes a ceiling loose. A publisher's ceiling is judged
  only on a topic it publishes alone, since the topic carries the sum of
  its publishers.
- **`max_age` implies no liveness bound (K16).** It bounds received
  messages; only a subscriber with a `fault_reaction` judges silence and is
  a hazard's detector. play_launch conforms; nano-ros's half is open.

## v0.3.42 - 2026-12-12

F6, the contract-semantics register's open entries (K14 to K33).
GRAMMAR_VERSION 0.3.42. Workspace version 0.26.0, because the API changed:
- `measured::Observed` gains `min` and `configured`;
- `model::Meta` gains `target`;
- `field_table::Kind` gains `Design`;
- `check` exports `judge_measured_on_target` and `drop_tightness::losses_in`;
- `PathDecl` gains `resamples`;
- `Measured` gains `fold_paths`.

What each consumer does at its bump:
- call `judge_measured_on_target` beside `judge_links_on_target`;
- skip a resampling route in a merged-graph `drop-tightness`;
- fold `measured.paths` with `fold_paths`;
- write `meta.target`;
- run `migrate` over its contracts, for `version`.

- **`version` is deprecated (K27).** A contract's root `version` was read
  by nothing; `rlm:` names the grammar a contract is written for. It
  reads with one `deprecated-spelling` warning, and `migrate` deletes it
  (`manifest-version`). Every fixture and documentation example is
  migrated.
- **Measured paths and ages are judged, and the last target facts leave
  the contract (K33, K19).** `judge_measured_on_target` reports
  `path-measured-exceeds` and `age-measured-exceeds` when a target's
  `measured.paths` or `measured.ages` maximum breaks the designed
  `max_latency` or `max_age`. A consumer calls it beside
  `judge_links_on_target`. `measured.paths.<p>` takes a `min`, the best
  case, which `Measured::fold_paths` folds over the path's `min_latency`.
  A contract's `min_latency` and a link's `clock` are deprecated: a best
  case and a clock hold for one target.
- **A configured link bound (K32).** `measured.links.<n>` takes
  `configured: <what guarantees it>` in place of `n` and `run`, for a
  transport the target's configuration guarantees (TSN, a fixed CAN
  schedule). Such a link is not `link-unsourced`, and its `max` is judged
  against the design as a measured one is.
- **A model names its target (K20).** `meta.target` names the target
  whose platform file's `measured:` facts the resolver folded into the
  model. A realizer building for another target reads its own instead.
  The field is optional and absent on older models.
- **`drop-tightness` follows theorem 5 (K18).** `judge_route` compares
  loss COUNTS over the event chain's own window. A hop bounded at
  `{ max: n, in: w }` may lose `losses_in(W)` = min(W, ⌈W/w⌉·n) of any W
  consecutive messages. It used to compare the ratios `n / w`, which read
  a chain `1 / 10` over a hop `10 / 100` as tight. A route through a
  resampling path (`PathDecl::resamples`: a timer, or `sync:`) is no
  longer judged, since a loss upstream is not a loss downstream there. A
  consumer's merged-graph rule must skip such a route too. Two hops of
  `1 / 20` under a chain's `1 / 10` are now reported, because each may
  lose one of the same 10 messages.
- **The field table says what the parser does (K24, K25).** Rows that
  can no longer be reached (`exit`, `advance`, the `min_dwell` range) are
  `removed`. The contract-side measured rows and `trigger.timer.jitter`
  are `deprecated`, as the parser has warned since v0.3.37. A new kind,
  `design`, marks a choice that is the same on every target (QoS,
  triggers, `sync`, `concurrency`, a mode's `dwell` and `transitions`).
  The format reference prints it.
- **The definitions follow the code (K22, K29, K30, K31, K15, K23, K28).**
  A drop window `in` counts messages and is never a time. An absent
  `dwell.max` is no ceiling. `dwell` and `transitions[].guard.holds` are
  static-only on Linux, because no topic carries the system's mode.
  `dynamic.md` names play_launch's monitors for `fault_reaction.within`
  (`reaction-within-runtime`) and the unverified notes
  `latency-unverified` and `detection-unverified`, and says that a take
  is judged by its own subscription's bounds.

## v0.3.41 - 2026-12-10

`migrate` moves a realization key out of the contract instead of leaving
it there (nano-ros #6232). GRAMMAR_VERSION 0.3.41 (no grammar change);
workspace version 0.25.0 (API: `migrate::Migration` has a new field,
`platform`; `migrate::PlatformEntry` and `migrate::merge_platform_entries`
are new).

- **`contract-realization` deletes what it reports.** A detection
  mechanism (`fault_reaction.mechanism`), a supervision's `mechanism`,
  `early` and `resume`, and a miss's `action` are refused in a contract
  since v0.3.36, yet `migrate` only reported them, so a migrated contract
  still did not parse. Each is now deleted (a mapping it leaves empty goes
  with it) and returned in `Migration::platform` as the entry for each
  target's platform file. `merge_platform_entries` writes them under the
  platform file's `realization:`: it keeps an entry already stated with
  the same value and refuses, writing nothing, on a different one. A
  caller that knows no platform file prints them
  (`PlatformEntry::as_flow`); a target that states none is reported by
  the checker as `realization-unstated`.

## v0.3.40 - 2026-12-10

Stage F1a of `docs/design/contract-semantics.md` (the key-by-key audit) and
the last two run-time keys of register K13. GRAMMAR_VERSION 0.3.40 (no
grammar change); workspace version 0.24.0 (API: `model::LinkContract` has a
new field, `measured_max_ms`; `Measured::fold_timers`,
`consequence::sub_rate_tolerance_ms` and the run-time half of
`check::conformance` (`trace_cases`, `judge_trace`, `TraceCase`,
`TraceCheck`, `Verdict`) are new).

- **The audit.** `docs/design/audit.md` gives each of the 213 live keys,
  and the platform file's `measured:`, `realization:` and `supervision:`,
  its kind, its definition, every reader in rlm, play_launch and nano-ros,
  a verdict and its covering test. It filed twenty register entries, K14
  to K33, now open in section 5.3; among them nano-ros's mean-rate
  `min_rate` monitor (K14), run-time checks that judge a topic rather than
  an endpoint (K15), and a `drop-tightness` that compares ratios over
  different windows (K18).
- **Run-time conformance cases.** A case may carry a `trace` and the
  `verdict` its key's definition gives (`holds`, `violated`,
  `unverified`): a topic's `drop` (K1, K2), a publisher's `min_rate` (K9),
  a target's measured jitter folded over a contract's (K12), a
  subscriber's `min_rate` and an event chain's `miss` (K13). rlm judges
  each with `judge_trace`; a realizer runs its monitor on the same traces
  through `trace_cases()`. A static case may list `deprecated` paths
  (K12's contract-written observations).
- **`sub.min_rate` and `miss` have a run-time meaning a realizer can
  monitor (K13).** A subscriber's `min_rate` is a gap bound at the take,
  with tolerance `consequence::sub_rate_tolerance_ms`: the producing
  timers' jitter plus the link's measured transport, which bounds its
  variation. The model carries that measurement as
  `LinkContract::measured_max_ms`. An event chain's `miss` counts an
  activation as missed when no output carrying its stamp follows within
  `max_latency`. A node path's `miss` is static-only on Linux by decision.
- **One fold of a target's measured timers** (K12):
  `Measured::fold_timers`, which play_launch's loader now calls.

## v0.3.39 - 2026-12-10

The two lexical disagreements that needed a decision, D6 and D10 of
`docs/design/lexical.md`, decided. GRAMMAR_VERSION 0.3.39; workspace
version 0.23.0 (API: `DurationParseError::NonAscii` is new;
`rlx::units::{number_len, split_quantity, QuantityError, non_ascii_hint}`
and `subst::is_config_name` are new).

- **One number and one unit grammar for every quantity (D6).** A number is
  the YAML 1.2 core float without its sign (`5`, `.5`, `5.`, `1e3`), read
  by `rlx::units::number_len` in the duration and rate literals, value
  expressions and rlx. A literal is ASCII: number, optional ASCII space,
  unit (`rlx::units::split_quantity`). So `1e3ms` and `.5 m` now read, a
  duration takes `min` and `h`, and a duration with a no-break space before
  its unit is refused as a rate's was. Micro is `u`, as UCUM writes it:
  `µs` and `μs` are refused naming `us`. A unit's power is digits only, so
  `m^2.0` is refused in a value expression as in rlx.
- **One launch-configuration name (D10).** `$(var <name>)` takes stock
  `launch`'s argument (any characters but whitespace, quotes, `\`, `$`
  and parentheses), after exactly `$(var ` and with no padding, in string
  substitution, a QoS value, a condition and a value expression
  (`subst::is_config_name`). So `$(var use-lidar)` and `$(var a.b)` read
  everywhere, and `$(var  x )` is refused everywhere.

## v0.3.38 - 2026-12-10

Register fixes K5 and K10 completed, the conformance suite and the
relational oracle, and the parser fixes the L1 grammar fuzzers found
(`docs/design/lexical.md`, "Fixed in v0.3.38"). GRAMMAR_VERSION 0.3.38;
workspace version 0.22.0 (API: `DropContract::max_drop_rate` is removed;
`check::judge_drop_route` and `check::conformance` are new).

- **`rate-hierarchy` reads only an assumed rate (K10).** Its publisher
  clause is judged against a written topic rate only where the manifest
  derives none (`check::rates::assumed_rates`): a publisher's `min_rate`
  below the rate its own timer produces is a loose bound, not an error. A
  derived rate is a consumer's to judge (`min-rate-mismatch`,
  `derived-rate-hierarchy` in play_launch).
- **`drop-tightness` is one clause set (K5).** `check::judge_drop_route`
  holds both clauses (a part looser than the whole; the parts' union bound
  past the whole), for the per-manifest rule and for a consumer's merged
  graph.
- **The model's `max_drop_rate` is removed.** `drop` is the window bound
  `max` of `window` plus `max_consecutive`; an old model's field is ignored
  on read.
- **Conformance suite.** `conformance/<case>/{contract.yaml, case.json}`,
  run by `check::conformance::run_all()`: a consumer runs it at its pinned
  tag. Eight cases, register K5, K10 and K11.
- **Relational oracle (stage F2).** The test-only crate `oracle` states the
  nine relational rules as Datalog; a differential test checks the checker
  against it (`docs/design/static.md`, which also classifies every rule).
- **Documents.** `docs/design/composition-proofs.md` (F5) and
  `docs/design/dynamic.md` (F4: each monitored key's trace property; K13's
  `max_jitter`, `arrival_curve` and the dwell ceiling now monitored).

- **D1.** A rate literal with a non-ASCII character inside (`5µHz`, a
  no-break space before `Hz`) is refused instead of panicking.
- **D2.** A rate literal that is not finite (`inf Hz`, `NaN kHz`,
  `infinity Hz`, `1e999 Hz`) is refused.
- **D3.** The `rlm:` header refuses a sign in a version part (`v+1.2.3`).
- **D4.** A value expression refuses a unit power past 2147483647 (it used
  to saturate) and a unit or `*`/`/` whose dimension exponent does not fit
  (it used to overflow).
- **D5.** rlx refuses a unit, a dimension product or an integer power whose
  dimension exponent does not fit (`5 Wh^2147483647` overflowed
  `Dim::powi`). `Dim` gains `checked_times`, `checked_per` and
  `checked_powi`; `times`, `per` and `powi` saturate.
- **D7.** One range per key, whatever the spelling: a literal negative
  duration (`max_latency: -5ms`) and a non-positive rate (`rate: 0Hz`) are
  refused as `value-range`, through the check a value read from the launch
  tree gets (`values::out_of_range`).
- **D8.** `drop:`/`miss:` written `N / W` refuses `N` more than `W`, with the
  map form's message.
- **D9.** The `satisfiability` rule reads `if:`/`unless:` with
  `cond::evaluate`'s parser (`cond::parse`, `cond::Cond`): `a or b and c`
  is `a or (b and c)`, no spaces are needed around `==`/`!=`, and
  parentheses read. It used to read `(a or b) and c`.

## v0.3.37 - 2026-12-10

The first conformance fixes of `docs/design/contract-semantics.md`'s register,
and the split of a target's facts out of the contract (section 7, decision
4). GRAMMAR_VERSION 0.3.37; workspace version 0.21.0 (API: `PlatformFile`
gains `measured`, `DropContract` gains `max` and `window`, the `links` rule
is the function `judge_links_on_target`).

- **One computation of each consequence (K4, K10).** `types::consequence`
  holds the topic-rate derivation (`derive_topic_rates` over a `RateGraph`)
  and the sampling cost (`sampling_cost_ms`, one period plus the timer's
  release jitter). `derive`'s sampling cost now adds the jitter the model
  carries, as the resolver's did. The per-manifest rules `sync-feasibility`,
  `rate-hierarchy`, `drop-sanity` and `queue-drain-rate` read the rate the
  manifest derives from its timers; a written `rate` is read only where
  nothing derives one (`effective_topic_rate`).
- **`measured:` in the platform file (K11, K12).** Link transport, timer
  release jitter, path response and data age, as observed on that target
  (`types::measured::Measured`). A contract's `source: { measured: { ... } }`
  on any bound, and a timer's `jitter`, are `deprecated-spelling`; `migrate`
  reports each (`contract-measured`) with the platform-file entry to write.
- **Links judged per target.** `link-unsourced` (no measurement on this
  target: unverified) and the new `link-measured-exceeds` (fact against
  design) are emitted by `check::judge_links_on_target(manifest, target,
  measured)`; the per-manifest checker no longer judges links. A contract's
  deprecated observation still counts for one release.
- **The model carries `drop`'s window** (`DropContract::{max, window}`), so a
  run-time monitor can judge `drop: { max, in }` as a window bound;
  `max_drop_rate` stays for older readers.

## v0.3.36 - 2026-12-06

play_launch phase 107 at R+1 and R+2 in one release, by decision, as S3
did at v0.3.27. Every spelling phase 107 replaced (v0.3.31 to v0.3.35) is a
parse error naming its replacement and `play_launch migrate`, which still
rewrites each one it can write, and reports the platform-file entry for the
ones it cannot. play_launch 0.43.0 shipped v0.3.35 with every one of them
warned. GRAMMAR_VERSION 0.3.36; workspace version 0.20.0 (API:
`extension::bundled_deprecation` is `bundled_refusal`, and
`BUNDLED_RULE` is `bundled-extension-refused`). The model is unchanged.

- **Refused, each a `removed` field-table row:** `acknowledged:`
  (`deviations:`), a subscriber's `state:` (`sampled:`) and `on_violation:`
  (`fault_reaction:`), an input's top-level `min_interarrival`
  (`arrival_curve.min_interarrival`), a subscriber's or server's `budget`
  and `budget_period` (the platform file's
  `realization.nodes.<node>.reservations`), a timer's `param` and
  `period_param` (`rate: $(param <name>) Hz`, `period: $(param <name>) s`),
  `drop.max_count` and `miss.tolerate` (`max: N, in: W`),
  `miss.consecutive` (`max_consecutive`), `miss.action` (the platform
  file's `deadline_policy`), a hazard's `detection` (`fdti`),
  `independence[].not_sharing` (`coupling_factors`), a mode's `min_dwell`
  (`dwell: { min, max, param, source }`), `exit` and `advance`
  (`transitions: [{ to, guard: { holds } }]`) and `requires_lost`
  (`requires: [{ lost: <c> }]`), and in a contract
  `fault_reaction.mechanism` and `supervise.mechanism` / `early` /
  `resume` (the platform file's `realization:`). `DEPRECATED_IN` and
  `DEPRECATED_USES` are empty.
- **A bundled extension is refused.** A consumer that finds no file for a
  `use:` entry naming `vehicle.braking` refuses it with
  `extension::bundled_refusal` (rule `bundled-extension-refused`), naming
  `rlm/vehicle.braking.rlx` beside the contract. `extension::BUNDLED`
  stays as data (`migrate` reads its parameter keys); the `.rlx` file is
  unchanged, so `rlm.lock` hashes do not move.
- **Rule ids and paths.** The phase 107 renames (`ack-*` to `deviation-*`,
  `mode-exit-*` and `mode-advance-unwired` to `transition-*`, and the
  renamed keys in a deviation's `at:`) are `Stage::Refused`: an old id or
  path in `deviations:` matches nothing and is named for the consumer's
  `deviation-renamed` error.
- **Schedule.** `rule_names::PUBLISHED` gains `0.3.35`, the tag
  play_launch 0.43.0 pins.
- **Kept:** the idle parse helpers (`spelled_key`, `note_spelling`,
  `note_deprecated`) for the next rename; the extension derive target
  `hazard.detection`, read as `hazard.fdti` (the reference extensions are
  pinned by hash); every `migrate` rewrite.
- **Fixed:** an unknown or refused key of a service server is reported at
  `nodes.<n>.srv.<e>.<key>` (it named `nodes.<n>.<key>`); a mode with no
  `dwell:` no longer reads one; `state-consistency` and `causal-dag` name
  `sampled: true`; `drop-sanity` suggests `max: 0, in: N`.

## v0.3.35 - 2026-12-06

play_launch phase 107, a home for one input's reservation. A subscriber's
or service server's `budget` + `budget_period` (a server of budget Q per
period P for that one callback) has been deprecated in the contract since
v0.3.31, pointing at the platform file's `overrides.<node>.budget`. That
key reserves the whole node and has no period, so moving a per-callback
server there changed what an image records (the safety island's
`mrm_handler` served `operation_mode_state` at 2 ms per 100 ms). The
platform file now states it per input. GRAMMAR_VERSION 0.3.35; workspace
version 0.19.0 (API: `realization::ReservationRealization`,
`NodeRealization::reservations`).

- **`realization.nodes.<node>.reservations.<sub|srv>.<endpoint>: { budget,
  period }`** in a platform file of any target: both durations with a unit,
  each > 0, budget <= period; a key without a kind is refused.
  `Manifest::apply_realization` folds it into the input's `budget` and
  `budget_period`, so the model's `budget_ms`/`budget_period_ms` carry it
  and nothing that reads the model changes. The platform file's value wins
  over the contract's (`Overridden`); an entry for an input the contract
  does not declare, or for a kind that is not an input (`pub.<e>`), is
  `Unusable`; one for a node no manifest has is left to
  `Realization::unmatched`.
- **The deprecation note** on the contract's `budget`/`budget_period` now
  names `realization.nodes.<node>.reservations.sub.<endpoint>` (or
  `.srv.`), not `overrides.<node>.budget`.
- **`migrate`** (`contract-reservation`): still report-only, now once per
  input rather than once per key, with the exact platform-file entry to
  paste.

## v0.3.34 - 2026-12-05

play_launch phase 107, stage C, at release R: how a target realizes a
contract moves to that target's platform file, beside `supervision: {
tick, switch }` (which moved there in v0.3.22). A contract states what the
code does and what it must achieve; which mechanism detects a fault, how a
run-time monitor is tuned and what an executor does on a deadline miss are
how a realizer runs the system, and two realizers (Linux and an RTOS) make
those choices differently for one contract. Every moved key reads this
release with a `deprecated-spelling` note naming its platform-file key;
nothing is refused. The model is unchanged: its fields are filled from
whichever source states the value. GRAMMAR_VERSION 0.3.34; workspace
version 0.18.0 (API: `realization` module, `Realized`,
`Supervision::mechanism_from`, `OnViolation::mechanism_from`,
`MissSpec::action_from`, `PlatformFile::realization`,
`parse::parse_realization_str`).

- **`realization:` in a platform file**, of any target:
  `nodes.<node>.fault_reaction.<subscriber>.mechanism`,
  `nodes.<node>.supervise.<bound path below the node>: { mechanism, early,
  resume }`, `nodes.<node>.deadline_policy.<path>`, and
  `event_chains.<chain>.{ supervise, deadline_policy }`. A node is keyed
  by its FQN or its contract key, the `overrides:` vocabulary; a supervised
  bound by its contract path below the node (`paths.brake.max_latency`,
  `paths.brake.safe_state.settle`), the path `Manifest::bounds` names.
  `early` and `resume` are read by the contract grammar's own rules
  (`parse_realization_str`), so one value is refused alike in both places.
  `deadline_policy` is nano-ros's `ResolvedTask.deadline_policy` word, and
  the input play_launch's `SCHED_FLAG_DL_OVERRUN` was waiting for.
- **Deprecated in the contract**: `fault_reaction.mechanism`,
  `supervise.mechanism`, `supervise.early`, `supervise.resume` and
  `miss.action`. A supervision's `mechanism` is no longer required: a
  contract that leaves it to the platform file parses, with a placeholder
  marked `Realized::Unstated`. A supervision's `reaction`/`enters` and
  `observes` stay in the contract: what a miss starts and what shows the
  safe state reached are statements about the system.
- **`Manifest::apply_realization(&realization, &fqn_of)`** is the one call
  a consumer makes per manifest, before any rule reads a mechanism: the
  platform file's value wins, a contract's is kept where the platform file
  states none, and the `RealizationReport` lists `Unstated` supervisions,
  `Overridden` contract values, `Unusable` entries (a bound the contract
  does not supervise; `early` on a bound that is not a settle) and the
  entries matched, so `Realization::unmatched` over a launch tree names
  the entries nothing used. An entry keyed by a node's FQN is applied after
  its bare key's, so the FQN's wins.
- **`migrate`**: `contract-realization` reports each moved key with the
  platform-file entry to write, and writes nothing: `migrate` rewrites one
  contract, and the contract does not say which target's platform file the
  entry belongs in.

## v0.3.33 - 2026-12-05

play_launch phase 107, stage D with renames N7 to N9, at release R:
a mode's ways out are guarded transitions (statecharts, Harel 1987), its
dwell is one map, and a loss it needs is an item of `requires:`. Every old
spelling reads this release with a `deprecated-spelling` note naming its
replacement, and `migrate` rewrites it; nothing is refused. The new
spelling is sugar: it parses into the same `ModeDecl` (`min_dwell`,
`dwell_max`, `exit`, `advance`, `requires_lost`), so the model, play_launch's
readers and nano-ros are unchanged. GRAMMAR_VERSION 0.3.33; workspace
version 0.17.0 (API: `Context::{Dwell, Transition, Guard, RequiresItem}`,
`Form::Dwell`; the bound key is `dwell`).

- **`dwell: { min, max, param, source }`** replaces `min_dwell:` (a
  duration, `{ duration, param, source }`, or `{ duration: { min, max },
  param, source }`). `min` is required; `max` defaults to `min`. A bare
  duration under `dwell:` is refused (write `{ min: <d> }`), and writing
  both spellings is an error. `Manifest::bounds` names it
  `modes.<m>.dwell`; `bound_key(Context::Mode, "min_dwell")` still finds
  the row (`OLD_BOUND_SPELLINGS`). `migrate`: `min-dwell-dwell`, keeping
  each value's text.
- **`transitions: [{ to, guard: { holds } }]`** replaces `exit: { holds,
  to }` and `advance: { holds }`. A transition whose `to` is the level's
  next level in the file's `fallback:` lists is the old advance (leave the
  dwell early); any other is the old exit. Refused: a guard on `lost`
  (what a loss does is `fallback:`), a transition on a level without a
  dwell, two transitions of one kind (or one beside the old key of that
  kind), and a transition to a level that is the next level of two
  different ones in two sequences, which cannot say which kind it is.
  `migrate`: `exit-advance-transitions`, which names an advance's `to`
  from the file's `fallback:` lists, and leaves for a hand edit an advance
  whose next level is not one name there and an exit that names the next
  level (a transition to it would read as an advance).
- **`requires: [..., { lost: <c> }]`** replaces `requires_lost: [<c>]`.
  `migrate`: `requires-lost-requires`, into an existing flow list or a
  name, or as a new `requires:`; a block list is left for a hand edit.
- **Rule ids** (`RENAMED_RULES`, `Accepted`): `mode-exit-target` ->
  `transition-target`; `mode-exit-unwired` and `mode-advance-unwired` ->
  `transition-unwired`. The consumer emits them. Key renames for
  `deviations` paths (`RENAMED_KEYS`): `min_dwell` -> `dwell`, `exit` and
  `advance` -> `transitions`, `requires_lost` -> `requires`.
  `current_path` now follows a key renamed twice (`window` -> `min_dwell`
  -> `dwell`).
- **N9 prose.** "budget" in the sense of a time limit is "bound" in the
  field table and `launch-manifest.md` (the map form is `<bound> (map
  form)`); the reservation's `budget` and the rule ids keep the word.
- `modes.<m>.within` is unchanged: it is a deadline on reaching the level,
  not a dwell.

## v0.3.32 - 2026-12-05

play_launch phase 107, stage B and renames N1-N6, at release R: one place
for an input's arrival curve, one weakly-hard shape for a drop and a miss,
and the words the standards define. Every old spelling reads this release
with a `deprecated-spelling` note naming its replacement, and `migrate`
rewrites it; nothing is refused. Contract keys only: the model and the
Rust field names are unchanged (`EndpointProps::state`,
`EndpointProps::on_violation`, `HazardDecl::detection`, `DropSpec::max_count`,
`MissSpec::{tolerate, consecutive}`, `IndependenceDecl::not_sharing`,
`Manifest::acknowledged`). GRAMMAR_VERSION 0.3.32; workspace version 0.16.0
(API: `bound::OLD_BOUND_SPELLINGS`; `Manifest::bounds` names the new keys;
`rlx::typeck::RENAMED_DERIVE_TARGETS` and `current_derive_target`).

- **B. An input's arrival curve holds its `min_interarrival`.**
  `arrival_curve:` is the token bucket `{ rate, burst }`, the sporadic bound
  `{ min_interarrival }`, or both (network calculus; the sporadic task
  model's T_min). A server takes `arrival_curve: { min_interarrival }`
  only. `min_interarrival` on the endpoint itself is deprecated
  (`migrate`: `min-interarrival-arrival-curve`, which creates the map or
  adds to an existing one). The model is identical.
- **N1. One weakly-hard shape.** `drop:` and `miss:` are both `{ max, in,
  max_consecutive }`: at most `max` in any `in` consecutive, at most
  `max_consecutive` in a row (Bernat, Burns and Llamosí 2001). `max_count:
  "N / W"` and `tolerate: "N / W"` are deprecated for `max: N, in: W`, and a
  miss's `consecutive:` for `max_consecutive:` (`weakly-hard-shape`). The
  shorthand `drop: "N / W"` stays. The new form refuses `in: 0` and a `max`
  above its `in`. Bound paths: `drop.max`, `miss.max`,
  `miss.max_consecutive`.
- **N2. `hazards.<h>.detection` is `fdti`** (ISO 26262-1:2018, the fault
  detection time interval, beside `ftti`; `detection-fdti`). An extension
  may derive `hazard.fdti`; `hazard.detection` is the same target and still
  accepted (`RENAMED_DERIVE_TARGETS`), so no reference `.rlx` file changed
  (their hashes are pinned). `eval_derive`, `Env::reads` and the prover
  find a derive by either name.
- **N3. `acknowledged:` is `deviations:`** (MISRA Compliance:2020, the
  deviation record; `acknowledged-deviations`). The consumer's rule ids
  about the list are renamed in `RENAMED_RULES` at `Accepted`:
  `ack-error` -> `deviation-error`, `ack-stale` -> `deviation-stale`,
  `ack-renamed` -> `deviation-renamed`; `rule-id-renamed` rewrites them in
  either list.
- **N4. `independence[].not_sharing` is `coupling_factors`** (ISO 26262-9,
  dependent failure analysis; `not-sharing-coupling-factors`).
- **N5. `on_violation:` is `fault_reaction:`** (ISO 26262-1, fault reaction;
  `on-violation-fault-reaction`). `Context::OnViolation` prints as
  `fault_reaction`; the bound path is `...fault_reaction.within`.
- **N6. A subscriber's `state: true` is `sampled: true`** (cause-effect
  chain analysis: register, last-is-best communication; `state-sampled`).
- `RENAMED_KEYS` carries every key rename at `Accepted`, so an entry's
  `at:` written with an old key still matches and `SpanIndex` finds the
  line under the new path. Two new section forms: `@<key>` (directly under
  `<key>`, any depth: `drop.max_count`) and `~<key>` (under an entry of
  `<key>`, any depth: `sub.<e>.state`).
- `bound::bound_key` (and so `spelled`) still finds a bound row by an old
  spelling (`OLD_BOUND_SPELLINGS`), so a consumer that builds a contract in
  code keeps compiling.

## v0.3.31 - 2026-12-05

play_launch phase 107, stages A and E, at release R: what is not the
contract's leaves it, and the grammar says which keys are the safety
layer. Every old spelling reads this release with a `deprecated-spelling`
note naming its replacement; nothing is refused. GRAMMAR_VERSION 0.3.31;
workspace version 0.15.0 (API: `Field::layer` and the type `Layer`,
`DeprecatedSpelling::note`, `extension::bundled_deprecation` and
`BUNDLED_RULE`, `profile::reference_named`; `integrity::DEFAULT_INTEGRITY_LEVELS`
removed). The model is unchanged.

- **A contract states no reservation (A1).** A subscriber's or a server's
  `budget` and `budget_period` are a server's (Q, P): how a realizer runs
  the callback, which is the target's platform file's (`overrides.<node>:
  { budget }` beside `reservations:`). Deprecated rows; the parser notes
  each with the reason, and the model still carries them this release
  (nano-ros reads `SubContract::budget_ms`/`budget_period_ms`). `migrate`
  reports each (`contract-reservation`) and writes nothing: the contract
  does not say which target's platform file.
- **No integrity scale in the core (A2).** `DEFAULT_INTEGRITY_LEVELS` is
  gone, and the format reference no longer prints an ASIL table as core
  grammar: ISO 26262's scale and map are the `iso26262` profile's
  (`profile::reference_named("iso26262")`), as every other standard's is
  its profile's. A contract with hazards already names its profile in
  `use:`.
- **The bundled `vehicle.braking` is deprecated (A3).** It stays in
  `extension::BUNDLED` this release, unedited (every `rlm.lock` pins its
  hash). A consumer that resolves a `use:` entry from the bundle, with no
  file beside the contract or in an `rlm_extensions` package, warns
  `deprecated-bundled-extension` with `extension::bundled_deprecation`,
  which names how to ship the file. Tracked in `DEPRECATED_USES`.
- **A timer reads its parameter once (A4).** `trigger.timer.period`
  (a duration, or `$(param <p>) s`) is the same timer at `1 / period`, one
  of `rate` and `period`. `param` and `period_param` are deprecated: write
  `rate: $(param <p>) Hz` or `period: $(param <p>) s`, which `migrate`
  (`timer-param-read`) writes. The read form binds nothing: the rate IS
  the parameter's value, so `timer-param`'s agreement holds by
  construction. The written number is dropped, so a node the launch tree
  does not start, or a parameter no launch source sets, is
  `param-node-unknown`/`param-unset` where the old form reported
  `timer-param` or nothing.
- **The layer column (E).** Every field-table row is `core` or `safety`,
  printed in the format reference. Safety: hazards, capabilities, modes,
  independence, a subscriber's `on_violation`, a path's `safe_state`, a
  bound's `supervise`, and every key under them (`Context::layer`; a test
  pins the safety rows of the mixed contexts).
- `DeprecatedSpelling` gains `note`: the sentence a consumer prints after
  the replacement when a key moves or is written another way rather than
  renamed.

## v0.3.30 - 2026-12-03

A process's `output` reaches the model (play_launch issue #0112).
GRAMMAR_VERSION 0.3.30; workspace version 0.14.0 (API: a field added to
`NodeInstance`). The contract grammar is unchanged.

- **`NodeInstance::output`**: launch's `output` for a node, container or
  raw executable, as written after substitution (`log`, `screen`, `both`,
  `own_log`, `full`). `None` is launch's default, `log`: stderr to the
  screen, both streams to the log. `OVERRIDE_LAUNCH_PROCESS_OUTPUT` is a
  run-time override, so the realizer applies it, not the producer. A
  composable node has none; its output is its container's.
- Additive (`serde(default)`, omitted when `None`), so an older model reads
  unchanged and re-emits byte-identical; an older reader drops it, which is
  the behaviour it had.

## v0.3.29 - 2026-11-17

How a process ends reaches the model (play_launch issues #0084 and
#0090). GRAMMAR_VERSION 0.3.29; workspace version 0.13.0 (API: fields
added to `NodeInstance`, and the type `ExitCodes`). The contract grammar
is unchanged.

- **`NodeInstance::sigterm_timeout`, `NodeInstance::sigkill_timeout`**:
  launch's per-action shutdown timeouts in seconds (the action's own, else
  the launch configuration of the same name), from the shutdown's SIGINT
  to a SIGTERM and from that to a SIGKILL. `None` is launch's 5.
- **`NodeInstance::shutdown_on_exit_codes`** and the type **`ExitCodes`**:
  the exit codes on which a process's exit ends the launch, from an
  `on_exit` (or `OnProcessExit` handler) that is a function of the exit
  event and the producer evaluated for every code. A code is launch's
  `returncode`: the status, or `-N` for signal N. Written as a plain map,
  `only: [...]` or `except: [...]`, whichever is shorter (an untagged
  enum: serde_yaml writes a tagged one as a YAML tag, which
  `yaml.safe_load` refuses). `on_exit: shutdown` is every code and wins.
- All three are additive (`serde(default)`), so an older model reads
  unchanged; an older reader drops them, which is the behaviour it had.

## v0.3.28 - 2026-11-17

What a process starts in and under reaches the model (play_launch issues
#0085 and #27). GRAMMAR_VERSION 0.3.28; workspace version 0.12.0 (API:
fields added to `NodeInstance`). The contract grammar is unchanged.

- **`NodeInstance::env_unset`**: the variables the process starts without
  (`<unset_env>`, `UnsetEnvironmentVariable`), inherited ones included,
  in effect where the node was declared.
- **`NodeInstance::launch_prefix`**: `launch-prefix` / `prefix=`, the
  command line the process runs under, as written after substitution; the
  realizer splits it as a shell would and prepends it, also when it
  replaces the process's executable.
- **`NodeInstance::cwd`**: the working directory the process starts in.
- All three are additive (`serde(default)`), so an older model reads
  unchanged; a reader before v0.3.28 drops them, which is the behaviour it
  had.
- `rule_names::PUBLISHED` gains v0.3.27 (play_launch 0.36.0).

## v0.3.27 - 2026-11-16

The S3 old spellings are refused (play_launch phase 104 S3, R+1 and R+2 in
one release, by decision). GRAMMAR_VERSION 0.3.27; model schema 6;
workspace version 0.11.0 (API: fields and types removed).

- **Every S3 old spelling is a parse error** naming its replacement and
  `play_launch migrate <contract> --write`, which still rewrites each: a
  manifest-level `functions:` (`capabilities:`), a hazard's `enters:`
  (`leaves:`), a manifest-level `paths:` and a mode override's `paths.`
  target (`event_chains:`), `min_rate_hz`/`max_rate_hz`/`rate_hz` and an
  override target ending `_hz` (`min_rate`/`max_rate`/`rate` with a unit),
  a contract's `supervision:` (the platform file's), `policy:` (the
  checker's `--deny <rule>`), `integrity_levels:` (`use:` of a profile),
  `max_transport` written on any endpoint or on a service (a link the
  endpoint names), `observes:` as a string (`{ input }`) and `early.drop`
  (`early.decrease`). Each old key is a `removed` row of the field table;
  `DEPRECATED_IN` and `DEPRECATED_USES` are empty.
- **Removed from the API:** `Manifest::policy`, `Manifest::supervision`,
  `Manifest::integrity_levels`, `Policy`, `PolicySeverity`,
  `ServiceDecl::max_transport`, the field-table contexts `Policy` and
  `Supervision`, and the service's `max_transport` bound key.
  `SupervisionPlatform` stays: the platform file reads it.
  `EndpointProps::max_transport` stays, filled only from a link
  (`transport::apply_links`, for a subscriber and a client).
- **The S3 renames are `Retired`** in `rule_names`: `enters-unknown-mode`
  and `enters-not-removed` in `acknowledged:` match nothing (`ack-stale`),
  and so does a path through `functions`, `enters`, a manifest-level
  `paths` or a `_hz` rate key. `migrate` maps every one.
- **Model schema 6:** `Contracts::scope_paths` is `event_chains` and
  `OverrideTable::ScopePaths` is `EventChains`; the old names are read
  through serde aliases, for good. `EarlyCheckContract::drop_mps` is gone:
  `SystemModel::from_yaml_str` reads a model's `drop_mps` as the decrease
  when it states none. A reader before v0.3.27 refuses a schema-6 model.
- **Fixed:** a refused or unknown key of a timer is reported at
  `...trigger.timer.<key>`, and one of a service or an action at
  `services.<name>.<key>` / `actions.<name>.<key>`; both used to name a
  path that does not exist.
- `check_terms.py` lists the S3 old words as retired.

## v0.3.26 - 2026-11-16

QoS enum values are checked (play_launch issue #0083). GRAMMAR_VERSION
0.3.26.

- **A QoS enum value outside its ROS 2 set is a parse error** naming the
  key, the value and the set: `reliability` (`reliable`, `best_effort`,
  `system_default`, `best_available`), `durability` (`volatile`,
  `transient_local`, `system_default`, `best_available`), `history`
  (`keep_last`, `keep_all`, `system_default`), `liveliness` (`automatic`,
  `manual_by_topic`, `system_default`, `best_available`). Any string used to
  parse, so a typo (`transient-local`) reached the match. `system_default`
  and `best_available`, which `qos-compat` refused, are values.
- **`$(var <arg>)` in a QoS enum is evaluated.** The value may be exactly
  `$(var <arg>)` naming an arg of `args:`; the parser refuses an undeclared
  arg, a `type: bool` arg, and a `choices:` entry outside the set, so every
  launch configuration is checked at parse time. `substitute_manifest` now
  substitutes the QoS enum fields (topic and endpoint blocks; it skipped
  them, so the reference reached the match as the literal) and refuses a
  free-string arg that evaluates outside the set
  (`SubstError::InvalidQosValue`, with `SubstError::path()`). Any other
  reference (`$(param ...)`, `$(var x @n)`) is refused.
- **The match refuses what it does not know.** `qos-match` takes
  `qos::compatible`: an unknown value is an error, never compatible (the
  table ended in `_ => true`); `best_available` matches; `system_default`
  on either side is the RMW's value and draws a warning that the pair is
  not checked. `qos-compat` names the allowed set, and warns on a
  `$(var ...)` read without a launch scope.
- **API:** new module `qos` (`QosField`, the value sets, `classify`,
  `compatible`, `Match`); `SubstError::InvalidQosValue`. Workspace version
  0.10.0.

## v0.3.25 - 2026-11-15

S3, T4's last relocation: a supervised settle's observation and response
check say what is measured, so a realizer that does not run rlx can
enforce them without knowing the domain. GRAMMAR_VERSION 0.3.25.

- **`observes:` is a map**, `{ input, reached }`. `input` is the subscriber
  the safe state is seen on (what the string said); `reached` is a
  predicate in `when:`'s grammar that holds once the safe state is reached
  (`{ field: twist.twist.linear.x, le: 0.01 }`). Before it, "standstill" and
  the speed field were known only by convention, and the island transcribed
  them into its board configuration by hand. The string form reads for one
  release as `{ input }`; `migrate` writes the map (`observes-map`).
- **`early.decrease`** replaces `early.drop`: the least the observed field
  (`reached.field`) decreases by `within`, a quantity with its unit in any
  dimension (`0.25 m/s`, `5 kPa`), through rlx's unit table (the private
  speed parser, which knew only `m/s` and `km/h`, is gone). `drop` reads for
  one release; `migrate` renames it (`early-decrease`). `EarlyCheck` carries
  `decrease_si`, `decrease_dim` and `decrease_text`, and `speed_mps()` for
  the speed case, which the static check compares with the extension's
  `derive settle.speed_lost`.
- **API:** `Supervision::observes` is `Option<Observes>`; `EarlyCheck`'s
  fields changed as above; `rlx::value::quantity_literal`. Workspace
  version 0.9.0.

## v0.3.24 - 2026-11-15

S3: T4's two free changes and T3's two relocations. GRAMMAR_VERSION 0.3.24.

- **A client names a link.** `nodes.<n>.cli.<e>.link: <name>` states the
  request leg's transport on a `links:` entry, as a subscriber's hop has
  since phase 97; writing `link` and `max_transport` both is refused. A
  client's own `max_transport:` and a service's `max_transport:` are
  deprecated: a transport is the hop of one endpoint (a service can be
  called in-process and across a network), stated once on a link with its
  source. Both still read for one release. `migrate`'s `max-transport-link`
  rewrite now also moves a client's value onto a link of its own
  (`<node>_<ep>`), and reports a service's value, whose clients may be in
  another contract. The response leg is still not modelled.
- **Deprecated: `integrity_levels:`.** A scale is a profile, named by
  `use:`, so one form remains: `use: { iso26262: "^1" }` for `[QM,
  ASIL_A..ASIL_D]`, `iec61508` for `[none, SIL_1..SIL_4]`, or a local
  profile file for another scale. The two forms derive the same criticality
  (both bundled profiles' maps are the thirds map an inline scale uses).
  New rewrite `integrity-levels-use`: an exact match becomes the profile's
  `use:` entry; another scale is reported.

- **Deprecated: `policy:`.** A rule's severity is project policy for the
  tool, not a fact or a requirement of the system, so it moves to the
  checker's command line: `check --deny <rule>` raises every finding of that
  rule to an error (play_launch), as clippy's `-D <lint>` keeps lint levels
  out of the source. No contract in the corpus writes `policy:`. It still
  reads for one release; a consumer reads `{ unsupervised_measured: error }`
  as `--deny` of `measured-unsupervised` and
  `supervised-executor-long-callback`, and warns.
- **Reworded: `settle.response`.** It was described as the vehicle's
  braking response, but it is a generic actuation delay (the final
  element's part of the safety function response time, IEC 62061 and ISO
  13849), added to a written settle as well as a derived one. Text only.

## v0.3.23 - 2026-11-15

No grammar change. play_launch 0.35.0 shipped v0.3.22, so it joins
`rule_names::PUBLISHED`. The workspace's Cargo version moves to 0.8.0 for
the API break of v0.3.19 to v0.3.22, which added public fields to structs a
consumer may build by literal (`EndpointProps::on_rejected_enters`,
`OnTimeout::enters`, `PlatformFile::supervision`) and should have moved it
then.

## v0.3.22 - 2026-11-15

The S3 relocation of `supervision` (decision 3). GRAMMAR_VERSION 0.3.22;
the model is unchanged.

### Changed

- **`supervision: { tick, switch }` is a platform fact**: a platform file
  of any target states it (`PlatformFile::supervision`), so one contract
  checked for a Linux and a Zephyr image takes each target's terms from
  that target's file. AADL puts these terms on the processor and AUTOSAR's
  `WdgMSupervisionCycle` is ECU configuration, not component description.
  A contract's root `supervision:` is deprecated: it still reads for one
  release where no platform file states the terms, and the consumer says
  so. A platform file's tick must be positive, its switch non-negative.
- **A deprecation's schedule counts published releases**
  (`rule_names::PUBLISHED`, `releases_between`), the grammar tags a
  published play_launch release shipped, not tags: an author meets a grammar
  through the release they install, and one release may ship several tags
  (S3's release R is v0.3.19 to v0.3.22). This answers play_launch phase 104
  S1's open question. A tag joins the list when a play_launch release that
  pins it is published.

## v0.3.21 - 2026-11-15

The third S3 rename: a rate is a value with its unit. GRAMMAR_VERSION
0.3.21; the model and the Rust field names are unchanged (`*_rate_hz`, in
Hz).

### Changed

- **Rate keys lose their `_hz` and take a unit** (T6, decision 5):
  `min_rate: 100Hz` and `max_rate:` on an endpoint, a topic's `rate:`, a
  timer's `trigger.timer.rate:` (also `{ value: 10Hz, source }`) and an
  arrival curve's `rate:`. The value is read through rlx's unit table: `Hz`
  or `kHz`, with or without a space; a bare number is refused (`has no
  unit`), and so is a unit of another dimension (`10ms` names a period).
  `$(param x) Hz` reads as before. The old `_hz` keys read for one release,
  a number of Hz, with a `deprecated-spelling` note; both spellings at once
  is an error naming the new key. A timer keeps `rate` rather than taking
  a period: every other key is a rate, the checker sums rates, and the
  launch parameters contracts read are mostly rates.
- Bound keys and budget sources say `min_rate`, `max_rate` and
  `...trigger.timer.rate`. An `acknowledged:` path, or a mode override's
  target, through an old `_hz` key still matches this release; an override
  value under a new key is written with its unit and carried in Hz.
- A key suggestion names the current key, never a deprecated spelling.

### Added

- `migrate`: `rate-units` rewrites each old rate key and its number
  (`min_rate_hz: 10` becomes `min_rate: 10Hz`, in a timer's map form and
  in a mode's `overrides:` too); a reference keeps its text.

## v0.3.20 - 2026-11-15

The second S3 rename: an end-to-end requirement is an event chain.
GRAMMAR_VERSION 0.3.20; the model is unchanged (it still says
`scope_paths`, renamed at the next schema bump, read backward-compatibly).

### Changed

- **A manifest level's `paths:` is `event_chains:`** (decision 4; reopens
  `standard-names.md` S5). `paths` meant two things: a node's internal
  path, which keeps the word, and an end-to-end requirement, which the
  docs, the rule ids (`chain-latency`) and AUTOSAR TIMEX
  (`TimingDescriptionEventChain`) call an event chain. A mode's
  `overrides:` names one under `event_chains.` too; `paths.` there is read
  and its targets carried as `event_chains.<c>.<key>`.
- Every dotted path of a root event chain, in `Manifest::bounds`,
  `budget_sources`, the check rules' diagnostics and override targets, is
  `event_chains.<c>...`. An `acknowledged:` path through `paths.` still
  matches this release (`rule_names::RENAMED_KEYS`).

### Added

- `migrate`: `paths-event-chains` (every manifest level, and the top of a
  mode's `overrides:`). The older rewrites read either key.

## v0.3.19 - 2026-11-15

The first S3 rename (play_launch phase 104, `docs/design/grammar-revision/`
README, "S3 decisions"): one key per meaning. Release R for each rename:
the old spelling reads with `deprecated-spelling`, is refused at R+1, and
`play_launch migrate` rewrites it. GRAMMAR_VERSION 0.3.19; the model and the
Rust field names are unchanged (`Manifest::functions`, `HazardDecl::enters`),
so nano-ros pays a tag bump only.

### Changed

- **`functions:` is `capabilities:`** (decision 2). What a mode `requires`
  and a fault removes is a capability, the automated-driving literature's
  word (capability monitoring); IEC 61508's "safety function" is
  detect-and-react, which this key is not. `capabilities.<c>` takes the same
  three shapes, `m`, `of` and `when`.
- **A hazard's `enters:` is `leaves:`** (decision 1b). It names the mode the
  fault takes away, which the system leaves by that mode's `fallback:`
  sequence; `supervise.enters` names the level a miss enters, the opposite
  direction under the same word. The two rules named for the key follow:
  `leaves-unknown-mode` and `leaves-not-removed` (`enters-unknown-mode` and
  `enters-not-removed` in `acknowledged:` still match this release, through
  `rule_names::RENAMED_RULES`).
- **A client names a mode with `enters:`** (decisions 1 and 6):
  `on_timeout`, `on_timeout.then` and `on_rejected` take `{ enters: <mode> }`
  or `{ reaction: <event chain> }`, exactly one, as a hazard does. `reaction:`
  keeps ISO 26262's word for the behaviour from detection to the safe
  state, now naming a path or an event chain everywhere. A mode under a
  client's `reaction:` still reads; only the consumer can tell a mode from a
  chain, so it reports the old spelling (`field_table::DEPRECATED_USES`).
  `OnTimeout::enters` and `EndpointProps::on_rejected_enters` say which key
  was written.

### Added

- `Manifest::deprecated_spellings` again (removed in v0.3.9 with the last
  rename it carried): every old key the parser read, by dotted path, for
  the consumer's one `deprecated-spelling` loop. Not serialized.
- `migrate`: `functions-capabilities`, `hazard-enters-leaves` and
  `call-reaction-enters` (a client's `reaction:` naming a mode of the same
  manifest level). `hazard-reaction-enters` and `guard-all-of-function`
  write the new spellings.
- `rule_names::RENAMED_KEYS`: `functions` and `hazards.<h>.enters`, so an
  `acknowledged:` path through the old key matches this release.

## v0.3.18 - 2026-11-14

The fallback-sequence grammar of milestone M1g, and the fixes of #9 and
#10. GRAMMAR_VERSION 0.3.18; the model stays schema 5.

### Added

The fallback-sequence grammar of milestone M1g (#3 to #7), driven by the
L4 safety island's behaviour ladder. Every key is additive: the model stays
schema 5, and a model written before reads with the new fields absent. The
normative statement of which levels a hazard runs and which of their rows
are judged is `launch-manifest.md`, "Which levels a hazard runs, and which
rows are judged"; its arithmetic is the new
`ros_launch_manifest_derive::levels` (`skip`, `judgements`, `binding`), so
the two realizers agree on the verdict and on the binding row.

- **A dwell as a range** (#3): `modes.<m>.min_dwell: { duration: { min,
  max }, param, source }`. `min` is the least time promised (the bound's
  value, `ModeDecl::dwell_min_ms`); `max` is the longest the level lasts
  while available and what every level below is charged
  (`ModeDecl::dwell_max`, `ModeDecl::dwell_charged_ms`; the model's
  `DwellContract.max_ms`, `DwellContract::charged_ms`). The parameter's
  value must lie in the range (`dwell-param`). A reader that charges a
  dwell from the model must read `max_ms`: one built before this release
  charges `duration_ms`, the least time.
- **Leaving a dwell early, downward** (#3): `modes.<m>.advance: { holds:
  <function> }`, only on a dwelling level. It shortens the level and changes
  no charge. Rule text: `mode-advance-unwired`.
- **A level entered on a loss** (#4): `modes.<m>.requires_lost: [<function>,
  ...]`. The level is available only while at least one of them is lost;
  the walk skips it for a hazard whose fault removes none of them
  (`levels::skip`). Disjoint from `requires` (a parse error); not on the
  minimal risk condition (`requires-lost-at-mrc`).
- **`exit.to` a level above** (#5): an exit may re-enter a level above it
  in a fallback sequence that lists both; the level's dwell restarts, and a
  consumer adds no row for the re-entry. `mode-exit-target` is narrowed
  accordingly.
- **A level's own deadline** (#6): `modes.<m>.within: <duration> | {
  duration, source }`, a deadline bound. Every level a hazard runs has one
  row; a level without a dwell is judged against the hazard's `ftti` and
  its `within`, a dwelling level against its `within` only (`level-within`);
  the binding row is the judged pair with the largest share of its
  deadline. The model's `ModeContract.within_ms`.
- **Predicate values read from the launch tree** (#7): the constant of a
  `when:` (hazard or function) or of a mode's `commands` predicate may be
  `$(let <name>)`, `$(param ...)`, `$(var ...)` or an expression of them.
  Any dimension, evaluated to SI (`values::ANY`); a `$(param)`/`$(var)` may
  omit its unit there. Unknown without a launch tree, it parses to the new
  `PredicateValue::Read` and is never judged. A value relative to the
  field's past (its value at entry) stays out of the grammar.

### Fixed

- **`explicit-trigger` on a timer whose rate is an unevaluated reference**
  (#9). `trigger: { timer: { rate_hz: $(param rate) Hz } }` checked
  without a launch tree to read `rate` from used to report the path as
  having no trigger. It is an explicit timer trigger whose period is
  unknown: the parser keeps the reference in the new
  `PathDecl::timer_rate_unread` (the trigger itself stays `None`, so no
  rate is guessed), `explicit-trigger` stays quiet on it, and
  `queue-drain-rate`, the one in-crate rule that needs the period, reports
  an info saying the comparison was not made.

### Documentation

- **`enters-not-removed` (warning), rule text** (#10). A hazard's
  `enters:` must name a mode the hazard takes away: the functions its
  fault removes, a redundant group's `m` counted (a group of n members
  losing k is removed only when `n - k < m`), must include at least one
  the mode `requires`. Stated in `launch-manifest.md`,
  `contract-theory.md`, `contract-verification.md` and the format
  reference (`enters`, `functions.<f>.m`); play_launch implements it.

## v0.3.17 - 2026-11-14

Closes the grammar revision's S1 (play_launch phase 104). GRAMMAR_VERSION
0.3.17; the model stays schema 5.

### Removed

- **A `max_transport` written on a subscriber** is a parse error naming
  the link form and `migrate` (deprecated in v0.3.16, an info from
  v0.3.4). A subscriber's transport is its link's: `links.<l>: {
  max_transport }` and `sub.<ep>.link: <l>`. The `transport-inline` rule is
  gone, and `field_table::DEPRECATED_USES` is empty again. A client's
  `max_transport` (the request leg) is unchanged; `migrate`'s
  `max-transport-link` still rewrites the old form.

## v0.3.16 - 2026-11-14

The two remaining decisions of the grammar revision's S1 (play_launch phase
104; `docs/design/grammar-revision/T1.md` 1b and `T2.md`). GRAMMAR_VERSION
0.3.16. The model stays schema 5: a model written before still loads (the
removed field is dropped on read).

### Removed

- **`nodes.<n>.paths.<p>.tolerance`**: the stamp spread a fan-in path
  accepts is `sync.max_interval`, one quantity under one key. The key is
  refused naming `sync.max_interval`; `PathDecl.tolerance` and the model's
  `PathContract.tolerance_ms` (read by nothing) are gone. Without a `sync:`
  block no synchroniser waits, so the key bounded nothing; adding one
  turns the path's derived output rate from the SUM of its inputs into
  their MIN, so that choice is the author's: `migrate` folds the value
  into an existing `sync:` (absent `max_interval`, or the same one) and
  otherwise reports the path with both choices.

### Deprecated

- **A `max_transport` written on a subscriber** (`nodes.<n>.sub.<ep>`):
  name a link (`links.<l>: { max_transport }`, `sub.<ep>.link: <l>`). It
  was the info `transport-inline`, "legal for one release of overlap",
  from v0.3.4 and never scheduled; it is now a `deprecated-spelling`
  warning, refused at the next release. A transport is a platform fact,
  best effort and measured, and a link is where it is stated once with
  its source. A client's `max_transport` (the request leg) is unchanged.
- `field_table::DEPRECATED_USES`: deprecations no row can carry, because
  the key stays live in another use (this one: the `Endpoint` row serves
  clients too). The overdue test holds them to the schedule.

### Changed

- **`migrate`**: `max-transport-link` replaces
  `topic-max-transport-subscribers`. A topic's `max_transport` becomes one
  link, named after the topic, that each listed subscriber stating none
  names; a subscriber's own becomes a link `<node>_<ep>`. One step, not
  two through the deprecated inline form. `tolerance-sync` is new. The
  value is copied as written, so a migrated link without a `source:` is
  `link-unsourced` until a measurement is added.
- The `links` row no longer lists `monitor` (removed in v0.3.15).

## v0.3.15 - 2026-11-13

The removal release of the grammar revision (play_launch phase 104 S1) and
the specification half of the defects the review found (phase 103;
`docs/design/grammar-revision/`). GRAMMAR_VERSION 0.3.15. The model stays
schema 5: its additions are optional, and a model written before still
loads (removed fields are dropped on read).

### Removed

Each was deprecated at v0.1.59 or v0.1.60 with "removed in the next grammar
release" and stayed accepted for 33 releases. Each is now refused with a
message naming its replacement; `migrate` still rewrites every one.

- **`external_topics:`**: write `topics.<name>.external`. The type, its
  parser and the `dangling-entity` reading of it are gone.
- **`topics.<t>.max_transport`**: a transport is stated on the subscriber
  (`sub.<ep>.link` or its own `max_transport`). The model's
  `TopicContract.max_transport_ms` and `edge_transport_ms` are gone; a
  hop's transport is the subscriber's.
- **`paths.<p>.input`**: write `trigger: { input: [...] }`. The
  `inherited-rate` rule, which only reported a stale legacy list, is gone.
- **`modes.<m>.exit.on`**: write `holds:`. `ModeExit.spelled_on` is gone.
- **`links.<l>.monitor`**: parsed and read by nothing (phase 97 P5 was not
  adopted). `LinkMonitor` and the model's `LinkMonitorContract` are gone.
- A mode named in `hazards.<h>.reaction` is refused by the consumer (its
  field-table text says so); write `enters:`.

The rule-id renames refused since v0.3.9 (`fault-reaction-budget`,
`degradation-level-budget`, `budget-overflow`) and the key rename
`guards` -> `monitors` are retired: an old id in `acknowledged:` now reads
as `ack-stale`.

### Added

- **A schedule that enforces itself.** `rule_names::overdue` and
  `field_table::DEPRECATED_IN`: every deprecated row states its release,
  and a test fails once a deprecation, or a rename, sits at a stage past
  its schedule (one release per stage, plus one of slack).
- **`PredicateValueContract::Constant { value }`**: a message constant's
  value, filled by a producer that can read the `.msg` (`ConstantValue`).
  A run time compares the field with the value, never the name; `None`
  means it could not be resolved, and a consumer must say so.
- **`FaultKind::DEFAULT`** and `HazardDecl::classes` / `HazardContract::
  classes`: what an omitted `on:` means, stated once for every realizer:
  omission, late, loss, reported and overrun. A class added since v0.3.13,
  or later, counts only where it is named.
- `check-terms` scans the field table's live rows (a live row still listed
  `trigger: spontaneous`). `docs/key-inventory.md` is regenerated (it
  listed 16 island contracts; the tree has 1).

### Changed

- **`hazards.<h>.enters` is the mode the hazard takes away**, and its
  reaction is that mode's `fallback:` sequence, each level by its own
  `reaction:`; the named mode's own `reaction:` is not what the hazard
  runs. This is the meaning the checker always used; the field table now
  states it, beside `supervise.enters` (the level a miss enters).
- A rate key given a value with a unit (`rate_hz: 100Hz`) says the key's
  name carries the unit, instead of "remove the quotes"; a timer rate's
  error names `trigger.timer`.

## v0.3.14 - 2026-11-09

### Added

- **`mobile.protective_stop`**, a reference extension (play_launch phase
  100 F5, `docs/design/safety-functions.md` S4): a protective field must
  cover `speed * reaction_total + speed^2 / (2 decel) + margin`. Every
  worst case is proved. Illustrative, as the other references are; section
  8 of `docs/design/extension-examples.md`. Not bundled: a contract ships a
  copy in its package's `rlm/` directory, so no grammar or model change.

### Fixed

- **A topic declared with only a type is kept.** `filter_manifest`
  removed every topic left with no endpoints after conditional cleanup,
  including one that never had any: `topics.<t>: { type: ... }`, which
  gives the type of a topic the consumer derives from the launch tree
  (play_launch phase 102 E3: Autoware's `/planning/scenario_planning/
  max_velocity`, whose `commands` predicate then read as untyped). Only a
  topic the cleanup emptied is removed now.

## v0.3.13 - 2026-11-09

The contract safety model's grammar (play_launch phases 100 to 102 M1;
`docs/design/safety-functions.md`, `docs/design/fault-tolerance.md`).
GRAMMAR_VERSION 0.3.13. Every key is additive, so the model stays schema 5.

### Added

- **`modes.<m>.commands`**: `{ <topic>: [<predicate>, ...] }`, what a level
  commands while it is active, each predicate in the `when:` shape. Model:
  `ModeContract.commands`. A topic named here is a final element; its
  arbiter, the invariant and silence are derived by the consumer.
- **`hazards.<h>.requirement`**: `{ id, source }`, the hazard analysis's
  requirement the hazard implements. Model: `HazardContract.requirement`.
- **`functions.<f>.m`**: a redundant group's count (MooN), only beside
  `all_of`, from 1 to the member count. Model: `FunctionContract.m`.
- **`independence:`**: a list of `{ of, not_sharing }` over the deployment
  facts `process`, `container` and `cpus`. `host` is refused, naming why.
  Model: `Contracts.independence`.
- **`topics.<t>.external: { side, on_silence: { after } }`**: the map form
  of `external`, stating that an external consumer reaches its safe state
  after `after` of silence. Only with an external subscriber side. Model:
  `TopicContract.on_silence_after_ms`.
- **Fault classes `repetition`, `resequencing`, `insertion`** in every
  `on:` list. Model: `FaultKind`.

## v0.3.12 - 2026-11-05

Phase 98 M7 at R+2 (play_launch `docs/roadmap/phase-99-tier-rename.md`
T5): the old word is retired from user-facing text. GRAMMAR_VERSION 0.3.12;
no API change, so the workspace Cargo version stays 0.7.0.

### Added

- **`tier` in `scripts/check_terms.py`'s retired list** (`tier`/`tiers`,
  write `task`). TIER IV's packages (`tier4_*`) and the company's name
  ("TIER IV") are another word spelled the same and are left out by the
  pattern itself (no word boundary before a digit or `_`; a lookahead for
  ` IV`), not by excluding a file; the self-test injects the word into a
  Rust literal and a guide, and holds a `tier4_*` / "TIER IV" line as a
  negative control. `model/src/system_config.rs` (the removed rows and
  `migrate`) and `sched/src/platform.rs` (the v1 schema's refusal) name the
  old key to say where it went and are allowlisted; history (the CHANGELOG,
  `docs/design/`) is not scanned. Its first run moved two lines of
  `scheduling.md` to "task" and marked the four that name the old spelling.

### Kept

- The `system.toml` removed rows (`SYSTEM_TOML_REMOVED`), the model's
  `execution.tiers` rewrite and `migrate`'s two rewrites, for good.

## v0.3.11 - 2026-11-05

Phase 98 M7 at R+1 (play_launch `docs/roadmap/phase-99-tier-rename.md`
T4): the old spellings of the scheduling unit are refused, and the model
moves with them to schema 5. GRAMMAR_VERSION 0.3.11; the model's schema is
5. The renamed model field and the removed aliases are an API break, so
the workspace Cargo version moves to 0.7.0.

### Changed

- **`[tiers.*]` and `[[component]] group_tiers` are refused** by
  `parse_system_config`, each with its own message naming the key to write
  (`[tasks.<name>]`, `[[component]] group_tasks`), the tasks or components
  the file wrote under the old key, and `migrate` with its rewrite id. The
  rows are `system_config::SYSTEM_TOML_REMOVED`, the `system.toml`
  counterpart of the field table's `removed` rows, kept for good: the
  reader is lenient, so without them an old key would be ignored in
  silence. One negative test per row.
- **Model schema 5**: `Execution::tiers` is `Execution::tasks`, written
  `execution.tasks`. `SystemModel::from_yaml_str` rewrites a schema-4 (or
  older) model's `execution.tiers` on read, for good, before the legacy
  `_us` duration keys are read; a model carrying both keys is
  `ModelError::BothSpellings`. A test loads one system written as schema 4
  and as schema 5 to the same model (with a negative control).

### Removed

- The deprecated aliases of v0.3.10: `TierDef`, `TierPlatformSpec`,
  `ResolvedTier`, `ResolvedTierTable`, `DEFAULT_TIER` (sched and model),
  `ResolvedTaskTable::is_single_tier`, and `sched/tests/tier_aliases.rs`.
- `SystemConfigToml::tiers`, `ComponentBlock::group_tiers`,
  `SystemConfigToml::deprecated_spellings` and `SystemDeprecatedSpelling`:
  nothing reads the old keys any more, so nothing warns.

### Kept

- `migrate_system_toml_str` and its two rewrites (`tiers-tasks`,
  `group-tiers-group-tasks`), now comparing the task table and bindings on
  the raw TOML (the old text no longer parses as a config).
- `upgrade_legacy_duration_keys` (was `upgrade_legacy_tier_keys`).

## v0.3.10 - 2026-11-05

Phase 98 M7 at release R (play_launch `docs/roadmap/phase-99-tier-rename.md`
T1): the scheduling unit is a **task**, the word AUTOSAR OS, the RTOS APIs
and the periodic task model use for one set of scheduling parameters into
which several runnables are mapped. GRAMMAR_VERSION 0.3.10; the model's
schema stays 4. The renamed public fields and variants are an API break,
so the workspace Cargo version moves to 0.6.0.

### Changed

- **`system.toml` writes `[tasks.<name>]`** (and `[tasks.<name>.<target>]`)
  and **`[[component]] group_tasks`**. The old `[tiers.*]` and
  `group_tiers` read for this release: `parse_system_config` folds them into
  the new fields (`SystemConfigToml::tasks`, `ComponentBlock::group_tasks`;
  the old fields keep what the file wrote and are `#[deprecated]`), and
  `SystemConfigToml::deprecated_spellings` returns one
  `SystemDeprecatedSpelling` per old key, which `apply_to_launch` also adds
  to its diagnostics (`system config: deprecated-spelling: ...`, naming the
  new key, the tasks or components, and `migrate`). One name under both
  spellings is an error.
- **The sched types**: `TierDef` is `TaskDef`, `TierPlatformSpec`
  `TaskPlatformSpec`, `ResolvedTier` `ResolvedTask`, `ResolvedTierTable`
  `ResolvedTaskTable` (its field `tiers` is `tasks`), `DEFAULT_TIER`
  `DEFAULT_TASK` (value still `"default"`), `is_single_tier`
  `is_single_task`; `SchedError::UnknownTier` is `UnknownTask`,
  `NodeMatchedByMultipleTiers` `NodeMatchedByMultipleTasks`, and the
  variants' `tier` fields are `task`; `AssignRule.tier` is `task`;
  `BandViolation.tier` is `task`. Their messages say task.
- Docs: `scheduling.md` ("Task types"), `model-boundary.md`.

### Added

- **Deprecated aliases** for one release: `TierDef`, `TierPlatformSpec`,
  `ResolvedTier`, `ResolvedTierTable`, `DEFAULT_TIER` (sched root and their
  modules; `TierDef`/`TierPlatformSpec` also through `model`) and
  `ResolvedTaskTable::is_single_tier`, so a consumer can bump the tag before
  renaming (`sched/tests/tier_aliases.rs`). A field or a variant cannot be
  aliased: a consumer that names `ResolvedTierTable { tiers }`, a
  `SchedError` variant or `AssignRule.tier` moves with this tag.
- **`system_config::migrate_system_toml_str`** and `SYSTEM_TOML_REWRITES`
  (`tiers-tasks`, `group-tiers-group-tasks`): a textual edit of the table
  headers, top-level `tiers` keys and `[[component]]` `group_tiers` keys,
  returning the contract migrate's `Migration`. The result must read as the
  same task table and bindings or nothing is written; an old key written
  inline is reported in `skipped`.

### Not changed yet

- The model keeps `execution.tiers` (schema 4); schema 5 writes
  `execution.tasks` at R+1, which also refuses `[tiers.*]` and
  `group_tiers` and deletes the aliases. R+1 ships after a play_launch
  release carrying this tag is on PyPI and nano-ros has migrated its
  `system.toml` files (its phase 536 W1).

## v0.3.9 - 2026-11-05

Phase 98 N6 at R+1, the model's schema 4, and N5's R+2 step for S1-S5.
GRAMMAR_VERSION 0.3.9; the model's schema is 4. The renamed public fields
and types are an API break, so the workspace Cargo version moves to 0.5.0.

### Changed

- **The model takes the N6 words (schema 4).** `HazardContract.guards` is
  `monitors` (`GuardContract` is `MonitorContract`), `SubContract.ingress`
  is `arrival_curve` (`IngressContract` is `ArrivalCurve`),
  `PubContract.on_demand` is `aperiodic`, and the sched crate's
  `EffectiveTrigger::Spontaneous` is `Aperiodic` (`kind: aperiodic`). A
  model of schema 3 or older is read for good: the old field names and
  `kind: spontaneous` are read under the new ones, so a schema-3 model and
  a schema-4 model of the same system load to the same `SystemModel`
  (`a_schema_3_model_reads_as_the_same_schema_4_model`). A model written
  now carries only the new names, and an older reader refuses it by the
  version.
- **The contract types follow**: `HazardDecl.monitors` (`MonitorGroup`),
  `EndpointProps.aperiodic` and `arrival_curve` (`ArrivalCurveDecl`),
  `Trigger::Aperiodic` and the types crate's `EffectiveTrigger::Aperiodic`;
  the sched crate's `PlatformFile.mapper` is `priority_assignment`.

### Removed

- **The v0.3.7 old spellings are refused (R+1).** A hazard's `guards:`, a
  subscriber's `ingress:` and a publisher's `on_demand:` are `removed`
  rows whose messages name the new key and `migrate`; `trigger:
  spontaneous` is refused naming `trigger: aperiodic`; a platform file's
  `mapper:` is `PlatformError::RenamedMapper` naming `priority_assignment:`.
  `migrate` still rewrites the contract spellings. `Manifest::deprecated_spellings`,
  `DeprecatedSpelling` and `PlatformFile::spelled_mapper` are gone.
- **The v0.3.8 rule ids are refused (R+1).** `rule_names` now says where a
  rename is with `RenamedRule::stage` / `RenamedKey::stage` (a `Stage`:
  `Accepted`, `Refused`, `Retired`, replacing the `refused` flag):
  `fault-reaction-budget`, `degradation-level-budget`, `budget-overflow`
  and the `guards` path segment are `Refused`, so `accepted()` no longer
  maps them and the consumer reports them naming the new id.
- **The S1-S5 old ids are retired (R+2).** Their renames are `Retired`: the
  new `noticed()` / `noticed_path()` (what a consumer names in its refusal
  message) no longer map them, so an `acknowledged:` entry naming one reads
  as any id that matches nothing, `ack-stale`. `current()` and `migrate`
  still map them, for good. Their words were already in `check-terms`.
- **`check-terms`** lists the v0.3.7/v0.3.8 old rule ids, `on_demand` and
  `spontaneous`, and (in Markdown example blocks) the `guards:`,
  `ingress:`, `on_demand:` and `mapper:` keys, a release ahead of R+2.

## v0.3.8 - 2026-11-04

Phase 98 N6 M3, release R: "budget" in the sense of a time limit. GRAMMAR_VERSION
0.3.8; no key added or removed, the model's schema stays 3 and the
workspace Cargo version 0.4.0.

### Changed

- **Three rule ids take the time-limit words**: `fault-reaction-budget` is
  `fault-reaction-time` (detection plus reaction against the FTTI),
  `degradation-level-budget` is `degradation-level-time`, and
  `budget-overflow` (a child chain's bound over its ancestor's) is
  `latency-bound-overflow`. `budget` keeps its reservation sense, CPU time
  per server period. `rule_names::RENAMED_RULES` lists the three as
  accepted: an `acknowledged:` entry naming an old id still matches this
  release (the consumer warns), and `migrate`'s `rule-id-renamed` rewrites
  it. `ladder-rung-budget`, refused since v0.3.6, now names
  `degradation-level-time` directly.

## v0.3.7 - 2026-11-04

Phase 98 N6, release R for four of the imprecise names (play_launch
`docs/roadmap/phase-98-standard-names.md`, `docs/design/standard-names.md`
§3). GRAMMAR_VERSION 0.3.7; the model's schema stays 3 and the workspace
Cargo version 0.4.0. Each old spelling reads for this release with a
`deprecated-spelling` warning from the consumer, and is refused in the
next.

### Changed

- **`hazards.<h>.monitors`** (was `guards`, M2): the topics watched for a
  fault are its monitored signals; in formal methods a guard is a
  transition's condition. `rule_names::RENAMED_KEYS` maps
  `hazards.<h>.guards[i]` in an `acknowledged:` path, accepted this
  release.
- **`sub.<e>.arrival_curve`** (was `ingress`, M4): a token bucket bounding
  what arrives is network calculus's arrival curve.
- **`pub.<e>.aperiodic`** and **`trigger: aperiodic`** (were `on_demand`
  and `trigger: spontaneous`, M5): an activation with no period and no
  minimum separation is aperiodic in the periodic / sporadic / aperiodic
  task model. The `rate-hierarchy` messages say "aperiodic publisher".
- **A platform file's `priority_assignment:`** (was `mapper:`, M1): what it
  names is a priority assignment policy. `PlatformFile.spelled_mapper` says
  the old key was written; both keys is
  `PlatformError::BothPriorityAssignmentSpellings`, neither is
  `MissingPriorityAssignment`. The band errors name the new key.

### Added

- **`Manifest::deprecated_spellings`**: every old N6 spelling a file wrote,
  with its dotted path, collected on the root manifest (not serialized). A
  consumer warns per entry.
- **`migrate` rewrites** `guards-monitors`, `ingress-arrival-curve` and
  `aperiodic` (key and trigger value), at every manifest level, block and
  flow; a mapping writing both spellings is left for a hand edit.

### Not changed yet

- The model keeps its field names (`guards`, `ingress`, `on_demand`,
  `Spontaneous`, `execution.sched.mapper`) and the Rust types theirs:
  nano-ros reads them, so they move with its pull request.
- M3 (`budget` in the time-limit sense) followed in v0.3.8.

## v0.3.6 - 2026-11-04

Phase 98 N4 (play_launch `docs/roadmap/phase-98-standard-names.md`): the
spellings renamed in v0.3.3 are refused. GRAMMAR_VERSION 0.3.6; the
model's schema stays 3 and the workspace Cargo version 0.4.0.

### Changed

- **The old keys are parse errors naming the new key.** `severity_levels:`,
  a hazard's `severity:`, a mode's `window:` and a profile's
  `severity_scale:` were read with a `deprecated-spelling` warning in
  v0.3.3-v0.3.5; each is now a `removed` field-table row (or, for the
  profile key, its own refusal) whose message names `integrity_levels:`,
  `integrity:`, `min_dwell:` or `integrity_scale:` and
  `play_launch migrate <contract> --write`, which still rewrites them.
  The `spelled_*` fields that carried the warning are gone from
  `Manifest`, `HazardDecl`, `ModeDecl` and `Profile`.
- **`types::rule_names`** marks each rename `refused`, true for all
  eleven rule ids and three keys. `current()`/`current_path()` still map
  every old spelling (what `migrate` rewrites); the new
  `accepted()`/`accepted_path()` map only the renames still accepted,
  which is what a consumer matching `acknowledged:` entries reads, so an
  old id there matches nothing and the consumer reports it.

### Added

- **`scripts/check_terms.py`** (phase 98 N5), run by
  `types/tests/retired_terms.rs`: fails when a retired word (`rung`,
  `ladder`, `severity_levels`, `severity_scale`, `severity: ASIL_*`,
  "scope path", an old rule id) reaches `README.md`, `docs/*.md` or a
  string literal in a crate's `src/`, with a self-test that injects one
  word per scanned kind. History (`docs/design/`, the design issues, the
  CHANGELOG) and the files that map an old name to its new one are not
  scanned. Its first run moved four doc lines from "scope path" to "event
  chain" and the `launch-manifest.md` heading to "Cross-scope event
  chains".

### Kept

- `SystemModel::from_yaml_str` still rewrites a schema 1 or 2 model's old
  field names, the `removed` rows stay, and `migrate` keeps every rewrite.

## v0.3.5 - 2026-11-04

Links follow-up (play_launch phase 97). GRAMMAR_VERSION 0.3.5; no key
added or removed, the model's schema stays 3 and the workspace Cargo
version 0.4.0.

### Changed

- **No monitor holds a link.** The runtime link monitor (phase 97 P5) is
  not adopted, by user decision: a link's bound is measured and sourced,
  and `play_launch check --against <run>` holds it
  (`transport-exceeded`). `transport-inline` no longer says the number is
  "held by a monitor" and suggests `links.<name>: { max_transport }`.
  `links.<name>.monitor` stays in the grammar, documented as reserved,
  parsed and not read; the field table, `format-reference.md`,
  `launch-manifest.md` and `design/links.md` say so (L5 marked not
  adopted).
- **`chain-latency`'s per-manifest flat sum** documents where a consumer
  drops it: every chain it traces a route for, which play_launch 0.24.1
  extends to a reaction chain the nominal graph does not walk (judged on
  the reaction walk from the chain's inputs).

## v0.3.4 - 2026-11-03

play_launch phase 97, `docs/design/links.md`: links, a transport measured,
sourced and monitored. GRAMMAR_VERSION 0.3.4. Additive: the model's
schema stays 3 and the workspace Cargo version 0.4.0.

### Added

- **`links:`** (L1): `links.<name>: { max_transport, clock, monitor }` at
  a manifest's root, visible to its inline includes. `max_transport` is
  required, a bound with `source:`; `clock` is `synced` or `unsynced`
  (the default); `monitor` is `{ reaction: <path> }` or `{ enters:
  <mode> }`. Types `LinkDecl`, `LinkClock`, `LinkMonitor`,
  `Manifest.links`; field-table contexts `Link`, `LinkMonitor`.
- **`sub.<ep>.link: <name>`**: the link a subscriber's hop crosses. Its
  `max_transport` is put on the subscriber at parse
  (`types::transport::apply_links`), so every reader of transport reads
  it unchanged. Refused: an unknown name, `link` beside a written
  `max_transport`, `link` on a `pub:` or `cli:` endpoint. Only a
  subscriber names a link (phase 90 G3: a transport is the hop into one
  subscriber).
- **`source.measured.run`**: where a measured budget was observed, free
  text (`Measurement.run`).
- **Rules** `link-unsourced` (warning: a link whose bound states no
  `source:`) and `transport-inline` (info: a subscriber's own written
  `max_transport`, which a link would state once with its source).
- **Model**: `SubContract.link`, `Contracts.links` (`LinkContract`:
  the bound, `synced`, the source kind, the run, the monitor as
  `LinkMonitorContract`), all optional.

### Fixed

- **One transport precedence** (L2, play_launch #0042's last reader):
  `types::edge_transport_ms` (the subscriber's own value, else the
  topic's) is called by `derive`'s `TopicView::transport_ms` and by the
  per-manifest `chain-latency` flat sum, which read only the deprecated
  topic-level value and so summed no transport for a contract that
  states it per subscriber. `Manifest::topic_transport_ms` and
  `topic_edge_transports` give a manifest's per-hop and per-edge values.

## v0.3.3 - 2026-11-03

Phase 98 (play_launch), design issue 57, `docs/design/standard-names.md`:
the vocabulary takes the standards' words. GRAMMAR_VERSION 0.3.3. Every
renamed key keeps its old spelling for this release (a
`deprecated-spelling` warning naming the new key; `migrate` rewrites it);
the next release refuses it with a message naming the new key. A saved
model loads for good. The model's schema is 3. The renamed public fields
are an API break, so the workspace Cargo version moves to 0.4.0.

### Changed

- **`hazards.<h>.severity` is `integrity`, and `severity_levels` is
  `integrity_levels`** (N1). The value is an ASIL, SIL or DAL, which is an
  integrity level; ISO 26262's severity is the S0-S3 class an ASIL is
  derived from, so the old key named the wrong concept. Types:
  `HazardDecl.integrity` (+ `spelled_severity`),
  `Manifest.integrity_levels` (+ `spelled_severity_levels`); model
  `HazardContract.integrity`, `Contracts.integrity_levels`, read under the
  old names too (serde aliases). Module `types::severity` is
  `types::integrity` (`DEFAULT_INTEGRITY_LEVELS`),
  `Criticality::from_severity` is `from_integrity`. Rewrite
  `severity-integrity`.
- A profile's `severity_scale:` is `integrity_scale:` (the old key read for
  this release, `Profile.spelled_severity_scale`). The seven bundled
  profiles are 1.1.0 and require rlm >= 0.3.3: their files changed, so
  their sha256 did; an `rlm.lock` naming 1.0.0 reports drift until
  `check --update-lock`.
- **rung, ladder, floor and window are degradation level, fallback
  sequence, minimal risk condition and dwell** (S2-S4). A mode's
  `window:` is `min_dwell:` (`ModeDecl.min_dwell` + `spelled_window`;
  bound key `min_dwell`; rewrite `window-min-dwell`). The model's
  `HazardContract.rungs` is `degradation_levels` of `LevelRoute { level,
  role: LevelRole::{Level, Dwell, Mrc} }` and `ModeContract.window` is
  `min_dwell: DwellContract`; the schema-2 names and the role values
  `rung`/`window`/`floor` are read too. Field-table prose and parse
  messages use the new words.
- **A manifest-level `paths:` entry is an event chain** (S5, AUTOSAR
  TIMEX's term; the academic literature's cause-effect chain), no longer
  a "scope path": "scope" already names a launch-file scope. The key
  `paths:` is unchanged; messages and the field table say event chain.
- **Renamed rule ids keep their old ids for one release**
  (`types::rule_names::RENAMED_RULES`): `severity-unknown` ->
  `integrity-unknown`, `severity-scale-conflict` ->
  `integrity-scale-conflict`, `ladder-rung-budget` ->
  `degradation-level-budget`, `ladder-unterminated` ->
  `fallback-without-mrc`, `ladder-window-floor` -> `dwell-at-mrc`,
  `call-unbounded-floor` -> `call-unbounded-mrc`, `window-expiry` ->
  `dwell-expiry`, `window-param` -> `dwell-param`, `window-unbound` ->
  `dwell-unbound`, `scope-budget` -> `chain-latency`,
  `scope-sampling-feasibility` -> `chain-sampling-feasibility` (a
  per-mode `mode:<rule>` id follows its rule). An `acknowledged:` entry naming an old id, or a path
  through a renamed key (`rule_names::RENAMED_KEYS`, `current_path`),
  still matches; rewrite `rule-id-renamed` moves both.
- SystemModel schema 3 (`SCHEMA_VERSION`): a model written now carries only
  the new names, so an older reader refuses it by its version instead of
  dropping the renamed fields in silence. Versions 1 and 2 are read and
  upgraded.

## v0.3.2 - 2026-11-02

A supervision's reaction that hands its output back and resumes it
(safety island phase 15 S6, rtss-work-2026-demo phase 10 G1; play_launch
charges it). GRAMMAR_VERSION 0.3.2. Additive for every contract that
parsed before it. Workspace Cargo version unchanged; `Supervision` has one
new field. The model is unchanged: the gap is a term of the checker's
overrun rows, and no realizer reads it yet.

### Added

- Contract: `<budget>.supervise.resume: { after }`, on any `supervise:`
  (a node path's `max_latency` or a safe state's settle). Once the
  supervision's reaction has run, the path that normally publishes the
  reaction's output takes it over again when it next runs; if that path
  then stays silent for `after`, the reaction resumes the output, once and
  for good. `after` is `<n> periods` (of the path that publishes the
  reaction's output: the consumer reads its timer's period) or a duration.
  The consumer charges the gap, `after` + the supervision's detection
  delay, once on every overrun row whose fallback is this reaction. Types:
  `Supervision.resume: Option<Resume { after: ResumeAfter::Periods(u32) |
  Duration(Duration) }>`; field-table context `SuperviseResume`.

### Refused at parse time

- `resume:` that is not a mapping, lacks `after`, has an unknown key, or an
  `after` that is a bare number, zero or negative, or neither `<n> periods`
  nor a duration.

### Decided (docs/design/extension-system.md section 11)

- Why the gap is a core key and not an extension derive target.
- How an rlx expression names a key when two contexts declare the same
  name (section 12's open item): the rule already enforced, now stated.

## v0.3.1 - 2026-11-02

A supervised settle's response check (island phase 16; play_launch
0.22.0). GRAMMAR_VERSION 0.3.1. Additive for every contract that parsed
before it. Workspace Cargo version unchanged; `Supervision` and
`SettleSuperviseContract` have one new field each (play_launch's model
builder names the latter's fields and is updated with it).

### Added

- Contract: `safe_state.settle.supervise.early: { within, drop }`. The
  platform arms a second, earlier due over the same settle, command +
  `within` + the observation (`observes`), and judges it against the speed
  it saw when it armed: met when the vehicle has shed at least `drop` (a
  speed, `m/s` or `km/h`) or is at standstill; a miss starts the
  supervision's `reaction`/`enters`, as the settle's miss does. A command
  that never took effect is caught at `within` instead of at the end of
  the whole settle. Types: `Supervision.early: Option<EarlyCheck { within,
  drop_mps, drop_text }>`; field-table context `SuperviseEarly`.
- Model: `SettleSuperviseContract.early: Option<EarlyCheckContract {
  within_ms, drop_mps }>`, serde-defaulted and skipped when absent.
- rlx: the derive target `settle.speed_lost : Velocity` (the speed the
  settle sheds by `elapsed` after its command) and the core input
  `elapsed : Time`, readable only by that derive.
- `vehicle.braking` 1.1.0 (requires rlm >= 0.3.1): `derive
  settle.speed_lost`, the same profile's shed speed (nothing during the
  response, then the jerk ramp, then the held deceleration). Its
  `settle.duration` is unchanged.

### Refused at parse time

- `early:` under any `supervise:` but a settle's; `early:` that is not a
  mapping, lacks `within` or `drop`, has an unknown key, a `within` <= 0 or
  without a unit, or a `drop` that is not a positive speed with `m/s` or
  `km/h`.

Kept for the consumer: whether `within` lies past the response and before
the settle's end, and whether the nominal profile sheds `drop` by then
(play_launch `supervised-early`).

## v0.3.0 - 2026-10-31

Breaking for Rust consumers and for authored scheduling files; no contract
changes meaning (the contract grammar already refused a bare duration).
GRAMMAR_VERSION 0.3.0, workspace Cargo version 0.3.0.
play_launch phase 96.

### Removed

- The legacy `system.toml` scheduling schema and its `.toml` bridge
  (play_launch phase 41.6): `bridge.rs`, `parse_legacy_toml`,
  `parse_system_sched`, `SystemSched`, `PlatformFile.legacy`,
  `MapperInput.legacy`, `MapError::MissingLegacySpec`,
  `PlatformError::Legacy`. `parse_platform_file` refuses a `.toml` file
  with `PlatformError::LegacyToml`, which names the v2 form. `TierDef`,
  `TierPlatformSpec`, `AssignRule` and `resolve()` remain: nano-ros's own
  `system.toml` `[tiers.*]` and the model's `execution.tiers` use them.
- The duration aliases and the bare-number leniency (play_launch phase 63
  W6): `deadline_us`, `period_us`, `budget_us`, `spin_period_us`,
  `time_slice_us`, `rr_timeslice_us`, `lifespan_ms`, `tolerance_ms`,
  `max_interval_ms`, `timeout_ms` are unknown fields, and a bare number
  under a duration key asks for a unit, in a platform file, a `system.toml`
  `[tiers.*]` table, and every other serde path. `duration::compat`
  (`opt_micros`, `opt_millis`, `millis`, `micros`), `LegacyUnit` and
  `from_legacy_scalar` are gone: deserialize `Option<Duration>` directly,
  which is strict.

### Changed

- `mapper: manual` derives nothing: every node goes to the default tier,
  and the platform file's `overrides:` are the only placement. It is now
  reachable from a v2 YAML file and needs no priority band.

### Added

- `HazardContract.rungs: Vec<RungRoute>` (play_launch phase 85 D4): per
  rung of the reaction, the checker's route (`rung`, `role`
  rung/window/floor, `route_ms`, `starts_at`, `output`), a consequence the
  resolver writes, so an image can monitor the same quantity the checker
  charged. Additive.
- `SystemModel::from_yaml_str` still loads a model written before the
  Duration migration: it rewrites `execution.tiers`' legacy `_us` keys (a
  bare number there was microseconds) before the typed read.

## v0.2.6 - 2026-10-27

### Fixed

- `Manifest::bounds` lists `services.<s>.max_transport` (added in v0.2.5),
  so a consumer's budget book sees it like every other bound.
- The v0.2.5 notes said the new struct fields were built with
  `..Default::default()` everywhere outside this repository: play_launch's
  model builder named every `CliContract`/`SrvContract` field and had to be
  updated. The fields are still additive (serde-defaulted).

## v0.2.5 - 2026-10-27

Service calls on a reaction route (play_launch phase 95 wave 1; design
`docs/design/service-contracts.md`). GRAMMAR_VERSION 0.2.5. Additive for
every contract that parsed before it. Workspace Cargo version unchanged:
the new struct fields are additive and the structs are built with
`..Default::default()` everywhere outside this repository.

### Added

- Contract, on a client (`cli.<e>`): `timeout:` (how long the code waits
  before it gives up; a duration, `$(param …)`-capable), `on_timeout:`
  (`{ reaction: <mode | scope path> }`, or `{ retry: { attempts, backoff },
  then: { reaction } }`), `on_rejected: { reaction }` (what the code does on
  `success: false`). `max_transport:` on a client is now documented as the
  request leg's cost.
- Contract, on a server (`srv.<e>`): `idempotent:` (a repeated request has
  the effect of one; licenses a retry) and `stale_after:` (requests older
  than this, by source timestamp, are refused).
- Contract, on a service (`services.<s>`): `max_transport:`, the request
  leg for every client that states none of its own.
- Types: `CallTimeout` (a reference with no number yet keeps the key's
  presence: the code gives up, how soon is unknown), `OnTimeout`,
  `RetryDecl`; field-table contexts `OnTimeout`, `Retry`, `CallReaction`.
- Model: `CliContract.{timeout_ms, on_timeout, on_rejected,
  max_transport_ms, sources}` (`OnTimeoutContract { reaction, attempts,
  backoff_ms }`), `SrvContract.{idempotent, stale_after_ms}`. Serde-defaulted
  and skipped when absent: a model written before them reads, and a model
  without them serializes as before.

### Refused at parse time

- `timeout`/`on_timeout`/`on_rejected` under `pub:`/`sub:`; `idempotent`/
  `stale_after` anywhere but `srv:`; a `timeout:` or `stale_after:` <= 0 or
  without a unit; `on_timeout` that is not a mapping, states neither
  `reaction:` nor `retry:`, states `reaction:` beside `retry:`/`then:`, or
  `then:` without `retry:`; `retry.attempts: 0`; a negative `backoff`; a
  `{ reaction }` map without `reaction`.

Kept for the consumer, not refused: a `retry:` with no `attempts` or no
`then:` (play_launch reports `call-retry-unbounded`, and only for a call on
a reaction route).

## v0.2.4 - 2026-10-27

Contract values read from the launch tree (play_launch phase 94 wave 1;
design `docs/design/contract-values.md`). GRAMMAR_VERSION 0.2.4. Additive
for every contract that parsed before it: a value with no reference is the
literal it always was. **Workspace Cargo version `0.2.1` -> `0.2.2`**:
`Manifest`, `ParamDecl` and seven model contract structs have new fields,
and `types` depends on `rlx` (without z3).

### Added

- Contract: a quantity may READ its number. `$(param [<node>] <name>)
  <unit>` reads a node's effective parameter, `$(var <name> [@<node>])
  <unit>` a launch configuration, `$(let <name>)` an entry of the new root
  `let:`; `+ - * /` and parentheses combine them (`3 / $(let lidar_rate)`).
  Accepted on every bound key and its braces form's `duration:`, a timer's
  and a topic's `rate_hz` (and `{ value }`), QoS `deadline`,
  `lease_duration`, `lifespan`, a mode's `window`, `drop.max_consecutive`,
  `miss.consecutive`, `ingress`, `min_interarrival`, `budget`,
  `budget_period`, `sync`'s durations, and an extension key's value.
  Not on a measurement record (`source: { measured }`) or `supervision:`.
- `types::values`: the expression (`Expr`, `parse_expr`), the static check
  (`check_static`), and evaluation against a consumer's `Lookup`
  (`Manifest::resolve_values`, `Manifest::evaluate_text`,
  `resolve_manifest_str`: parse, evaluate, parse again with the numbers in
  place). Units and dimensions are rlx's (`rlx::units`, `rlx::dim`): one
  unit table for the extension language and the core grammar.
- `Manifest.lets` (the root `let:`, in order) and `Manifest.value_refs`
  (every reference-bearing value by the dotted path of its scalar, with
  its expression and, once resolved, its value and every read behind it).
- `params.<p>.default`: what `$(param <p>)` reads when no launch source
  sets the parameter. A non-number for an `integer`/`double` is refused.
- Model: `sources:` on `PathContract`, `SubContract`, `PubContract`,
  `SrvContract`, `TopicContract`, `HazardContract`, `ModeContract`: per
  model field (`rate_hz`, `max_age_ms`, `qos.lease_duration_ms`), the value
  as written and each read (`ValueSource`, `ValueRead { kind: param | var |
  let }`). The number stays in its field: a reader of the model is
  unchanged, and an entry with nothing read serializes as before.
- `migrate`: `ext-param-read` rewrites a bundled extension's `param` key
  holding a bare parameter name (`decel: target_acceleration`) to the read
  form (`decel: $(param target_acceleration) m/s^2`). The bare form stays
  legal.

### Refused at parse time

- a `$(param)`/`$(var)` without a unit, except on a count (which has none);
  a `$(let)` with one; a unit not on rlx's table; a malformed reference
  (`$(env …)` included); a `$(let)` naming no earlier entry; a `let:` entry
  reading itself or a later entry; `let:` in an inline include;
- `source:` beside a reference (`source-on-reference`): the reference is
  the value's source.

### Decided where the design is silent

- A count takes a reference with no unit; everywhere else the unit is
  required.
- The dimension check is the consumer's (`param-dimension`), so its message
  names the value and its source and a wrong dimension does not drop the
  file the way a grammar error does. A value outside its key's range is
  `value-range`.
- Without a launch tree a reference is unknown and its key absent; an
  unknown timer rate leaves the path's trigger unknown, never a guessed
  timer. A `$(let)` of literals evaluates without one.

### Changed (API)

- `Manifest` has `lets` and `value_refs`; `ParamDecl` has `default`; the
  model structs above have `sources`. A struct literal without
  `..Default::default()` needs them.

## v0.2.3 - 2026-10-26

Acknowledging a finding in the contract (play_launch phase 85 D8).
GRAMMAR_VERSION 0.2.3. Additive for every contract that parsed before it.
**Workspace Cargo version `0.2.0` -> `0.2.1`**: `Manifest` has a new
field.

### Added

- Contract: a root `acknowledged:` list of `{ rule, at, reason }`
  (`Manifest.acknowledged: Vec<AckDecl>`, field-table context
  `acknowledged[]`). Each entry names a finding by its rule id and the
  dotted path the diagnostic reports, with why it is kept. Refused:
  - a missing or empty `rule`, `at` or `reason` (an acknowledgement
    without a reason only hides the finding);
  - an unknown key, a value that is not a string, a list element that is
    not a map, a value that is not a list;
  - two entries naming the same rule and path (the second could never
    match);
  - the key in an inline include: the list is the file's.

  The grammar only carries the list. Matching it against diagnostics is
  the consumer's (play_launch `check`): a matching warning or info is
  printed as acknowledged and counted apart, an entry matching an error is
  an error (`ack-error`), and an entry matching nothing is a warning
  (`ack-stale`).

### Changed (API)

- `Manifest` has `acknowledged`: a struct literal without
  `..Default::default()` needs it.

## v0.2.2 - 2026-10-26

Every worst-case claim of every reference extension is proved, `rail.ebd`'s
distance check included. GRAMMAR_VERSION 0.2.2 (it names the release); no
grammar or API change, so the workspace version stays 0.2.0.

### Changed

- `rlx::prove` orders the `where` bindings before the final query. For
  each binding that is a quantity, in order, it tries to prove that the
  binding moves with the claim's key between the two points (`lo <= hi`)
  or against it (`lo >= hi`), each query given the directions already
  proved, and adds what it proves as a fact. A proved direction follows
  from the two copies, so it changes no verdict Z3 could reach; it spares
  the final query from deriving it inside a product. `rail.ebd`'s four
  unknown distance claims (over `speed_error`, `acceleration`,
  `traction_cut_off` and `brake_build_up`) are proved in 2.8 s, where each
  had run out its time before.
- A refutation reads the model of the last query that answered
  satisfiable. The prover asserted the positivity assumption, which
  discards Z3's model, and then pinned keys and asked once more; under
  load that last query timed out and the model was absent or stale, so a
  wrong direction on `rail.ebd`'s check came back as "Z3 gave no model" or
  "a counterexample the evaluator does not reproduce" in about half the
  runs. Measured on two deliberately wrong claims: 18 of 18 refuted after,
  3 of 6 before.
- `rail.ebd 1.0.1` names the braking distance (`braking`), which brings
  its distance check to 0.2 s. The formula and every number are those of
  1.0.0, which the prover now also proves.

## v0.2.1 - 2026-10-24

The reference extension `rail.ebd` moves to 1.0.0, after ERA SUBSET-026-3
v4.0.0 section 3.13 (docs/design/reference-extensions-verification.md).
GRAMMAR_VERSION 0.2.1 (it names the release); no grammar or API change,
so the workspace version stays 0.2.0.

### Changed

- `rail.ebd 1.0.0`. The dead time is `max(traction_cut_off,
  brake_build_up)`, since both run from the one command (0.1.0 added them,
  which erred safe). The train may accelerate through it
  (`settle.acceleration`, A_est) from an under-read speed
  (`settle.speed_error`, V_ura), and braking starts from the speed it
  reaches; 0.1.0 held the entry speed, which erred unsafe. The table is
  `settle.a_safe`, SUBSET-026's A_safe: the guaranteed deceleration with
  the correction factors applied and the worst gradient folded in. The
  distance check is `stop_before_svl` against `hazard.distance_to_svl`,
  the supervised location the emergency brake curve targets (0.1.0
  checked the end of authority). A contract on 0.1.0 renames `a_ebd` and
  `distance_to_eoa` and writes the two new keys.
- The settle's six worst-case claims are proved. The distance check's
  claims, other than `decreasing in a_safe`, are past what Z3 decides (the
  braking distance squares a speed that grows with acceleration times the
  dead time) and come back unknown; the reference test admits exactly
  those, and never a refutation.

## v0.2.0 - 2026-10-23

The extension system's release (play_launch phase 91 E8-E11).
GRAMMAR_VERSION 0.2.0; workspace Cargo version 0.2.0, because public
items of `types` and `model` are removed. Every contract that loaded under
v0.1.71 still loads and, checked by play_launch, gets the same verdicts and
totals, plus `deprecated-implicit-extension` where it relied on the vehicle
keys or the ASIL scale without naming them; `migrate` names them.

### Changed

- The vehicle keys leave the core grammar. `hazards.<h>.entry_speed` and
  `settle: { decel, jerk }` are keys of the bundled extension
  `vehicle.braking 1.0.0` (`types::extension::BUNDLED`,
  `types/extensions/vehicle.braking.rlx`, extension-examples.md section 1).
  The parser collects them as extension keys with or without `use:`
  (`extension::LEGACY_KEYS`); the consumer loads the extension implicitly
  for one minor release when a contract writes them without `use:`, with
  `deprecated-implicit-extension`, reading a plain-number `entry_speed` as
  m/s. The next minor release requires `use: { vehicle.braking: "^1" }`.
- The ASIL default scale is the bundled `iso26262` profile on the same
  schedule: hazard severities with no profile and no `severity_levels:` get
  the same warning, then an error.
- model: a derived bound is a plain number with its source. New
  `DerivedSource { by, version, sha256, hazard, inputs }`;
  `SafeStateContract.settle_ms` carries a derived settle (the largest over
  the hazards whose reaction ends there) with `settle_derived`;
  `HazardContract` gains `ftti_derived`, `detection_ms` and
  `detection_derived`. A model written before still reads.
- Format reference: the core grammar, pointing at the new extension
  reference for the keys extensions add.

### Added

- migrate: `use-implicit` (the `use:` entries a level needs so nothing loads
  implicitly: `vehicle.braking`, `iso26262`) and `entry-speed-unit` (`8.33`
  becomes `8.33 m/s`).
- `types::extension::REFERENCE`: the five reference extensions as files
  (`types/extensions/reference/`: `machine.iso13855`, `medical.occlusion`,
  `uav.descent`, `rail.ebd`, `process.pst`), each marked illustrative (no
  clause of a standard checked against its text). rlx's `tests/reference.rs`
  holds each, and the bundled `vehicle.braking`, to its block in
  extension-examples.md and proves every worst case.
- `docs/extension-reference.md`, generated from `types/extensions/` by
  `rlx/tests/extension_reference.rs`; `docs/extension-guide.md`, the
  author's guide, whose rlx examples a test loads and proves.

### Removed

- types: `HazardDecl.entry_speed`, `SafeState.settle_profile`,
  `SettleProfile` (the braking arithmetic is `vehicle.braking`'s rlx), and
  the field-table rows `entry_speed`, `decel`, `jerk`.
- model: `HazardContract.entry_speed_mps`, `SafeStateContract.settle_profile`,
  `SettleProfileContract`.

## v0.1.71 - 2026-10-23

Profiles (play_launch phase 91 E6). GRAMMAR_VERSION 0.1.71. Additive for
every contract, model and extension that loaded before it. Workspace Cargo
version unchanged: the types crate gains a module and no public item
changes.

### Added

- types: `profile` -- the profile format (`parse_profile`): a severity
  scale, its criticality map stated level by level, an optional
  `requires: { rlm }` and optional rlx `functions:`. Refused: an unknown
  key, a map that misses or invents a level, a criticality outside
  `low | medium | high | null`, a map that falls as severity rises.
- Seven reference profiles, bundled (`profile::REFERENCE`, files in
  `types/profiles/`): `iso26262` (identical to the default scale and map,
  with ASIL decomposition as an rlx `fn`), `iec61508`, `iec61511`,
  `do178c`, `iec62304`, `iso13849`, `en50129`. Design:
  `docs/design/extension-system.md` sections 7.1 and 8.1.
- rlx tests: every profile's `functions:` type-checks, and
  `asil_decomposition_margin` reproduces ISO 26262 Part 9's permitted
  decompositions.

### Changed

- Format reference: the severity section and `severity_levels` name the
  profiles; a contract using one may not also write `severity_levels:`.

## v0.1.70 - 2026-10-22

Worst-case proofs (play_launch phase 91 E5). GRAMMAR_VERSION 0.1.70.
Additive for every contract, model and extension that loaded before it.
Workspace Cargo version unchanged: the rlx crate gains a module and a
feature, and no public item changes.

### Added

- rlx: `prove` (feature `smt`, on by default, z3 0.12 as `check`'s): each
  `worst_case` claim of a `derive` or `check` is proved, refuted with a
  counterexample the evaluator reproduces (and, where one exists, the
  domain that would make it hold), or left unknown. Semantics and encoding:
  `docs/design/extension-system.md` section 6.1. A consumer that wants no
  libz3/libclang turns default features off.
- rlx CLI: `rlx prove [--strict] [--timeout-ms=N] <file>...`.
- rlx: a `domain:` interval on a table key bounds every entry's value
  (`a_ebd in (0 m/s^2, 5 m/s^2]`); the evaluator refuses an entry outside
  it, naming the entry.

### Changed

- The reference extensions state the signs their worst cases need, found by
  the prover: `medical.occlusion` `compliance > 0 mL/mmHg`, `process.pst`
  `max_rise_rate > 0 bar/s`, `rail.ebd` `a_ebd in (0 m/s^2, 5 m/s^2]` and
  non-negative delays. `uav.descent` stays as the design first writes it,
  refuted, and `extension-examples.md` section 4 shows the checker's real
  report and the domains it names.

## v0.1.69 - 2026-10-21

A client's call mode (nano-ros RFC-0108 D8.3, phase-509 P8).
GRAMMAR_VERSION 0.1.69. Additive for every contract and model written
before it. Workspace Cargo 0.1.21 -> 0.1.22: `EndpointProps`, `ActionDecl`
and `Contracts` gain public fields.

### Added

- Contract: `call: blocking | async` on a `cli:` endpoint, and on an
  `actions.<a>` entry for every client it lists. `blocking`: the callback
  that sends the request waits for the response. `async`: a later
  callback takes it. Absent is "not stated". Refused: any other value, and
  the key under `pub:`/`sub:`/`srv:`.
- Model: `Contracts::cli_endpoints` and `Contracts::action_cli_endpoints`,
  client endpoint ref -> `CliContract { call: Option<CallMode> }`, absent
  when unstated. nano-ros refuses a blocking call to a server at the
  client's own level or a less urgent one, and reports an unstated one.

## v0.1.68 - 2026-10-21

An input's release bound (nano-ros RFC-0108 D1, phase-509 P4).
GRAMMAR_VERSION 0.1.68. Additive for every contract and model written
before it. Workspace Cargo 0.1.20 -> 0.1.21: `EndpointProps`,
`SrvEndpointProps`, `SubContract` and `SrvContract` gain public fields.

### Added

- Contract, on a `sub:` endpoint and a `srv:` server:
  - `min_interarrival: <duration>` -- the least time between two
    arrivals. The callback is then a sporadic task (T_min).
  - `budget: <duration>` + `budget_period: <duration>` -- the execution
    time the callback may use per server period. The callback is then
    served: put behind a server and analysed as a periodic task (Q, P).

  Refused: a value that is not a positive duration with a unit; a
  `budget` without `budget_period`, and the reverse; a `budget` longer
  than its period; any of the three under `pub:`/`cli:`; a
  `min_interarrival` longer than `1 / min_rate_hz` on the same subscriber.
  An event input with none of these and no rate bound is what a consumer
  calls unanalysable; nano-ros refuses it on an image whose contract
  supervises a deadline.
- Model: `SubContract` and `SrvContract` gain `min_interarrival_ms`,
  `budget_ms` and `budget_period_ms`, absent when unstated. A struct
  literal without `..Default::default()` needs the new fields.

## v0.1.67 - 2026-10-19

A tier names the reserved band it crosses (nano-ros RFC-0079 section 6,
issue 1967). GRAMMAR_VERSION 0.1.67. Workspace Cargo 0.1.19 -> 0.1.20:
`TierDef` gains a public field (`above`).

### Added

- System config: `[tiers.<name>] above = "transport"` places a tier above
  the port's reserved transport band instead of in its application pool
  ("crossing into a reserved band requires naming it"). The value is
  `ReservedBand` (`sched::ReservedBand`, re-exported by `model`), a closed
  set whose one member is `transport`: a misspelt band is a parse error
  naming the band. The key is refused in a platform sub-table, because it
  is a system fact rather than one kernel's number. rlm carries it verbatim
  into the model's `execution.tiers`; the realizer that owns the port's
  address plan places the tier. A `TierDef` struct literal without
  `..Default::default()` needs the new field.

## v0.1.66 - 2026-10-17

Extensions that check and derive (play_launch phase 91 E3, E4): the rlx
dimension checker, its evaluator, and `use:` in contracts. GRAMMAR_VERSION
0.1.66. Workspace Cargo 0.1.18 -> 0.1.19: the types API gains public
fields (`Manifest.uses`, `HazardDecl.ext`, `SafeState.settle_ext`).

- **Added (`rlx`, play_launch phase 91 E4):** the evaluator (`rlx::eval`).
  `eval_derive`, `eval_check` and `eval_report` evaluate an item on input
  values keyed by declared path, checking its `domain:` first and refusing a
  missing input, a division by zero, a negative `sqrt`, a `bands` slice
  outside its table and any non-finite value (eight `rlx-*` codes, each with
  a span), never panicking. Each records a deterministic trace: every
  binding, every branch taken, each call and `sum over` term. `Env::reads`
  lists what an item needs (through bindings and fns); `param_value` applies
  `magnitude` and `unit U` to a parameter's number; `identity` is the name,
  version and sha256 of the canonical ASCII form (one hash for both
  spellings). All six examples reproduce their documented numbers.
- **Fixed (examples):** process.pst's `trip_setpoint` is `param Pressure unit
  bar` (without the unit, the parameter's 9 read as 9 Pa and the ftti came
  out 22 s, not 4 s), and the UAV example's contract now states the settle
  parameters its arithmetic uses.
- **Added (play_launch phase 91 E4):** `use: { <extension>: "<requirement>" }`
  (`Manifest.uses`, `types::VersionReq` with cargo's `^ ~ = >=` meaning).
  With it, `hazards.<h>` and `safe_state.settle` may carry keys the contract
  layer does not know; they are kept as written (`HazardDecl.ext`,
  `SafeState.settle_ext`: a scalar's text or a table's entries) for the
  consumer to check against the extensions it loads. Without `use:` an
  unknown key is still refused, and an inline include's own `use:` governs
  only its own keys. A settle with extension keys may state neither a
  duration nor a profile: an extension derives it. GRAMMAR_VERSION 0.1.66.
- **Added (`rlx`, play_launch phase 91 E3):** dimensions, units and the
  load-time checker. Dimensions are integer exponents over the seven SI base
  dimensions, with a built-in table of named ones (Velocity, Acceleration,
  Jerk, Pressure, Energy, ...) and `dimension X = ...` declarations (any
  order; a cycle, an unknown name or a redefined built-in is refused). Each
  unit has a dimension and an f64 factor to SI (mmHg, mL, km/h, min, h, Wh,
  bar, deg, ...); affine temperature units are refused. Every expression in
  every branch is checked when the file loads, used or not: the exploration's
  unit bug `sqrt(2 v0 / a)` is refused ("the argument is Time; ... should be
  Time^2"). A bare name resolves to a binding, a `sum over` variable, a `fn`
  parameter, then a key or input by its last segment; two keys sharing a last
  segment are refused (`rlx-ambiguous-key`), so a bare name is never
  ambiguous. The value API (`Env::parse_value`, `parse_table`) checks a
  contract value against its key type: `30 km/h` converts, a bare `15` for a
  Velocity needs a unit, `15 s` names both dimensions. Fourteen new codes;
  the refused corpus has 51 files. A derive may target only `settle.duration`,
  `hazard.detection` or `hazard.ftti` (design section 4).

## v0.1.65 - 2026-10-17

The core interface extensions read and fill, and the front end of their
language (play_launch phase 91 E1, E2). GRAMMAR_VERSION 0.1.65. Workspace
Cargo 0.1.17 -> 0.1.18: the types API breaks (`BudgetSource.derived`,
`HazardDecl.detection` and `deadline_by` are new public fields).

- **Added:** `source: { derived: { by, version, sha256, inputs, trace } }`,
  the record of a derived value (`types::Derivation`): the extension that
  computed it, its identity, what it read and the steps it took. A bare
  `source: derived` is unchanged. The record is read as written; it is
  refused only when malformed (a missing `by` or `version`, a name that is
  not dotted lowercase, a version that is not `MAJOR.MINOR.PATCH`, a
  `sha256` that is not 64 lowercase hex digits).
- **Added:** `hazards.<h>.detection`, a bound: fault to detection when that
  is physics rather than a detector's timeout (an occlusion building
  pressure). The consumer charges it before the detection it derives.
- **Added:** `hazards.<h>.deadline_by: <extension>/<check>` (`types::CheckRef`):
  the check that is the hazard's requirement when it is not a time. A
  hazard states `ftti`, `deadline_by`, or both.
- **Refused:** `hazards.<h>.reaction_total`. It is read-only: the consumer
  computes it (detection + route + settle) for extension checks.
- **Added:** the `rlx` crate (`ros-launch-manifest-rlx`, play_launch phase 91
  E2), the front end of the extension language: the character rules of
  design 5.3 (UTF-8, NFC, no bidi, invisible or control characters
  anywhere; allowed Greek, confusables and reserved letters refused, one
  script per identifier), a tokenizer and hand-written parser for the
  extension format and the expression core (an AST rlx owns; units kept as
  syntax for E3), recursion and unit-named bindings refused (`rlx-shadow`:
  a binding `h` would make `2 h` ambiguous), and `rlx fmt --ascii |
  --unicode` (the ASCII form is canonical; formatting swaps operator
  spellings in place, so comments and aligned columns survive). `rlx check`
  and `rlx fmt` are its CLI. The six `.rlx` examples of
  `docs/design/extension-examples.md` parse verbatim (a test keeps them in
  step with the doc); 29 refused files pin one diagnostic each.

## v0.1.64 - 2026-10-17

A subscriber's ingress bound (nano-ros phase-462 W6b, RFC-0074, issue
0760). The grammar moves: `GRAMMAR_VERSION` 0.1.64. Additive for every
contract and model written before it.

### Added

- Contract: `sub.<endpoint>.ingress: { rate_hz, burst }` -- what the
  subscriber is made to ABSORB, a token bucket. It is neither a QoS policy
  (so `qos-match` never compares it) nor the rate the subscriber needs
  (`min_rate_hz` is that); a consumer bounds the device's read path and the
  router's pacing by it. **Both keys are required**: an absent burst would
  read as unbounded, which is the hole the bound exists to close. Refused:
  - under `pub:` / `cli:`;
  - `rate_hz` not a finite number > 0;
  - `burst` not an integer >= 1;
  - `rate_hz` below the endpoint's own `min_rate_hz`.

  Whether a board can absorb the bound (its per-frame cost against a tier's
  slack) is the consumer's check, not the grammar's.
- Model: `SubContract.ingress: Option<IngressContract { rate_hz, burst }>`,
  absent when the contract states none. A `SubContract` or `EndpointProps`
  struct literal without `..Default::default()` needs the new field.
  **Workspace Cargo version `0.1.16` -> `0.1.17`**.

### Fixed

- `GRAMMAR_VERSION` read 0.1.62 after v0.1.63 was released, so
  `the_grammar_version_is_the_release` was red. v0.1.63's grammar did not
  move, but the test holds the constant to the newest release heading.

## v0.1.63 - 2026-10-16

A mode override's target, resolved (nano-ros phase-462 W4). Additive for
every model written under v0.1.62: the new field is optional and absent
when unresolved. GRAMMAR_VERSION unchanged (0.1.62): the contract grammar
does not move, only what the model carries.

### Added

- Model: `ModeOverrideContract.resolved: Option<ResolvedOverride>` --
  the override's requirement in the model's OWN keys (`table`: one of
  `node_paths | scope_paths | pub_endpoints | sub_endpoints | topics`;
  `key`: the entry's key there; `field`: the requirement's field). `target`
  stays as the contract wrote it, in the declaring scope's vocabulary,
  which a consumer of the model cannot resolve: it has no scope namespaces.
  The producer (play_launch's resolver) already resolves the target to
  apply the mode in its own checks; this carries that answer out. A struct
  literal of `ModeOverrideContract` without `..Default::default()` needs
  the new field. **Workspace Cargo version `0.1.15` -> `0.1.16`**.

## v0.1.62 - 2026-10-16

A supervised settle (play_launch phase 93, the follow-up "lower a
supervised settle"). Additive for every contract that parsed under v0.1.61,
except that a written settle's `supervise:` moves from the duration's bound
to the settle. GRAMMAR_VERSION 0.1.62.

### Added

- `safe_state.settle: { ..., supervise: { reaction | enters, mechanism,
  observes } }` takes a derived profile's settle too (v0.1.61 refused it
  without a written `duration`): the WHOLE settle, command to standstill
  (the profile or the duration, plus the `response`), is supervised.
  `SafeState.settle_supervise`, `Manifest::supervised_settles()`.
- `supervise.observes: <node>/<subscriber>`: the input the platform sees
  standstill on, from which the consumer derives how late standstill is
  seen (the input's period + its `max_transport`). A settle's supervision
  only; refused on any other budget. `Supervision.observes`.
- Model: `SafeStateContract.supervise` (`SettleSuperviseContract {
  response_ms, observe_ms, observes, reaction, mechanism }`), the
  standstill deadline a realizer arms.

### Changed (API)

- `Supervision` has an `observes` field and `SafeState` a
  `settle_supervise` field. A written settle's `supervise:` is
  `SafeState.settle_supervise`, no longer `SafeState.settle.supervise`, so
  `Manifest::supervised()` (bounds only) no longer lists it. A struct
  literal of `Supervision` or `SafeState` without `..Default::default()`
  needs the new field. **Workspace Cargo version `0.1.14` -> `0.1.15`**.

## v0.1.61 - 2026-10-16

Phase 93 S1 (play_launch `docs/roadmap/phase-93-supervised-budgets.md`):
supervised budgets. All additive: every contract that parsed still parses
to the same values. GRAMMAR_VERSION 0.1.61.

### Added

- `supervise: { reaction: <path> | enters: <mode>, mechanism: executor |
  timer }` beside `source:` in the map form of every budget key (and of a
  settle's written `duration`); refused on a mode's `window`, a least time.
  `Bound.supervise`, `OptBound::supervise`, `Manifest::supervised()`.
- `BudgetLevel` (bound, supervised, unsupervised), derived by
  `BudgetLevel::of` / `Bound::level()`: analysed -> bound; supervised;
  measured alone -> unsupervised; any other source -> none.
- `FaultKind::Overrun` (types and model): the verdict of a supervision.
  Refused in an `on:` list with a pointer to `supervise:`.
- Top-level `policy: { unsupervised_measured: warn | error }` (`Policy`)
  and `supervision: { tick, switch }` (`SupervisionPlatform`): the severity
  of the consumer's `measured-unsupervised` rule, and the platform terms of
  a supervision's detection delay.
- `SourceKind::Allocated` (`source: allocated`): a value chosen inside a
  range the consumer derives.
- A timer's `rate_hz` takes the map form `{ value, source }`; the source is
  `PathDecl.timer_rate_source` and `Manifest::budget_sources()` lists it as
  `...trigger.timer.rate_hz`.
- Model: `PathContract.supervise` (`SuperviseContract { route_deadline_ms,
  reaction, mechanism }`), the lowering a realizer's route monitor reads.

### Changed (API)

- `Bound` has a `supervise` field, `Manifest` `policy` and `supervision`,
  `PathDecl` `timer_rate_source`, `model::PathContract` `supervise`: a
  struct literal without `..Default::default()` needs them.
  `SourceKind`, `FaultKind` (types and model) have a new variant: an
  exhaustive match needs an arm. **Workspace Cargo version `0.1.13` ->
  `0.1.14`**.

## v0.1.60 - 2026-10-15

Phase 90 G3 (its bound part) and G6, on G2's one `Bound`. Every contract
that parsed still parses to the same values except a node path's `drop:`,
which nothing read and which is now refused; `migrate` rewrites both G3
spellings. GRAMMAR_VERSION 0.1.60. **Workspace Cargo version `0.1.12` ->
`0.1.13`** (types API break): `SettleProfile.response` is
`SafeState.settle_response`.

### Added

- `drop-tightness` (check rule 20, warning): a topic on a scope path's
  route (in the path's manifest) permits a larger drop rate (`max_count`)
  than the scope path's end-to-end `drop:`, the scope-vs-topic check
  `contract-theory.md` designed. Fixture `manifest_drop_tightness`.
- `migrate` rewrites `topic-max-transport-subscribers` (the topic's value
  onto each listed subscriber of the same file that states none; a topic
  whose subscribers are not all in the file is left, and named) and
  `node-path-drop-topic` (a node path's `drop:` onto the topic its one
  output publishes; several outputs are left for a hand edit).
- `safe_state.settle.source` (since 0.1.60): where a written `duration`
  comes from.
- `SafeState::response_ms()` and `SafeState::written_settle_ms()`.

### Changed

- G3: `topics.<t>.max_transport` is deprecated (parses for one release, read
  as before: the default of every subscriber that states none); the
  transport is stated on the subscriber endpoint.
- G3: `drop:` on a node path is a parse error naming `topics.<t>.drop` and
  `play_launch migrate`; on a scope path it stays (the end-to-end budget).
- G3: `scope-budget`'s per-manifest flat sum still reads only the
  topic-level transport, so a contract migrated off it carries no
  transport in that sum (the consumer's topology-aware check reads each
  subscriber's). Its warnings on `manifest_endpoint_transport` and
  `manifest_mixed_transport` keep firing, with smaller totals.
- G6: `settle` takes one map form, `{ duration | decel, jerk ; response ;
  source }`; `settle: 2s` is shorthand for `{ duration: 2s }`. `response`
  is the settle's (`SafeState.settle_response`), added to a written
  duration as to a profile; omitted means 0. A settle map with neither a
  duration nor a profile, or a `source:` with no duration, is an error.
  `settle.response`'s kind is fact (was requirement). `Form::Settle` in the
  Bounds table.

## v0.1.59 - 2026-10-15

Phase 90 G4 and G5: one meaning per key for `reaction` and `on`, and the
severity-to-criticality map stated in the grammar. G3 (its non-bound part):
one place per fact for a topic's external side and a path's input trigger.
G7: two dead keys removed. Every contract that parsed still parses to the
same values, except the G7 keys, which nothing writes; the old spellings
are deprecated, reported by the consumer, and rewritten by
`ros_launch_manifest_types::migrate` (play_launch's `migrate` verb).
`GRAMMAR_VERSION` is `0.1.59`. **Workspace Cargo version `0.1.11` ->
`0.1.12`**: the types API breaks (`ModeExit.on` is `ModeExit.holds`, and
`IncludeKind::External` is gone).

### Added

- **`hazards.<h>.enters: <mode>`**, the mode a hazard enters (the top of its
  fallback ladder). A hazard writes exactly one of `enters` and `reaction`
  (both is a parse error), so `reaction` names a path in all three contexts.
  Stored as `HazardDecl.enters`; `HazardDecl::entry()` is the name the
  reaction starts from (`enters`, else `reaction`), resolved the way the
  consumer always has (a mode of the scope first).
- **`modes.<m>.exit.holds: <function>`**, replacing `exit.on`.
- **`severity` module**: `DEFAULT_SEVERITY_LEVELS`, `criticality_of(rank,
  scale_len)` (rank 0 none, the rest by `ceil(3 rank / n)`: low, medium,
  high) and `criticality_map`, printed in the format reference under
  "Severity to criticality". `sched::Criticality::from_severity` wraps it.
- **`migrate` module**: `migrate_str` rewrites deprecated spellings as
  minimal textual edits (comments and layout kept), from the `REWRITES`
  table: `hazard-reaction-enters` and `exit-on-holds` (G4),
  `path-input-trigger` and `external-topics-to-topics` (G3),
  `guard-all-of-function` (G7).
- `field_table::Status::Deprecated`: a key that parses for one release
  whose fact now has its one place elsewhere (not a same-context rename);
  `canonical` names the replacement as written.

### Changed

- `ModeExit.on` is now `ModeExit.holds`; `ModeExit.spelled_on` records the
  deprecated `on:` spelling (types API break; the model's `ExitContract.on`
  keeps its name and wire form).
- `hazards.<h>.reaction: <mode>` and `exit.on` are deprecated: they parse for
  one release.
- A written `nodes.<n>.criticality` on a node a hazard reaches is an error in
  the consumer (was info or warning); the field table says so.
- G3: the `external_topics:` section is deprecated (parses for one release,
  removed in the next): `topics.<n>.external` is the one place. `migrate`
  moves each entry under `topics:` (`side:` becomes `external:`; an entry
  whose topic is declared adds `external:` to it; an entry with no `type:`,
  or one that disagrees with the declared topic, is left for a hand edit).
- G3: a path's legacy `input:` list is deprecated for `trigger: { input:
  [...] }` (parses for one release, read as that trigger when no `trigger:`
  is written). `migrate` rewrites it, and deletes it beside a `trigger:`.
- The `wiring` rule reads a path's inputs from either spelling
  (`effective_trigger`), and `$(var ...)` is substituted in `trigger: {
  input }` as in `input:`, so the two spellings check and resolve alike
  (before, a `trigger: { input }` path's inputs were not wiring-checked and
  not substituted).
- `filter_manifest` keeps a topic with no endpoints that marks an
  `external:` side (it dropped every endpoint-less topic, which silently
  deleted the mark), so a moved `external_topics:` entry keeps its effect.

### Removed

- G7: `includes.<n>: { manifest: <file> }`, the file-reference include, and
  its `if`/`unless` rows: nothing loaded the file, so it declared nothing.
  A parse error naming the inline form. `IncludeKind::External` and
  `IncludeDecl::external()` are gone (types API break; `IncludeKind` has the
  one `Inline` variant).
- G7: the inline `{ all_of: [...] }` guard in `hazards.<h>.guards`: a parse
  error naming `functions.<f>: { all_of: [...] }` guarded by name, which
  `migrate` writes (`guard-all-of-function`). The function form stays.

## v0.1.58 - 2026-10-15

Where a contract's budgets come from, and the parameters that set them.
Every key is optional and every old contract parses to the same values; the
rules that read the new keys live in the consumer (play_launch).
`GRAMMAR_VERSION` is `0.1.58` (the format reference dates the keys `since
v0.1.58`). Workspace Cargo version unchanged: fields are only added, to
structs every consumer builds with `..Default::default()`.

### Added

- **A timer bound to its parameter.** `trigger: { timer: { rate_hz: 10,
  param: update_rate } }` names the parameter of the path's node that holds
  the rate (Hz); `period_param:` names one that holds the period (seconds).
  Stored as `PathDecl.timer_param` (`TimerParam::Rate` / `Period`), so the
  `Trigger::Timer` variant every consumer matches is unchanged.
- **A staleness bound bound to its parameter.** `max_age: { duration: 500ms,
  param: timeout_operation_mode_availability }` (seconds), stored as
  `EndpointProps.max_age_param`.
- **The vehicle's response in a derived settle.** `settle: { decel, jerk,
  response: 256ms }`, stored as `SettleProfile.response`: the time from the
  braking command to the deceleration the profile assumes, added to the
  derived profile time.
- **A budget's source.** Every budget key (`max_latency`, `max_jitter`,
  `max_transport`, `max_age`, `max_response`, `within`, `ftti`, a timer's
  `jitter`, a settle's `response`) also takes the map form `{ duration,
  source }`, and a window takes `source` beside `duration`. `source:` is
  `requirement`, `measured`, `derived` or `analysed`; `{ measured: { max, n,
  margin } }` (or `{ measured: { margin, terms: { <name>: { max, n, period
  } } } }`) states the observations a measured budget was sized from.
  Collected per manifest in `Manifest.budget_sources`, keyed by the budget's
  dotted contract path. `Measurement::budget_ms()` is the rule: each term
  `period + max x (1 + margin)`, rounded up to the next ms, summed.

## v0.1.57 - 2026-10-13

The system config and the model name no realizer's facts: W8 of
`docs/model-boundary.md`. **Workspace Cargo version `0.1.10` -> `0.1.11`**:
public fields and types are removed. Schema stays 2, and every model written
before this still loads.

### Removed

- **`[deploy.*]`, the whole table.** `SystemConfigToml.deploy`, `DeployBlock`
  and the placement path in `apply_to_launch` that read it, including the
  `kind = "embedded"` filter (one realizer's board-build concept) and the
  opaque `[deploy.<n>.nros]` sub-table. Placement is `[host.*]` alone. A
  `[deploy.*]` table is now ignored like any other table this crate does not
  declare, and places nothing.
- **Realizer-owned keys:** `SystemConfigToml.lifecycle` (`LifecycleBlock`),
  `.param_services` (`ParamServicesBlock`), `SystemDefaults.features`, and the
  `SystemConfigToml::lifecycle_autostart()` accessor. A node's lifecycle
  autostart comes from its launch file and contract.
- **The read-tolerant model fields:** `Execution.features`, `Deploy.target`
  (with `Target`) and `Deploy.extra` (with `ExtraValue`). No release since
  v0.1.55 wrote them, and both known consumers pin v0.1.56. `Execution` and
  `Deploy` do not deny unknown fields, so an older model that still carries
  the keys loads and they are ignored; the golden fixture keeps them on disk
  as the evidence (`execution_layer_slices`).

### Changed

- With no `[host.*]` in scope for a launch file, nothing is placed:
  `execution.deploy` stays empty and every node runs wherever the model is
  realized. A launch no host governs used to fall back to `[deploy.*]`.

### Fixed

- `cargo clippy --workspace --all-targets -- -D warnings` is clean on Rust
  1.98 again: two `field_reassign_with_default` sites in `system_config`'s
  tests and one `map_or_identity` in `derive/tests/parity.rs`. Test code only.

## v0.1.56 - 2026-10-12

`GRAMMAR_VERSION` follows the release again, and the crates' doc comments name
no realizer. No behaviour, type, field or API change beyond the version
string. Workspace Cargo version stays `0.1.10`; schema stays 2.

### Fixed

- `GRAMMAR_VERSION` was left at `0.1.54` by v0.1.55, so a checker built from
  v0.1.55 reported "reads rlm v0.1.54" for a contract needing a newer grammar
  while `--version` said v0.1.55, and `the_grammar_version_is_the_release`
  failed on the v0.1.55 commit. It is `0.1.56` now. Pin v0.1.56 rather than
  v0.1.55.

### Changed

- The crates' doc comments name no realizer (`docs/model-boundary.md`, "The
  system config is this crate's format"). Doc comments in `model`, `sched`,
  `derive`, `check` and `types` describe launch systems, resolvers and
  realizers instead of naming the tools that consume them; cross-repository
  issue and phase numbers are dropped, the reasoning they carried stays.
  - `system_config`: the realizer-owned keys still declared
    (`[lifecycle]`, `[param_services]`, `[system] features`, the build fields
    of `[deploy.*]` and its opaque sub-table) are each documented as "a
    realizer-owned key, parsed and ignored here". `apply_params_to_nodes` no
    longer describes `[lifecycle] autostart` as projected.
  - The generated `docs/format-reference.md` follows four field
    descriptions (`srv`, `cli`, `max_latency`, timer `jitter`).
  - Left as they are: the `DeployBlock.nros` field and its test data (the
    field is removed at W8), one diagnostic's text in `jitter-range`
    (runtime output), and a cgroup path in a `posix` test.

## v0.1.55 - 2026-10-12

The model stops carrying one realizer's build facts
(`docs/model-boundary.md`, W6). No API change: the fields stay and still
deserialise, so a model written by an older resolver loads unchanged. Workspace
Cargo version stays `0.1.10`; schema stays 2.

### Changed

- `SystemConfigToml::apply_to_launch` no longer writes:
  - `Execution.features` (from `[system] features` and `[param_services]`);
  - `Deploy.target` (from `[deploy.<n>] board`, `kind`; every new model has
    `None`);
  - `Deploy.extra` (the `[deploy.*]` build fields and the placing table's
    name, `host_name` / `deploy_name`).

  Placement is unchanged: a node is in `execution.deploy` exactly when it
  was, with the `domain` / `locator` / `rmw` its block states. The keys that
  fed the removed fields still PARSE, into nothing.
- Those three fields are documented as read-tolerant and are deleted at W8.

### Migration

A reader of `execution.features`, `Deploy.target` or `Deploy.extra` must take
those facts from its own layer before bumping to this tag; no realizer other
than the one the fields came from read them.

## v0.1.54 - 2026-10-12

One model field. **Workspace Cargo version `0.1.9` -> `0.1.10`**:
`ScopeInfo` gains a field, which breaks a struct literal without
`..Default::default()`. It is optional and skipped when absent, so a model
without it is unchanged on the wire. Schema stays 2.

### Added

- `ScopeInfo.ns`: the ROS namespace in effect where the scope's file was
  included, absent for the root namespace. play_launch's web launch tree
  shows each include under its namespace. When it ran from a model with no
  launch-time dump (`up <model.yaml>`), it had only the scope table, and the
  namespace an include was made under is not recoverable from its nodes,
  which may set their own. It is a launch fact, so it passes
  `docs/model-boundary.md`; a realizer ignores it, as it ignores `args`.

## v0.1.53 - 2026-10-12

Not released. A tag of this name was pushed by mistake on v0.1.52's commit
and deleted the same day; the version number is skipped. Pin v0.1.54 for
`ScopeInfo.ns`.

## v0.1.52 - 2026-10-12

A fix to v0.1.51's list spelling, for play_launch issue #0068. No schema
change: schema stays 2, workspace Cargo version unchanged (`0.1.9`).

### Fixed

- A `StrList` element is written inside a flow sequence, and v0.1.51 quoted
  it only by the scalar rule (would it read as a number, a bool, nothing).
  An element that flow syntax re-shapes went out bare: `a: b` reads back as
  a mapping, `a, b` as two elements, `a #b` loses its tail. Autoware's
  `component_state_monitor` passes `["topic_state_monitor_x:
  map_topic_status", ...]`, so its `launch.map` parameter reached the node as
  a `string` where it declares `string_array`, and the component refused to
  construct. An element is now quoted unless it reads back as itself between
  `[` and `]`. The schema-1 upgrade goes through the same spelling.

## v0.1.51 - 2026-10-11

**SystemModel schema 1 -> 2**, for play_launch issue #0067. Workspace Cargo
version unchanged (`0.1.9`): no type changes shape. A reader on an older
release refuses a schema-2 model (`unsupported SystemModel schema version
2`), which is the point: the meaning of a value changed.

### Why

In schema 1 an inline list parameter rode as a `ParamValue::Str` holding its
YAML flow text (`"['a', 'b']"`), so a STRING whose text looked like a list
(`<param value="[a, b]" type="str"/>`) arrived as the same `Str("[a, b]")`
and play_launch spawned it as a list. The parser kept the two apart (it
single-quotes such a string); the model did not.

### Changed

- `Str` is always a string. A list is `StrList`, each element spelled as a
  YAML scalar that reads back as what it was: `5`, `1.5`, `1.0`, `true`, `a`,
  and a string that would read as something else single-quoted (`'5'`,
  `'true'`, `''`). The params-file projection (`resolved_params`,
  `param_file_values`) uses the same spelling, so a string element `'5'` in a
  params file is now quoted where it used to read as the integer 5.
- `SystemModel::from_yaml_str` upgrades a schema-1 model on read: an inline
  `Str` that parses as a flow sequence of scalars becomes a `StrList`, which
  is what it meant then. A model built in memory (`Meta::default()`, version
  0) is left alone.

### Added

- `ParamValue::list_from_flow(text)`: a list from YAML flow text in that
  spelling, for producers lowering an inline list.

### For nano-ros

`to_bake_string` is unchanged, so an inline list now bakes as its elements
joined by `,`, as a params-file list already did, where it used to bake as
its flow text. Neither is read back as an array by `infer_param_value`, which
has no array type.

## v0.1.50 - 2026-10-11

One model field, for play_launch issue #0063. **Workspace Cargo version
`0.1.8` -> `0.1.9`**: `NodeInstance` gains a field, which breaks a struct
literal without `..Default::default()`. It is optional and skipped when
absent, so a model without it is unchanged on the wire.

### Why

`on_exit=Shutdown()` (Python) and `on_exit="shutdown"` (XML, YAML) mark a
process as required: when it exits, `launch` ends the whole system. A
scenario runner is the usual case, taking its simulator and stack down with
it. play_launch read the flag from its launch-time dump, which `up
<model.yaml>` does not have, so a system resolved to a model and started
from it ignored the declaration and kept running after its required process
exited.

### Added

- `NodeInstance.on_exit: Option<OnExit>`, with `OnExit::Shutdown`
  (serialised `shutdown`, the XML/YAML spelling). Nodes and containers only,
  as with `respawn`. It is a launch fact (what the system does when a process
  ends), so it passes `docs/model-boundary.md`'s test. A realizer with no
  process lifecycle ignores it, as it ignores `respawn`.

## v0.1.49 - 2026-10-06

Three keys, a header and the semantics the Autoware Safety Island's
contract had to explain in comments, for play_launch phase 85 (D1, D3,
D5, D7). **Workspace Cargo version `0.1.7` -> `0.1.8`**:
`Trigger::Timer` gains a field (a struct-pattern break), and `Manifest`,
`EndpointProps`, `PubContract` and `PathContract` gain fields, which
breaks a struct literal without `..Default::default()`. The model's
additions are optional and skipped when absent, so a model without them
is unchanged on the wire, and `sched`'s `EffectiveTrigger` is untouched.

### Why

The island's board runs (phase8-W30/W31) sized three costs the grammar
could not state where they happen: the UART link (stated as
`max_transport`, which the consumer's fault arithmetic did not charge:
play_launch phase 85 I1), the handler tick's release jitter (folded into
`call_mrm` and the timeline tool's `TICK_MS`), and the absence of a rate
on two publishers driven by a service callback (given a 10 Hz floor for
want of a spelling, which the board image turned into two
`rate-hierarchy-runtime` violations at start-up). A contract written for
a newer grammar was refused for its first new key, which reads as the
author's typo; and the contract's head comment explained thirteen points
of grammar semantics no doc line said.

### What changed

- `types`, `pub.<ep>.on_demand: true` (D3): a publisher that publishes
  when asked and promises no rate. Refused beside `min_rate_hz` and under
  `sub:`/`cli:`. `model::PubContract.on_demand`: a consumer derives no
  rate monitor for the endpoint. `check`, `rate-hierarchy`: a topic
  `rate_hz` beside an on-demand publisher, and a non-`state` subscriber's
  `min_rate_hz` on a topic whose every publisher is on demand, are errors.
- `types`, `trigger: { timer: { rate_hz, jitter } }` (D1): the timer's
  measured release jitter, less than one period. `Trigger::Timer.jitter`,
  `PathDecl::timer_jitter()`; `EffectiveTrigger` unchanged.
  `model::PathContract.timer_jitter_ms`, beside `trigger` (not inside
  `sched`'s variant, which every consumer constructs). Read by
  play_launch's reaction walk and `window-expiry`; the chain derivation's
  sampling cost is still one period.
- `types`, the `rlm:` header (D5): `rlm: v0.1.49` (or `0.1.49`,
  `>=0.1.49`) names the grammar a file needs; `parse_manifest_str` reads
  it before any key of the body and refuses a newer one: "this contract
  needs rlm >= v0.1.50; this checker reads rlm v0.1.49". `GRAMMAR_VERSION`
  is the release (a test holds it to this file's newest heading),
  `parse_grammar_version` the spelling, `Manifest.rlm` what the file
  wrote. A checker before v0.1.49 refuses the key as unknown: the
  fallback no header can avoid. `field_table::SINCE` dates the keys added
  from this release on, and the format reference prints "since v0.1.49".
- Field table, so `docs/format-reference.md` (D7): `srv`/`cli`, `input`,
  `trigger`, `min_rate_hz`, `state`, `max_transport` (endpoint and
  topic), `max_latency`, `concurrency`, `criticality`, `severity_levels`,
  `window` and `settle` now say what the island's head comment had to:
  an omitted service is not neutral, an empty `input` is not a timer,
  `min_rate_hz` is a requirement and not a detector, where a tick and a
  link are charged, a node path's `max_latency` is also nano-ros's
  deadline, a scope path's is the nominal traversal, every path of a node
  serialises unless declared, criticality is the max over hazards, the
  default severity scale is ISO 26262's, and the settle formula.
- `docs/launch-manifest.md`: Metadata (`rlm:`), Derived Rates
  (`on_demand`), Path triggers (`jitter`).

## v0.1.48 - 2026-10-06

Two grammar refusals made clearer, for play_launch phase 85 (I9, I10).
Additive only (`nearest_all` is new; `nearest` keeps its signature), so
the workspace Cargo version stays `0.1.7`.

- **An endpoint key is a local name.** A `/` in a `pub:`/`sub:`/`srv:`/
  `cli:` key is a parse error, saying to remap the topic in the launch
  file or wire it under `topics:`. `sub: { /abs/topic: ... }` used to
  become the endpoint `/node//abs/topic` and match nothing, in silence.
- **"Did you mean" reads the key's shape.** `nearest_all` (new; `nearest`
  is its first entry) prefers a key the typo is a word prefix of, or one
  with the same stem once a unit suffix (`_hz`, `_ms`, ...) is dropped,
  over edit distance: `max_rate` now suggests `max_rate_hz`, not
  `max_age`. The edit-distance budget is a third of the key's length,
  and ties are all listed.
- **Every unknown key at once.** `parse_manifest_str` collects every
  unknown key of the file into one refusal (`... Also refused in this
  file (N more): ...`); one unknown key alone reads as before.

## v0.1.47 - 2026-09-29

What `window:` means, written down. Text only: no grammar, type or API
change, and the workspace Cargo version stays `0.1.7`.

### Why

v0.1.46 documented `modes.<m>.window` as "stay at most this long" and its
`duration` as "how long the rung may last". The rung it was made for is a
takeover request, whose number is a promise to the DRIVER: Drive Pilot's
10 s is time the driver is given, so the rung below must not start before
it. "At most" said the opposite, and it cannot be met exactly by any
implementation anyway: whatever enforces the window notices the deadline
some time after it passes (on its next tick, or when a one-shot timer
fires). The Autoware Safety Island's handler holds the request on its
100 ms tick and was measured ending it 10000 or 10099 ms after it went on
(phase8-W7); read as "at most 10 s", that looked like a 99 ms violation,
while the consumer's arithmetic (play_launch phase 83) had in fact charged
that tick all along, as the first hop of the route below the window.

### What changed

- `types` (the field table, so `docs/format-reference.md` too): `window` is
  a transitional rung the system stays in AT LEAST `duration` while it stays
  available; the rung below starts no sooner than the deadline and within
  its own reaction route after it, which is where the late notice of the
  deadline is charged. `duration` is "the least time the rung lasts".
- `model`: `ModeContract.window`'s doc comment says the same.
- `docs/launch-manifest.md`: the `window:` paragraph states the interval --
  no sooner than `duration` after the rung went on, no later than
  `route + duration + route below` after the fault was detected -- and why
  the notice is charged once, in the route below; the consumer's rule table
  gains `window-expiry` (play_launch phase 84), which checks that the route
  below starts at the node the window's `param:` names and charges it at
  least the period of the timer that publishes the rung's output.

## v0.1.46 - 2026-09-28

Four keys for a takeover: a fault by value, a timed rung, the driver's answer,
and a settle derived from the braking profile. **Workspace Cargo version
`0.1.6` -> `0.1.7`**: `Manifest.functions` is a map of `FunctionDecl` (was
`GuardGroup`), `model::Contracts.functions` a map of `FunctionContract` (was
`GuardContract`), and `HazardDecl`, `ModeDecl`, `SafeState` and their model
twins gain fields, which breaks a struct literal.

### Why

The Autoware Safety Island's phase 8 is a Drive Pilot-style takeover: the
vehicle leaves its operating domain, the driver is asked to take over within
10 s, and if nobody does the island runs a minimal-risk manoeuvre. Four parts
of that could not be stated (simple-autoware-safety-island,
`docs/design/rtss-work-2026/brief-D-scenario.md` section 1.3):

- `on: reported` said SOME node checks something; nothing said which value,
  so neither a probe nor a plot could evaluate it, and a function could only
  be lost by silence.
- A rung the system waits in and then leaves had no spelling. The L4 design
  fixture had to encode its `T_odd = 10 s` as an FTTI for want of one.
- The driver's answer, which ends the ladder successfully, had none either.
- `safe_state.settle` was a constant. The island's contract assumed 3.0 m/s
  and derived 2034 ms by hand; its phase-7 runs braked from 4.23 m/s and
  missed the 3 s interval while the island met every term of its own.

### What changed

- `types`, grammar (all closed; a misuse is a parse error naming the key):
  - `hazards.<h>.when` and `functions.<f>: { of: [...], when: {...} }`:
    `{ field: <dotted path>, <op>: <constant> }` with exactly one of
    `equals | not_equals | lt | le | gt | ge`. An ordering operator needs a
    number; a constant in upper snake case is a message constant name
    (`PredicateValue::Constant`), any other string a literal. `of:` without
    `when:`, `when:` without `of:`, and `all_of:` beside either are refused.
    On a function the predicate is what LOSES it.
  - `modes.<m>.window`: `10s` (unbound) or `{ duration, param }`, the
    parameter as `<node>.<parameter>` split at the first dot (`ParamRef`). A
    zero window is refused.
  - `modes.<m>.exit: { on: <function>, to: <mode> }`, both required, and
    only on a windowed rung -- otherwise a parse error, which is what keeps
    general transitions out of the grammar.
  - `hazards.<h>.entry_speed`, m/s, a positive number.
  - `safe_state.settle` is a duration as before, or
    `{ decel: <param>, jerk: <param> }` with an optional measured
    `duration:` beside it (`SafeState.settle_profile`).
    `SettleProfile::settle_s(v0, decel, jerk)` is the arithmetic, one copy for
    every consumer: 3.0 m/s gives 2033.33 ms and 4.23 m/s 2525.33 ms at
    a = 2.5, j = 1.5.
- `model`: `HazardContract.{when, entry_speed_mps}`,
  `FunctionContract { members, all_of, when }`,
  `ModeContract.{window, exit}`, `SafeStateContract.settle_profile`. All
  optional and skipped when absent, so a model without them is unchanged. A
  constant name travels as `{ constant: MANUAL }`, never as a string.
- `check`, `wiring`: a path output naming a `cli:` (or `srv:`) endpoint that
  a service wires is no longer "not wired by any topic". The consumer's
  reaction walk crosses a service through exactly that edge; the warning
  fired on the island's own contract on every run.
- Field table (five new contexts: `functions.<name>`, `when`,
  `modes.<name>.window`, `modes.<name>.exit`, `safe_state.settle`),
  `docs/format-reference.md` regenerated, and `docs/launch-manifest.md`
  gains "The takeover keys", with the consumer's twelve rules.

The rules that read the keys are the consumer's (play_launch phase 83):
`when-requires-reported`, `when-field-unknown`, `ladder-window-floor`,
`window-param`, `window-unbound`, `mode-exit-target`, `mode-exit-unwired`,
a cumulative `ladder-rung-budget`, and the four `settle-*` rules.

### Tests

`types`: `the_four_takeover_keys_parse`,
`a_literal_settle_still_parses_as_before`,
`a_predicate_has_exactly_one_operator_and_a_fitting_constant`,
`a_function_map_is_closed`, `a_window_is_positive_and_names_its_parameter`,
`an_exit_needs_a_window_and_both_ends`,
`entry_speed_is_a_positive_number_in_metres_per_second`,
`a_settle_profile_names_both_parameters_and_nothing_else`,
`settle_arithmetic_reproduces_the_islands_numbers`. `model`:
`the_takeover_keys_round_trip`. `check`:
`a_service_client_in_a_path_output_is_wired`. `cargo test --workspace
--all-features` 566 -> **577 passed, 0 failed**.
## v0.1.45 - 2026-09-25

Documentation only. No grammar, no arithmetic, no API change: the workspace
Cargo version stays `0.1.6`, and play_launch need not bump its pin for this —
v0.1.44 remains the code-bearing tag.

Phase 82 made fault detection CLASS-AWARE, and three documents still described
the rule it replaced.

- **`docs/contract-theory.md`** gave the omission row as `qos.lease_duration`
  alone, omitting the mechanism-gated `sub.max_age`, and said a hazard's
  interval is "the min over them". It is min WITHIN a class and **max ACROSS**
  the classes a hazard claims — so a hazard is timed by the slowest fault it
  claims, and omitting `on:` buys no slack, which is the point of composing
  that way. Checked against `detector_interval_ms` and `interval_over_kinds`
  rather than against another document, and it agrees with
  `docs/launch-manifest.md`, which was written from the code independently.
- **Design issue #32** (capture mode) still described adding a documentation
  section that no longer exists. Its body and its original status line are
  untouched — it is a decision log — and a dated status line above them
  records that the section was removed in `2fcb4d5`, that
  `--save-manifest-dir` was never implemented and will not be under that name,
  and that what exists is `play_launch measure` for costs and
  `scripts/capture_manifest.py` for structure.
- **Appendix C** is narrowed rather than deleted, and retitled for what it now
  is. Its structure half shipped; its statistical half — an observed maximum
  times a confidence factor — manufactures a REQUIREMENT out of a MEASUREMENT,
  so the mathematics is kept as a described technique with the ruling stated:
  a bound derived from the behaviour it would check is unfalsifiable, and says
  nothing about operating conditions the run never visited. Stated as
  permanent rather than provisional.
- **`docs/slides.md`** moves capture from open items to shipped-in-part, with
  the same split.

`cargo test --workspace`: **566 passed, 0 failed**, unchanged.

## v0.1.44 - 2026-09-25

`TopicView` is public, so the transport precedence is derived in one place.
Additive — the workspace Cargo version stays `0.1.6`, and nothing that
compiled against v0.1.43 stops compiling.

### Why

The rule "a subscriber's `max_transport` first, the topic's as fallback" was
moved here in v0.1.42 (play_launch issue #0042) and play_launch's resolver
went on computing it too, because `TopicView` was `pub(crate)` and the crate
re-exported only `parse_criticality_label`. Two copies of one rule, agreeing
by discipline and a test rather than by construction — play_launch issue
#0052.

### What changed

`TopicView` and its fields are `pub`, re-exported at the crate root. That is
the whole change, and the second obstacle the issue recorded dissolved on
inspection: the view is four declared facts and holds no model reference, so
it was `ModelView::from_model` that needed a `SystemModel`, not `TopicView`.
A consumer holding only a `ManifestIndex` — which is what the resolver has at
load time, before any model exists — can build one.

The alternative shape (a two-argument `transport_ms(sub, topic)` helper) was
rejected: it makes the rule single while leaving the view private, so design
issue #55's step 2, a per-edge transport class derived from placement, would
have to be plumbed as a second argument list rather than as a field on the
shared type — and it would leave the consumer assembling the inputs itself,
which is where the precedence was hiding to begin with.

play_launch deletes its copy at the same pin bump. `cargo test --workspace`:
**566 passed, 0 failed.**

## v0.1.43 - 2026-09-25

A hazard's `on:` is a set of fault classes. **Workspace Cargo version
`0.1.5` -> `0.1.6`**: `HazardDecl.on` and `model::HazardContract.on` change
from `Option<FaultKind>` to `Vec<FaultKind>`, an API break for anything that
reads them.

### Why

`hazards.<h>.on` took exactly one class while `on_violation.on` took a list.
A guard watched by a liveliness lease AND an age limit had to drop one of
them from the claim, and the only way to name both was to omit the key. The
consumer (play_launch, phase 82) read an omitted key as "any class" and took
the minimum over every mechanism, so on the Autoware Reference Design WG's L4
design an omitted `on:` read detection 20 ms where `on: omission` read 30 ms:
saying less about the fault bought 10 ms of slack. play_launch issue #0046.

The consumer's rule is now that the detection interval must cover every
class the hazard claims (the max over the classes of the min over each
class's mechanisms). Under that rule an omitted key is the strictest reading,
and a list is a strictly more informative declaration than an omission
rather than an unspellable one. This release is the grammar half.

### What changed

- `types`: `on: omission` and `on: [omission, late]` both parse; a scalar is
  the set of one, a list keeps its written order with duplicates dropped, and
  an omitted key is the empty set. Each member meets the same closed-set
  refusal as before (`on: crash` and `on: [omission, crash]` are both "not a
  fault class"). `on: []` is a parse error, "state at least one fault class
  or omit the key", because an empty set would read as omitted, which is the
  opposite of what an empty list looks like it says.
- `model`: `HazardContract.on` is a `Vec<FaultKind>`. On the wire a set of
  one is a bare scalar -- exactly the shape a pre-v0.1.43 model carried -- and
  a larger set is a list; both read back. A single-class model is therefore
  byte-identical to what this repository wrote before, and a reader built
  against v0.1.42 still reads it. Only a model that actually carries two or
  more classes needs a v0.1.43 reader.
- `derive`, `check`, `sched` do not read the field; unchanged.
- Field table, `docs/format-reference.md` (regenerated), and the FDTI
  section of `docs/launch-manifest.md`, which now states the per-class max,
  the omitted-key reading, and when `max_age` counts toward an omission
  (only under `on_violation.mechanism: diagnostics | application`, where the
  node evaluates the age on its own clock; the rule is the consumer's,
  documented here beside the grammar it reads).

### Tests

`types`: `hazard_on_is_a_set_of_fault_classes` (scalar, list, duplicates,
omitted), and three new refusals in
`fault_reaction_closed_sets_refuse_unknown_members` (a bad member inside a
list, `on: []`, a mapping). `model`:
`hazard_on_is_a_scalar_when_single_and_reads_either_shape`. `cargo test --workspace
--all-features` 564 -> **566 passed, 0 failed**.

## v0.1.42 - 2026-09-24

A subscriber's `max_transport` reaches the model, so the shared derivation can
see it. Additive: the workspace Cargo version stays `0.1.5` and a model
written before this parses with the field absent.

### Why

`max_transport` is legal grammar on a topic AND on a subscriber endpoint, and
this repository's own documentation specified the precedence — `docs/launch-
manifest.md` §"Heterogeneous transport on a single topic" gives
`sub.max_transport ?? topic.max_transport ?? 0`. The play_launch checker
implemented exactly that. `model::SubContract` had no transport field, so the
endpoint value never reached the model, and `derive` — which reads the model —
used the topic's for every edge.

Two copies of one derivation therefore computed different route totals
wherever a contract used the override, with no diagnostic. That is the hole
left in phase 78's "one derivation, two consumers", and `derive` was
contradicting this repository's documentation, not only the consumer.

### What changed

`model::SubContract` gains `max_transport_ms`, treated exactly like `buffer`
(serde-defaulted, skipped when absent). `TopicView` keeps the topic default
and gains a per-subscriber map plus `transport_ms(sub_ep)` — override else
topic — populated only for refs that declare one, so it is normally empty.
`graph.rs` reads it per edge. The graph algebra is unchanged; only the weights
are now per edge, and the header comment says so.

`check/src/rules/scope_budget.rs` is deliberately NOT changed. It is a flat
sum over a scope's nodes and topics with no publisher-subscriber pairing, so
there is no edge for an endpoint value to attach to; honouring the override
there means giving the rule a graph, which design issue #55 lists under "not
decided". The new check test pins what it says TODAY, so a later convergence
appears as a failing assertion rather than as silence.

### The fixture, and why the old one did not help

`tests/fixtures/manifest_endpoint_transport/`: one topic with two subscribers,
one declaring `max_transport: 0ms` and one declaring none, with a scope path
per branch — because a single route total cannot fail in both directions at
once. Collocated route `10 + 0 + 20 = 30ms` (40 if the override is ignored);
remote route `10 + 10 + 5 = 25ms` (15 if the override leaks to every
subscriber).

A fixture declaring endpoint-level `max_transport` already existed
(`manifest_mixed_transport`, whose header documents its own 70-vs-80ms
consequence) — and **nothing referenced it**: no `.rs`, no `.md`, no `.toml`.
Parsing was covered; no consumer that could see the divergence ever ran it.
The new fixture is wired into two crates' tests for that reason.

Non-vacuity, both directions: reverting the edge weight to the topic's value
fails the route assertion (`left: 40.0, right: 30.0`), and making the lookup
key-blind fails the other way (`left: Some(0.0), right: Some(10.0)` for the
subscriber that declared none).

`cargo test --workspace` 560 -> **564 passed, 0 failed**.

### Docs

`docs/contract-theory.md` defined transport as coming "from the topic's
`max_transport`" in its symbol table and its series section. Corrected to the
per-edge rule the grammar and the checker already had.

## v0.1.41 - 2026-09-24

An include can carry a condition, and the conditions inside one are evaluated.
**Workspace Cargo version `0.1.4` -> `0.1.5`**: `IncludeDecl` changes shape,
which is an API break for anything that matches on it.

### Why

`includes:` was the ONE structural element in this grammar with no `if:` /
`unless:`. Nodes, topics, services, actions, scope paths and node paths all
carry them and are all filtered by `cond.rs::filter_manifest`. The
specification claimed carrying per-child conditions was what an include entry
was FOR, and neither spelling parsed.

The usage measurement argued for retiring the block instead: one fixture in
this repository uses it, no real contract does, external includes are never
loaded by the checker, and the consumer composes scopes through its own scope
table without reading `includes:` at all. The project owner ruled the other
way, on better grounds:

> Our contract should reflect the launch file structure. If the launch file has
> a condition on any X, the contract should have one too.

`IncludeDecl::Inline`'s own doc comment says it comes "from `<group>` block",
and a `<group>` is exactly what a launch author writes `if=` on. Low usage is
then a statement about adoption rather than about whether the feature belongs.
Recorded as design issue #56.

### The shape

`IncludeDecl` becomes a struct carrying `if_condition` / `unless_condition`
plus an `IncludeKind` (`External { manifest }` / `Inline(Box<Manifest>)`),
which is where every other declaration keeps its conditions. Two accessors
(`.inline()`, `.external()`) removed the `match` at all four call sites, so
the change outside `types/` is three lines.

The serde representation is `untagged` + `flatten` on purpose: the old
externally-tagged enum serialized as `{"External":{"manifest":...}}`, which
the parser could not read back. A serialized include is now the YAML the
parser accepts.

### The spellings

- External: `if:` / `unless:` beside `manifest:`.
- Inline: at the nested manifest's root, beside `nodes:` / `topics:`.
- A root condition on a STANDALONE manifest is refused, naming the include
  entry as where it belongs -- at a root nobody includes it would select
  nothing, and silently ignoring it is the failure mode phase 69 removed.

### The filtering, including the part that is easy to get wrong

`filter_manifest` retains includes on their condition and clears it on
survivors, like every other entity. For refs into a scope
(`include_name/group_name`), the existing mechanism is reused rather than
duplicated: conditional include names join the `conditional_nodes` set, and
SURVIVING include names join the owner set. Both halves are load-bearing --
adding only the first silently drops every ref into an include that survived
its own `if: "true"`.

**Conditions inside an inline include are now evaluated too.** The filter
walked the outer include and never recursed, so a node declaring
`if: "false"` inside a surviving group stayed, with its condition still set --
making it the one surviving entity in a filtered manifest that kept one. That
gap predates this release and was invisible while the container itself could
not be filtered. Recursion runs after the outer retain, so a dropped include
is never walked.

### Tests

Six added, `cargo test --workspace` **554 -> 560**, 0 failed. Each new
behaviour was checked by removing the code that implements it and watching the
test fail with the symptom the issue described; the ref-cleanup control
(a ref into an UNCONDITIONAL missing include is kept, so the cleanup cannot
swallow a typo) passes before and after, as a control should.

## v0.1.40 - 2026-09-23

One behaviour fix, in `derive`: `MapperNode::scope` now carries the node's
ROS NAMESPACE instead of the owning launch-file scope id. Issue 52 R5, the
last seam of the shared derivation, and the reason both consumers carried a
one-line FQN workaround. The workspace version stays `0.1.4`: no API
changes shape, only what one field holds.

`sched`'s `[[assign]] scope =` selector matches a node whose scope equals
the selector or is a descendant of it (`scope_selector_matches`,
`sched/src/resolve.rs`), so the field has to be the namespace:
`/perception/lidar` for `/perception/lidar/a`. `derive` copied
`NodeInstance::scope`, which is a different tree. The two agree only when
every launch scope pushes exactly its own namespace segment.

The failure was silent, not loud. On a model with one launch scope `/`
holding `/perception/sensor_node` and `/control/control_node`, every node
carried the scope `/`, so `[[assign]] scope = "/perception"` selected
nothing and those nodes fell to the default tier. No error was raised: a
selector is an error only when it matches no node in the SYSTEM, and `/`
always matches.

`NodeView::scope` is unchanged and still the scope id, because `graph.rs`
tests scope-path subtree membership with it. Both meanings are real; only
the mapper field was wrong about which one it wanted.

The golden `RankedPlan` snapshot is byte-for-byte unchanged, as it must be:
scope feeds tier binding, not the order. Three tests in
`derive/src/tests.rs` hold the fix, one of them end to end on the
`timer_chain` fixture.

**For consumers.** play_launch and nano-ros may drop their FQN workaround
on this tag. Keeping it is harmless, since deriving the namespace of a
namespace is the namespace, so the two sides can migrate independently.

## v0.1.39 - 2026-09-23

Documentation only, plus five stale strings in code. No grammar change, no
arithmetic change, no API change: the workspace version stays `0.1.4` and a
contract that parsed at v0.1.38 parses here.

v0.1.38 fixed the EXAMPLES in the hand-written docs and left the prose and the
arithmetic unverified. This release checks both against the source, one
document at a time.

### The specification describes the language that exists

`docs/launch-manifest.md`: a mechanical diff of the generated
`docs/format-reference.md` against the prose found **six live fields the spec
never mentioned** — `nodes.<n>.params:`, `nodes.<n>.concurrency.exclusive:`,
the whole `functions:`/`modes:` vocabulary, `severity_levels:`, and the
subscriber's `buffer` and `on_violation`. That gap is now zero. Retired
spellings are collected into one fifteen-row table, each naming its
replacement and the phase that removed it.

Three field errors: every `external_topics:` example used the deprecated
`external:` key rather than `side:`; `max_response` sat under a heading
implying `cli:` accepts it (that spelling is a parse error) and was marked
"Not checked" when it is read as a deadline and by `response-blocking`; and
`version:` was documented as required when the parser defaults it to 1.

### The arithmetic is stated as it computes

Most of it had never been written down at all. Now documented, each citing
its implementation: derived rates, the derived route and its cost, FDTI and
FRTI, criticality, and the mode ladder.

Two formulas were WRONG rather than missing, and both in the direction that
reads as correct:

- **Fan-in rate.** `contract-theory.md` asserted `f = min(f_A, f_B)`
  unconditionally and `slides.md` had a table row saying the same. It is the
  SUM of the input rates without `sync:` — one callback fires once per
  message on EACH topic it is registered for — and the min only with it.
  Taking the min in both cases understates a fan-in node's load by exactly
  the factor that decides whether it fits.
- **Sampling cost.** The theory document gave `S = Sum(P_i + C_i)` and
  attributed the verdict to `scope-sampling-feasibility`. `sampling_cost_ms`
  is the sum of the sampling PERIODS alone, which is what that rule judges;
  `P_i + C_i` is the traversal cost, which is what the mapper's feasibility
  check sums.

Also corrected: `max_age` was described as runtime-only (`lifespan-age` reads
it, and it is an FDTI mechanism); a `max_age`-versus-budget consistency check
was documented that exists nowhere; `qos-match` was said to run per
satisfiable arg model when it has no arg logic at all; `consistency` was said
to merge three fields when it merges five; and the example diagnostics
throughout the spec were invented rather than the strings the rules emit.

### The scheduling document had gone stale at the crate boundary

`docs/scheduling.md` still said "this derivation is per-consumer", which
v0.1.37 made false — `derive/` is the one derivation both consumers call, and
its fact rules are not the ones the old table listed. It also claimed `sched`
has no `types` dependency (it does, for `Duration`), described a submodule
that does not exist, called `ResolvedTier` a 13-field record (14), and gave
the apply layer as `sched_setscheduler(2)` rather than `sched_setattr(2)`.
The v0.1.38 tie rule is now taught as the general rule rather than a footnote,
including why `ResolvedTier::posix` stays `None` for the two simple mappers.

### The design log reads as history

`docs/design-issues.md` keeps every entry's body and vocabulary — an entry
explaining why `chains:` was removed must keep saying `chains:` — and gains a
status legend and per-entry status lines. Two entries were contradicted by
the code rather than merely dated: **#50** records a decision to drop
`min_latency` that was REVERSED in phase 67 and never written down, and
**#52** still said "no code yet" while R1-R4 had all landed and `derive` had
shipped as the fifth workspace member.

### The doc test could not see a class of example

`sched/tests/docs_yaml.rs` matched a fence with `trim_end()` and no
`trim_start()`, so every INDENTED fence was invisible to it — and three
existed, two of them teaching a spelling the parser rejects. A guard that
cannot see a class of example is worse than no guard, because it reads as
coverage. Fixed, with bodies dedented by the fence's own indentation so an
indented block is not judged on its leading spaces. **45 blocks parsed, 2
expect-error, 2 skipped, 49 total** — up from 40 blocks, of which five were
unreachable.

### Five strings in code

`NodeDecl.criticality`'s doc comment still said the field is "advisory, not
schema-enforced" and that unrecognised values "are ignored, never a parse
error" — false since phase 70 made it a closed set, and predating phase 72,
which made the label a consequence. `scope-budget` printed the retired
`max_transport_ms` in a diagnostic authors read. Three module docs named
`max_interval_ms`, `timeout_ms`, `max_drop_rate` and `rr_timeslice_us` as if
they were current field names.

### Known divergence, not fixed here

A subscriber's `max_transport` is legal grammar and the checker honours it
(preferring it over the topic's, for the heterogeneous-transport case it was
added for), but `model::SubContract` has no transport field, so `derive`
reads the topic's value alone and the two copies of one derivation compute
different route totals wherever a contract uses the override. Filed as
play_launch issue #0042; fixing it needs a model field and a lowering, which
is a release of its own.

## v0.1.38 - 2026-09-22

Three issues filed against `ea5cbea` from the 2026-09-18 safety-island runs,
tracked in play_launch's tracker (`docs/issues/0037`, `0038`, `0039` there —
this repository has none of its own). The workspace Cargo version stays
`0.1.4`: `mod consistency` was private, so the rule's removal is not an API
change, and `rr_policy_for_ties` is `pub(crate)`.

### The checker honours the escape hatches the grammar offers (#0037)

Three rules ignored `external:`, each checkable by reading the rule beside the
type it consumes:

- `dangling-entity` warned on a topic with no publishers or no subscribers
  without reading `topic.external`, while the SAME rule read `svc.external`
  and `act.external` through `server_is_external`. The topic branch now skips
  the no-publishers warning for `pub | both` and the no-subscribers warning for
  `sub | both`, through a `topic_side_is_external` shaped like its service
  twin, and also reads the manifest-level `external_topics:` block. Key
  matching there is exact plus leading-slash normalisation: a `topics:` key may
  be relative, and resolving that needs a scope namespace this crate never
  sees.
- `service-wiring` warned for a `cli:` endpoint whose service was marked
  `external: server` — the exact case `dangling-entity`'s own header calls
  normal and exempts. Both rules now agree, through one `has_a_server`.
- `consistency` was a registered no-op whose body was a comment about phase
  34.5, counted in the documented 20 rules. Removed; the registry is 19. The
  id stays live because the real cross-scope rule is the consumer's, which
  emits it from seven sites in `manifest_loader.rs`, and `--rule` is a free
  string list, so `--rule consistency` still filters real diagnostics.

Eight tests, including two negative controls (`external: sub` still demands a
publisher; `external: client` still warns) and a registry test pinning 19
rules with unique ids. Verified non-vacuous: with `check/src/rules` stashed, 6
of the 8 fail and the 2 controls pass.

### Equal periods, equal priority (#0039)

`rate_monotonic` sorted by rate and broke ties by NODE NAME, giving two 30 Hz
nodes priorities 40 and 30 — a policy statement (this node preempts that one)
whose policy was the alphabet, so renaming a node changed who preempts whom.
The crate's own `chain_aware` already did the opposite: an exact tie collapses
into one rank and then takes a `SCHED_RR`-if-the-slice-fits decision, warning
`UnmitigatedPriorityTie` where FIFO cannot be made fair. The three mappers now
agree.

`rank_groups` collapses consecutive nodes with exactly equal `rate_hz` /
`deadline_us` into one group; the spread runs over DISTINCT values, and one
tier per rank carries all tied nodes as sorted `members`. `chain_aware`'s
decision is reused rather than reimplemented: `rr_policy_for_ties` now takes a
period closure instead of `&MapperInput`, which was necessary rather than
cosmetic — it read each node's period off `node.paths`, which the two simple
mappers never populate, so they would have seen `None` on every tie and could
never have derived RR.

Consequences worth knowing downstream:

- A multi-member tier names itself after the shared fact (`rate_hz=30`); a
  one-member tier still names itself after the node, so nothing moves for
  untied plans. play_launch's `flatten_to_one_tier_per_node` explodes grouped
  tiers before applying overrides.
- Band-compression ties take the same decision, deliberately. Five distinct
  rates in a three-level band already produced equal priorities, silently
  FIFO; judging a mapper-created tie by a different rule than a derived one
  would be a third policy. On a platform file that states `rr_timeslice`, such
  a plan can now carry `SCHED_RR` where it carried `SCHED_FIFO`, and where the
  slice does not fit a warning appears that was previously absent.
- `ResolvedTier::posix` stays `None` for these two mappers, so RR is expressed
  in `sched_class` only. Filling the typed placement would be more consistent
  with `chain_aware`, but play_launch's `derive_reservations` and
  `report_jitter_placement` both test `tier.posix` for real-time-ness, so every
  `rate_monotonic` tier would become reservation-eligible and stop producing
  jitter warnings.

`deadline_monotonic` had the identical test protected by the same omission
(the issue named only `rate_monotonic`) and got the same fix.
`derive/tests/snapshots/contract_derived_chain.ranked_plan.txt` does not move:
it snapshots `chain_aware_rank`, which this does not touch.

### The prose says what the grammar accepts, and a test keeps it that way (#0038)

`docs/format-reference.md` is generated and was correct; the hand-written docs
taught `max_drop_rate`, topic-level `max_consecutive`, `_ms`/`_us` spellings,
the removed scope-interface blocks and the deleted chain rules — all parse
errors or deletions at HEAD. A contract author copying the first example under
"drops" or "timing" got a parse error whose hint named a key the doc never
showed.

`sched/tests/docs_yaml.rs` feeds every fenced yaml block in `README.md` and
`docs/*.md` to the parser that owns it (a top-level `target:`/`mapper:` makes
it a platform file, everything else a contract) — 40 blocks, 38 parse, 1
marked `expect-error` (the `chains:` migration example), 1 marked `skip` (a
shape sketch whose body is an ellipsis). Markers are HTML comments carrying a
required reason. This is the part that keeps the prose from drifting again.

Two things the test found that no issue listed:

- **`if:` on an include is a parse error in both forms**, and `IncludeDecl`
  has no field to store a condition while `filter_manifest` never filtered
  includes — so the documented claim that "the include entry exists to carry
  per-child conditions" was never true. The examples and the prose now say what
  the grammar does; whether per-child include conditions SHOULD exist is a code
  question, not a doc one.
- **Node paths do accept `drop:`** — the schema allows it, `drop-sanity`
  checks it, and two fixtures author it, against the doc's "node paths have
  latency only".

`cargo test --workspace`: 551 passed, 0 failed.

## v0.1.37 - 2026-09-21

Design issue #52 (`docs/design-issues.md`): one derivation of the
scheduling mapper's input for both consumers. Before this release
play_launch (`sched_derive.rs`) and nano-ros (`mapper_input.rs`) each built
the `chain_aware` mapper's `MapperInput` from their own view of the system
and disagreed on the trigger, the chains, the criticality,
`claims_concurrency`, `rate_hz`, `deadline_us` and `exec_ms`. The model now
carries every fact the checker resolves per entity, and one function in
this repository derives the mapper's input from it. Landed as four units:
R1 `9563b54`, R2 `2367972`, R3 `13c3f63`, R4 (this release).

The workspace Cargo version stays `0.1.4`. Every model change below is
additive, `SCHEMA_VERSION` stays 1, an older model parses with the new
fields absent, and no manifest key was added (the format reference and the
`types` field table are untouched). The new crate is the fifth workspace
member; nothing that existed changed its signature.

### Model (R1): the checker's facts, per entity

`ros-launch-manifest-model`, all `Option`al or empty by default, absent from
the wire form when unset:

- `PathContract.trigger: Option<sched::EffectiveTrigger>`, the value of
  `PathDecl::effective_trigger()` at resolve time, serialized in the
  adjacent `kind`/`value` shape the `sched` crate already used
  (`{ kind: timer, value: { rate_hz: 100 } }`, `{ kind: input, value:
  [..] }`, `once`, `spontaneous`, `unclassified`).
  `PathContract::effective_trigger()` reads it.
- `PathContract.sync: Option<SyncContract { policy: exact | approximate |
  timeout_any, max_interval_ms, timeout_ms }>` and
  `PathContract.min_latency_ms: Option<f64>`.
- `SubContract.buffer: Option<BufferContract>`, `latest` | `queue`, the
  discipline of a `state: true` subscription.
- `Contracts.severity_levels: Vec<String>` (empty = the ISO 26262 default)
  and `Contracts.node_criticality: BTreeMap<String, sched::Criticality>`,
  the EFFECTIVE criticality after the hazard derivation (hazards decide
  first, the label where none reaches), keyed by node FQN. The advisory
  string on `NodeInstance.criticality` stays for dashboards; the mapper
  reads the map.
- `PathContract.input` no longer documents "Empty = periodic (timer-driven)".
  That convention was retired with Vocabulary v2 in the `types` crate; the
  trigger fact is the field above. The rule for a model without one:
  `trigger: None` reads as `Unclassified`, never as a timer, so a model
  resolved by a pre-`v0.1.37` play_launch ranks nothing, loudly, instead of
  something wrongly.
- `Contracts::is_empty` now also counts `node_concurrency`, which it had
  missed.

The golden model (`model/tests/golden/perception.system_model.yaml`) gains a
100 Hz timer path carrying every per-path fact, and a test loads the golden
text with all six keys stripped to prove the pre-migration form still
parses.

### The `derive` crate (R2): one function from the model to the mapper

`ros-launch-manifest-derive`, depending on `model` and `sched` (the reverse
is impossible: `model` already depends on `sched`), so `sched` stays
parser-free and `model` stays a schema. Its API:

- `mapper_input_from_model(&SystemModel, &DeriveFacts) -> (MapperInput,
  DeriveReport)`: one `MapperNode` per `structure.nodes` entry, paths from
  `contracts.node_paths` (trigger, `max_latency_ms`, `max_jitter_ms`,
  `miss`, inputs, outputs); `criticality` from `node_criticality` first and
  the parsed label second; `rate_hz` = the fastest `Timer` trigger among
  the node's paths and nothing else; `deadline_us` = min over path
  `max_latency_ms` and `srv_endpoints.max_response_ms`;
  `claims_concurrency` by play_launch's merged-group rule (the one that
  models an executor; it differs from nano-ros's old rule on `[[a, b],
  [c]]` over `{a, b, c}`); `legacy` left `None` for the `.toml` bridge.
- `resolve_chains(&SystemModel, &DeriveFacts) -> Vec<ResolvedChain>`:
  play_launch's `manifest_graph::{build_global_graph,
  subgraph_for_scope_path, critical_path}` ported from `ManifestIndex`
  onto the model (`structure.topics`, `node_paths` inputs and outputs,
  `sub_endpoints.state` to break cycles, `structure.scopes` for the
  subtree, `scope_paths` for the budget). One chain per scope path with a
  `max_latency_ms`; timer paths are boundaries at `period_ms = 1000 /
  rate_hz`, the rest segments; criticality is the max over members.
- `DeriveFacts { path_exec_ms: BTreeMap<"<node FQN>/<path>", f64>,
  node_exec_ms: BTreeMap<"<node>", f64> }` and
  `DeriveFacts::exec_ms_for`: the consumer's cost facts, the one input the
  model does not carry. play_launch fills `node_exec_ms` from the platform
  file's `budget_us`, nano-ros fills `path_exec_ms` from its `[wcet]`
  profile. A node budget is attributed only when the node has exactly one
  path, and the same rule applies to `MapperPath::exec_ms` and to chain
  boundaries. No WCET is invented.
- `DeriveReport { paths_without_trigger, chains_resolved, chains_skipped:
  Vec<SkippedChain { scope_path, reason: ChainSkip }> }`, `ChainSkip` being
  `NoBudget | NoEndpoints | Cycle | NoRoute | NoPathOnRoute`, so a consumer
  can say which paths a stale model left unclassified and why a scope path
  produced no chain, instead of silently ranking nothing.
- `derive::view::ModelView` (the model as the derivation reads it) and
  `derive::graph` (the causal graph, subgraph and critical path) are public
  for consumers that explain a route; `parse_criticality_label` is
  re-exported.

Authored `topics.<t>.rate_hz` and `pub.<ep>.min_rate_hz` are derive-only
for the scheduler from here on: runtime promises the monitors read and the
resolver keeps checking against the timers (`rate-mismatch`,
`min-rate-mismatch` stay warnings; `derivable-rate`, `derivable-min-rate`
stay infos), but no mapper reads them. The one visible change is to
`rate_monotonic`: a node with no timer path has no rate to be monotonic
about and lands on the default tier, where `chain_aware` already put it.

### Parity (R3): the fixture and the golden snapshot

- `derive/tests/fixtures/contract_derived_chain.system_model.yaml`:
  play_launch's `contract_derived_chain`, resolved by the 0.10.0 binary
  (identical to 0.11.0's resolution for this launch) with R1's fields
  filled by hand from the contract; its header lists the four hand edits.
  play_launch phase-78 W1 re-emits it and phase-78 W2's `from_dump ==
  from_model` gate is what proves the hand copy right.
- `derive/tests/snapshots/contract_derived_chain.ranked_plan.txt`: the
  `{:#?}` text of `chain_aware_rank(&mapper_input_from_model(fixture, no
  facts))`, compared byte for byte by `derive/tests/parity.rs`
  (`UPDATE_RANKED_PLAN_SNAPSHOT=1` re-takes it). Both consumers' gates
  compare against this text: control > filter (one segment) > sensor tick
  (the 100 Hz boundary), one `ChainFeasibleWithoutWcet` naming the
  boundary. Authored rates added at 7 Hz to every topic and publisher, and
  then removed, rank to the same text and the same `MapperInput`.

Two seams R3 found that the consumers must reconcile when they pin this
tag:

1. The scope-path key. The model documents `contracts.scope_paths` keys as
   `"<scope id>/<path name>"` (`bringup.launch.xml/points_to_cmd`), and
   `resolve_chains` splits the key at its last `/` to find the scope.
   play_launch 0.11.0's resolver writes `/bringup.launch.xml/points_to_cmd`
   (`model_builder::fqn` prepends a slash the scope id does not carry), and
   read as emitted the derivation finds no scope `/bringup.launch.xml` and
   resolves no chain. The fixture is normalised to the documented shape;
   play_launch phase-78 W1 must emit that shape (or the model's doc must
   change, which it did not here).
2. The one-path budget rule on a multi-path timer node. play_launch's
   `sched_derive.rs` gave a node's `budget_us` to `MapperPath::exec_ms`
   only when the node has one path, but gave it to the chain BOUNDARY
   whatever the path count. The crate applies the one-path rule in both
   places: on the fixture with a second timer path on the sensor and a 2 ms
   node budget, play_launch counted 12 ms of sampling cost with no warning;
   the derivation counts 10 ms, says so (`ChainFeasibleWithoutWcet`), and
   reaches 12 ms only from a per-path fact
   (`DeriveFacts::path_exec_ms`). A consumer that wants the old number
   supplies the per-path fact.

### Fixed (R4)

- `chains_from_view` linked a hop whose declared path carries no trigger
  fact as a segment member, so a pre-R1 model ranked one item where the
  design says it ranks nothing (a hop is attributed to a path by the
  output it publishes, which needs no trigger). Such a hop is now skipped
  like an undeclared node; a route left with no classified hop is reported
  as `ChainSkip::NoPathOnRoute`. The snapshot is unchanged.

### Migration order

rlm ships this tag; play_launch pins `v0.1.37`, lowers the new fields,
lands parity test 2 and deletes its derivation, ships as 0.12.0; nano-ros
bumps both pins, replaces `mapper_input.rs` with a `DeriveFacts` builder and
one call, lands parity test 3 and re-resolves its models. Until a
consumer's pin moves, a model it resolved carries no `trigger`, and the
shared function ranks nothing on it; `DeriveReport.paths_without_trigger`
is what makes that visible.
