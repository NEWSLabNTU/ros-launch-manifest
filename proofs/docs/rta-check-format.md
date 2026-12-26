# The `rta-check` case format (draft)

**Status: stable from v0.3.70, format 5.** A released format number never
changes meaning. New facts get a new number, and an older number stays
decodable unless the CHANGELOG says it is refused (since v0.3.70, formats 1
to 4 naming `releases` are refused). `lake exe rta-check` (`RtaCheck.lean`)
reads it. It covers response-time claims on one core. Certificates for chain
or hazard bounds are a different format, which does not exist yet (rlm #30).

`rta-check` checks response-time claims with `RlmProofs.Check.answer` and
`answerAll` (`Check/Response.lean`). It adds no logic of its own: it decodes a
case, calls the checker, and prints its answer. Three tools are meant to share
the format:
- nano-ros's Rust port of `Check.answer`, which runs a differential test
  against this executable on exported cases;
- nano-ros #6657's export of the cases its `rta` analysed;
- play_launch's response-time engine (`ros-launch-rt-engine`), whose verdicts
  are checked as certificates.

## Shape

The input is **JSON Lines**: one case per line, so a producer that streams
many cores (nano-ros #6657) can be checked as it writes. A case is one core:
what an analysis states of it (`CoreFacts`), plus the claims to check on it
(one `Found` and one `R` per claimed task). Shown here across lines for
reading; on the wire each case is one line.

```json
{
  "format": 1,
  "id": "bounded-0042",
  "producer": { "name": "ros-launch-rt-engine", "version": "0.3.66" },
  "facts": {
    "tasks": [
      { "level": 0, "rank": 0, "threshold": 0, "cost": 2, "period": 10, "jitter": 0,
        "budgeted": false, "suspends": false, "waits": false, "bursts": false },
      { "level": 1, "rank": 0, "threshold": 1, "cost": 3, "period": 20, "jitter": 1,
        "budgeted": false, "suspends": false, "waits": false, "bursts": false }
    ],
    "locks": false,
    "tail": false,
    "slot": [0, 1]
  },
  "origin": "actual",
  "check": "answer",
  "claims": [
    { "task": 1, "R": 6,
      "found": { "blocking": 0, "length": 5, "starts": [2], "ends": [5] } }
  ]
}
```

**Format 2** (rlm #123) is format 1 with `facts.tail_cost`: the cost of the
work a level's pass does after its callbacks. With `tail: true` and a tail
cost, the check charges each level's tail to the cost of each of that level's
tasks (`Check/Tail.lean`); with `tail: true` and no cost it answers
`unanalysable tail`, as format 1 does. A format 1 case that names `tail_cost`
is a decode error, so a format 1 reader can never misread a format 2 case as
one without a tail. Every format 1 case has the same answer under format 2.

**Format 3** (rlm #124) is format 2 with `facts.lock_facts` and
`facts.nested`: each lock the core's tasks share, with its protocol, its
ceiling and each taker's longest section, and whether a section ever nests
inside another. With `locks: true`, the check judges the core when every lock
is under a ceiling protocol (`"ceiling"`) with a ceiling at least as urgent as
every taker, every taker's section is stated and `nested` is `false`; the
blocking a claim states must then also cover the longest section, on a lock
whose ceiling is the claim's level or more urgent, of each task behind it.
Priority inheritance (`"inherit"`, the ceiling stated as the most urgent
taker's level) is judged the same way, and where any lock inherits, the
blocking must also cover the sum over every task behind the claim of its
cost, if it blocks by its threshold, or else its longest such section.
A plain lock (`"plain"`) is judged only when every taker is on one level
`l` (rlm #138): it is then analysed as a ceiling lock with ceiling `l`, its
stated ceiling not read, so its sections add nothing to the blocking of a
more urgent level, and a claim gets the answer it would with the lock stated
as `"ceiling"` at `l`. That rests on a premise the realizer monitors
(`Rta.SingleLevelPlain`): one CPU, no critical section that suspends, no yield
to a job of the same level while holding, and no mutex shared with another
process (`meta.middleware_env` is the evidence for the last). A plain lock with
takers on two levels or more, or with none, stays `unanalysable lock`.
Otherwise `locks: true` stays `unanalysable lock`, as in formats 1 and 2. A
format 1 or 2 case that names `lock_facts` or `nested` is a decode error.
Every format 1 and 2 case has the same answer under format 3. A format 3 to
5 case with a single-level plain lock answered `unanalysable lock` before
v0.3.70 and is judged since; no field was added.

**Format 4** (rlm #129) is format 3 with each task's own tail and a choice
of where `R` ends. `facts.tail_cost` lists, per **task**, the tail its job
causes (its component's tick plus the executor's hold work), as
`{ "task", "cost" }`; an entry that names `level` is a decode error, and a
task the list does not name costs 0. The top-level field `r_ends` is
required and says which event `R` ends at:
- `"tail"`: at the end of the job's tail. Each task's tail is charged to that
  task's cost (`answerTaskTail`, `answerAllTaskTail`, `Check/OwnTail.lean`);
  this is format 2's `answerTail` with the cost per task.
- `"callback"`: at the end of the callback, the event nano-ros reports
  deadlines on (`answerOwnTail`, `answerAllOwnTail`). Every job that can delay
  the claimed one carries its own tail, earlier jobs of the claimed task
  included; the claimed job's finish counts its callback's cost only. A level
  whose callbacks may take several messages in one dispatch (`bursts`, or
  unstated) is `unanalysable burst` under `"check": "answer"`, as for any
  format, and is judged under `"answerAll"` (rlm #142,
  `Check/OwnTailBursts.lean`): each task of the level that may burst has its
  bound to the end of its job, tail included, derived from its own claim's
  numbers (each end raised until the finish holds with its cost plus its tail
  cost), checked from the nominal release, and asked strictly below its
  period, so that its job is done before its next message arrives. The
  claimed task's own finish is then checked as on a level in rank order (or
  by the pass count where a task of the level `waits`), from its claim's own
  `origin`. No field was added; a case that answered `burst` this way under
  `answerAll` now answers `bounded` or `not_shown`, or `invalid` where its
numbers make no core (checked first, as `answerAll` does). The bound holds of the
  whole-drain executor and of option C alike: option C's out-of-turn starts
  are bursts in the model's sense (`RunsAllCut.of_optionC`). It does not judge
  a backlog (a burster's job not done before its next message), which only
  option C's own window bound could.

Format 4 may also name the lock the tails run under (rlm #129, D5):
`facts.tail_lock` is `{ "lock", "hold", "handoff" }`. `lock` is the place in
`lock_facts` of the executor's lock, stated there as an ordinary lock: its
ceiling the most urgent level that shares the executor, its takers every
task with a nonzero tail cost, each with its longest hold as its `section`.
`hold` is `"per_piece"` (the lock is let go after each piece of the tail) or
`"whole_tail"`, and `handoff` whether letting it go hands it to the most
urgent job waiting. Per piece with a handoff, a section is the hold work plus
one piece, as stated. Otherwise the section must cover the task's `cost`
plus its tail cost, the callback in progress and the whole tail; a smaller
one is `unanalysable tail`. So is an absent or `null` `hold` or `handoff`, a
task with a tail cost that is no taker, and a taker whose threshold is more
urgent than the lock's ceiling. The blocking a claim states must cover the
section of each less urgent taker, as for any lock under format 3.

Without `tail_lock`, a task with a nonzero tail cost whose threshold is not
its level is `unanalysable tail`, and with or without it so is `tail: true`
with no `tail_cost`. A format 1
to 3 case that names `r_ends` is a decode error, and formats 1 to 3 keep
their answers.

**Format 5** is format 4 with an optional per-task field,
`facts.tasks[m].releases`: `"proved"` or `"unproved"`, whether the task's
releases are proved to keep its `period` and `jitter`. Absent or `null` is
`"proved"`, and any other value is a decode error. A message-released
callback, whose publisher's rate nothing proves, is `"unproved"`; its
`period` and `jitter` are still required, and read only as numbers. A claim
about task `k` is answered `unanalysable releases` when some task of `k`'s
level or a more urgent one (a smaller `level`) is unproved; the cut is by
level, so a task on `k`'s level ranked behind it counts too. A less urgent
unproved task refuses nothing: it holds `k` up only by blocking, through its
cost and its sections, and the answer is the one format 4 gives. Precedence:
`invalid` (a period of 0, a threshold less urgent than its level, or tasks of
one slot that differ in level or rank) first, then `releases`, then every
other refusal in format 4's order. The checks are `answerTaskTailRel`,
`answerOwnTailRel` and their `answerAll` forms (`Check/Releases.lean`); a
`bounded` is proved with the release premise only for the tasks of `k`'s
level or a more urgent one (`answerTaskTailRel_sound`). A format 1 to 4 case
that names `releases` is a decode error, and formats 1 to 4 keep their
answers.

**Equal ranks** (rlm #139, every format, no new field): tasks of one level
with the same `rank` in different slots are served in any order, possibly a
different one in each pass, and an answer holds for every such order. A
claim about task `k` is charged each other task of its level and rank as one
ranked ahead of it, its releases up to each start of `k`, and never as a
blocking, so it is answered exactly as with `k` ranked last among them
(`answer_congr_behind`). This is how a plain node whose callbacks stock rclcpp
serves in no stated order is stated. The `eqrank-` cases show it; distinct
ranks are answered as before. (Tasks of one slot still share a rank, as
before.)

A section is the longest the task holds the lock in any run, stated, kernel
overheads included. The largest hold time seen in runs is evidence about
the lock, not a bound on it, and is not a section.

`format` is required on every case. An executable refuses a case whose
format it does not know, with an `error` line, so a later extension (for
example a field for `answerAll`'s burst path) cannot be read wrongly by an
older one. `id` is a join key and is never parsed; where the case came from
goes in `producer`.

## Fields

Each field mirrors the Lean structure of the same name. A field the Lean
`Option` makes optional may be **absent or `null`**, which means *not
stated*; the checker then answers `unanalysable`, as `CoreFacts` documents.
`false` and absent are different answers. All numbers are natural numbers in
one time unit, which the producer chooses and states nowhere: the checker is
unit-free. A negative or fractional number is a decode error.

| JSON | Lean | Notes |
|---|---|---|
| `facts.tasks[m].level`, `rank`, `threshold`, `cost`, `period`, `jitter` | `CoreFacts.task m : Task` | all required |
| `facts.tasks[m].budgeted`, `suspends`, `waits`, `bursts` | `CoreFacts.budgeted m` etc. | `bool` or absent |
| `facts.tasks[m].releases` | `rel m` of `answerTaskTailRel` / `answerOwnTailRel` and their `answerAll` forms (`Check/Releases.lean`) | format 5 only; `"proved"` or `"unproved"`, absent or `null` is `"proved"` |
| `facts.locks`, `facts.tail` | `CoreFacts.locks`, `tail` | `bool` or absent |
| `facts.tail_cost` | `tc : Nat → Nat` of `answerTail` / `answerAllTail` (`Check/Tail.lean`) | formats 2 and 3; a list of `{ "level", "cost" }`, one entry per level at most; a level it does not list costs 0; absent means no cost is stated |
| `facts.tail_cost` | `tc : Fin n → Nat` of `answerTaskTail` / `answerOwnTail` and their `answerAll` forms (`Check/OwnTail.lean`) | formats 4 and 5; a list of `{ "task", "cost" }`, one entry per task at most, `task < n`; a task it does not list costs 0; absent means no cost is stated |
| `facts.slot` | `CoreFacts.slot` | list of `n` naturals, or absent |
| `facts.lock_facts[k].protocol`, `ceiling`, `takers` | `CoreFacts.lockFacts : List LockFacts` | formats 3 to 5; `protocol` is `"ceiling"`, `"inherit"` or `"plain"`; `takers` a list of `{ "task", "section" }`, `section` a natural or absent / `null` (not stated); absent means no lock facts |
| `facts.nested` | `CoreFacts.nested` | formats 3 to 5; `bool` or absent |
| `format` | none | `1` to `5`; required |
| `facts.tail_lock.lock`, `hold`, `handoff` | `TailLock` of `answerTaskTail` / `answerOwnTail` (`Check/OwnTail.lean`) | formats 4 and 5; `lock` a place in `lock_facts`; `hold` `"per_piece"` or `"whole_tail"`, `handoff` a `bool`, each absent / `null` when not stated; absent means the tails hold their own level |
| `r_ends` | which checker | formats 4 and 5, and required there: `"tail"` or `"callback"` |
| `id` | none | a join key, unique per producer run |
| `producer.name`, `producer.version` | none | provenance, never parsed out of `id` |
| `origin` | `Origin` | `"nominal"` or `"actual"` |
| `check` | which checker | `"answer"` or `"answerAll"` |
| `claims[k].task` | `i : Fin n` | `< n`, else a decode error |
| `claims[k].R` | `R` | |
| `claims[k].found.blocking`, `length`, `starts`, `ends` | `Found` | `starts`/`ends` as lists, missing entries read as 0 as in Lean |

A case holds **at most one claim per task**, in either mode; a second claim
for a task is a decode error, since the answers are joined on `(id, task)`.

`"check": "answerAll"` needs a claim for **every** task of the core, since
`answerAll` reads every task's `Found` and `R` (`Fin n → Found`); a case that
omits one is a decode error, never a default.

## Output

One JSON line per claim, in input order. The output does not echo the
inputs: a differential test joins two outputs on `(id, task)`, and an echo
would be a second copy of the input that could drift from it.

```json
{"id":"rt-engine/bounded/0042","task":1,"answer":"bounded"}
{"id":"...","task":0,"answer":"not_shown"}
{"id":"...","task":2,"answer":{"unanalysable":"queue"}}
{"id":"...","task":0,"answer":{"unanalysable":"releases"}}
{"id":"...","error":"claims[0].task: 3 is not < 2"}
```

`answer` is the `Answer` constructor, and an `unanalysable` reason is the
`Why` constructor's name. A case that does not decode prints one `error` line
and its claims are not checked. The exit status is 0 when every case decoded,
whatever the answers, and 1 otherwise, so a `not_shown` is a result, not a
failure of the tool.
