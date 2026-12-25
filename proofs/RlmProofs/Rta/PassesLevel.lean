import RlmProofs.Rta.Passes

/-!
# A tighter count for a level that works in passes

`order_of_passes` counts a pass for every competing job released in the busy
interval, a more urgent level's among them. A job behind `j` starts only when
no more urgent level waits (rule 5, `Obeys.start`), so at each such start the
job the busy interval keeps waiting is of `j`'s own level. Each pass after the
first in which one starts is then tied to a job of that level competing with
`j`: one released after the pass's front, which a job behind may overtake, or
one that finishes in the pass, the job waiting at its front or an earlier job
of its callback (`level_event`). A job is released once and finishes once, so
a task behind `j` starts at most once more than twice the competing jobs of
`j`'s level released in the interval (`order_of_passes_level`). Neither count
is below the other everywhere, so the bound takes the smaller
(`order_of_passes_min`).

The factor 2 counts a job of the level once for its release and once for its
finish. One job can be tied to two passes this way: a job behind starts in a
pass while it waits, released after the pass's front, and again in the next
pass, after it has run at the front. Whether a run can need both for every job
is not settled here.
-/

namespace RlmProofs.Rta

variable {n : Nat} {c : Core n} {r : CoreRun n} {U : Nat}

/-- Competing with `i`, on its level. -/
def sameComp (c : Core n) (i p : Fin n) : Bool :=
  competes c i p && decide ((c.task p).level = (c.task i).level)

/-- Instants in `[a, b)` at which a competing job of `j`'s level, released in
`[a, b)`, runs for the last time. -/
noncomputable def finSame (c : Core n) (r : CoreRun n) (j : Job n) (a b t : Nat) : Bool :=
  @decide (a ≤ t ∧ t < b ∧ ∃ w : Job n, ¬ Behind c j w ∧ (c.task w.task).level = (c.task j.task).level ∧
      a ≤ r.release w.task w.index ∧ r.release w.task w.index < b ∧ r.runs t = some w ∧
      r.schedule.completed_by w (t + 1)) (Classical.propDecidable _)

/-- Instants in `[a, b)` at which a competing job of `j`'s level is released. -/
noncomputable def relSame (c : Core n) (r : CoreRun n) (j : Job n) (a b t : Nat) : Bool :=
  @decide (a ≤ t ∧ t < b ∧ ∃ w : Job n, ¬ Behind c j w ∧ (c.task w.task).level = (c.task j.task).level ∧
      r.release w.task w.index = t) (Classical.propDecidable _)

/-- Instants in `[a, b)` at which a job of task `p` is released. -/
noncomputable def relOf (r : CoreRun n) (p : Fin n) (a b t : Nat) : Bool :=
  @decide (∃ k, a ≤ r.release p k ∧ r.release p k < b ∧ r.release p k = t) (Classical.propDecidable _)

theorem level_le_of_sameComp {i p : Fin n} (h : sameComp c i p = true) :
    (c.task p).level ≤ (c.task i).level := by
  unfold sameComp at h
  simp only [Bool.and_eq_true, decide_eq_true_eq] at h
  omega

section LevelCount

variable {j : Job n} {a b : Nat} {l : Nat}

/-- **Each start behind `j` in a later pass is tied to a job of `j`'s level**,
in that pass: one released by the start, or one that finishes before it. -/
theorem level_event {T : Nat} (h : ObeysCut c r U) {E : Job n → Nat → Prop} {slot : Fin n → Nat} (P : Passes c r l T E slot) (hb : Busy c r j a b)
    (hbT : b ≤ T) (hjl : (c.task j.task).level = l) {x : Job n} {u : Nat} (hx : StartsAt r x u)
    (hxb : Behind c j x) (hxl : (c.task x.task).level = l) (hau : a ≤ u) (hub : u < b)
    (hpass : P.pass a < P.pass u) (hE : ∀ z w, E z w → z.task ≠ x.task) :
    ∃ e, P.pass e = P.pass u ∧ e ≤ u ∧
      ((e < u ∧ finSame c r j a b e = true) ∨ relSame c r j a b e = true) := by
  obtain ⟨f, hfu, hfp, hfirst⟩ := front_exists P.pass u
  have haf : a < f := Nat.not_le.mp fun hfa => by
    have := P.mono hfa
    omega
  have hpe : ∀ {e}, f ≤ e → e ≤ u → P.pass e = P.pass u := fun hfe heu =>
    Nat.le_antisymm (P.mono heu) (hfp ▸ P.mono hfe)
  -- What competes with `j` and starts before `u` is done by `u`.
  have done_by : ∀ {w : Job n}, ¬ Behind c j w → r.started w u → r.release w.task w.index ≤ u →
      r.schedule.completed_by w u := fun {w} hw hs hrw => Classical.byContradiction fun hnd => by
    have hwl : (c.task w.task).level ≤ l := hjl ▸ level_le_of_competing hw
    have hne : w ≠ x := by
      rintro rfl
      exact hw hxb
    exact held_off h hx.1 hxl hwl hne hs ⟨hrw, hnd⟩
  -- A job of the level waiting at `s` in the pass and done by `u` finishes in it.
  have fin_of : ∀ {w : Job n} {s : Nat}, ¬ Behind c j w → (c.task w.task).level = l → f ≤ s →
      s ≤ u → r.pending w s → r.schedule.completed_by w u →
      ∃ e, P.pass e = P.pass u ∧ e ≤ u ∧
        ((e < u ∧ finSame c r j a b e = true) ∨ relSame c r j a b e = true) := by
    intro w s hw hwl hfs hsu hp hd
    obtain ⟨e, hse, heu, hne, hce⟩ := crossing (Q := r.schedule.completed_by w) hp.2 hd hsu
    have hre := runs_of_completes hne hce
    have hrel := hb.released_since h (by omega) hre hw
    have hrb := (h.only_pending w e hre).1
    refine ⟨e, hpe (by omega) (Nat.le_of_lt heu), Nat.le_of_lt heu, Or.inl ⟨heu, cdec.mpr
      ⟨by omega, by omega, w, hw, hwl.trans hjl.symm, hrel, by omega, hre, hce⟩⟩⟩
  by_cases hsame : ∃ y : Job n, ¬ Behind c j y ∧ (c.task y.task).level = l ∧ r.pending y f
  · obtain ⟨y, hy, hyl, hpend⟩ := hsame
    by_cases hz : ∃ z v, StartsAt r z v ∧ slot z.task = slot y.task ∧ f ≤ v ∧ v < u
    · obtain ⟨z, v, hzv, hzt, hfv, hvu⟩ := hz
      obtain ⟨hzl', hzr⟩ := P.slot_same hzt
      have hzc : ¬ Behind c j z := by
        unfold Behind at hy ⊢
        dsimp only at hy ⊢
        rw [hzl', hzr]
        exact hy
      have hzl : (c.task z.task).level = l := hzl'.trans hyl
      have hzp := h.only_pending z v hzv.1
      exact fin_of hzc hzl hfv (Nat.le_of_lt hvu) hzp
        (done_by hzc (started_after hzv.1 hvu) (Nat.le_trans hzp.1 (Nat.le_of_lt hvu)))
    · have hstarted : r.started y u := Classical.byContradiction fun hns =>
        hE _ _ (P.front hx (by omega) hxl hfu hfp hfirst hpend hns
          (fun z v hzv hzt hfv hvu => hz ⟨z, v, hzv, hzt, hfv, hvu⟩) (Behind.of_competing hy hxb)) rfl
      exact fin_of hy hyl (Nat.le_refl f) hfu hpend (done_by hy hstarted (Nat.le_trans hpend.1 hfu))
  · -- The job waiting at `u` is of `j`'s level, and was not waiting at `f`.
    obtain ⟨y, hy, hrel, hpend⟩ := hb.waiting h hau hub
    have hyl : (c.task y.task).level = l := by
      have h₁ := hjl ▸ level_le_of_competing hy
      have h₂ := h.start x y u hx.1 hx.2 hpend
      omega
    have hfy : f < r.release y.task y.index := Nat.not_le.mp fun hle =>
      hsame ⟨y, hy, hyl, hle, fun hc => hpend.2 (completed_mono hfu hc)⟩
    have hyu := hpend.1
    exact ⟨_, hpe (Nat.le_of_lt hfy) hyu, hyu, Or.inr (cdec.mpr
      ⟨hrel, by omega, y, hy, hyl.trans hjl.symm, rfl⟩)⟩

theorem countTo_interleave (R1 R0 : Nat → Bool) : ∀ N,
    countTo (fun x => if x % 2 = 1 then R1 (x / 2) else R0 (x / 2)) (2 * N) =
      countTo R1 N + countTo R0 N
  | 0 => rfl
  | N + 1 => by
    rw [show 2 * (N + 1) = 2 * N + 1 + 1 by omega, countTo_succ, countTo_succ,
      countTo_interleave R1 R0 N, countTo_succ, countTo_succ]
    have h0 : (2 * N) % 2 = 0 := by omega
    have h1 : (2 * N + 1) % 2 = 1 := by omega
    have d0 : 2 * N / 2 = N := by omega
    have d1 : (2 * N + 1) / 2 = N := by omega
    simp only [h0, h1, d0, d1, ite_true, Nat.zero_ne_one, ite_false]
    omega

/-- So starts in later passes are no more than those releases and finishes. -/
theorem later_passes_le_level {T : Nat} (h : ObeysCut c r U) {E : Job n → Nat → Prop} {slot : Fin n → Nat} (P : Passes c r l T E slot) (hb : Busy c r j a b)
    (hbT : b ≤ T) (hjl : (c.task j.task).level = l) {m : Fin n} (hE : ∀ z w, E z w → z.task ≠ m) :
    countTo (fun t => startAt c r j m a b t && decide (P.pass t ≠ P.pass a)) b ≤
      countTo (finSame c r j a b) b + countTo (relSame c r j a b) b := by
  have hev : ∀ {t}, (startAt c r j m a b t && decide (P.pass t ≠ P.pass a)) = true →
      ∃ e, P.pass e = P.pass t ∧ e ≤ t ∧
        ((e < t ∧ finSame c r j a b e = true) ∨ relSame c r j a b e = true) := by
    intro t ht
    simp only [Bool.and_eq_true, decide_eq_true_eq] at ht
    obtain ⟨hst, hpa⟩ := ht
    obtain ⟨hat, htb, x, hx, hxb, hxm⟩ := cdec.mp hst
    have hxl := (hb.behind_level h hx hat htb hxb).trans hjl
    exact level_event h P hb hbT hjl hx hxb hxl hat htb (Nat.lt_of_le_of_ne (P.mono hat) (Ne.symm hpa))
      (fun z v hz hzx => hE z v hz (hzx.trans hxm))
  rw [← countTo_interleave]
  let g : Nat → Nat := fun t =>
    if ht : (startAt c r j m a b t && decide (P.pass t ≠ P.pass a)) = true then
      (if finSame c r j a b (Classical.choose (hev ht)) = true ∧ Classical.choose (hev ht) < t then
        2 * Classical.choose (hev ht) + 1 else 2 * Classical.choose (hev ht))
    else 0
  refine count_le_of_inj (g := g) b (fun t htb ht => ?_) (fun t t' _ _ ht ht' he => ?_)
  · obtain ⟨_, het, hk⟩ := Classical.choose_spec (hev ht)
    simp only [g, ht, ↓reduceDIte]
    split
    · next hf =>
      refine ⟨?_, by omega⟩
      rw [show (2 * Classical.choose (hev ht) + 1) % 2 = 1 by omega,
        show (2 * Classical.choose (hev ht) + 1) / 2 = Classical.choose (hev ht) by omega]
      simpa using hf.1
    · next hf =>
      have hr : relSame c r j a b (Classical.choose (hev ht)) = true := by
        rcases hk with ⟨h₁, h₂⟩ | h₃
        · exact absurd ⟨h₂, h₁⟩ hf
        · exact h₃
      refine ⟨?_, by omega⟩
      rw [show (2 * Classical.choose (hev ht)) % 2 = 0 by omega,
        show 2 * Classical.choose (hev ht) / 2 = Classical.choose (hev ht) by omega]
      simpa using hr
  · obtain ⟨hp, _, _⟩ := Classical.choose_spec (hev ht)
    obtain ⟨hp', _, _⟩ := Classical.choose_spec (hev ht')
    have hsame : Classical.choose (hev ht) = Classical.choose (hev ht') := by
      simp only [g, ht, ht', ↓reduceDIte] at he
      split at he <;> split at he <;> omega
    rw [hsame] at hp
    have hst := (Bool.and_eq_true _ _).mp ht
    have hst' := (Bool.and_eq_true _ _).mp ht'
    exact Classical.byContradiction fun hne =>
      passes_differ h P hb hbT hjl hst.1 hst'.1 hne hE (hp.symm.trans hp')

/-- A job is released once, so release instants of `p` are no more than its
releases. -/
theorem rels_le_releases (h : ObeysCut c r U) (hab : a ≤ b) (p : Fin n) (hp : (c.task p).level ≤ U) :
    countTo (relOf r p a b) b ≤ countTo (releasedIn r p a (b - a)) b := by
  refine count_le_of_inj (g := fun t => if ht : relOf r p a b t = true then
      Classical.choose (cdec.mp ht) else 0) b (fun t _ ht => ?_) (fun t t' _ _ ht ht' he => ?_)
  · simp only [ht, ↓reduceDIte]
    obtain ⟨h₁, h₂, _⟩ := Classical.choose_spec (cdec.mp ht)
    refine ⟨decide_eq_true ⟨h₁, by omega⟩, ?_⟩
    have := index_le_release h p hp (Classical.choose (cdec.mp ht))
    omega
  · simp only [ht, ht', ↓reduceDIte] at he
    obtain ⟨_, _, hr⟩ := Classical.choose_spec (cdec.mp ht)
    obtain ⟨_, _, hr'⟩ := Classical.choose_spec (cdec.mp ht')
    rw [he] at hr
    exact hr.symm.trans hr'

theorem finSame_le (h : ObeysCut c r U) (hU : (c.task j.task).level ≤ U) (hab : a ≤ b) {L : Nat} (hbL : b ≤ a + L) :
    countTo (finSame c r j a b) b ≤
      sumOver n (sameComp c j.task) fun p => eta (c.task p).period (c.task p).jitter L := by
  rw [countTo_eq_cnt]
  refine Nat.le_trans (cnt_cover (List.finRange n)
    (fun p t => sameComp c j.task p && finishOf r p a b t) b fun e _ he => ?_) ?_
  · obtain ⟨_, _, w, hw, hwl, hrel, hrb, hr, hc⟩ := cdec.mp he
    exact ⟨w.task, List.mem_finRange _, by
      rw [sameComp, competes_of_competing hw, Bool.true_and, decide_eq_true hwl, Bool.true_and]
      exact cdec.mpr ⟨w.index, hrel, hrb, hr, hc⟩⟩
  · unfold sumOver
    refine sum_le _ fun p => ?_
    cases hK : sameComp c j.task p with
    | false => simp [cnt_none]
    | true =>
      simp only [Bool.true_and, ite_true]
      rw [← countTo_eq_cnt]
      have hp := Nat.le_trans (level_le_of_sameComp hK) hU
      refine Nat.le_trans (finishes_le_releases h hab p hp)
        (Nat.le_trans ?_ (eta_mono _ _ (by omega : b - a ≤ L)))
      exact (h.releases p hp).releases_in_window (c.period_pos p) a (b - a) b

theorem relSame_le (h : ObeysCut c r U) (hU : (c.task j.task).level ≤ U) (hab : a ≤ b) {L : Nat} (hbL : b ≤ a + L) :
    countTo (relSame c r j a b) b ≤
      sumOver n (sameComp c j.task) fun p => eta (c.task p).period (c.task p).jitter L := by
  rw [countTo_eq_cnt]
  refine Nat.le_trans (cnt_cover (List.finRange n)
    (fun p t => sameComp c j.task p && relOf r p a b t) b fun e _ he => ?_) ?_
  · obtain ⟨hae, heb, w, hw, hwl, hrel⟩ := cdec.mp he
    exact ⟨w.task, List.mem_finRange _, by
      rw [sameComp, competes_of_competing hw, Bool.true_and, decide_eq_true hwl, Bool.true_and]
      exact cdec.mpr ⟨w.index, by omega, by omega, hrel⟩⟩
  · unfold sumOver
    refine sum_le _ fun p => ?_
    cases hK : sameComp c j.task p with
    | false => simp [cnt_none]
    | true =>
      simp only [Bool.true_and, ite_true]
      rw [← countTo_eq_cnt]
      have hp := Nat.le_trans (level_le_of_sameComp hK) hU
      refine Nat.le_trans (rels_le_releases h hab p hp)
        (Nat.le_trans ?_ (eta_mono _ _ (by omega : b - a ≤ L)))
      exact (h.releases p hp).releases_in_window (c.period_pos p) a (b - a) b

end LevelCount

/-- **The count by `i`'s own level**: a task behind `i` on its level runs at
most its cost once more than twice the competing jobs of that level over `L`. -/
def passCountLevel (c : Core n) (i : Fin n) (L : Nat) (m : Fin n) : Nat :=
  if (c.task m).level = (c.task i).level ∧ (c.task i).rank < (c.task m).rank then
    (1 + 2 * sumOver n (sameComp c i) fun p => eta (c.task p).period (c.task p).jitter L) *
      (c.task m).cost
  else 0

/-- **What passes give `Order`, by `i`'s level**, a task `B` marks counted by
`W` (`order_of_passes_with`). -/
theorem order_of_passes_level_with {T : Nat} (h : ObeysCut c r U) {i : Fin n}
    (hU : (c.task i).level ≤ U) {E : Job n → Nat → Prop}
    {slot : Fin n → Nat} (P : Passes c r (c.task i).level T E slot) (L : Nat) (B : Fin n → Bool)
    (hE : ∀ y v, E y v → B y.task = true) (W : Fin n → Nat)
    (hW : ∀ (j : Job n) a b, j.task = i → Busy c r j a b → b ≤ a + L → b ≤ T →
      ∀ m, B m = true → cnt (lateBehind c r j a m) a (b - a) ≤ W m) :
    Order c r i L (fun m => if B m = true then W m else passCountLevel c i L m) T := by
  refine ⟨P.own i rfl, fun j a b hj hb hbL hbT m => ?_⟩
  by_cases hBm : B m = true
  · simp only [hBm, ↓reduceIte]
    exact hW j a b hj hb hbL hbT m hBm
  simp only [hBm]
  have hEm : ∀ z w, E z w → z.task ≠ m := fun z w hz hzm => hBm (hzm ▸ hE z w hz)
  subst hj
  by_cases hm : (c.task m).level = (c.task j.task).level ∧ (c.task j.task).rank < (c.task m).rank
  rotate_left
  · rw [passCountLevel, ite_eq_right hm]
    refine Nat.le_of_eq (cnt_none _ fun e he => Bool.eq_false_iff.mpr fun hl => ?_)
    obtain ⟨k, hs, _⟩ := late_starts m e he hl
    obtain ⟨u, hau, hub, hS, hB⟩ := startsIn_iff.mp hs
    have hl := hb.behind_level h hS hau hub hB
    unfold Behind at hB
    dsimp only at hB hl
    exact hm ⟨hl, by omega⟩
  rw [passCountLevel, ite_eq_left hm]
  rcases Nat.lt_or_ge a b with hab | hba
  · have hcount := (task_count h m (startsIn c r j m a b) b
      (late_covered h m (by rw [hm.1]; exact hU))).1
    refine Nat.le_trans hcount (Nat.mul_le_mul_right _ ?_)
    have hsplit : countTo (startAt c r j m a b) b ≤
        countTo (fun t => startAt c r j m a b t && decide (P.pass t = P.pass a)) b +
          countTo (fun t => startAt c r j m a b t && decide (P.pass t ≠ P.pass a)) b := by
      rw [countTo_eq_cnt, countTo_eq_cnt, countTo_eq_cnt]
      refine Nat.le_trans (cnt_mono _ fun e _ he => ?_) (cnt_or _ _ 0 b)
      rw [Nat.zero_add] at he ⊢
      by_cases hp : P.pass e = P.pass a <;> simp [he, hp]
    have h₁ := first_pass_one h P hb hbT rfl (m := m) hEm
    have h₂ := later_passes_le_level h P hb hbT rfl (m := m) hEm
    have h₃ := finSame_le h hU (Nat.le_of_lt hab) hbL (j := j)
    have h₃' := relSame_le h hU (Nat.le_of_lt hab) hbL (j := j)
    have h₄ := indices_le_starts (c := c) (r := r) (j := j) (m := m) (a := a) (b := b)
    omega
  · have : b - a = 0 := by omega
    rw [this]
    exact Nat.zero_le _

/-- **What passes give `Order`, by `i`'s level**, where no start is an
exception. -/
theorem order_of_passes_level {T : Nat} (h : ObeysCut c r U) {i : Fin n} (hU : (c.task i).level ≤ U)
    {slot : Fin n → Nat} (P : Passes c r (c.task i).level T (fun _ _ => False) slot) (L : Nat) : Order c r i L (passCountLevel c i L) T := by
  have o := order_of_passes_level_with h hU P L (fun _ => false) (fun _ _ hf => hf.elim) (fun _ => 0)
    (fun _ _ _ _ _ _ _ _ hm => Bool.noConfusion hm)
  exact ⟨o.own, fun j a b hj hb hbL hbT m => by simpa using o.behind j a b hj hb hbL hbT m⟩

/-- The smaller of the two counts. -/
def passCountMin (c : Core n) (i : Fin n) (L : Nat) (m : Fin n) : Nat :=
  min (passCount c i L m) (passCountLevel c i L m)

/-- **What passes give `Order`**, with the smaller count. -/
theorem order_of_passes_min {T : Nat} (h : ObeysCut c r U) {i : Fin n} (hU : (c.task i).level ≤ U)
    {slot : Fin n → Nat} (P : Passes c r (c.task i).level T (fun _ _ => False) slot) (L : Nat) : Order c r i L (passCountMin c i L) T :=
  ⟨P.own i rfl, fun j a b hj hb hbL hbT m => Nat.le_min.mpr
    ⟨(order_of_passes h hU P L).behind j a b hj hb hbL hbT m,
      (order_of_passes_level h hU P L).behind j a b hj hb hbL hbT m⟩⟩

/-- **What passes give `Order`, with the smaller count**, a task `B` marks
counted by `W` (nano-ros #7464, #7528). The count needs `once` and `front` only
for the task it counts, so a level whose subscriptions run several messages in
one pass (option C) keeps it for every other task. -/
theorem order_of_passes_min_with {T : Nat} (h : ObeysCut c r U) {i : Fin n}
    (hU : (c.task i).level ≤ U) {E : Job n → Nat → Prop}
    {slot : Fin n → Nat} (P : Passes c r (c.task i).level T E slot) (L : Nat) (B : Fin n → Bool)
    (hE : ∀ y v, E y v → B y.task = true) (W : Fin n → Nat)
    (hW : ∀ (j : Job n) a b, j.task = i → Busy c r j a b → b ≤ a + L → b ≤ T →
      ∀ m, B m = true → cnt (lateBehind c r j a m) a (b - a) ≤ W m) :
    Order c r i L (fun m => if B m = true then W m else passCountMin c i L m) T := by
  have o₁ := order_of_passes_with h hU P L B hE W hW
  have o₂ := order_of_passes_level_with h hU P L B hE W hW
  refine ⟨o₁.own, fun j a b hj hb hbL hbT m => ?_⟩
  have h₁ := o₁.behind j a b hj hb hbL hbT m
  have h₂ := o₂.behind j a b hj hb hbL hbT m
  by_cases hBm : B m = true
  · simp only [hBm, ↓reduceIte] at h₁ ⊢
    exact h₁
  · simp only [hBm] at h₁ h₂ ⊢
    exact Nat.le_min.mpr ⟨h₁, h₂⟩

/-- **From the nominal release, on a level that works in passes**, with the
smaller count. -/
theorem response_from_nominal_passes_min {i : Fin n} (h : ObeysCut c r (c.task i).level) {k R : Nat}
    {slot : Fin n → Nat} (P : Passes c r (c.task i).level (r.nominal i k + R) (fun _ _ => False) slot)
    {B L : Nat} {s f : Nat → Nat} (hs : SolvesShared c i B (passCountMin c i L) L s f)
    (hR : ∀ q < eta (c.task i).period (c.task i).jitter L,
      f q + (c.task i).jitter ≤ R + q * (c.task i).period) :
    r.schedule.completed_by ⟨i, k⟩ (r.nominal i k + R) :=
  response_from_nominal_shared h (order_of_passes_min h (Nat.le_refl _) P L) hs hR

/-- **From the actual release, on a level that works in passes**, with the
smaller count. -/
theorem response_from_release_passes_min {i : Fin n} (h : ObeysCut c r (c.task i).level) {k R : Nat}
    {slot : Fin n → Nat} (P : Passes c r (c.task i).level (r.release i k + R) (fun _ _ => False) slot)
    {B L : Nat} {s f : Nat → Nat} (hs : SolvesShared c i B (passCountMin c i L) L s f)
    (hR : ∀ q < eta (c.task i).period (c.task i).jitter L,
      f q ≤ R + (q * (c.task i).period - (c.task i).jitter)) :
    r.schedule.completed_by ⟨i, k⟩ (r.release i k + R) :=
  response_from_release_shared h (order_of_passes_min h (Nat.le_refl _) P L) hs hR

end RlmProofs.Rta
