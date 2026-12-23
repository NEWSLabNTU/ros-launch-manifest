# The `rta-check` case format (draft)

**Status: draft, for review by nano-ros (the `Check.answer` Rust port and
#6657's export) and play_launch (#34).** No executable reads this format yet.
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

One JSON document holds a list of cases. A case is one core: what an analysis
states of it (`CoreFacts`), plus the claims to check on it (one `Found` and
one `R` per claimed task).

```json
{
  "format": 1,
  "cases": [
    {
      "id": "rt-engine/bounded/0042",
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
  ]
}
```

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
| `facts.slot` | `CoreFacts.slot` | list of `n` naturals, or absent |
| `origin` | `Origin` | `"nominal"` or `"actual"` |
| `check` | which checker | `"answer"` or `"answerAll"` |
| `claims[k].task` | `i : Fin n` | `< n`, else a decode error |
| `claims[k].R` | `R` | |
| `claims[k].found.blocking`, `length`, `starts`, `ends` | `Found` | `starts`/`ends` as lists, missing entries read as 0 as in Lean |

`"check": "answerAll"` needs a claim for **every** task of the core, since
`answerAll` reads every task's `Found` and `R` (`Fin n → Found`); a case that
omits one is a decode error, never a default.

## Output

One JSON line per claim, in input order:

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

## Open questions

1. Should `id` carry provenance (producer, version) in a field of its own?
2. nano-ros #6657 may export many cores per run: one document per run, or one
   JSON line per case (JSON Lines) so a stream can be checked as it is
   written?
3. Should the output echo the case's inputs, so a differential test can diff
   two outputs without the input beside them?
