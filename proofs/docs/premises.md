# The premises of the response-time check

`Check.answer` and `Check.answerAll` (`Check/Response.lean`) say `bounded` only
when the numbers pass and every premise below holds. This page collects the
premises in one place. The Lean sources stay the authority: where this page
and a docstring disagree, the docstring is right and this page is stale.

A premise is in one of four states:
- **checked**: the checker reads a fact for it and refuses (`unanalysable`)
  when the fact is broken or not stated;
- **assumed**: nothing reads it, and `bounded` is true only of runs that meet
  it;
- **host**: a property of the platform, stated through the facts but not
  observable to the checker;
- **monitored**: nothing in the checker reads it, the realizer watches runs
  for it, and `bounded` covers only runs where the monitor saw it kept.

## The scheduling model (`Rta/Levels.lean`)

One core. Fixed priority with preemption thresholds: levels are scheduled by
priority with preemption between them, and a started job holds its
`threshold`, which is at least as urgent as its level. Level 0 is the most
urgent, and rank 0 inside a level. A run obeys rules 1 to 6, the fields of
`Obeys`:

| Rule | Field | Meaning | State |
| --- | --- | --- | --- |
| 6 | `releases`, `in_order` | releases keep the period and the jitter, in index order. A bound reads `releases` only of the tasks of its callback's level and the more urgent ones (`ObeysCut`, `RunsCut`); a less urgent task holds it up only by blocking | assumed |
| 1 | `cost_le`, `only_pending` | no job costs more than its task's cost; only released, unfinished jobs run | assumed |
| 2 | `never_idle` | the CPU is never idle while a job waits | assumed |
| 5 | `start` | a job starts only when no job of a more urgent level waits | assumed |
| 3 | `preempt` | a started job is preempted at once by a level more urgent than the level it holds: its threshold, or the ceiling of a lock it holds (`held`) | assumed |
| 3, 4 | `hold` | and by no other: while it is unfinished, only jobs of a level more urgent than the level it holds run | assumed |
| locks | `frozen` | the ceiling protocol: the level a job holds changes only while it runs, as it takes or lets go of a lock. Asked only of a core with no priority-inheriting lock (`Core.inherit = false`) | host |
| locks | `sections` | a stretch at a held level more urgent than its threshold, while a job of that level or a more urgent one waits, is one critical section, no longer than the stated one (`Core.critical`); sections taken back to back count as one. A lock let go per piece with a handoff to the most urgent waiter meets it with one piece as the section. Under priority inheritance it rests on: sections do not nest, a holder's level rises only while it holds a lock and does not run, and a lock is let go only while its holder runs | host |
| locks | `SingleLevelPlain` (`PlainTaken`) | a plain lock whose takers are all on one level `l` (rlm #138): only a job of a stated taker holds it, and only while it is released and not done, from its first instant on. Under `hold` no job of level `l` then runs while another holds it (`SingleLevelPlain.runs_more_urgent`), so no taker waits for it (`never_waits`), and the check analyses it as a ceiling lock at `l`, which raises nobody (`ceiling_at_own_level`). A real run meets it only on one CPU, with no critical section that suspends, no yield to a job of the same level while holding, and no mutex shared with another process; the realizer **monitors** these, and `answer_sound_plain` covers only runs where they were seen kept | monitored |

`hold` with `threshold ≤ level` means **a job runs to completion against the
jobs of its own level**. A scheduler that can preempt a started job in favour
of one of the same level does not obey the model. Linux `SCHED_RR` between
threads of one priority is such a scheduler: at slice expiry it requeues the
running thread behind its equals. No theorem here covers it.

Inside a level, rule 5 is `InRankOrder`: jobs start in the order of `ahead`
(rank, then index). **Equal ranks mean any order** (rlm #139): between tasks
of one level and one rank there is no rule (`not_ahead_of_equal_rank`), so the
executor may serve them in any order, a different one in each pass, and every
bound holds for each such order. A plain node whose periodic callbacks stock
rclcpp serves in no stated order is stated that way. The check charges a task
every other task of its level and rank as it charges one ranked ahead (their
jobs up to each of its starts, never a blocking), so a claim is answered
exactly as with the task ranked last among them (`answer_congr_behind`): the
bound of the worst order. `Check/EqualRankExample.lean` has a run that serves
two such tasks in both orders, with the premises holding of it. Distinct
ranks are answered as before.

## Premises the checker reads (`CoreFacts`)

Every field is a premise. A field that is `none` counts as broken.

| Fact | Scope | Refusal | Meaning |
| --- | --- | --- | --- |
| `task` | core | (wrong answer, not a refusal) | **everything that runs on the core**: callbacks, the RMW backend's tasks, interrupt handlers, the kernel tick, the session drain. The check cannot see a missing task, and without it `bounded` can be false |
| `budgeted` | core | `budget` | a budget (a server, or real-time throttling) holds a task back |
| `suspends` | core | `suspension` | a job waits mid-run |
| `locks` | core | `lock` | tasks share a lock. With `lockFacts` (format 3's `lock_facts`) and `nested = some false`, judged when every lock is under a ceiling protocol or priority inheritance, with a ceiling at least as urgent as every taker (under inheritance, the most urgent taker's level) and every taker's section stated. The blocking must then cover the longest lower section on a lock with a ceiling at the callback's level or more urgent; with any inheriting lock, the sum over every less urgent task of its cost, if it blocks by its threshold, or else its longest such section (`share`). A plain lock is judged only when every taker is on one level, as a ceiling lock at that level (rlm #138, `LockFacts.ceilingIn`, its stated ceiling not read), under the monitored premise `SingleLevelPlain`; a plain lock with takers on two levels or more, or with none, is refused |
| `tail` | core | `tail` | a pass does work of its own after its callbacks. With each level's tail cost stated (`answerTail`, format 2's `tail_cost`), the tail is charged to every job of its level instead, and the core is judged; a level where a task's threshold is above its level is still refused. With each task's own tail cost stated (format 4), it is charged to that task's jobs only (`answerTaskTail`, or `answerOwnTail` for a bound to the end of the callback); a task with a tail cost whose threshold is above its level is refused |
| `slot` | level | `queue` | which tasks share a queue; unstated, a level with two or more tasks is refused |
| `bursts` | level | `burst` | one dispatch can run several jobs of a task; `answerAll` judges such a level when each such task responds within strictly less than its period. With each task's own tail and `R` to the end of the callback, `answerAllOwnTail` judges it when each such task's job, its tail included, ends strictly within its period, a bound the check derives from that task's numbers (rlm #142); `answerOwnTail` refuses it |
| `waits` | level | (switches to the pass count) | a job can wait one more pass of its level; `Rta/Passes.lean` bounds such a level by counting passes |
| `rel` (format 5's `releases`) | the callback's level and the more urgent ones | `releases` | whether a task's releases are proved to keep its period and jitter (`Check/Releases.lean`); absent is proved. A less urgent unproved task refuses nothing. The cut is by level, so a task on the callback's level ranked behind it counts. Format 5 answers `invalid` first, then `releases`, then the refusals above in their order |

A period of 0, a threshold less urgent than its level, or tasks of one slot
that differ in level or rank are refused as `invalid`.

## Premises of a charged tail (`Check/Tail.lean`)

Read only when a tail is stated with its cost. Nothing proves them.

- A tail runs on the worker of its pass, right after that pass's last
  callback, and the worker takes no job of its own level before it is done.
- While it runs, the worker holds the level the job before it held.
- A tail of level `l` costs at most its stated cost, kernel overheads included.
- A pass that ran no callback has no tail: work the executor does when it wakes
  with nothing to run is a task of its own.

## Premises of each task's own tail (`Check/OwnTail.lean`)

Read only when a tail is stated with each task's cost (format 4). Nothing
proves them; `answerOwnTail_sound` takes them as `Runs` of the charged facts
and a `TailSplit` of the run.

- A job of task `i` causes at most its stated tail cost `tc i` of tail work,
  kernel overheads included, and its callback costs at most `C_i`
  (`TailSplit.tail_le`, `callback_le`).
- That tail runs at `i`'s level on the worker of the job that caused it,
  right after the callback, and the worker takes no other job before it is
  done: the job the scheduler's rules speak of is the callback followed by its
  tail (`TailSplit.split`), so a job of `i` costs at most `C_i + tc i`.
- While the tail runs, the worker holds the level the callback held. The check
  asks that a task with a tail cost has its threshold at its level, and
  refuses (`tail`) one that holds a more urgent level.
- The callback runs first in its job, so it has ended once the job has had the
  service the callback needs (`TailSplit.callbackDone`). With `r_ends:
  "callback"` the bound is on that instant; every other job that can delay it,
  earlier jobs of the same task included, is charged its tail.
- A component that ticks once for several of its callbacks in one pass is
  charged once per callback. That is more than it does, and so passes.

**On a level whose callbacks burst** (rlm #142, `Check/OwnTailBursts.lean`).
`answerAllOwnTail_sound` takes `RunsAll` of the charged facts: on such a
level, rank order except as a burst allows (`RankOrderUnlessBurst`), or the
pass rules except as a burst allows (`Passes` with `BurstAt`) where a task of
the level waits one more pass. A burst start is one of a task whose earlier
job was still pending, tail included, at or after the burst job's release;
the check asks each task that may burst to end its whole job, tail included,
strictly within its period, so no such start happens, and the level is in
order. Both executors meet these premises:
- **Whole drain** (nano-ros today), one dispatch runs a subscription for every
  waiting message: these are its premises as stated.
- **Option C** (nano-ros from 2027-01-05), a dispatch runs only the messages
  that waited when it began, giving way by rank: every start out of turn it
  makes (`OptionCAt`) is a burst start, since the dispatch's first job was
  pending when it began and the later one was released by then
  (`Rta.burstAt_of_optionCAt`). `RunsAllCut.of_optionC` builds the premises
  from option C's, and `answerAllOwnTail_sound_optionC` states the bound under
  them. A level where option C keeps a backlog (a burster not done before its
  next message) is `not_shown` here: only option C's window bound
  (`Rta.response_from_nominal_passes_option_c`) judges a backlog, and no check
  uses it yet, with or without a tail.

**A tail under the executor's lock** (rlm #129, D5). Where the executor's
levels share one lock and its tails run under it, the facts state that lock
as an ordinary lock (format 4's `tail_lock`, naming one of `lock_facts`):
ceiling at the most urgent level sharing the executor, every task with a tail
cost a taker. Its blocking is the longest hold of a less urgent taker, once
per busy period, through the lock rules above.
- The executor states how it holds the lock over a tail, per piece or the
  whole tail, and whether letting it go hands it to the most urgent waiter.
  Unstated, either is a missing fact, and the check refuses (`tail`).
- Per piece with a handoff, a taker's section is its hold work plus its
  longest piece, stated. Otherwise it is the callback in progress plus the
  whole tail, and the check refuses a section below `C + tc`.
- While inside the lock the tail holds its ceiling. A task with a tail cost may
  then have a threshold other than its level, as long as it is no more urgent
  than the ceiling; every other task with a tail cost still needs its
  threshold at its level.

**Request pieces** (rlm #129, D3). A set-parameter or lifecycle request's
piece of work runs at most once per request, and requests are at least the
service's contract `min_interarrival` apart, so the piece is an ordinary
sporadic task: at its level, threshold = level, cost the piece's cost, period
the `min_interarrival`. It needs no premise or proof of its own; an unstated
spacing leaves the task unstated, which the check cannot see (`task` above).

## Premises nothing reads

- Every cost includes the kernel's overheads.
- The executor follows rules 1 to 6, and on a level that works in passes the
  rules of passes. The evidence is the executor's own, not a proof.
- Arrivals keep to the stated periods and jitter. For a subscription, one
  stream per publisher, at the rate its contract states.

## Host premises

What the platform must give for the facts above to be true. See
`docs/design/guarantees.toml`, entry "Host premises", and
`docs/design/host-facts.md`.

- The preemption model is fully preemptive (for Linux, `PREEMPT_RT`), so a
  more urgent level does preempt at once (rule 3), within the stated kernel
  latency.
- Real-time throttling is off. On Linux that needs `sched_rt_runtime_us = -1`
  and, from 6.12, a fair server runtime of 0 on every CPU (debugfs, root
  only). Without both readings, `budgeted` is `some true`.
- Interrupts, CPU frequency and memory residency are counted in the costs or
  stated as tasks.

## Linux scheduling classes

How a Linux plan maps onto the model. This is a reading of the model, not a
theorem about Linux.

| Configuration | Covered by |
| --- | --- |
| `SCHED_FIFO`, distinct priorities, one thread per task | `answer_sound`: level = priority order, rank 0, threshold = level, distinct slots |
| `SCHED_FIFO`, several threads at one priority | `answer_sound`: one level, rank 0, distinct slots. A thread that a more urgent one preempts stays at the head of its priority's list, which `hold` needs. A job that blocks or calls `sched_yield` goes to the tail: that is `suspends` |
| `SCHED_RR`, several threads at one priority | not covered: slice expiry breaks `hold`. Standard analysis only |
| `SCHED_DEADLINE` | not covered: a budget (`budgeted`) |
| `SCHED_OTHER` | not analysed (`Priority::Default`) |
| a mutex shared between threads, `PTHREAD_PRIO_PROTECT`, ceiling set to the most urgent taker's priority | `answer_sound` with `lockFacts`, protocol `ceiling`: the holder runs at the ceiling (`held`), and changes it only while it runs (`frozen`) |
| a mutex shared between threads, `PTHREAD_PRIO_INHERIT`, sections not nested | `answer_sound` with `lockFacts`, protocol `inherit`: several less urgent threads can block, one job per task (`one_early_of_task`), each for its `share`; the blocking covers their sum. The tighter per-lock sum is not proved |
| a mutex shared between threads, `PTHREAD_PRIO_NONE`, every taker on one level, on one CPU, with no suspension or same-level yield while holding (monitored) | `answer_sound_plain` with `lockFacts`, protocol `plain`: analysed as a ceiling lock at the takers' level, which blocks no other level (rlm #138) |
| a mutex shared between threads, `PTHREAD_PRIO_NONE`, takers on two levels or more | not covered: unbounded priority inversion |
| a mutex shared with another process (Fast DDS shared-memory transport, play_launch #244) | not covered: its other takers are no task of the core. `meta.middleware_env` is the evidence that none is in use |
