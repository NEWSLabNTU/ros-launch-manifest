import Lean.Data.Json
import RlmProofs.Check.Response
import RlmProofs.Check.Tail
import RlmProofs.Check.OwnTail
import RlmProofs.Check.OwnTailBursts
import RlmProofs.Check.Releases

/-!
# `lake exe rta-check`

Reads cases in the format of `docs/rta-check-format.md` (versions 1 to 5), one
per line on standard input, and prints one line per claim with the answer of
`RlmProofs.Check.answerTail` (or `answerAllTail`), which are `answer` and
`answerAll` when no tail cost is stated. Format 4 states each task's own tail
and where `R` ends: at the end of the tail, `answerTaskTail` (or
`answerAllTaskTail`), or at the end of the callback, `answerOwnTail` (or
`answerAllOwnTail`). Format 5 states per task whether its releases are proved,
and answers with the `Rel` forms of the format 4 checks (`Check/Releases.lean`).
It adds no logic of its own: it
decodes, calls the checker, and prints. A case that does not decode prints one
`error` line and its claims are not checked. The exit status is 0 when every
case decoded, whatever the answers, and 1 otherwise.
-/

open Lean (Json)
open RlmProofs.Rta RlmProofs.Check

namespace RtaCheck

abbrev Decode := Except String

def field (j : Json) (path k : String) : Decode Json :=
  match j.getObjVal? k with
  | .ok v => pure v
  | .error _ => throw s!"{path}{k}: missing"

def nat (j : Json) (path k : String) : Decode Nat := do
  match (← field j path k).getNat? with
  | .ok v => pure v
  | .error _ => throw s!"{path}{k}: not a natural number"

/-- Absent or `null` is not stated. -/
def optBool (j : Json) (path k : String) : Decode (Option Bool) :=
  match j.getObjVal? k with
  | .error _ | .ok .null => pure none
  | .ok v => match v.getBool? with
    | .ok b => pure (some b)
    | .error _ => throw s!"{path}{k}: not a bool"

def natList (j : Json) (path : String) : Decode (List Nat) := do
  let .ok a := j.getArr? | throw s!"{path}: not a list"
  let mut out := #[]
  for h : x in [0:a.size] do
    match a[x].getNat? with
    | .ok v => out := out.push v
    | .error _ => throw s!"{path}[{x}]: not a natural number"
  pure out.toList

structure TaskIn where
  task : Task
  budgeted : Option Bool
  suspends : Option Bool
  waits : Option Bool
  bursts : Option Bool
  /-- Format 5: whether its releases are proved to keep its period and jitter. -/
  releases : Bool

def taskIn (fmt : Nat) (j : Json) (path : String) : Decode TaskIn := do
  let task : Task := {
    level := ← nat j path "level", rank := ← nat j path "rank",
    threshold := ← nat j path "threshold", cost := ← nat j path "cost",
    period := ← nat j path "period", jitter := ← nat j path "jitter" }
  let budgeted ← optBool j path "budgeted"
  let suspends ← optBool j path "suspends"
  let waits ← optBool j path "waits"
  let bursts ← optBool j path "bursts"
  -- Format 5: `releases`, "proved" or "unproved"; absent or
  -- `null` is proved. Formats 1 to 4 have no such field, so one that names
  -- it is refused rather than read as proved.
  let releases ← match j.getObjVal? "releases" with
    | .error _ | .ok .null => pure true
    | .ok v => do
      unless fmt ≥ 5 do throw s!"{path}releases: formats 1 to 4 have no releases; state format 5"
      match v.getStr? with
      | .ok "proved" => pure true
      | .ok "unproved" => pure false
      | _ => throw s!"{path}releases: not \"proved\" or \"unproved\""
  pure { task, budgeted, suspends, waits, bursts, releases }

def found (j : Json) (path : String) : Decode Found := do
  let p := path ++ "found."
  let f ← field j path "found"
  pure {
    blocking := ← nat f p "blocking", length := ← nat f p "length"
    starts := ← natList (← field f p "starts") (p ++ "starts")
    ends := ← natList (← field f p "ends") (p ++ "ends") }

def whyName : Why → String
  | .budget => "budget" | .suspension => "suspension" | .lock => "lock"
  | .tail => "tail" | .burst => "burst" | .queue => "queue" | .invalid => "invalid"
  | .releases => "releases"

def answerJson : Answer → Json
  | .bounded => "bounded"
  | .not_shown => "not_shown"
  | .unanalysable w => Json.mkObj [("unanalysable", Json.str (whyName w))]

/-- One case: an `error` line, or one line per claim. -/
def check (line : String) : Decode (Json × Array Json) := do
  let j ← match Json.parse line with
    | .ok j => pure j
    | .error e => throw s!"not JSON: {e}"
  let id ← field j "" "id"
  let fmt ← nat j "" "format"
  unless fmt == 1 || fmt == 2 || fmt == 3 || fmt == 4 || fmt == 5 do
    throw s!"format: {fmt} is not a format this checker knows"
  let facts ← field j "" "facts"
  -- Format 2 (rlm #123): `facts.tail_cost`, each level's tail cost. A level
  -- it does not list costs 0. Format 1 has no such field, so one that names
  -- it is refused rather than read as format 2.
  -- Format 4 (rlm #129) lists each task's own tail instead, read once the
  -- tasks are known.
  let tc ← if fmt ≥ 4 then pure none else match facts.getObjVal? "tail_cost" with
    | .error _ | .ok .null => pure none
    | .ok v => do
      unless fmt ≥ 2 do throw "facts.tail_cost: format 1 has no tail cost; state format 2"
      let .ok a := v.getArr? | throw "facts.tail_cost: not a list"
      let mut out : Array (Nat × Nat) := #[]
      for h : x in [0:a.size] do
        let p := s!"facts.tail_cost[{x}]."
        let l ← nat a[x] p "level"
        if out.any (·.1 == l) then throw s!"{p}level: level {l} already has a tail cost"
        out := out.push (l, ← nat a[x] p "cost")
      let costs := out
      pure (some fun (l : Nat) => ((costs.find? (·.1 == l)).map (·.2)).getD 0)
  let .ok ts := (← field facts "facts." "tasks").getArr? | throw "facts.tasks: not a list"
  let mut tasks := #[]
  for h : m in [0:ts.size] do
    tasks := tasks.push (← taskIn fmt ts[m] s!"facts.tasks[{m}].")
  let n := tasks.size
  let get (i : Fin n) : TaskIn := tasks[i.val]'(by omega)
  let slot ← match facts.getObjVal? "slot" with
    | .error _ | .ok .null => pure none
    | .ok v => do
      let s ← natList v "facts.slot"
      unless s.length == n do throw s!"facts.slot: {s.length} entries for {n} tasks"
      pure (some fun (i : Fin n) => s.getD i.val 0)
  -- Format 3 (rlm #124): `facts.lock_facts`, each lock's protocol, ceiling
  -- and takers with their longest section, and `facts.nested`. Formats 1
  -- and 2 have neither, so one that names them is refused.
  let lockFacts ← match facts.getObjVal? "lock_facts" with
    | .error _ | .ok .null => pure []
    | .ok v => do
      unless fmt ≥ 3 do throw "facts.lock_facts: formats 1 and 2 have no lock facts; state format 3"
      let .ok a := v.getArr? | throw "facts.lock_facts: not a list"
      let mut out : Array (LockFacts n) := #[]
      for h : x in [0:a.size] do
        let p := s!"facts.lock_facts[{x}]."
        let protocol ← match (← field a[x] p "protocol").getStr? with
          | .ok "ceiling" => pure Protocol.ceiling
          | .ok "inherit" => pure Protocol.inherit
          | .ok "plain" => pure Protocol.plain
          | _ => throw s!"{p}protocol: not \"ceiling\", \"inherit\" or \"plain\""
        let ceiling ← nat a[x] p "ceiling"
        let .ok ks := (← field a[x] p "takers").getArr? | throw s!"{p}takers: not a list"
        let mut takers : Array (Fin n × Option Nat) := #[]
        for h : y in [0:ks.size] do
          let q := s!"{p}takers[{y}]."
          let t ← nat ks[y] q "task"
          let sec ← match ks[y].getObjVal? "section" with
            | .error _ | .ok .null => pure none
            | .ok sv => match sv.getNat? with
              | .ok v => pure (some v)
              | .error _ => throw s!"{q}section: not a natural number"
          if ht : t < n then takers := takers.push (⟨t, ht⟩, sec)
          else throw s!"{q}task: {t} is not < {n}"
        out := out.push { protocol, ceiling, takers := takers.toList }
      pure out.toList
  let nested ← optBool facts "facts." "nested"
  if nested.isSome && fmt < 3 then
    throw "facts.nested: formats 1 and 2 have no lock facts; state format 3"
  let f : CoreFacts n := {
    task := fun i => (get i).task
    budgeted := fun i => (get i).budgeted, suspends := fun i => (get i).suspends
    waits := fun i => (get i).waits, bursts := fun i => (get i).bursts
    locks := ← optBool facts "facts." "locks", tail := ← optBool facts "facts." "tail"
    slot := slot, lockFacts := lockFacts, nested := nested }
  -- Format 4 (rlm #129): `facts.tail_cost` per task, `{ "task", "cost" }`,
  -- and `r_ends`, the event `R` ends at.
  let tcTask : Option (Fin n → Nat) ← if fmt < 4 then pure none else
    match facts.getObjVal? "tail_cost" with
    | .error _ | .ok .null => pure none
    | .ok v => do
      let .ok a := v.getArr? | throw "facts.tail_cost: not a list"
      let mut out : Array (Nat × Nat) := #[]
      for h : x in [0:a.size] do
        let p := s!"facts.tail_cost[{x}]."
        if (a[x].getObjVal? "level").isOk then
          throw s!"{p}level: format 4 states each task's tail, as \"task\""
        let t ← nat a[x] p "task"
        unless t < n do throw s!"{p}task: {t} is not < {n}"
        if out.any (·.1 == t) then throw s!"{p}task: task {t} already has a tail cost"
        out := out.push (t, ← nat a[x] p "cost")
      let costs := out
      pure (some fun (i : Fin n) => ((costs.find? (·.1 == i.val)).map (·.2)).getD 0)
  -- Format 4 (rlm #129, D5): `facts.tail_lock`, the executor's lock the
  -- tails run under, as a place in `lock_facts` with how it is held.
  let tl : Option (TailLock n) ← match facts.getObjVal? "tail_lock" with
    | .error _ | .ok .null => pure none
    | .ok v => do
      unless fmt ≥ 4 do throw "facts.tail_lock: formats 1 to 3 have no tail lock; state format 4"
      let p := "facts.tail_lock."
      let lock ← nat v p "lock"
      unless lock < lockFacts.length do
        throw s!"{p}lock: {lock} is not < {lockFacts.length}, the number of lock_facts"
      let hold ← match v.getObjVal? "hold" with
        | .error _ | .ok .null => pure none
        | .ok h => match h.getStr? with
          | .ok "per_piece" => pure (some TailHold.perPiece)
          | .ok "whole_tail" => pure (some TailHold.wholeTail)
          | _ => throw s!"{p}hold: not \"per_piece\" or \"whole_tail\""
      pure (some { lock, hold, handoff := ← optBool v p "handoff" })
  let toCallback ← match j.getObjVal? "r_ends" with
    | .error _ | .ok .null =>
      if fmt ≥ 4 then throw "r_ends: missing" else pure false
    | .ok v => do
      unless fmt ≥ 4 do throw "r_ends: formats 1 to 3 have no r_ends; state format 4"
      match v.getStr? with
      | .ok "tail" => pure false
      | .ok "callback" => pure true
      | _ => throw "r_ends: not \"tail\" or \"callback\""
  let origin ← match (← field j "" "origin").getStr? with
    | .ok "nominal" => pure Origin.nominal
    | .ok "actual" => pure Origin.actual
    | _ => throw "origin: not \"nominal\" or \"actual\""
  let all ← match (← field j "" "check").getStr? with
    | .ok "answer" => pure false
    | .ok "answerAll" => pure true
    | _ => throw "check: not \"answer\" or \"answerAll\""
  let .ok cs := (← field j "" "claims").getArr? | throw "claims: not a list"
  let mut claims : Array (Fin n × Nat × Found) := #[]
  for h : k in [0:cs.size] do
    let p := s!"claims[{k}]."
    let t ← nat cs[k] p "task"
    if ht : t < n then
      if claims.any (·.1.val == t) then
        throw s!"claims[{k}].task: task {t} already has a claim"
      claims := claims.push (⟨t, ht⟩, ← nat cs[k] p "R", ← found cs[k] p)
    else throw s!"claims[{k}].task: {t} is not < {n}"
  let rel (i : Fin n) : Bool := (get i).releases
  let line (i : Fin n) (a : Answer) : Json :=
    Json.mkObj [("id", id), ("task", Json.num i.val), ("answer", answerJson a)]
  if all then
    let byTask (i : Fin n) := claims.find? (·.1 == i)
    for h : m in [0:n] do
      if (byTask ⟨m, h.upper⟩).isNone then
        throw s!"claims: answerAll needs a claim for every task, and task {m} has none"
    let w (i : Fin n) : Found := ((byTask i).map (·.2.2)).getD ⟨0, 0, [], []⟩
    let r (i : Fin n) : Nat := ((byTask i).map (·.2.1)).getD 0
    if fmt == 5 then
      if toCallback then
        pure (id, claims.map fun (i, _, _) => line i (answerAllOwnTailRel f rel tcTask tl w origin r i))
      else
        pure (id, claims.map fun (i, _, _) => line i (answerAllTaskTailRel f rel tcTask tl w origin r i))
    else if fmt == 4 then
      if toCallback then
        pure (id, claims.map fun (i, _, _) => line i (answerAllOwnTail f tcTask tl w origin r i))
      else
        pure (id, claims.map fun (i, _, _) => line i (answerAllTaskTail f tcTask tl w origin r i))
    else
      pure (id, claims.map fun (i, _, _) => line i (answerAllTail f tc w origin r i))
  else if fmt == 5 then
    if toCallback then
      pure (id, claims.map fun (i, r, w) => line i (answerOwnTailRel f rel tcTask tl i w origin r))
    else
      pure (id, claims.map fun (i, r, w) => line i (answerTaskTailRel f rel tcTask tl i w origin r))
  else if fmt == 4 then
    if toCallback then
      pure (id, claims.map fun (i, r, w) => line i (answerOwnTail f tcTask tl i w origin r))
    else
      pure (id, claims.map fun (i, r, w) => line i (answerTaskTail f tcTask tl i w origin r))
  else
    pure (id, claims.map fun (i, r, w) => line i (answerTail f tc i w origin r))

end RtaCheck

def main : IO UInt32 := do
  let stdin ← IO.getStdin
  let stdout ← IO.getStdout
  let mut failed := false
  repeat
    let line ← stdin.getLine
    if line.isEmpty then break
    let line := line.trimAsciiEnd.toString
    if line.isEmpty then continue
    match RtaCheck.check line with
    | .ok (_, out) => for o in out do stdout.putStrLn o.compress
    | .error e =>
      failed := true
      let id := match Lean.Json.parse line >>= (·.getObjVal? "id") with
        | .ok v => v
        | .error _ => Lean.Json.null
      stdout.putStrLn (Lean.Json.mkObj [("id", id), ("error", Lean.Json.str e)]).compress
  pure (if failed then 1 else 0)
