import RlmProofs.Check.Response

/-!
# Equal ranks on one level: any order, and the bound of the worst one

A plain ROS 2 node with several periodic callbacks under stock rclcpp states
no order between them (rlm #139, play_launch #234). Such callbacks are stated
as one level with equal ranks, and that means: **the executor may serve them
in any order**, a different one in each pass if it likes.

The model already reads ranks that way. `ahead` has no rule between two tasks
of one rank (`not_ahead_of_equal_rank`), so `InRankOrder`, and `Passes`'s
`front`, hold of a run whichever of them starts first, and every soundness
theorem (`answer_sound_cut` and its siblings) is about all such runs. What the
check charges a task `i` for a task `m` of its level and rank is what it
charges for one ranked ahead: `m`'s jobs are in `before` (counted up to each
start of `i`, `before_of_equal_rank`), `m` never blocks `i`
(`not_blocks_of_equal_rank`, `not_lockBlocks_of_equal_rank`), and no pass
count names `m` as behind `i` (`behindTask_of_equal_rank`).

This file states what that amounts to: **the check of a claim about `i` reads
the ranks only through which tasks are behind `i`** (`solves_congr_behind`,
`passCountMin_congr_behind`, `answer_congr_behind`). So with equal ranks it
answers exactly what it answers with `i` ranked last among the tasks of its
rank, the others keeping theirs: the bound of the order that serves `i` after
all of them. A core with distinct ranks is untouched by any of this.
-/

namespace RlmProofs.Check

open RlmProofs.Rta

variable {n : Nat}

/-- Two cores that differ at most in their ranks. -/
def SameButRanks (c c' : Core n) : Prop :=
  (∀ m, c'.task m = { c.task m with rank := (c'.task m).rank }) ∧ c'.critical = c.critical ∧
    c'.inherit = c.inherit

namespace SameButRanks

variable {c c' : Core n}

theorem level (h : SameButRanks c c') (m : Fin n) : (c'.task m).level = (c.task m).level := by
  rw [h.1 m]

theorem threshold (h : SameButRanks c c') (m : Fin n) :
    (c'.task m).threshold = (c.task m).threshold := by
  rw [h.1 m]

theorem cost (h : SameButRanks c c') (m : Fin n) : (c'.task m).cost = (c.task m).cost := by
  rw [h.1 m]

theorem period (h : SameButRanks c c') (m : Fin n) : (c'.task m).period = (c.task m).period := by
  rw [h.1 m]

theorem jitter (h : SameButRanks c c') (m : Fin n) : (c'.task m).jitter = (c.task m).jitter := by
  rw [h.1 m]

end SameButRanks

section Congr

variable {c c' : Core n} {i : Fin n}

/-- The rank comparison every rule of the check is made of, over `c`'s levels. -/
theorem behind_iff (hs : SameButRanks c c') (hb : ∀ m, behindTask c i m = behindTask c' i m)
    (m : Fin n) :
    ((c.task i).level < (c.task m).level ∨
        (c.task i).level = (c.task m).level ∧ (c'.task i).rank < (c'.task m).rank) ↔
      ((c.task i).level < (c.task m).level ∨
        (c.task i).level = (c.task m).level ∧ (c.task i).rank < (c.task m).rank) := by
  have := hb m
  unfold behindTask at this
  rw [hs.level, hs.level] at this
  exact (decide_eq_decide.mp this).symm

theorem before_congr_behind (hs : SameButRanks c c') (hb : ∀ m, behindTask c i m = behindTask c' i m)
    (m : Fin n) : before c' i m = before c i m := by
  have h := behind_iff hs hb m
  unfold before
  rw [hs.level, hs.level]
  refine decide_eq_decide.mpr ?_
  constructor
  · rintro ⟨hne, hlt⟩
    refine ⟨hne, ?_⟩
    by_cases hp : (c.task i).level < (c.task m).level ∨
        (c.task i).level = (c.task m).level ∧ (c.task i).rank < (c.task m).rank
    · have := h.mpr hp
      omega
    · omega
  · rintro ⟨hne, hlt⟩
    refine ⟨hne, ?_⟩
    by_cases hp : (c.task i).level < (c.task m).level ∨
        (c.task i).level = (c.task m).level ∧ (c'.task i).rank < (c'.task m).rank
    · have := h.mp hp
      omega
    · omega

theorem competes_congr_behind (hs : SameButRanks c c')
    (hb : ∀ m, behindTask c i m = behindTask c' i m) (m : Fin n) :
    competes c' i m = competes c i m := by
  unfold competes
  rw [before_congr_behind hs hb]

theorem preempts_congr (hs : SameButRanks c c') (m : Fin n) : preempts c' i m = preempts c i m := by
  unfold preempts
  rw [hs.level, hs.threshold]

theorem demand_congr (hs : SameButRanks c c') (m : Fin n) (Δ : Nat) : demand c' m Δ = demand c m Δ := by
  unfold demand
  rw [hs.period, hs.jitter, hs.cost]

theorem share_congr (hs : SameButRanks c c') (m : Fin n) : share c' i m = share c i m := by
  unfold share
  rw [hs.threshold, hs.level, hs.cost, hs.2.1]

/-- **The check's inequalities read the ranks only through which tasks are
behind `i`** (rlm #139). -/
theorem solves_congr_behind (hs : SameButRanks c c') (hb : ∀ m, behindTask c i m = behindTask c' i m)
    (X : Fin n → Nat) (w : Found) (o : Origin) (R : Nat) : solves c' i X w o R = solves c i X w o R := by
  have hbf : behindTask c' i = behindTask c i := funext fun m => (hb m).symm
  have hbe : before c' i = before c i := funext (before_congr_behind hs hb)
  have hce : competes c' i = competes c i := funext (competes_congr_behind hs hb)
  have hpe : preempts c' i = preempts c i := funext (preempts_congr hs)
  have hde : demand c' = demand c := funext fun m => funext (demand_congr hs m)
  have hse : share c' i = share c i := funext (share_congr hs)
  have hcov : ∀ R q f, covers o (c'.task i) R q f ↔ covers o (c.task i) R q f := fun R q f => by
    cases o <;> simp only [covers, hs.period, hs.jitter]
  simp only [solves, hbf, hbe, hce, hpe, hde, hse, hs.2.1, hs.2.2, hcov, hs.level, hs.threshold,
    hs.cost, hs.period, hs.jitter, behind_iff hs hb]

/-- **And so does the count of passes.** -/
theorem passCountMin_congr_behind (hs : SameButRanks c c')
    (hb : ∀ m, behindTask c i m = behindTask c' i m) (L : Nat) :
    passCountMin c' i L = passCountMin c i L := by
  have hce : competes c' i = competes c i := funext (competes_congr_behind hs hb)
  have hsc : sameComp c' i = sameComp c i := funext fun p => by
    unfold sameComp
    rw [competes_congr_behind hs hb, hs.level, hs.level]
  have key : ∀ m, ((c.task m).level = (c.task i).level ∧ (c'.task i).rank < (c'.task m).rank) ↔
      ((c.task m).level = (c.task i).level ∧ (c.task i).rank < (c.task m).rank) := fun m => by
    have h := behind_iff hs hb m
    constructor
    · rintro ⟨hl, hr⟩
      have := h.mp (Or.inr ⟨hl.symm, hr⟩)
      omega
    · rintro ⟨hl, hr⟩
      have := h.mpr (Or.inr ⟨hl.symm, hr⟩)
      omega
  funext m
  simp only [passCountMin, passCount, passCountLevel, hce, hsc, hs.level, hs.cost, hs.period,
    hs.jitter, key]

end Congr

/-- The facts with the tasks' ranks replaced. -/
def CoreFacts.withRanks (f : CoreFacts n) (rank : Fin n → Nat) : CoreFacts n :=
  { f with task := fun m => { f.task m with rank := rank m } }

/-- Which tasks are behind `i`, by the facts' levels and ranks. -/
def behindIn (task : Fin n → Task) (i m : Fin n) : Bool :=
  decide ((task i).level < (task m).level ∨
    (task i).level = (task m).level ∧ (task i).rank < (task m).rank)

/-- **The check's answer reads the ranks only through which tasks are behind
`i`** (rlm #139), where the new ranks keep every queue on one rank. So a claim
about a task with peers of its rank is answered as it is with that task ranked
last among them: the bound of the order that serves it after all of them. -/
theorem answer_congr_behind {f : CoreFacts n} {rank : Fin n → Nat} {i : Fin n}
    (hb : ∀ m, behindIn (f.withRanks rank).task i m = behindIn f.task i m)
    (hv : slotsValid (f.withRanks rank) = slotsValid f) (w : Found) (o : Origin) (R : Nat) :
    answer (f.withRanks rank) i w o R = answer f i w o R := by
  have hex : excluded (f.withRanks rank) i = excluded f i := by
    simp only [excluded, hv]
    rfl
  unfold answer
  rw [hex]
  split
  · rfl
  · unfold CoreFacts.core?
    by_cases hc : (∀ m, 0 < (f.task m).period) ∧ ∀ m, (f.task m).threshold ≤ (f.task m).level
    · have hc' : (∀ m, 0 < ((f.withRanks rank).task m).period) ∧
          ∀ m, ((f.withRanks rank).task m).threshold ≤ ((f.withRanks rank).task m).level := hc
      rw [dite_eq_left hc, dite_eq_left hc']
      dsimp only
      let c : Core n := ⟨f.task, hc.1, hc.2, criticalOf f, inheritOf f⟩
      let c' : Core n := ⟨(f.withRanks rank).task, hc'.1, hc'.2, criticalOf (f.withRanks rank),
        inheritOf (f.withRanks rank)⟩
      have hcrit : criticalOf (f.withRanks rank) = criticalOf f := rfl
      have hinh : inheritOf (f.withRanks rank) = inheritOf f := rfl
      have hs : SameButRanks c c' := ⟨fun m => rfl, hcrit, hinh⟩
      have hbt : ∀ m, behindTask c i m = behindTask c' i m := fun m => (hb m).symm
      have hor : orderly (f.withRanks rank) (c'.task i).level = orderly f (c.task i).level := rfl
      show (if solves c' i (behindCount (f.withRanks rank) c' i w.length) w o R then _ else _) =
        (if solves c i (behindCount f c i w.length) w o R then _ else _)
      have hbc : behindCount (f.withRanks rank) c' i w.length = behindCount f c i w.length := by
        unfold behindCount
        rw [hor, passCountMin_congr_behind hs hbt]
      rw [hbc, solves_congr_behind hs hbt]
    · have hc' : ¬ ((∀ m, 0 < ((f.withRanks rank).task m).period) ∧
          ∀ m, ((f.withRanks rank).task m).threshold ≤ ((f.withRanks rank).task m).level) := hc
      rw [dite_eq_right hc, dite_eq_right hc']

end RlmProofs.Check
