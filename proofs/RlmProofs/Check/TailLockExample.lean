import RlmProofs.Check.OwnTailBursts

/-!
# The tail-lock premises can hold (rlm #129, D5)

nano-ros's case d5 of rlm #129. Two levels share one executor, whose lock the
tails run under:

| task | callback | level | C | T | own tail |
|---|---|---|---|---|---|
| 0 | `/h/h` | 0 | 10 | 100 | 0 |
| 1 | `/l/l` | 1 | 20 | 1000 | 50, held whole |

The executor's lock has its ceiling at level 0, the most urgent level that
shares it. `/l/l`'s tail is held whole with no handoff, so its longest hold
is its callback in progress and its whole tail, `20 + 50 = 70`: the section
the facts state. `/h/h` is blocked by it once, and its bound is
`70 + 10 = 80`, as nano-ros charges. `/l/l`'s own callback ends by 30.

Then a run of the charged core in which every premise of the check holds,
and `/h/h` really waits for `/l/l`'s tail. Every 1000, `/l/l` is released at
the frame's start and runs its callback `[0, 20)` at its own level, takes the
executor's lock and runs its tail `[20, 70)` at level 0. `/h/h`, released at
25, waits for the lock to be let go and runs `[70, 80)`.
-/

namespace RlmProofs.Check.TailLockExample

open RlmProofs.Rta

/-- d5's facts: the executor's lock, ceiling 0, with `/l/l`'s longest hold. -/
def facts : CoreFacts 2 where
  task
    | 0 => ⟨0, 0, 0, 10, 100, 0⟩
    | 1 => ⟨1, 0, 1, 20, 1000, 0⟩
  budgeted _ := some false
  suspends _ := some false
  waits _ := some false
  bursts _ := some false
  locks := some true
  tail := some true
  slot := some fun m => m.val
  lockFacts := [⟨.ceiling, 0, [(1, some 70)]⟩]
  nested := some false

def tc : Fin 2 → Nat
  | 0 => 0
  | 1 => 50

/-- The tails run under lock 0, held whole, with no handoff. -/
def whole : TailLock 2 := ⟨0, some .wholeTail, some false⟩

def found : Fin 2 → Found
  | 0 => ⟨70, 80, [70], [80]⟩
  | 1 => ⟨0, 80, [10], [30]⟩

def bound : Fin 2 → Nat
  | 0 => 80
  | 1 => 30

example : answerAllOwnTail facts (some tc) (some whole) found .nominal bound 0 = .bounded := by decide
example : answerAllOwnTail facts (some tc) (some whole) found .nominal bound 1 = .bounded := by decide
/-- One below `/h/h`'s least bound is not shown: the hold is charged. -/
example : answerOwnTail facts (some tc) (some whole) 0 (found 0) .nominal 79 = .not_shown := by decide
/-- To the end of its tail, `/l/l`'s job ends by 80. -/
example : answerTaskTail facts (some tc) (some whole) 1 ⟨0, 80, [10], [80]⟩ .nominal 80 = .bounded := by
  decide
/-- A blocking below the hold is not shown. -/
example : answerOwnTail facts (some tc) (some whole) 0 ⟨69, 79, [69], [79]⟩ .nominal 80 =
    .not_shown := by decide
/-- Held whole, a section below the callback and the whole tail is refused. -/
example : answerOwnTail { facts with lockFacts := [⟨.ceiling, 0, [(1, some 50)]⟩] } (some tc)
    (some whole) 0 ⟨50, 60, [50], [60]⟩ .nominal 60 = .unanalysable .tail := by decide
/-- Let go per piece with a handoff, the section is the hold work and one piece,
50 here, and `/h/h`'s bound is 60. -/
example : answerOwnTail { facts with lockFacts := [⟨.ceiling, 0, [(1, some 50)]⟩] } (some tc)
    (some ⟨0, some .perPiece, some true⟩) 0 ⟨50, 60, [50], [60]⟩ .nominal 60 = .bounded := by decide
/-- Per piece with no handoff, the whole hold again. -/
example : answerOwnTail { facts with lockFacts := [⟨.ceiling, 0, [(1, some 50)]⟩] } (some tc)
    (some ⟨0, some .perPiece, some false⟩) 0 ⟨50, 60, [50], [60]⟩ .nominal 60 =
    .unanalysable .tail := by decide
/-- An unstated handoff is a missing fact. -/
example : answerOwnTail facts (some tc) (some ⟨0, some .wholeTail, none⟩) 0 (found 0) .nominal 80 =
    .unanalysable .tail := by decide
/-- So is a tail whose task is no taker of the lock. -/
example : answerOwnTail { facts with lockFacts := [⟨.ceiling, 0, [(0, some 0)]⟩] } (some tc)
    (some whole) 0 (found 0) .nominal 80 = .unanalysable .tail := by decide
/-- Without the tail lock, `/l/l`'s tail holds its own level and blocks nothing
above it: the lock's section still does. -/
example : answerOwnTail facts (some tc) none 0 (found 0) .nominal 80 = .bounded := by decide

/-- The facts the check judges. -/
abbrev charged : CoreFacts 2 := facts.withTaskTail tc

/-- The core it builds from them. -/
def core : Core 2 where
  task := charged.task
  period_pos := by decide
  threshold_le := by decide
  critical := criticalOf charged
  inherit := inheritOf charged

theorem core_eq : charged.core? = some core := by
  unfold CoreFacts.core?
  rw [dite_eq_left (by decide)]
  rfl

theorem fin2 (i : Fin 2) : i = 0 ∨ i = 1 := by
  rcases i with ⟨i, hi⟩
  rcases (by omega : i = 0 ∨ i = 1) with rfl | rfl
  · exact Or.inl rfl
  · exact Or.inr rfl

/-- Where each task's jobs are released in a frame of 1000. -/
def rel : Fin 2 → Nat
  | 0 => 25
  | 1 => 0

/-- Where each task's job starts in its frame, and how long it runs. -/
def off : Fin 2 → Nat
  | 0 => 70
  | 1 => 0

def dur : Fin 2 → Nat
  | 0 => 10
  | 1 => 70

def run : CoreRun 2 where
  nominal i k := 1000 * k + rel i
  release i k := 1000 * k + rel i
  cost j := dur j.task
  runs t :=
    if t % 1000 < 70 then some ⟨1, t / 1000⟩
    else if t % 1000 < 80 then some ⟨0, t / 1000⟩
    else none
  elevated j t :=
    if j.task = 1 ∧ j.index = t / 1000 ∧ 20 ≤ t % 1000 ∧ t % 1000 < 70 then some 0 else none

theorem runs_iff (i : Fin 2) (k t : Nat) :
    run.runs t = some ⟨i, k⟩ ↔ 1000 * k + off i ≤ t ∧ t < 1000 * k + off i + dur i := by
  rcases fin2 i with rfl | rfl <;> simp only [run] <;> (repeat' split) <;>
    simp [Job.mk.injEq, off, dur] <;> omega

theorem service_eq (i : Fin 2) (k t : Nat) : run.schedule.service ⟨i, k⟩ t =
    if t ≤ 1000 * k + off i then 0 else if 1000 * k + off i + dur i ≤ t then dur i
    else t - (1000 * k + off i) := by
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

theorem service_le_dur (i : Fin 2) (k t : Nat) : run.schedule.service ⟨i, k⟩ t ≤ dur i := by
  rw [service_eq]
  (repeat' split) <;> omega

theorem rel_le (i : Fin 2) : rel i ≤ off i := by rcases fin2 i with rfl | rfl <;> decide

theorem dur_pos (i : Fin 2) : 0 < dur i := by rcases fin2 i with rfl | rfl <;> decide

theorem pending_iff (i : Fin 2) (k t : Nat) :
    run.pending ⟨i, k⟩ t ↔ 1000 * k + rel i ≤ t ∧ t < 1000 * k + off i + dur i := by
  unfold CoreRun.pending Schedule.completed_by
  rw [service_eq]
  have := rel_le i
  have := dur_pos i
  simp only [CoreRun.schedule, run]
  (repeat' split) <;> omega

theorem started_iff (i : Fin 2) (k t : Nat) : run.started ⟨i, k⟩ t ↔ 1000 * k + off i < t := by
  unfold CoreRun.started
  rw [service_eq]
  have := dur_pos i
  (repeat' split) <;> omega

theorem level (i : Fin 2) : (core.task i).level = i.val := by
  rcases fin2 i with rfl | rfl <;> rfl

/-- `/l/l` holds level 0 in its tail, and its own level otherwise. -/
theorem held_eq (j : Job 2) (t : Nat) : held core run j t =
    if j.task = 1 ∧ j.index = t / 1000 ∧ 20 ≤ t % 1000 ∧ t % 1000 < 70 then 0
    else (core.task j.task).level := by
  rcases j with ⟨i, k⟩
  unfold held
  by_cases h : i = 1 ∧ k = t / 1000 ∧ 20 ≤ t % 1000 ∧ t % 1000 < 70
  · have he : run.elevated ⟨i, k⟩ t = some 0 := by simp only [run]; exact ite_eq_left h
    rw [he, ite_eq_left h]
    rfl
  · have he : run.elevated ⟨i, k⟩ t = none := by simp only [run]; exact ite_eq_right h
    rw [he, ite_eq_right h]
    rcases fin2 i with rfl | rfl <;> rfl

theorem frame {i : Fin 2} {k t : Nat} (h : run.pending ⟨i, k⟩ t) : t / 1000 = k ∧ rel i ≤ t % 1000 ∧
    t % 1000 < off i + dur i := by
  rw [pending_iff] at h
  have : off i + dur i ≤ 80 := by rcases fin2 i with rfl | rfl <;> decide
  omega

theorem critical1 : core.critical 1 0 = 70 := by decide

/-- The rules hold, the two lock rules among them. -/
theorem obeys : Obeys core run where
  releases i := by
    refine ⟨fun k => ?_, fun k => Nat.le_refl _, fun k => Nat.le_add_right _ _⟩
    rcases fin2 i with rfl | rfl <;> simp [run, core, facts, CoreFacts.withTaskTail, rel] <;> omega
  in_order i k := by simp only [run]; omega
  cost_le j := by
    rcases j with ⟨i, k⟩
    rcases fin2 i with rfl | rfl <;> exact Nat.le_refl _
  only_pending := by
    rintro ⟨i, k⟩ t h
    rw [runs_iff] at h
    rw [pending_iff]
    have := rel_le i
    omega
  never_idle := by
    rintro ⟨i, k⟩ t h
    have ⟨_, _, h₃⟩ := frame h
    have : off i + dur i ≤ 80 := by rcases fin2 i with rfl | rfl <;> decide
    simp only [run]
    (repeat' split) <;> simp <;> omega
  start := by
    rintro ⟨i, k⟩ ⟨i', k'⟩ t h hns hp
    rw [level, level]
    rw [runs_iff] at h
    rw [started_iff] at hns
    have hf := frame hp
    rcases fin2 i with rfl | rfl <;> rcases fin2 i' with rfl | rfl <;>
      simp [off, dur, rel] at h hns hf ⊢ <;> omega
  preempt := by
    rintro ⟨i, k⟩ ⟨i', k'⟩ t h hs hp
    rw [held_eq, level]
    rw [runs_iff] at h
    rw [started_iff] at hs
    have hf := frame hp
    rcases fin2 i with rfl | rfl <;> rcases fin2 i' with rfl | rfl <;>
      simp [off, dur, rel, level] at h hs hf ⊢ <;> (try split) <;> omega
  hold := by
    rintro ⟨i, k⟩ ⟨i', k'⟩ t h hne hs hp
    rw [held_eq, level]
    rw [runs_iff] at h
    rw [started_iff] at hs
    have hf := frame hp
    rcases fin2 i with rfl | rfl <;> rcases fin2 i' with rfl | rfl <;>
      simp [off, dur, rel, level, Job.mk.injEq] at h hs hf hne ⊢ <;> (try split) <;> omega
  frozen := by
    rintro _ ⟨i, k⟩ t h
    have h' : ¬ (1000 * k + off i ≤ t ∧ t < 1000 * k + off i + dur i) := fun h' =>
      h ((runs_iff i k t).mpr h')
    simp only [run]
    rcases fin2 i with rfl | rfl
    · simp
    · simp only [off, dur] at h'
      by_cases h₁ : (1 : Fin 2) = 1 ∧ k = (t + 1) / 1000 ∧ 20 ≤ (t + 1) % 1000 ∧ (t + 1) % 1000 < 70
      · exfalso
        omega
      · by_cases h₂ : (1 : Fin 2) = 1 ∧ k = t / 1000 ∧ 20 ≤ t % 1000 ∧ t % 1000 < 70
        · exfalso
          omega
        · rw [ite_eq_right h₁, ite_eq_right h₂]
  sections := by
    rintro ⟨i, k⟩ l u v hl _ _
    rcases fin2 i with rfl | rfl
    · exact absurd hl (by simp [core, facts, CoreFacts.withTaskTail])
    · have hl0 : l = 0 := by
        simp [core, facts, CoreFacts.withTaskTail] at hl
        omega
      subst hl0
      rw [critical1]
      have := service_le_dur 1 k v
      exact Nat.le_trans this (Nat.le_add_left _ _)

/-- Rank order holds on each level: each level has one task, whose jobs never
wait together. -/
theorem in_rank_order (l : Nat) : InRankOrder core run l := by
  rintro ⟨i, k⟩ ⟨i', k'⟩ t h hns hp hl hl' hah
  dsimp only at hl hl'
  rw [level] at hl hl'
  have hi : i = i' := Fin.ext (by omega)
  subst hi
  unfold ahead at hah
  dsimp only at hah
  rw [runs_iff] at h
  rw [started_iff] at hns
  have hf := frame hp
  rcases fin2 i with rfl | rfl <;> simp [off, dur, rel] at h hns hf hah <;> omega

/-- **The premises of `answerOwnTail_sound` hold** of the charged facts, the
core the check builds and this run, with the tail held under the executor's
lock. -/
theorem runs : Runs (effectiveTask facts (some tc)) core run where
  rules _ _ _ _ := obeys
  in_order l _ := in_rank_order l
  in_passes l _ ho := by
    have h₁ : noneOn charged.task charged.bursts l = true := decide_eq_true fun _ _ => Or.inl rfl
    have h₂ : noneOn charged.task charged.waits l = true := decide_eq_true fun _ _ => Or.inl rfl
    have h₃ : sharedSlotOn charged l = false :=
      decide_eq_false fun ⟨_, _, hne, _, _, hs⟩ => hne (Fin.ext hs)
    change orderly charged l = false at ho
    simp [orderly, calm, h₁, h₂, h₃] at ho

/-- `/l/l`'s callback and the tail it causes: 20 and 50. -/
def split : TailSplit facts tc run where
  callback j := if j.task = 1 then 20 else 10
  tail j := if j.task = 1 then 50 else 0
  split j := by
    rcases j with ⟨i, k⟩
    rcases fin2 i with rfl | rfl <;> rfl
  callback_le j := by
    rcases j with ⟨i, k⟩
    rcases fin2 i with rfl | rfl <;> simp [facts]
  tail_le j := by
    rcases j with ⟨i, k⟩
    rcases fin2 i with rfl | rfl <;> simp [tc]

/-- And `/h/h` does wait for the tail: at 25 it is released, and `/l/l` runs
inside the lock, at level 0. -/
example : run.pending ⟨0, 0⟩ 25 ∧ run.runs 25 = some ⟨1, 0⟩ ∧ run.elevated ⟨1, 0⟩ 25 = some 0 :=
  ⟨(pending_iff 0 0 25).mpr (by decide), by simp [run], by simp [run]⟩

/-- `/l/l`'s callback has ended at 20 and its job, with the tail, has not. -/
example : split.callbackDone ⟨1, 0⟩ 20 ∧ ¬ run.schedule.completed_by ⟨1, 0⟩ 20 := by
  unfold TailSplit.callbackDone Schedule.completed_by
  rw [service_eq]
  decide

end RlmProofs.Check.TailLockExample
