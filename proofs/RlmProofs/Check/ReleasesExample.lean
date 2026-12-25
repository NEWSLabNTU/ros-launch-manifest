import RlmProofs.Check.Releases

/-!
# A bound with a less urgent task whose releases are not proved (format 5)

Two tasks on one core. Task 0 is a timer of level 0: cost 1, every 2. Task 1
is a callback of level 1 released by messages: its facts state a period of
2, as format 5 still asks a number of every task, but nothing proves it
(`releases: "unproved"`).

| task | level | C | T | releases |
|---|---|---|---|---|
| 0 | 0 | 1 | 2 | proved |
| 1 | 1 | 1 | 2 | unproved |

The check bounds the timer at 1 and refuses the callback `releases`; marking
the timer unproved instead refuses both.

Then a run in which the callback's releases break its stated period: one
message every instant, each handled at no cost. `Obeys` fails, as task 1's
releases are 1 apart where 2 are stated; `RunsCut` at the timer's level
holds. So the timer's bound is a statement about this run, which the
all-tasks theorem `answer_sound` says nothing about.
-/

namespace RlmProofs.Check.ReleasesExample

open RlmProofs.Rta

def task : Fin 2 → Task
  | 0 => ⟨0, 0, 0, 1, 2, 0⟩
  | 1 => ⟨1, 0, 1, 1, 2, 0⟩

/-- Nothing excluded; one queue per task. -/
def facts : CoreFacts 2 where
  task := task
  budgeted _ := some false
  suspends _ := some false
  waits _ := some false
  bursts _ := some false
  locks := some false
  tail := some false
  slot := some fun m => m.val

/-- Task 1's releases are not proved. -/
def rel : Fin 2 → Bool
  | 0 => true
  | 1 => false

def found : Fin 2 → Found
  | 0 => ⟨0, 1, [0], [1]⟩
  | 1 => ⟨0, 2, [1], [2]⟩

/-- The timer is bounded, whatever the callback's period. -/
example : answerTaskTailRel facts rel none none 0 (found 0) .nominal 1 = .bounded := by decide
/-- The same bound as with every task proved. -/
example : answerTaskTailRel facts (fun _ => true) none none 0 (found 0) .nominal 1 = .bounded := by
  decide
/-- The callback itself reads its own releases. -/
example : answerTaskTailRel facts rel none none 1 (found 1) .nominal 2 = .unanalysable .releases := by
  decide
/-- And is bounded once they are proved. -/
example : answerTaskTailRel facts (fun _ => true) none none 1 (found 1) .nominal 2 = .bounded := by
  decide
/-- A more urgent unproved task refuses every claim of the levels below it. -/
example : answerTaskTailRel facts (fun m => m = 1) none none 1 (found 1) .nominal 2 =
    .unanalysable .releases := by decide
/-- On the claim's own level, a task ranked behind it counts: the cut is by
level. -/
example : answerTaskTailRel { facts with task := fun m => { task m with level := 0, rank := m.val, threshold := 0 } }
    rel none none 0 (found 0) .nominal 1 = .unanalysable .releases := by decide
/-- `releases` comes before the other refusals: a tail with no cost. -/
example : answerTaskTailRel { facts with tail := some true } rel none none 1 (found 1) .nominal 2 =
    .unanalysable .releases := by decide
example : answerTaskTail { facts with tail := some true } none none 1 (found 1) .nominal 2 =
    .unanalysable .tail := by decide
/-- But after `invalid`: a period of 0. -/
example : answerTaskTailRel { facts with task := fun m => { task m with period := 0 } } rel none none 1
    (found 1) .nominal 2 = .unanalysable .invalid := by decide
/-- Over the whole core, each claim with its own cut. -/
example : answerAllTaskTailRel facts rel none none found .nominal (fun m => if m = 0 then 1 else 2) 0 =
    .bounded := by decide
example : answerAllTaskTailRel facts rel none none found .nominal (fun m => if m = 0 then 1 else 2) 1 =
    .unanalysable .releases := by decide

/-! ## A run whose callback breaks its stated period -/

/-- The timer runs as it is released; the callback, released every instant,
costs nothing and never runs. -/
def run : CoreRun 2 where
  nominal i k := if i = 0 then 2 * k else k
  release i k := if i = 0 then 2 * k else k
  cost j := if j.task = 0 then 1 else 0
  runs t := if t % 2 = 0 then some ⟨0, t / 2⟩ else none

theorem fin2 (i : Fin 2) : i = 0 ∨ i = 1 := by
  rcases i with ⟨_ | _ | _, h⟩
  · exact Or.inl rfl
  · exact Or.inr rfl
  · omega

theorem service_timer (k t : Nat) : run.schedule.service ⟨0, k⟩ t = if 2 * k < t then 1 else 0 := by
  induction t with
  | zero => simp [Schedule.service, countTo, sumTo]
  | succ t ih =>
    rw [service_succ, ih]
    have : run.runs t = some ⟨0, k⟩ ↔ t = 2 * k := by
      simp only [run]
      split <;> simp <;> omega
    simp only [this]
    (repeat' split) <;> omega

/-- Only the timer's jobs wait, each at its release only. -/
theorem pending_timer : ∀ (j : Job 2) t, run.pending j t → j.task = 0 ∧ t = 2 * j.index := by
  rintro ⟨i, k⟩ t ⟨h₁, h₂⟩
  unfold Schedule.completed_by at h₂
  rcases fin2 i with rfl | rfl
  · rw [service_timer] at h₂
    simp only [run, CoreRun.schedule, ite_true] at h₁ h₂
    refine ⟨rfl, ?_⟩
    dsimp only
    split at h₂ <;> omega
  · simp [run, CoreRun.schedule] at h₂

theorem runs_timer : ∀ (j : Job 2) t, run.runs t = some j → j.task = 0 ∧ t = 2 * j.index := by
  rintro ⟨i, k⟩ t h
  simp only [run] at h
  split at h
  · have h' := Option.some.inj h
    cases h'
    exact ⟨rfl, by dsimp only; omega⟩
  · exact absurd h (by simp)

variable {c : Core 2}

/-- **The rules hold, with releases up to the timer's level**, for every core
with these tasks. -/
theorem obeys_cut (hc : c.task = task) : ObeysCut c run 0 := by
  refine ⟨fun i hi => ?_, fun i k => ?_, fun j => ?_, fun j t h => ?_, fun j t hp => ?_,
    fun j j' t h _ _ => ?_, fun j j' t h _ _ => ?_, fun j j' t h hne _ hp => ?_,
    frozen_unelevated (fun _ _ => rfl), sections_unelevated (fun _ _ => rfl)⟩
  · rcases fin2 i with rfl | rfl
    · refine ⟨fun k => ?_, fun k => ?_, fun k => ?_⟩ <;> simp [run, hc, task] <;> omega
    · simp [hc, task] at hi
  · rcases fin2 i with rfl | rfl <;> simp [run] <;> omega
  · rcases j with ⟨i, k⟩
    rcases fin2 i with rfl | rfl <;> simp [run, hc, task]
  · obtain ⟨h₁, h₂⟩ := runs_timer j t h
    refine ⟨by simp [run, h₁]; omega, fun hd => ?_⟩
    unfold Schedule.completed_by at hd
    rcases j with ⟨i, k⟩
    dsimp only at h₁ h₂
    subst h₁
    rw [service_timer] at hd
    simp only [run, CoreRun.schedule, ite_true] at hd
    split at hd <;> omega
  · obtain ⟨_, h₂⟩ := pending_timer j t hp
    simp [run, h₂]
  · obtain ⟨h₁, _⟩ := runs_timer j t h
    simp [hc, h₁, task]
  · obtain ⟨h₁, _⟩ := runs_timer j t h
    simp [held, run, hc, h₁, task]
  · obtain ⟨h₁, h₂⟩ := runs_timer j' t h
    obtain ⟨h₃, h₄⟩ := pending_timer j t hp
    rcases j with ⟨i, k⟩
    rcases j' with ⟨i', k'⟩
    dsimp only at h₁ h₂ h₃ h₄
    subst h₁ h₃
    exact absurd (by congr 1; omega) hne

/-- **And `Obeys` does not**: the callback's releases are 1 apart, where 2 are
stated. -/
theorem not_obeys (hc : c.task = task) : ¬ Obeys c run := fun h => by
  have := (h.releases 1).apart 0
  simp [run, hc, task] at this

theorem in_rank_order (hc : c.task = task) (l : Nat) : InRankOrder c run l := by
  intro j j' t h _ hp _ _ ha
  obtain ⟨h₁, h₂⟩ := runs_timer j t h
  obtain ⟨h₃, h₄⟩ := pending_timer j' t hp
  simp only [ahead, hc, h₁, h₃] at ha
  omega

/-- **The premises of the timer's bound hold** in this run. -/
theorem runs_cut (hc : c.task = task) : RunsCut facts c run 0 where
  rules _ _ _ _ := obeys_cut hc
  in_order l _ := in_rank_order hc l
  in_passes l _ ho := by
    have h₁ : noneOn facts.task facts.bursts l = true := decide_eq_true fun _ _ => Or.inl rfl
    have h₂ : noneOn facts.task facts.waits l = true := decide_eq_true fun _ _ => Or.inl rfl
    have h₃ : sharedSlotOn facts l = false :=
      decide_eq_false fun ⟨_, _, hne, _, _, hs⟩ => hne (Fin.ext hs)
    simp [orderly, calm, h₁, h₂, h₃] at ho

/-- **So the check's bound is a statement about this run**: every job of the
timer is done within 1 of its release, though the callback breaks its stated
period. -/
example : ∀ k, run.schedule.completed_by ⟨0, k⟩ (run.nominal 0 k + 1) := by
  have ha : answerTaskTailRel facts rel none none 0 (found 0) .nominal 1 = .bounded := by decide
  obtain ⟨_, c, hc, hall⟩ := answerTaskTailRel_sound ha
  have hc' : c.task = task := hc
  have hl : (c.task 0).level = 0 := by rw [hc']; rfl
  exact hall run (hl ▸ runs_cut hc')

end RlmProofs.Check.ReleasesExample
