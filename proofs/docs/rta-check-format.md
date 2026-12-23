# The `rta-check` case format (draft)

**Status: draft of version 1.** Reviewed by nano-ros's rlm maintainer;
waiting on the `Check.answer` Rust port's review (it and #6657's export read
this format, as does play_launch #34). No executable reads this format yet.
`lake exe rta-check` is meant to follow it once the format is agreed.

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

`format` is required on every case. An executable refuses a case whose
format it does not know, with an `error` line, so a later extension (for
example a field for `answerAll`'s burst path) cannot be read wrongly by an
older one. `id` is a join key and is never parsed; where the case came from
goes in `producer`.

## Fields

Each field mirrors the Lean structure of the same name. A field the Lean
`Option` makes optional may be **absent or `null`**, which means *not
stated*; the checker then answers `unanalysable`, as `CoreFacts` documents.
`false` and absent are different answers. A producer that cannot state a fact
leaves it out, or refuses the case, and never writes a guess: nano-ros maps a
task with no priority level (`Priority::Default`) to `unanalysable` before it
builds `CoreFacts`, and play_launch refuses a core whose callbacks it cannot
state. All numbers are natural numbers in
one time unit, which the producer chooses and states nowhere: the checker is
unit-free. A negative or fractional number is a decode error.

| JSON | Lean | Notes |
|---|---|---|
| `facts.tasks[m].level`, `rank`, `threshold`, `cost`, `period`, `jitter` | `CoreFacts.task m : Task` | all required |
| `facts.tasks[m].budgeted`, `suspends`, `waits`, `bursts` | `CoreFacts.budgeted m` etc. | `bool` or absent |
| `facts.locks`, `facts.tail` | `CoreFacts.locks`, `tail` | `bool` or absent |
| `facts.slot` | `CoreFacts.slot` | list of `n` naturals, or absent |
| `format` | none | `1`; required |
| `id` | none | a join key, unique per producer run |
| `producer.name`, `producer.version` | none | provenance, never parsed out of `id` |
| `origin` | `Origin` | `"nominal"` or `"actual"` |
| `check` | which checker | `"answer"` or `"answerAll"` |
| `claims[k].task` | `i : Fin n` | `< n`, else a decode error |
| `claims[k].R` | `R` | |
| `claims[k].found.blocking`, `length`, `starts`, `ends` | `Found` | `starts`/`ends` as lists, missing entries read as 0 as in Lean |

`"check": "answerAll"` needs a claim for **every** task of the core, since
`answerAll` reads every task's `Found` and `R` (`Fin n → Found`); a case that
omits one is a decode error, never a default. The claims are the producer's final
fixed point: `answerAll` checks the set it is given and searches no further,
so a set from an earlier round of a producer's iteration is a producer bug.
The checker repairs nothing: such a set is answered by the inequalities as
written, which it will usually fail (`not_shown`).

## Output

One JSON line per claim, in input order. The output does not echo the
inputs: a differential test joins two outputs on `(id, task)`, and an echo
would be a second copy of the input that could drift from it.

```json
{"id":"bounded-0042","task":1,"answer":"bounded"}
{"id":"...","task":0,"answer":"not_shown"}
{"id":"...","task":2,"answer":{"unanalysable":"queue"}}
{"id":"...","error":"claims[0].task: 3 is not < 2"}
```

`answer` is the `Answer` constructor, and an `unanalysable` reason is the
`Why` constructor's name. A case that does not decode prints one `error` line
and its claims are not checked. The exit status is 0 when every case decoded,
whatever the answers, and 1 otherwise, so a `not_shown` is a result, not a
failure of the tool.
