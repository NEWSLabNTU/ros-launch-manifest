import RlmProofs.Rta.Levels
import RlmProofs.Rta.Counting

/-!
# The busy interval of a job, and what runs in it

A job is *behind* `j` when its level, then its rank comes after `j`'s
(`Behind`). All others compete with `j`: they may keep it waiting.

An instant is quiet for `j` when no competing job, nor `j`, is left over from
before it. From a quiet instant on, until the next one:
* some competing job always waits or runs, so the CPU is never idle
  (`waiting`);
* every competing job that runs was released since (`released_since`);
* of the jobs behind `j` that had started before the interval, at most one
  runs in it, and its task is one that `blocks` `j`'s (`one_early_behind`,
  `early_behind_blocks`). With rank order no other job behind `j` runs in it
  (`behind_started`).
-/

namespace RlmProofs.Rta

variable {n : Nat} {c : Core n} {r : CoreRun n}

/-- `l` comes after `j` by level and rank. -/
def Behind (c : Core n) (j l : Job n) : Prop :=
  let t := c.task j.task
  let t' := c.task l.task
  t.level < t'.level ∨ t.level = t'.level ∧ t.rank < t'.rank

theorem Behind.ahead {j l : Job n} (h : Behind c j l) : ahead c j l := by
  unfold Behind at h
  unfold RlmProofs.Rta.ahead
  dsimp only at h ⊢
  omega

/-- What competes with `j` is ahead of what is behind `j`. -/
theorem Behind.of_competing {j p l : Job n} (hp : ¬ Behind c j p) (hl : Behind c j l) :
    Behind c p l := by
  unfold Behind at *
  dsimp only at hp hl ⊢
  omega

theorem level_le_of_behind {j l : Job n} (h : Behind c j l) :
    (c.task j.task).level ≤ (c.task l.task).level := by
  unfold Behind at h
  dsimp only at h
  omega

theorem level_le_of_competing {j p : Job n} (h : ¬ Behind c j p) :
    (c.task p.task).level ≤ (c.task j.task).level := by
  unfold Behind at h
  dsimp only at h
  omega

/-! ## Service -/

theorem service_succ (r : CoreRun n) (j : Job n) (t : Nat) :
    r.schedule.service j (t + 1) = r.schedule.service j t + (if r.runs t = some j then 1 else 0) := by
  simp only [Schedule.service, countTo, sumTo, CoreRun.schedule]
  by_cases h : r.runs t = some j <;> simp [h]

theorem service_mono (r : CoreRun n) (j : Job n) {a b : Nat} (h : a ≤ b) :
    r.schedule.service j a ≤ r.schedule.service j b := sumTo_mono _ h

/-- No job gets more than its cost. -/
theorem service_le_cost (h : Obeys c r) (j : Job n) (t : Nat) : r.schedule.service j t ≤ r.cost j := by
  induction t with
  | zero => exact Nat.zero_le _
  | succ t ih =>
    rw [service_succ]
    by_cases hr : r.runs t = some j
    · have : ¬ r.cost j ≤ r.schedule.service j t := (h.only_pending j t hr).2
      rw [ite_eq_left hr]
      omega
    · rw [ite_eq_right hr]
      exact ih

/-- A job that has had service first got it at some instant, when it had not
started. -/
theorem first_service {j : Job n} {a b : Nat} (ha : ¬ r.started j a) (hb : r.started j b) :
    ∃ u, a ≤ u ∧ u < b ∧ r.runs u = some j ∧ ¬ r.started j u := by
  unfold CoreRun.started at *
  induction b with
  | zero => exact absurd hb (Nat.lt_irrefl _)
  | succ b ih =>
    by_cases hs : 0 < r.schedule.service j b
    · obtain ⟨u, h₁, h₂, h₃⟩ := ih hs
      exact ⟨u, h₁, Nat.lt_succ_of_lt h₂, h₃⟩
    · rw [service_succ] at hb
      by_cases hr : r.runs b = some j
      · refine ⟨b, ?_, Nat.lt_succ_self _, hr, hs⟩
        by_cases hab : a ≤ b
        · exact hab
        · exact absurd (Nat.lt_of_lt_of_le (by rw [service_succ]; exact hb)
            (service_mono r j (Nat.not_le.mp hab))) ha
      · rw [ite_eq_right hr] at hb
        exact absurd hb hs

theorem started_mono {j : Job n} {a b : Nat} (h : a ≤ b) (hs : r.started j a) : r.started j b :=
  Nat.lt_of_lt_of_le hs (service_mono r j h)

theorem completed_mono {j : Job n} {a b : Nat} (h : a ≤ b) (hs : r.schedule.completed_by j a) :
    r.schedule.completed_by j b := Schedule.completed_mono h hs

/-- A job that runs at `t` was not done at any earlier instant. -/
theorem not_done_before (h : Obeys c r) {j : Job n} {u t : Nat} (hu : u ≤ t) (hr : r.runs t = some j) :
    ¬ r.schedule.completed_by j u := fun hc => (h.only_pending j t hr).2 (completed_mono hu hc)

theorem release_le_of_started (h : Obeys c r) {j : Job n} {t : Nat} (hs : r.started j t) :
    r.release j.task j.index < t := by
  obtain ⟨u, _, hut, hr, _⟩ := first_service (a := 0) (Nat.lt_irrefl _) hs
  exact Nat.lt_of_le_of_lt (h.only_pending j u hr).1 hut

/-! ## Quiet instants and the interval between them -/

/-- Nothing that competes with `j`, nor `j`, is left over from before `t`. -/
def Quiet (c : Core n) (r : CoreRun n) (j : Job n) (t : Nat) : Prop :=
  ∀ p, ¬ Behind c j p → r.release p.task p.index < t → r.schedule.completed_by p t

theorem quiet_zero (j : Job n) : Quiet c r j 0 := fun _ _ h => absurd h (Nat.not_lt_zero _)

theorem not_behind_self (j : Job n) : ¬ Behind c j j := by
  unfold Behind
  dsimp only
  omega

/-- `[a, b)` starts quiet, and no instant inside it is. Something that
competes with `j` was released at `a`. -/
structure Busy (c : Core n) (r : CoreRun n) (j : Job n) (a b : Nat) : Prop where
  quiet : Quiet c r j a
  inside : ∀ t, a < t → t < b → ¬ Quiet c r j t
  begins : a < b → ∃ p, ¬ Behind c j p ∧ r.release p.task p.index = a ∧ 0 < r.cost p

namespace Busy

variable {j : Job n} {a b : Nat}

/-- Some competing job, released since `a`, is not done at any instant. -/
theorem waiting (h : Obeys c r) (hb : Busy c r j a b) {t : Nat} (h₁ : a ≤ t) (h₂ : t < b) :
    ∃ p, ¬ Behind c j p ∧ a ≤ r.release p.task p.index ∧ r.pending p t := by
  rcases Nat.lt_or_eq_of_le h₁ with hlt | rfl
  · obtain ⟨p, hp⟩ := Classical.not_forall.mp (hb.inside t hlt h₂)
    obtain ⟨hcomp, hp⟩ := Classical.not_imp.mp hp
    obtain ⟨hrel, hnc⟩ := Classical.not_imp.mp hp
    refine ⟨p, hcomp, Nat.not_lt.mp fun hbefore => hnc ?_, Nat.le_of_lt hrel, hnc⟩
    exact completed_mono h₁ (hb.quiet p hcomp hbefore)
  · obtain ⟨p, hcomp, hrel, hcost⟩ := hb.begins h₂
    refine ⟨p, hcomp, Nat.le_of_eq hrel.symm, Nat.le_of_eq hrel, fun hc => ?_⟩
    have hs : r.started p a := Nat.lt_of_lt_of_le hcost hc
    have := release_le_of_started h hs
    omega

/-- A competing job that runs in the interval was released in it. -/
theorem released_since (h : Obeys c r) (hb : Busy c r j a b) {t : Nat} (h₁ : a ≤ t) {p : Job n}
    (hr : r.runs t = some p) (hp : ¬ Behind c j p) : a ≤ r.release p.task p.index :=
  Nat.not_lt.mp fun hlt => not_done_before h h₁ hr (hb.quiet p hp hlt)

/-- A job behind `j` that runs in the interval had started before it. -/
theorem behind_started {T : Nat} (h : Obeys c r) (ho : InRankOrderBefore c r (c.task j.task).level T)
    (hb : Busy c r j a b) (hbT : b ≤ T) {t : Nat} (h₁ : a ≤ t) (h₂ : t < b)
    {l : Job n} (hr : r.runs t = some l) (hl : Behind c j l) : r.started l a := by
  -- it does not start inside
  have inside : ∀ u, a ≤ u → u < b → r.runs u = some l → r.started l u := fun u h₃ h₄ hu =>
    Classical.byContradiction fun hns => by
      obtain ⟨p, hp, _, hpend⟩ := hb.waiting h h₃ h₄
      have h₅ := level_le_of_competing hp
      have h₆ := level_le_of_behind hl
      have h₇ := h.start l p u hu hns hpend
      exact ho l p u (by omega) hu hns hpend (by omega) (by omega) (Behind.of_competing hp hl).ahead
  apply Classical.byContradiction
  intro hna
  obtain ⟨u, h₃, h₄, h₅, h₆⟩ := first_service hna (inside t h₁ h₂ hr)
  exact h₆ (inside u h₃ (Nat.lt_trans h₄ h₂) h₅)

/-- A busy interval cut short is one too. -/
theorem cut (hb : Busy c r j a b) {b' : Nat} (hb' : b' ≤ b) : Busy c r j a b' :=
  ⟨hb.quiet, fun t h₁ h₂ => hb.inside t h₁ (by omega), fun h₁ => hb.begins (by omega)⟩

/-- Of the jobs behind `j` that had started when the interval began, only one
runs in it. -/
theorem one_early_behind (h : Obeys c r) (hb : Busy c r j a b) {t t' : Nat} (h₁ : a ≤ t) (h₂ : t < b)
    (h₁' : a ≤ t') (h₂' : t' < b) {l l' : Job n} (hr : r.runs t = some l) (hr' : r.runs t' = some l')
    (hl : Behind c j l) (hl' : Behind c j l') (hs : r.started l a) (hs' : r.started l' a) :
    l = l' := by
  have clash : ∀ {t} {x y : Job n}, a ≤ t → t < b → r.runs t = some x → Behind c j x →
      Behind c j y → x ≠ y → ∀ u, r.runs u = some y → r.started x u → u ≤ t → False := by
    intro t x y h₁ h₂ hx hbx hby hne u hu hsx hut
    have hrelx : r.release x.task x.index ≤ u := Nat.le_of_lt (release_le_of_started h hsx)
    have hhold := h.hold x y u hu hne hsx ⟨hrelx, not_done_before h hut hx⟩
    obtain ⟨p, hp, _, hpend⟩ := hb.waiting h h₁ h₂
    have := h.preempt x p t hx (started_mono hut hsx) hpend
    have := level_le_of_competing hp
    have := level_le_of_behind hby
    omega
  apply Classical.byContradiction
  intro hne
  obtain ⟨u, _, hua, hu, hnu⟩ := first_service (a := 0) (Nat.lt_irrefl _) hs
  obtain ⟨u', _, hua', hu', hnu'⟩ := first_service (a := 0) (Nat.lt_irrefl _) hs'
  have after : ∀ {x : Job n} {v w : Nat}, r.runs v = some x → v < w → r.started x w := by
    intro x v w hv hvw
    refine started_mono hvw ?_
    unfold CoreRun.started
    rw [service_succ, ite_eq_left hv]
    omega
  rcases Nat.lt_trichotomy u u' with hlt | heq | hgt
  · exact clash h₁ h₂ hr hl hl' hne u' hu' (after hu hlt) (by omega)
  · rw [heq, hu'] at hu
    exact hne (Option.some.inj hu).symm
  · exact clash h₁' h₂' hr' hl' hl (Ne.symm hne) u hu (after hu' hgt) (by omega)

/-- Its task is one that blocks `j`'s. -/
theorem early_behind_blocks (h : Obeys c r) (hb : Busy c r j a b) {t : Nat}
    (h₁ : a ≤ t) (h₂ : t < b) {l : Job n} (hr : r.runs t = some l) (hl : Behind c j l)
    (hs : r.started l a) : blocks c j.task l.task := by
  have hrel := release_le_of_started h hs
  obtain ⟨p, hp, _, hpend⟩ := hb.waiting h h₁ h₂
  have h₃ := h.preempt l p t hr (started_mono h₁ hs) hpend
  have h₄ := level_le_of_competing hp
  unfold blocks
  unfold Behind at hl
  dsimp only at hl
  omega

end Busy

end RlmProofs.Rta
