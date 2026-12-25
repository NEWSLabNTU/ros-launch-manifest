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

variable {n : Nat} {c : Core n} {r : CoreRun n} {U : Nat}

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
theorem service_le_cost (h : ObeysCut c r U) (j : Job n) (t : Nat) : r.schedule.service j t ≤ r.cost j := by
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
theorem not_done_before (h : ObeysCut c r U) {j : Job n} {u t : Nat} (hu : u ≤ t) (hr : r.runs t = some j) :
    ¬ r.schedule.completed_by j u := fun hc => (h.only_pending j t hr).2 (completed_mono hu hc)

theorem release_le_of_started (h : ObeysCut c r U) {j : Job n} {t : Nat} (hs : r.started j t) :
    r.release j.task j.index < t := by
  obtain ⟨u, _, hut, hr, _⟩ := first_service (a := 0) (Nat.lt_irrefl _) hs
  exact Nat.lt_of_le_of_lt (h.only_pending j u hr).1 hut

/-- The first instant from `u` on at which `x` runs, when it runs at `t`. -/
theorem next_run {x : Job n} {u t : Nat} (ht : r.runs t = some x) (hut : u ≤ t) :
    ∃ v, u ≤ v ∧ v ≤ t ∧ r.runs v = some x ∧ ∀ w, u ≤ w → w < v → r.runs w ≠ some x := by
  induction t using Nat.strongRecOn with
  | ind t ih =>
    by_cases hex : ∃ w, u ≤ w ∧ w < t ∧ r.runs w = some x
    · obtain ⟨w, hw₁, hw₂, hw⟩ := hex
      obtain ⟨v, h₁, h₂, h₃, h₄⟩ := ih w hw₂ hw hw₁
      exact ⟨v, h₁, by omega, h₃, h₄⟩
    · exact ⟨t, hut, Nat.le_refl _, ht, fun w h₁ h₂ hw => hex ⟨w, h₁, h₂, hw⟩⟩

/-- Under the ceiling protocol a job that does not run in `[u, v)` holds at `v`
what it held at `u`. -/
theorem frozen_between (h : ObeysCut c r U) (hc : c.inherit = false) {x : Job n} {u v : Nat} (huv : u ≤ v)
    (hn : ∀ w, u ≤ w → w < v → r.runs w ≠ some x) : r.elevated x v = r.elevated x u := by
  induction v with
  | zero =>
    have : u = 0 := by omega
    rw [this]
  | succ v ih =>
    rcases Nat.lt_or_eq_of_le huv with hlt | heq
    · rw [h.frozen hc x v (hn v (by omega) (Nat.lt_succ_self _))]
      exact ih (by omega) fun w h₁ h₂ => hn w h₁ (by omega)
    · rw [heq]

/-- A job that does not run in `[u, v)` gets no service there. -/
theorem service_le_of_not_runs {x : Job n} {u v : Nat}
    (hn : ∀ w, u ≤ w → w < v → r.runs w ≠ some x) :
    r.schedule.service x v ≤ r.schedule.service x u := by
  induction v with
  | zero => exact Nat.zero_le _
  | succ v ih =>
    by_cases huv : u ≤ v
    · rw [service_succ, ite_eq_right (hn v huv (Nat.lt_succ_self _))]
      exact ih fun w h₁ h₂ => hn w h₁ (by omega)
    · exact service_mono r x (by omega)

/-- A run in which no job ever holds a lock meets the two lock rules of
`Obeys` whatever the stated sections: what it holds never changes, and no job
holds a level more urgent than its threshold. -/
theorem frozen_unelevated (hn : ∀ j t, r.elevated j t = none) :
    c.inherit = false → ∀ j t, r.runs t ≠ some j → r.elevated j (t + 1) = r.elevated j t :=
  fun _ j t _ => by rw [hn, hn]

theorem sections_unelevated (hn : ∀ j t, r.elevated j t = none) :
    ∀ (x : Job n) (l u v : Nat), l < (c.task x.task).threshold →
      (∀ t, u ≤ t → t < v → r.runs t = some x → held c r x t ≤ l) →
      (∀ t, u ≤ t → t < v → ∃ p : Job n, r.pending p t ∧ (c.task p.task).level ≤ l) →
      r.schedule.service x v ≤ r.schedule.service x u + c.critical x.task l := by
  intro x l u v hl hh _
  refine Nat.le_trans (service_le_of_not_runs fun w h₁ h₂ hw => ?_) (Nat.le_add_right _ _)
  have := hh w h₁ h₂ hw
  rw [held_of_none (hn x w)] at this
  omega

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
theorem waiting (h : ObeysCut c r U) (hb : Busy c r j a b) {t : Nat} (h₁ : a ≤ t) (h₂ : t < b) :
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
theorem released_since (h : ObeysCut c r U) (hb : Busy c r j a b) {t : Nat} (h₁ : a ≤ t) {p : Job n}
    (hr : r.runs t = some p) (hp : ¬ Behind c j p) : a ≤ r.release p.task p.index :=
  Nat.not_lt.mp fun hlt => not_done_before h h₁ hr (hb.quiet p hp hlt)

/-- A job behind `j` that runs in the interval had started before it. -/
theorem behind_started {T : Nat} (h : ObeysCut c r U) (ho : InRankOrderBefore c r (c.task j.task).level T)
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
runs in it. With locks (rlm #124) the argument is the ceiling protocol's: a
job preempted by another's start holds the same level until it runs again
(`Obeys.frozen`), and it cannot run while that other one is unfinished. Under
priority inheritance this fails: chained blocking lets several run, one per
task (`one_early_of_task`). -/
theorem one_early_behind (h : ObeysCut c r U) (hc : c.inherit = false) (hb : Busy c r j a b) {t t' : Nat} (h₁ : a ≤ t) (h₂ : t < b)
    (h₁' : a ≤ t') (h₂' : t' < b) {l l' : Job n} (hr : r.runs t = some l) (hr' : r.runs t' = some l')
    (hl : Behind c j l) (hl' : Behind c j l') (hs : r.started l a) (hs' : r.started l' a) :
    l = l' := by
  -- `x` had started when `y` first ran, at `u`; both run in the interval.
  have clash : ∀ {tx ty : Nat} {x y : Job n}, a ≤ tx → tx < b → ty < b → a ≤ ty →
      r.runs tx = some x → r.runs ty = some y → Behind c j y → x ≠ y →
      ∀ u, r.runs u = some y → ¬ r.started y u → r.started y a → r.started x u → False := by
    intro tx ty x y h₁ h₂ _ hty hx hy hby hne u hu hnu hya hsx
    have hua : u < a := Classical.byContradiction fun hn =>
      hnu (started_mono (Nat.not_lt.mp hn) hya)
    have hrelx : r.release x.task x.index ≤ u := Nat.le_of_lt (release_le_of_started h hsx)
    have hhold := h.hold x y u hu hne hsx ⟨hrelx, not_done_before h (by omega) hx⟩
    -- the first instant from `u` on at which `x` runs
    obtain ⟨v, huv, hvt, hv, hnot⟩ := next_run hx (show u ≤ tx by omega)
    have hne' : v ≠ u := by
      rintro rfl
      rw [hu] at hv
      exact hne (Option.some.inj hv).symm
    have hfz : r.elevated x v = r.elevated x u := frozen_between h hc huv hnot
    have hheld : held c r x v = held c r x u := by unfold held; rw [hfz]
    have hsxv : r.started x v := started_mono huv hsx
    by_cases hav : a ≤ v
    · obtain ⟨p, hp, _, hpend⟩ := hb.waiting h hav (by omega)
      have := h.preempt x p v hv hsxv hpend
      have := level_le_of_competing hp
      have := level_le_of_behind hby
      omega
    · -- before the interval, `y` is started and unfinished, so `x` cannot run
      have hsyv : r.started y v := by
        refine started_mono (show u + 1 ≤ v by omega) ?_
        unfold CoreRun.started
        rw [service_succ, ite_eq_left hu]
        omega
      have hrely : r.release y.task y.index ≤ v := Nat.le_of_lt (release_le_of_started h hsyv)
      have hholdy := h.hold y x v hv (Ne.symm hne) hsyv ⟨hrely, not_done_before h (by omega) hy⟩
      have := held_le_level c r y v
      have := held_le_level c r x u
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
  · exact clash h₁ h₂ h₂' h₁' hr hr' hl' hne u' hu' hnu' hs' (after hu hlt)
  · rw [heq, hu'] at hu
    exact hne (Option.some.inj hu).symm
  · exact clash h₁' h₂' h₂ h₁ hr' hr hl (Ne.symm hne) u hu hnu hs (after hu' hgt)

/-- **One job per task**: of the jobs of one task that had started when the
interval began, only one runs in it, under any lock protocol. The one that
started later did so while the other was unfinished, so it is of a level more
urgent than the other one holds, which is no more urgent than their level. -/
theorem one_early_of_task (h : ObeysCut c r U) (_hb : Busy c r j a b) {t t' : Nat} (h₁ : a ≤ t)
    (h₁' : a ≤ t') {l l' : Job n} (hr : r.runs t = some l) (hr' : r.runs t' = some l')
    (ht : l.task = l'.task) (hs : r.started l a) (hs' : r.started l' a) : l = l' := by
  have clash : ∀ {tx : Nat} {x y : Job n}, a ≤ tx → r.runs tx = some x → x.task = y.task → x ≠ y →
      ∀ u, r.runs u = some y → ¬ r.started y u → r.started y a → r.started x u → False := by
    intro tx x y h₁ hx hxy hne u hu hnu hya hsx
    have hua : u < a := Classical.byContradiction fun hn =>
      hnu (started_mono (Nat.not_lt.mp hn) hya)
    have hrelx : r.release x.task x.index ≤ u := Nat.le_of_lt (release_le_of_started h hsx)
    have hhold := h.hold x y u hu hne hsx ⟨hrelx, not_done_before h (by omega) hx⟩
    have := held_le_level c r x u
    rw [hxy] at this
    omega
  apply Classical.byContradiction
  intro hne
  obtain ⟨u, _, _, hu, hnu⟩ := first_service (a := 0) (Nat.lt_irrefl _) hs
  obtain ⟨u', _, _, hu', hnu'⟩ := first_service (a := 0) (Nat.lt_irrefl _) hs'
  have after : ∀ {x : Job n} {v w : Nat}, r.runs v = some x → v < w → r.started x w := by
    intro x v w hv hvw
    refine started_mono hvw ?_
    unfold CoreRun.started
    rw [service_succ, ite_eq_left hv]
    omega
  rcases Nat.lt_trichotomy u u' with hlt | heq | hgt
  · exact clash h₁ hr ht hne u' hu' hnu' hs' (after hu hlt)
  · rw [heq, hu'] at hu
    exact hne (Option.some.inj hu).symm
  · exact clash h₁' hr' ht.symm (Ne.symm hne) u hu hnu hs (after hu' hgt)

end Busy

end RlmProofs.Rta
