import RlmProofs.Check.OwnTailBursts

/-!
# The own-tail premises can hold (rlm #129)

nano-ros's case d2 of rlm #129: one level of two callbacks, `/x/a` and
`/y/b`, whose components differ, and a less urgent level of one, `/z/c`.
Only `/x`'s component ticks, for 30, so only `/x/a`'s jobs cause a tail.

| task | callback | level | rank | C | T | own tail |
|---|---|---|---|---|---|---|
| 0 | `/x/a` | 0 | 0 | 20 | 100 | 30 |
| 1 | `/y/b` | 0 | 1 | 10 | 200 | 0 |
| 2 | `/z/c` | 1 | 0 | 10 | 400 | 0 |

`answerOwnTail` bounds each callback's end at nano-ros's own R (90, 60 and
70); `/z/c`'s 70 counts `/x/a`'s tail, since that tail delays it, and
`/y/b`'s 60 does too, while `/x/a`'s own tail is not in `/x/a`'s bound.

Then a run of the charged core in which every premise holds: `Runs` of the
charged facts, with rank order on each level, and a `TailSplit` in which
`/x/a`'s jobs do run their tail. Every 400, `/y/b` and `/z/c` are released at
the frame's start and `/x/a` 5 later. `/y/b` runs `[0, 10)`, `/x/a` its
callback `[10, 30)` and its tail `[30, 60)`, and `/z/c` `[60, 70)`. So
`/x/a`'s callback ends 25 after its release while its job, tail included,
ends only at 60: the two events differ in the run, and the bound is about the
first.
-/

namespace RlmProofs.Check.OwnTailExample

open RlmProofs.Rta

/-- d2's facts, with a tail stated. -/
def facts : CoreFacts 3 where
  task
    | 0 => ⟨0, 0, 0, 20, 100, 0⟩
    | 1 => ⟨0, 1, 0, 10, 200, 0⟩
    | 2 => ⟨1, 0, 1, 10, 400, 0⟩
  budgeted _ := some false
  suspends _ := some false
  waits _ := some false
  bursts _ := some false
  locks := some false
  tail := some true
  slot := some fun m => m.val

/-- Each task's own tail: `/x/a`'s component ticks for 30, the others not at
all. -/
def tc : Fin 3 → Nat
  | 0 => 30
  | _ => 0

/-- The check's fixed points over the charged costs (50, 10 and 10). -/
def found : Fin 3 → Found
  | 0 => ⟨10, 60, [10], [30]⟩
  | 1 => ⟨0, 60, [50], [60]⟩
  | _ => ⟨0, 70, [60], [70]⟩

/-- nano-ros's R for each callback. -/
def bound : Fin 3 → Nat
  | 0 => 90
  | 1 => 60
  | _ => 70

example : answerOwnTail facts (some tc) none 0 (found 0) .nominal 90 = .bounded := by decide
example : answerOwnTail facts (some tc) none 1 (found 1) .nominal 60 = .bounded := by decide
example : answerOwnTail facts (some tc) none 2 (found 2) .nominal 70 = .bounded := by decide
example : answerAllOwnTail facts (some tc) none found .nominal bound 0 = .bounded := by decide
example : answerAllOwnTail facts (some tc) none found .nominal bound 1 = .bounded := by decide
example : answerAllOwnTail facts (some tc) none found .nominal bound 2 = .bounded := by decide
/-- One below each least R is not shown. -/
example : answerOwnTail facts (some tc) none 0 (found 0) .nominal 29 = .not_shown := by decide
example : answerOwnTail facts (some tc) none 1 (found 1) .nominal 59 = .not_shown := by decide
example : answerOwnTail facts (some tc) none 2 (found 2) .nominal 69 = .not_shown := by decide
/-- To the end of the tail, `/x/a`'s own job carries its tail, and 30 is not
shown. -/
example : answerTaskTail facts (some tc) none 0 (found 0) .nominal 30 = .not_shown := by decide
/-- A task with a tail that holds a more urgent level than its own is refused. -/
example : answerOwnTail { facts with task := fun m => if m = 2 then ⟨1, 0, 0, 10, 400, 0⟩ else facts.task m }
    (some fun _ => 5) none 0 (found 0) .nominal 90 = .unanalysable .tail := by decide
/-- With no tail costs, a stated tail stays refused. -/
example : answerOwnTail facts none none 0 (found 0) .nominal 90 = .unanalysable .tail := by decide

/-- The facts the check judges. -/
abbrev charged : CoreFacts 3 := facts.withTaskTail tc

/-- The core it builds from them. -/
def core : Core 3 where
  task := charged.task
  period_pos := by decide
  threshold_le := by decide
  critical := criticalOf charged
  inherit := inheritOf charged

theorem core_eq : charged.core? = some core := by
  unfold CoreFacts.core?
  rw [dite_eq_left (by decide)]
  rfl

theorem fin3 (i : Fin 3) : i = 0 ∨ i = 1 ∨ i = 2 := by
  rcases i with ⟨i, hi⟩
  rcases (by omega : i = 0 ∨ i = 1 ∨ i = 2) with rfl | rfl | rfl
  · exact Or.inl rfl
  · exact Or.inr (Or.inl rfl)
  · exact Or.inr (Or.inr rfl)

/-- Where each task's jobs are released in a frame of 400. -/
def rel : Fin 3 → Nat
  | 0 => 5
  | _ => 0

/-- Where each task's job starts in its frame, and how long it runs. -/
def off : Fin 3 → Nat
  | 0 => 10
  | 1 => 0
  | _ => 60

def dur : Fin 3 → Nat
  | 0 => 50
  | _ => 10

def run : CoreRun 3 where
  nominal i k := 400 * k + rel i
  release i k := 400 * k + rel i
  cost j := dur j.task
  runs t :=
    if t % 400 < 10 then some ⟨1, t / 400⟩
    else if t % 400 < 60 then some ⟨0, t / 400⟩
    else if t % 400 < 70 then some ⟨2, t / 400⟩
    else none

theorem runs_iff (i : Fin 3) (k t : Nat) :
    run.runs t = some ⟨i, k⟩ ↔ 400 * k + off i ≤ t ∧ t < 400 * k + off i + dur i := by
  rcases fin3 i with rfl | rfl | rfl <;> simp only [run] <;> (repeat' split) <;>
    simp [Job.mk.injEq, off, dur] <;> omega

theorem service_eq (i : Fin 3) (k t : Nat) : run.schedule.service ⟨i, k⟩ t =
    if t ≤ 400 * k + off i then 0 else if 400 * k + off i + dur i ≤ t then dur i
    else t - (400 * k + off i) := by
  induction t with
  | zero => simp [Schedule.service, countTo, sumTo]
  | succ t ih =>
    rw [service_succ, ih]
    by_cases h : run.runs t = some ⟨i, k⟩
    · rw [ite_eq_left h]
      rw [runs_iff] at h
      (repeat' split) <;> omega
    · rw [ite_eq_right h]
      rw [runs_iff] at h
      (repeat' split) <;> omega

theorem cost_eq (j : Job 3) : run.cost j = dur j.task := rfl

theorem rel_le (i : Fin 3) : rel i ≤ off i := by rcases fin3 i with rfl | rfl | rfl <;> decide

theorem dur_pos (i : Fin 3) : 0 < dur i := by rcases fin3 i with rfl | rfl | rfl <;> decide

theorem pending_iff (i : Fin 3) (k t : Nat) :
    run.pending ⟨i, k⟩ t ↔ 400 * k + rel i ≤ t ∧ t < 400 * k + off i + dur i := by
  unfold CoreRun.pending Schedule.completed_by
  rw [service_eq]
  have := rel_le i
  have := dur_pos i
  simp only [CoreRun.schedule, run]
  (repeat' split) <;> omega

theorem started_iff (i : Fin 3) (k t : Nat) : run.started ⟨i, k⟩ t ↔ 400 * k + off i < t := by
  unfold CoreRun.started
  rw [service_eq]
  have := dur_pos i
  (repeat' split) <;> omega

variable {c : Core 3}

theorem level (hc : c.task = charged.task) (i : Fin 3) :
    (c.task i).level = if i = 2 then 1 else 0 := by
  rw [hc]
  rcases fin3 i with rfl | rfl | rfl <;> rfl

theorem held_eq (hc : c.task = charged.task) (j : Job 3) (t : Nat) :
    held c run j t = (c.task j.task).level := by
  unfold held
  rw [hc]
  rcases fin3 j.task with h | h | h <;> rw [h] <;> rfl

/-- The frame a job of task `i` runs in, from an instant it is pending. -/
theorem frame {i : Fin 3} {k t : Nat} (h : run.pending ⟨i, k⟩ t) : t / 400 = k ∧ rel i ≤ t % 400 ∧
    t % 400 < off i + dur i := by
  rw [pending_iff] at h
  have : off i + dur i ≤ 70 := by rcases fin3 i with rfl | rfl | rfl <;> decide
  omega

/-- The rules hold, for every core with the charged tasks: the one the check
builds among them. -/
theorem obeys (hc : c.task = charged.task) : Obeys c run where
  releases i := by
    refine ⟨fun k => ?_, fun k => Nat.le_refl _, fun k => Nat.le_add_right _ _⟩
    rw [hc]
    rcases fin3 i with rfl | rfl | rfl <;> simp [run, facts, CoreFacts.withTaskTail, rel] <;> omega
  in_order i k := by simp only [run]; omega
  cost_le j := by
    rcases j with ⟨i, k⟩
    rw [hc]
    rcases fin3 i with rfl | rfl | rfl <;> exact Nat.le_refl _
  only_pending := by
    rintro ⟨i, k⟩ t h
    rw [runs_iff] at h
    rw [pending_iff]
    have := rel_le i
    omega
  never_idle := by
    rintro ⟨i, k⟩ t h
    have ⟨_, _, h₃⟩ := frame h
    have : off i + dur i ≤ 70 := by rcases fin3 i with rfl | rfl | rfl <;> decide
    simp only [run]
    (repeat' split) <;> simp <;> omega
  start := by
    rintro ⟨i, k⟩ ⟨i', k'⟩ t h hns hp
    rw [level hc, level hc]
    rw [runs_iff] at h
    rw [started_iff] at hns
    have hf := frame hp
    rcases fin3 i with rfl | rfl | rfl <;> rcases fin3 i' with rfl | rfl | rfl <;>
      simp [off, dur, rel] at h hns hf ⊢ <;> omega
  preempt := by
    rintro ⟨i, k⟩ ⟨i', k'⟩ t h hs hp
    rw [held_eq hc, level hc, level hc]
    rw [runs_iff] at h
    have hf := frame hp
    rcases fin3 i with rfl | rfl | rfl <;> rcases fin3 i' with rfl | rfl | rfl <;>
      simp [off, dur, rel] at h hf ⊢ <;> omega
  hold := by
    rintro ⟨i, k⟩ ⟨i', k'⟩ t h hne hs hp
    rw [held_eq hc, level hc, level hc]
    rw [runs_iff] at h
    rw [started_iff] at hs
    have hf := frame hp
    rcases fin3 i with rfl | rfl | rfl <;> rcases fin3 i' with rfl | rfl | rfl <;>
      simp [off, dur, rel, Job.mk.injEq] at h hs hf hne ⊢ <;> omega
  frozen := frozen_unelevated (fun _ _ => rfl)
  sections := sections_unelevated (fun _ _ => rfl)

/-- Rank order holds on each level. -/
theorem in_rank_order (hc : c.task = charged.task) (l : Nat) : InRankOrder c run l := by
  rintro ⟨i, k⟩ ⟨i', k'⟩ t h hns hp hl hl' hah
  dsimp only at hl hl'
  rw [level hc] at hl hl'
  unfold ahead at hah
  simp only [hc] at hah
  rw [runs_iff] at h
  rw [started_iff] at hns
  have hf := frame hp
  rcases fin3 i with rfl | rfl | rfl <;> rcases fin3 i' with rfl | rfl | rfl <;>
    simp [off, dur, rel, facts, CoreFacts.withTaskTail] at h hns hf hl hl' hah <;> omega

/-- **The premises of `answerOwnTail_sound` hold**: `Runs` of the charged
facts, for every core with the charged tasks, `core` among them. -/
theorem runs (hc : c.task = charged.task) : Runs (effectiveTask facts (some tc)) c run where
  rules _ _ _ _ := obeys hc
  in_order l _ := in_rank_order hc l
  in_passes l _ ho := by
    have h₁ : noneOn charged.task charged.bursts l = true := decide_eq_true fun _ _ => Or.inl rfl
    have h₂ : noneOn charged.task charged.waits l = true := decide_eq_true fun _ _ => Or.inl rfl
    have h₃ : sharedSlotOn charged l = false :=
      decide_eq_false fun ⟨_, _, hne, _, _, hs⟩ => hne (Fin.ext hs)
    change orderly charged l = false at ho
    simp [orderly, calm, h₁, h₂, h₃] at ho

/-- The callback of `/x/a` and the tail it causes: 20 and 30. -/
def split : TailSplit facts tc run where
  callback j := if j.task = 0 then 20 else 10
  tail j := if j.task = 0 then 30 else 0
  split j := by
    rcases j with ⟨i, k⟩
    rcases fin3 i with rfl | rfl | rfl <;> rfl
  callback_le j := by
    rcases j with ⟨i, k⟩
    rcases fin3 i with rfl | rfl | rfl <;> simp [facts]
  tail_le j := by
    rcases j with ⟨i, k⟩
    rcases fin3 i with rfl | rfl | rfl <;> simp [tc]

/-- And the two events differ in this run: 30 after the frame starts, 25 after
its release, `/x/a`'s callback has ended and its job, with its tail, has not. -/
example : split.callbackDone ⟨0, 0⟩ 30 ∧ ¬ run.schedule.completed_by ⟨0, 0⟩ 30 := by
  unfold TailSplit.callbackDone Schedule.completed_by
  rw [service_eq]
  decide

/-- So the bound the check gives is a statement about this run: every job of
`/x/a`'s callback has ended within 90 of its nominal release. -/
example : ∀ k, split.callbackDone ⟨0, k⟩ (run.nominal 0 k + 90) := by
  have ha : answerOwnTail facts (some tc) none 0 (found 0) .nominal 90 = .bounded := by decide
  obtain ⟨c, hc, hall⟩ := answerOwnTail_sound ha
  exact hall run (runs hc) split

end RlmProofs.Check.OwnTailExample
