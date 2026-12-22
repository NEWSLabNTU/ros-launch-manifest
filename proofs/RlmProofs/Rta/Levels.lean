import RlmProofs.Rta.Arrivals

/-!
# The scheduling model: one core, levels and preemption thresholds

What nano-ros does on one core (RFC-0150, S7): levels are scheduled by fixed
priority with preemption between them, and inside a level one worker runs its
callbacks to completion. That is fixed priority with preemption thresholds
(Wang and Saksena 1999). Level 0 is the most urgent, and rank 0 inside a
level.

**Thresholds, not a relation.** `threshold i` is the level a job of task `i`
holds once it has started: only levels more urgent than that preempt it. It
is at least as urgent as the task's own level, so a level's callbacks never
preempt each other. An arbitrary relation "cannot preempt" would not do: were
`mid` allowed to preempt a started `lo` and `hi` not, `mid` would delay `hi`
through `lo`, and no blocking term counts that (nros 241's review of rlm
#76).

**Named premises of what is built on this**
* Every cost includes the kernel's overheads.
* No server, no self-suspension, no lock inside the RMW library, and no work
  after a pass. A checker refuses a core that has one.
* **No callback of the level waits one more pass of it** (`InRankOrder`).
  That breaks rule 5 inside the level: less urgent jobs start while it waits.
  It happens to a timer that comes due during a pass, and to any callback
  released again in a pass it already ran in, so the premise does not hold for
  a level that a timer shares. nano-ros bounds such a level by counting passes
  (nano-ros #7428). `Response.lean`'s general bounds (`*_shared`) replace this
  premise with `Order`: a task's own jobs in order, and a count of what starts
  behind them. `Passes.lean` gives that count for a level that works in
  passes, looser than nano-ros's own. Only the bounds of that level's own
  tasks need either premise.
* **One dispatch runs one job.** A nano-ros subscription runs its callback for
  every message that waits (nano-ros #7449), so the later ones of a burst go
  ahead of a more urgent callback of the level. That breaks `InRankOrder` too.
  `Bursts.lean` replaces it with `RankOrderUnlessBurst`, which allows exactly
  that, and recovers rank order where every task that bursts responds within
  less than its period (`response_from_nominal_bursts`).
* **The executor schedules by rules 1 to 6**: the fields of `Obeys`, and
  `InRankOrder` for the level. Nothing here proves it. Its evidence is nano-ros's: the dispatch rule settled in
  nano-ros #7191 and the tests that pin it.
-/

namespace RlmProofs.Rta

/-- A callback, as a task of one core. -/
structure Task where
  level : Nat
  rank : Nat
  /-- The level its jobs hold once started. -/
  threshold : Nat
  /-- The longest its jobs run, kernel overheads included. -/
  cost : Nat
  period : Nat
  jitter : Nat

/-- The `n` tasks of a core, and what a checker has to test of them. -/
structure Core (n : Nat) where
  task : Fin n → Task
  period_pos : ∀ i, 0 < (task i).period
  /-- A started job holds its own level or a more urgent one. -/
  threshold_le : ∀ i, (task i).threshold ≤ (task i).level

/-- Job `k` of task `i`, counted in the order of release. -/
structure Job (n : Nat) where
  task : Fin n
  index : Nat
  deriving DecidableEq

/-- A run of the core: what is released, what each job costs, and which job
has the CPU in each instant `[t, t + 1)`. -/
structure CoreRun (n : Nat) where
  nominal : Fin n → Nat → Nat
  release : Fin n → Nat → Nat
  cost : Job n → Nat
  runs : Nat → Option (Job n)

namespace CoreRun

variable {n : Nat}

/-- The run as the abstract theorem sees it. -/
def schedule (r : CoreRun n) : Schedule (Job n) where
  arrival j := r.release j.task j.index
  cost := r.cost
  served j t := decide (r.runs t = some j)

/-- Released and not done. -/
def pending (r : CoreRun n) (j : Job n) (t : Nat) : Prop :=
  r.release j.task j.index ≤ t ∧ ¬ r.schedule.completed_by j t

/-- It has had the CPU before `t`. -/
def started (r : CoreRun n) (j : Job n) (t : Nat) : Prop := 0 < r.schedule.service j t

end CoreRun

/-- `j` is to start before `j'` when both wait: a more urgent level, else a
more urgent rank; and one task's jobs in the order of their index, also when
jitter releases two at one instant. Between tasks of equal rank there is no
rule, so the bound holds for any order. nano-ros takes the one registered
first, not the one released first. -/
def ahead {n : Nat} (c : Core n) (j j' : Job n) : Prop :=
  let t := c.task j.task
  let t' := c.task j'.task
  t.level < t'.level ∨ t.level = t'.level ∧ (t.rank < t'.rank ∨ j.task = j'.task ∧ j.index < j'.index)

/-- **The rules of the scheduler**, 1 to 6. -/
structure Obeys {n : Nat} (c : Core n) (r : CoreRun n) : Prop where
  /-- Rule 6. Releases keep the period and the jitter. -/
  releases : ∀ i, Releases (c.task i).period (c.task i).jitter (r.nominal i) (r.release i)
  /-- Rule 6. A task's jobs are released in the order of their index. -/
  in_order : ∀ i k, r.release i k ≤ r.release i (k + 1)
  /-- Rule 1. No job costs more than its task's cost. -/
  cost_le : ∀ j, r.cost j ≤ (c.task j.task).cost
  /-- Rule 1. Only a job that is released and not done runs. -/
  only_pending : ∀ j t, r.runs t = some j → r.pending j t
  /-- Rule 2. The CPU is never idle while a job waits. -/
  never_idle : ∀ j t, r.pending j t → r.runs t ≠ none
  /-- Rule 5, between levels. A job starts only when none of a more urgent
  level waits. -/
  start : ∀ j j' t, r.runs t = some j → ¬ r.started j t → r.pending j' t →
    ¬ (c.task j'.task).level < (c.task j.task).level
  /-- Rule 3. A started job is preempted at once by a level its threshold
  allows. -/
  preempt : ∀ j j' t, r.runs t = some j → r.started j t → r.pending j' t →
    ¬ (c.task j'.task).level < (c.task j.task).threshold
  /-- Rules 3 and 4. And by no other: while it is not done, what else runs is
  of such a level, so never a job of its own. -/
  hold : ∀ j j' t, r.runs t = some j' → j ≠ j' → r.started j t → r.pending j t →
    (c.task j'.task).level < (c.task j.task).threshold

/-- **Rule 5, inside level `l`**: its jobs start in the order of `ahead`. A
level needs it only for the bounds of its own tasks, so a level that breaks
it costs the other levels nothing. -/
def InRankOrder {n : Nat} (c : Core n) (r : CoreRun n) (l : Nat) : Prop :=
  ∀ j j' t, r.runs t = some j → ¬ r.started j t → r.pending j' t →
    (c.task j.task).level = l → (c.task j'.task).level = l → ¬ ahead c j' j

/-- Rule 5 inside level `l`, before the instant `T` only. A bound for a job due
by `T` needs no more (`Response.lean`). -/
def InRankOrderBefore {n : Nat} (c : Core n) (r : CoreRun n) (l T : Nat) : Prop :=
  ∀ j j' t, t < T → r.runs t = some j → ¬ r.started j t → r.pending j' t →
    (c.task j.task).level = l → (c.task j'.task).level = l → ¬ ahead c j' j

theorem InRankOrder.before {n : Nat} {c : Core n} {r : CoreRun n} {l : Nat} (h : InRankOrder c r l)
    (T : Nat) : InRankOrderBefore c r l T :=
  fun j j' t _ => h j j' t

/-- The tasks that may block task `i`: they are not to start before its jobs,
and once started they hold `i`'s level or a more urgent one. -/
def blocks {n : Nat} (c : Core n) (i b : Fin n) : Prop :=
  (c.task b).threshold ≤ (c.task i).level ∧
    ((c.task i).level < (c.task b).level ∨
      (c.task i).level = (c.task b).level ∧ (c.task i).rank < (c.task b).rank)

/-- **At most one job blocks.** Two started, unfinished jobs that both hold a
level at least as urgent as `ℓ` while not being more urgent than `ℓ`
themselves cannot be: the second could not have started. -/
theorem one_blocker {n : Nat} {c : Core n} {r : CoreRun n} (h : Obeys c r) {i : Fin n} {j j' : Job n}
    {t : Nat} (hb : blocks c i j.task) (hb' : blocks c i j'.task) (hne : j ≠ j')
    (hrun : r.runs t = some j') (hs : r.started j t) (hp : r.pending j t) : False := by
  have hold := h.hold j j' t hrun hne hs hp
  obtain ⟨h₁, h₂⟩ := hb
  obtain ⟨_, h₄⟩ := hb'
  omega

end RlmProofs.Rta
