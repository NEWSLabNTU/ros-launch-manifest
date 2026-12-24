# The `rta-check` case format (draft)

**Status: draft of version 1.** Reviewed by nano-ros's rlm maintainer;
waiting on the `Check.answer` Rust port's review (it and #6657's export read
this format, as does play_launch #34). `lake exe rta-check` (`RtaCheck.lean`)
reads it.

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
Otherwise `locks: true` stays `unanalysable lock`, as in formats 1 and 2,
and so do plain locks (`"plain"`). A format 1 or 2 case that names `lock_facts` or `nested` is a decode
error. Every format 1 and 2 case has the same answer under format 3.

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
| `facts.locks`, `facts.tail` | `CoreFacts.locks`, `tail` | `bool` or absent |
| `facts.tail_cost` | `tc : Nat → Nat` of `answerTail` / `answerAllTail` (`Check/Tail.lean`) | format 2 only; a list of `{ "level", "cost" }`, one entry per level at most; a level it does not list costs 0; absent means no cost is stated |
| `facts.slot` | `CoreFacts.slot` | list of `n` naturals, or absent |
| `facts.lock_facts[k].protocol`, `ceiling`, `takers` | `CoreFacts.lockFacts : List LockFacts` | format 3 only; `protocol` is `"ceiling"`, `"inherit"` or `"plain"`; `takers` a list of `{ "task", "section" }`, `section` a natural or absent / `null` (not stated); absent means no lock facts |
| `facts.nested` | `CoreFacts.nested` | format 3 only; `bool` or absent |
| `format` | none | `1`, `2` or `3`; required |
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
{"id":"...","error":"claims[0].task: 3 is not < 2"}
```

`answer` is the `Answer` constructor, and an `unanalysable` reason is the
`Why` constructor's name. A case that does not decode prints one `error` line
and its claims are not checked. The exit status is 0 when every case decoded,
whatever the answers, and 1 otherwise, so a `not_shown` is a result, not a
failure of the tool.
