import RlmProofs.Rta.Response

/-!
# A level that works in passes

nano-ros runs a level in passes (nano-ros #7428): a pass looks at what is
ready, runs it by rank, and a callback runs at most once per pass. A timer that
comes due during a pass, or a callback released again in a pass it already ran
in, waits for the next pass while less urgent callbacks of the level run. So
the level breaks rank order, and `Response.lean`'s general bound asks instead
for `Order`: a count of what starts behind a job inside its busy interval.

`Passes` states the dispatch rule over a run, with the pass of each instant as
the parameter:
* passes follow time (`mono`);
* a callback starts at most one job a pass (`once`). nano-ros runs every
  waiting message of a subscription in one dispatch; that is one job here, so
  the rule holds where the analysis allows no burst (nano-ros #7449);
* a callback's own jobs start in order (`own`);
* a job waiting at the front of a pass is not overtaken in it by one behind
  it, unless its slot has already started a job in that pass (`front`). A
  slot is a callback: the tasks of one slot are its arrival streams, which
  share its queue, so a pass that serves one stream's message may leave
  another's waiting (nano-ros #7564). The count is the same, since the job
  that pass started is a competing job released in the interval.

`once` and `front` hold before an instant `T` only, and each allows the starts
an exception `E` names, none by default. `Bursts.lean` names the later
messages of a burst there, and shows they never start before `T` where every
callback that may burst responds within less than its period.

From them `order_of_passes` gives the count. Jobs of a less urgent level do not
start in a busy interval at all (rule 5). For a task `m` of the level:
* at most one of its jobs starts in the pass the interval begins in;
* each later pass begins inside the interval, so with a competing job waiting
  at its front, and uses one up before anything behind starts in it
  (`Busy.front_job`): that job, or one of its callback that the pass started
  first. It was released in the interval and has finished.

So `m` starts at most once more than the competing jobs released in the
interval, and no other task starts behind: `passCount`. This counts from the busy interval's start, as every
bound here does, and is looser than nano-ros's (q + 1) passes for job `q`.
That count does not hold from this start (a simulation by nros 241 found it
exceeded by 2); justifying it needs a window from the release instead.
-/
namespace RlmProofs.Rta

variable {n : Nat} {c : Core n} {r : CoreRun n} {U : Nat}

/-! ## Counting through a strictly increasing map -/

theorem countTo_succ (p : Nat → Bool) (N : Nat) : countTo p (N + 1) = countTo p N + (p N).toNat := rfl

theorem countTo_congr {p q : Nat → Bool} : ∀ {N : Nat}, (∀ t < N, p t = q t) → countTo p N = countTo q N
  | 0, _ => rfl
  | N + 1, h => by
    rw [countTo_succ, countTo_succ, countTo_congr fun t ht => h t (Nat.lt_succ_of_lt ht),
      h N (Nat.lt_succ_self _)]

/-- Taking one counted index out of `R` counts one less. -/
theorem countTo_remove {R : Nat → Bool} {v : Nat} (hv : R v = true) :
    ∀ {N : Nat}, v < N → countTo (fun t => R t && decide (t ≠ v)) N + 1 = countTo R N
  | 0, h => absurd h (Nat.not_lt_zero _)
  | N + 1, h => by
    rw [countTo_succ, countTo_succ]
    rcases Nat.lt_or_eq_of_le (Nat.le_of_lt_succ h) with hlt | rfl
    · have := countTo_remove hv hlt
      have hN : decide (N ≠ v) = true := decide_eq_true (by omega)
      rw [hN, Bool.and_true]
      omega
    · have hc : countTo (fun t => R t && decide (t ≠ v)) v = countTo R v :=
        countTo_congr fun t ht => by
          have : decide (t ≠ v) = true := decide_eq_true (by omega)
          rw [this, Bool.and_true]
      rw [hc, hv]
      simp

/-- If each index counted by `P` maps to one counted by `R`, and no two to the
same, `P` counts no more than `R`. -/
theorem count_le_of_inj {P : Nat → Bool} {g : Nat → Nat} :
    ∀ (M : Nat) {R : Nat → Bool} {N : Nat}, (∀ k < M, P k = true → R (g k) = true ∧ g k < N) →
      (∀ k k', k < M → k' < M → P k = true → P k' = true → g k = g k' → k = k') →
      countTo P M ≤ countTo R N := by
  intro M
  induction M with
  | zero => intro _ _ _ _; exact Nat.zero_le _
  | succ M ih =>
    intro R N hmap hinj
    rw [countTo_succ]
    cases hP : P M with
    | false =>
      have := ih (R := R) (N := N) (fun k hk hp => hmap k (Nat.lt_succ_of_lt hk) hp)
        (fun k k' hk hk' hp hp' he => hinj k k' (Nat.lt_succ_of_lt hk) (Nat.lt_succ_of_lt hk') hp hp' he)
      simpa using this
    | true =>
      obtain ⟨hR, hlt⟩ := hmap M (Nat.lt_succ_self _) hP
      have := ih (R := fun t => R t && decide (t ≠ g M)) (N := N)
        (fun k hk hp => by
          obtain ⟨h₁, h₂⟩ := hmap k (Nat.lt_succ_of_lt hk) hp
          refine ⟨?_, h₂⟩
          rw [h₁, Bool.true_and]
          exact decide_eq_true fun he =>
            Nat.lt_irrefl M (hinj k M (Nat.lt_succ_of_lt hk) (Nat.lt_succ_self _) hp hP he ▸ hk))
        (fun k k' hk hk' hp hp' he => hinj k k' (Nat.lt_succ_of_lt hk) (Nat.lt_succ_of_lt hk') hp hp' he)
      have hrm := countTo_remove hR hlt
      simp only [Bool.toNat_true]
      omega

/-- A predicate that changes from false to true does so at some step. -/
theorem crossing {Q : Nat → Prop} {s : Nat} (hs : ¬ Q s) :
    ∀ {t : Nat}, Q t → s ≤ t → ∃ e, s ≤ e ∧ e < t ∧ ¬ Q e ∧ Q (e + 1)
  | 0, ht, hst => by
    have : s = 0 := by omega
    subst this
    exact absurd ht hs
  | t + 1, ht, hst => by
    rcases Nat.lt_or_eq_of_le hst with hlt | rfl
    · by_cases hq : Q t
      · obtain ⟨e, h₁, h₂, h₃, h₄⟩ := crossing hs hq (Nat.le_of_lt_succ hlt)
        exact ⟨e, h₁, Nat.lt_succ_of_lt h₂, h₃, h₄⟩
      · exact ⟨t, Nat.le_of_lt_succ hlt, Nat.lt_succ_self _, hq, ht⟩
    · exact absurd ht hs

/-- The first instant of the pass `u` is in. -/
theorem front_exists (pass : Nat → Nat) (u : Nat) :
    ∃ f ≤ u, pass f = pass u ∧ ∀ t < f, pass t ≠ pass u := by
  induction u with
  | zero => exact ⟨0, Nat.le_refl _, rfl, fun t ht => absurd ht (Nat.not_lt_zero _)⟩
  | succ u ih =>
    by_cases hp : pass u = pass (u + 1)
    · obtain ⟨f, hf, hfp, hno⟩ := ih
      exact ⟨f, Nat.le_succ_of_le hf, hfp.trans hp, fun t ht => hp ▸ hno t ht⟩
    · by_cases hex : ∃ t < u + 1, pass t = pass (u + 1)
      · obtain ⟨t₀, ht₀, hpt⟩ := hex
        -- the earliest such instant
        have : ∀ m, (∃ t ≤ m, pass t = pass (u + 1)) →
            ∃ f ≤ m, pass f = pass (u + 1) ∧ ∀ t < f, pass t ≠ pass (u + 1) := by
          intro m
          induction m with
          | zero =>
            intro ⟨t, ht, hpt⟩
            have : t = 0 := by omega
            subst this
            exact ⟨0, Nat.le_refl _, hpt, fun t ht => absurd ht (Nat.not_lt_zero _)⟩
          | succ m ihm =>
            intro ⟨t, ht, hpt⟩
            by_cases hm : ∃ t ≤ m, pass t = pass (u + 1)
            · obtain ⟨f, hf, h₁, h₂⟩ := ihm hm
              exact ⟨f, Nat.le_succ_of_le hf, h₁, h₂⟩
            · have htm : t = m + 1 := by
                apply Classical.byContradiction
                intro hne
                exact hm ⟨t, by omega, hpt⟩
              subst htm
              exact ⟨m + 1, Nat.le_refl _, hpt, fun t' ht' hp' => hm ⟨t', by omega, hp'⟩⟩
        obtain ⟨f, hf, h₁, h₂⟩ := this (u + 1) ⟨t₀, Nat.le_of_lt ht₀, hpt⟩
        exact ⟨f, hf, h₁, h₂⟩
      · exact ⟨u + 1, Nat.le_refl _, rfl, fun t ht hpt => hex ⟨t, ht, hpt⟩⟩

/-! ## The rules of passes -/

/-- `x` starts at `u`: it has the CPU and had not had it before. -/
def StartsAt (r : CoreRun n) (x : Job n) (u : Nat) : Prop := r.runs u = some x ∧ ¬ r.started x u

/-- **The rules of a level that works in passes**, over a run, with the pass
of each instant as the parameter.

`slot` names the dispatch slot of each task: tasks of one slot are the arrival
streams of one callback, which share its queue (nano-ros #7564). By default
every task is its own slot. -/
structure Passes (c : Core n) (r : CoreRun n) (l T : Nat)
    (E : Job n → Nat → Prop := fun _ _ => False) (slot : Fin n → Nat := fun m => m.val) where
  pass : Nat → Nat
  /-- The tasks of one slot are streams of one callback: one level, one rank. -/
  slot_same : ∀ {p q : Fin n}, slot p = slot q →
      (c.task p).level = (c.task q).level ∧ (c.task p).rank = (c.task q).rank := by
    intro p q h
    have := Fin.ext h
    subst this
    exact ⟨rfl, rfl⟩
  mono : ∀ {t t' : Nat}, t ≤ t' → pass t ≤ pass t'
  /-- A task of the level starts at most once a pass, before `T`: a second
  start in a pass is one `E` allows. -/
  once : ∀ {x y : Job n} {u v : Nat}, StartsAt r x u → StartsAt r y v → u < v → v < T →
    (c.task x.task).level = l → x.task = y.task → pass u = pass v → E y v
  /-- A callback's jobs start in the order of their index, before `T`. -/
  own : ∀ i, (c.task i).level = l → OwnInOrderBefore r i T
  /-- A job waiting at the front of a pass is not overtaken in it by one behind
  it, unless its slot has already started a job in that pass (its own, or one
  of a stream sharing its queue), or `E` allows the start. -/
  front : ∀ {x y : Job n} {f u : Nat}, StartsAt r x u → u < T → (c.task x.task).level = l → f ≤ u →
    pass f = pass u → (∀ t < f, pass t ≠ pass u) → r.pending y f → ¬ r.started y u →
    (∀ z v, StartsAt r z v → slot z.task = slot y.task → f ≤ v → v < u → False) →
    Behind c y x → E x u

theorem started_after {x : Job n} {v w : Nat} (hv : r.runs v = some x) (hvw : v < w) :
    r.started x w := by
  refine started_mono hvw ?_
  unfold CoreRun.started
  rw [service_succ, ite_eq_left hv]
  omega

theorem starts_unique {x : Job n} {u v : Nat} (hu : StartsAt r x u) (hv : StartsAt r x v) : u = v := by
  have after : ∀ {v w : Nat}, r.runs v = some x → v < w → r.started x w := by
    intro v w hv hvw
    refine started_mono hvw ?_
    unfold CoreRun.started
    rw [service_succ, ite_eq_left hv]
    omega
  rcases Nat.lt_trichotomy u v with h | h | h
  · exact absurd (after hu.1 h) hv.2
  · exact h
  · exact absurd (after hv.1 h) hu.2

/-- Two jobs of a task of the level start in different passes before `T`. -/
theorem Passes.once_ne {l T : Nat} {E : Job n → Nat → Prop} {slot : Fin n → Nat} (P : Passes c r l T E slot) {x y : Job n} {u v : Nat}
    (hx : StartsAt r x u) (hy : StartsAt r y v) (hu : u < T) (hv : v < T)
    (hl : (c.task x.task).level = l) (ht : x.task = y.task) (hne : x ≠ y)
    (hE : ∀ z w, E z w → z.task ≠ x.task) : P.pass u ≠ P.pass v := by
  rcases Nat.lt_trichotomy u v with huv | rfl | hvu
  · exact fun h => hE _ _ (P.once hx hy huv hv hl ht h) ht.symm
  · exact fun _ => hne (Option.some.inj (hx.1.symm.trans hy.1))
  · exact fun h => hE _ _ (P.once hy hx hvu hu (ht ▸ hl) ht.symm h.symm) rfl

/-- A started, unfinished job of the level or a more urgent one keeps any job
of the level off the CPU. -/
theorem held_off (h : ObeysCut c r U) {x y : Job n} {u l : Nat} (hx : r.runs u = some x)
    (hxl : (c.task x.task).level = l) (hyl : (c.task y.task).level ≤ l) (hne : y ≠ x)
    (hs : r.started y u) (hp : r.pending y u) : False := by
  have := h.hold y x u hx hne hs hp
  have := held_le_level c r y u
  omega

namespace Busy

variable {j : Job n} {a b : Nat}

/-- **Each pass that begins inside the interval uses up a competing job**
before a job behind `j` starts in it: one that was waiting at its front, or
one of the same callback that the pass started first. It was released in the
interval and is done by then. -/
theorem front_job {l T : Nat} (h : ObeysCut c r U) {E : Job n → Nat → Prop} {slot : Fin n → Nat} (P : Passes c r l T E slot) (hb : Busy c r j a b)
    (hbT : b ≤ T)
    (hjl : (c.task j.task).level = l) {x : Job n} {u : Nat} (hx : StartsAt r x u) (hxb : Behind c j x)
    (hxl : (c.task x.task).level = l) (hub : u < b) (hpass : P.pass a < P.pass u)
    (hE : ∀ z w, E z w → z.task ≠ x.task) :
    ∃ s w, a < s ∧ s ≤ u ∧ P.pass s = P.pass u ∧ ¬ Behind c j w ∧ a ≤ r.release w.task w.index ∧
      r.pending w s ∧ r.schedule.completed_by w u := by
  obtain ⟨f, hfu, hfp, hfirst⟩ := front_exists P.pass u
  have haf : a < f := Nat.not_le.mp fun hfa => by
    have := P.mono hfa
    omega
  obtain ⟨y, hy, hrel, hpend⟩ := hb.waiting h (Nat.le_of_lt haf) (by omega)
  -- What competes with `j` and starts before `u` is done by `u`.
  have done_by : ∀ {w : Job n}, ¬ Behind c j w → r.started w u → r.release w.task w.index ≤ u →
      r.schedule.completed_by w u := fun {w} hw hs hrw => Classical.byContradiction fun hnd => by
    have hwl : (c.task w.task).level ≤ l := hjl ▸ level_le_of_competing hw
    have hne : w ≠ x := by
      rintro rfl
      exact hw hxb
    exact held_off h hx.1 hxl hwl hne hs ⟨hrw, hnd⟩
  by_cases hz : ∃ z v, StartsAt r z v ∧ slot z.task = slot y.task ∧ f ≤ v ∧ v < u
  · obtain ⟨z, v, hzv, hzt, hfv, hvu⟩ := hz
    have hzc : ¬ Behind c j z := by
      obtain ⟨hzl, hzr⟩ := P.slot_same hzt
      unfold Behind at hy ⊢
      dsimp only at hy ⊢
      rw [hzl, hzr]
      exact hy
    have hzrel := hb.released_since h (by omega) hzv.1 hzc
    have hpv : P.pass v = P.pass u := Nat.le_antisymm (P.mono (Nat.le_of_lt hvu)) (hfp ▸ P.mono hfv)
    refine ⟨v, z, by omega, Nat.le_of_lt hvu, hpv, hzc, hzrel, h.only_pending z v hzv.1,
      done_by hzc (started_after hzv.1 hvu) ?_⟩
    exact Nat.le_trans (h.only_pending z v hzv.1).1 (Nat.le_of_lt hvu)
  · have hstarted : r.started y u := Classical.byContradiction fun hns =>
      hE _ _ (P.front hx (by omega) hxl hfu hfp hfirst hpend hns
        (fun z v hzv hzt hfv hvu => hz ⟨z, v, hzv, hzt, hfv, hvu⟩) (Behind.of_competing hy hxb)) rfl
    exact ⟨f, y, haf, hfu, hfp, hy, hrel, hpend, done_by hy hstarted (Nat.le_trans hpend.1 hfu)⟩

end Busy

/-! ## The count -/

theorem countTo_eq_cnt (p : Nat → Bool) (N : Nat) : countTo p N = cnt p 0 N := by
  simp [cnt]

theorem countTo_single (A : Nat) : countTo (fun p => decide (p = A)) (A + 1) = 1 := by
  have h0 : countTo (fun p => decide (p = A)) A = 0 := by
    rw [countTo_eq_cnt]
    exact cnt_none A fun e he => by simp; omega
  simp only [countTo, sumTo] at h0 ⊢
  simp [h0]

open Classical in
/-- The indices of task `m` whose job is behind `j` and starts in `[a, b)`. -/
noncomputable def startsIn (c : Core n) (r : CoreRun n) (j : Job n) (m : Fin n) (a b k : Nat) : Bool :=
  decide (∃ u, a ≤ u ∧ u < b ∧ StartsAt r ⟨m, k⟩ u ∧ Behind c j ⟨m, k⟩)

theorem startsIn_iff {j : Job n} {m : Fin n} {a b k : Nat} :
    startsIn c r j m a b k = true ↔ ∃ u, a ≤ u ∧ u < b ∧ StartsAt r ⟨m, k⟩ u ∧ Behind c j ⟨m, k⟩ := by
  unfold startsIn
  exact @decide_eq_true_iff _ (Classical.propDecidable _)

/-- What runs behind `j` without having started at `a` started inside. -/
theorem late_starts {j : Job n} {a b : Nat} (m : Fin n) :
    ∀ e < b - a, lateBehind c r j a m (a + e) = true →
      ∃ k, startsIn c r j m a b k = true ∧ r.runs (a + e) = some ⟨m, k⟩ := by
  intro e he hl
  obtain ⟨y, hr, hy, hns, hym⟩ := runsSome_iff.mp hl
  obtain ⟨u, hau, hu, hru, hnu⟩ := first_service hns (started_after hr (Nat.lt_succ_self (a + e)))
  have hyeq : y = ⟨m, y.index⟩ := by
    cases y
    simp only at hym
    subst hym
    rfl
  refine ⟨y.index, startsIn_iff.mpr ⟨u, hau, by omega, ?_, ?_⟩, hyeq ▸ hr⟩
  · rw [← hyeq]
    exact ⟨hru, hnu⟩
  · rw [← hyeq]
    exact hy

/-- And by an index below `b`, for a task under the cut. -/
theorem late_covered (h : ObeysCut c r U) {j : Job n} {a b : Nat} (m : Fin n)
    (hm : (c.task m).level ≤ U) :
    ∀ e < b - a, lateBehind c r j a m (a + e) = true →
      ∃ k < b, startsIn c r j m a b k = true ∧ r.runs (a + e) = some ⟨m, k⟩ := by
  intro e he hl
  obtain ⟨k, hs, hr⟩ := late_starts m e he hl
  have h₁ := index_le_release h m hm k
  have h₂ := (h.only_pending _ _ hr).1
  exact ⟨k, by dsimp only at h₂; omega, hs, hr⟩

theorem cdec {p : Prop} : @decide p (Classical.propDecidable p) = true ↔ p :=
  @decide_eq_true_iff _ (Classical.propDecidable _)

/-- What a job behind `j` that starts inside its busy interval is at `j`'s level:
a less urgent one waits while a competing job does (rule 5). -/
theorem Busy.behind_level (h : ObeysCut c r U) {j : Job n} {a b : Nat} (hb : Busy c r j a b) {x : Job n}
    {u : Nat} (hx : StartsAt r x u) (hau : a ≤ u) (hub : u < b) (hxb : Behind c j x) :
    (c.task x.task).level = (c.task j.task).level := by
  obtain ⟨y, hy, _, hp⟩ := hb.waiting h hau hub
  have h₁ := level_le_of_behind hxb
  have h₂ := level_le_of_competing hy
  have h₃ := h.start x y u hx.1 hx.2 hp
  omega

/-- Instants in `[a, b)` at which a job of `m` behind `j` starts. -/
noncomputable def startAt (c : Core n) (r : CoreRun n) (j : Job n) (m : Fin n) (a b t : Nat) : Bool :=
  @decide (a ≤ t ∧ t < b ∧ ∃ x : Job n, StartsAt r x t ∧ Behind c j x ∧ x.task = m)
    (Classical.propDecidable _)

/-- Instants in `[a, b)` at which a competing job released in `[a, b)` runs
for the last time. -/
noncomputable def finishAt (c : Core n) (r : CoreRun n) (j : Job n) (a b t : Nat) : Bool :=
  @decide (a ≤ t ∧ t < b ∧ ∃ w : Job n, ¬ Behind c j w ∧ a ≤ r.release w.task w.index ∧
      r.release w.task w.index < b ∧ r.runs t = some w ∧ r.schedule.completed_by w (t + 1))
    (Classical.propDecidable _)

/-- Instants at which a job of task `p` released in `[a, b)` runs for the last time. -/
noncomputable def finishOf (r : CoreRun n) (p : Fin n) (a b t : Nat) : Bool :=
  @decide (∃ k, a ≤ r.release p k ∧ r.release p k < b ∧ r.runs t = some ⟨p, k⟩ ∧
      r.schedule.completed_by ⟨p, k⟩ (t + 1)) (Classical.propDecidable _)

/-- A job's service grows only while it runs. -/
theorem runs_of_completes {w : Job n} {e : Nat} (h₁ : ¬ r.schedule.completed_by w e)
    (h₂ : r.schedule.completed_by w (e + 1)) : r.runs e = some w := by
  apply Classical.byContradiction
  intro hne
  unfold Schedule.completed_by at h₁ h₂
  rw [service_succ] at h₂
  simp only [hne, ite_false, Nat.add_zero] at h₂
  exact h₁ h₂

section Count

variable {j : Job n} {a b : Nat} {l : Nat}

/-- Each index of `m` that starts in the interval has its own start instant. -/
theorem indices_le_starts {m : Fin n} :
    countTo (startsIn c r j m a b) b ≤ countTo (startAt c r j m a b) b := by
  refine count_le_of_inj (g := fun k => if hk : startsIn c r j m a b k = true then
      Classical.choose (startsIn_iff.mp hk) else 0) b (fun k _ hk => ?_) (fun k k' _ _ hk hk' he => ?_)
  · simp only [hk, ↓reduceDIte]
    obtain ⟨hau, hub, hs, hbeh⟩ := Classical.choose_spec (startsIn_iff.mp hk)
    exact ⟨cdec.mpr ⟨hau, hub, _, hs, hbeh, rfl⟩, hub⟩
  · simp only [hk, hk', ↓reduceDIte] at he
    obtain ⟨_, _, hs, _⟩ := Classical.choose_spec (startsIn_iff.mp hk)
    obtain ⟨_, _, hs', _⟩ := Classical.choose_spec (startsIn_iff.mp hk')
    rw [he] at hs
    have := Option.some.inj (hs.1.symm.trans hs'.1)
    exact congrArg Job.index this

/-- Two jobs of a task start in different passes. -/
theorem passes_differ {T : Nat} (h : ObeysCut c r U) {E : Job n → Nat → Prop} {slot : Fin n → Nat} (P : Passes c r l T E slot) (hb : Busy c r j a b) (hbT : b ≤ T)
    (hjl : (c.task j.task).level = l) {m : Fin n} {t t' : Nat}
    (ht : startAt c r j m a b t = true) (ht' : startAt c r j m a b t' = true) (hne : t ≠ t')
    (hE : ∀ z w, E z w → z.task ≠ m) :
    P.pass t ≠ P.pass t' := by
  obtain ⟨hat, htb, x, hx, hxb, hxm⟩ := cdec.mp ht
  obtain ⟨hat', htb', x', hx', hxb', hxm'⟩ := cdec.mp ht'
  refine P.once_ne hx hx' (by omega) (by omega) ((hb.behind_level h hx hat htb hxb).trans hjl)
    (hxm.trans hxm'.symm) ?_ (fun z w hz hzx => hE z w hz (hzx.trans hxm))
  rintro rfl
  exact hne (starts_unique hx hx')

/-- At most one of them starts in the pass the interval begins in. -/
theorem first_pass_one {T : Nat} (h : ObeysCut c r U) {E : Job n → Nat → Prop} {slot : Fin n → Nat} (P : Passes c r l T E slot) (hb : Busy c r j a b) (hbT : b ≤ T)
    (hjl : (c.task j.task).level = l) {m : Fin n} (hE : ∀ z w, E z w → z.task ≠ m) :
    countTo (fun t => startAt c r j m a b t && decide (P.pass t = P.pass a)) b ≤ 1 := by
  have := count_le_of_inj (P := fun t => startAt c r j m a b t && decide (P.pass t = P.pass a))
    (g := fun _ => 0) (R := fun t => decide (t = 0)) (N := 1) b
    (fun _ _ _ => ⟨decide_eq_true rfl, Nat.one_pos⟩) (fun t t' _ _ ht ht' _ => by
      simp only [Bool.and_eq_true, decide_eq_true_eq] at ht ht'
      exact Classical.byContradiction fun hne =>
        passes_differ h P hb hbT hjl ht.1 ht'.1 hne hE (ht.2.trans ht'.2.symm))
  simpa [countTo_single 0] using this

/-- Each start in a later pass uses up a competing job, which finishes before it. -/
theorem later_pass_finish {T : Nat} (h : ObeysCut c r U) {E : Job n → Nat → Prop} {slot : Fin n → Nat} (P : Passes c r l T E slot) (hb : Busy c r j a b)
    (hbT : b ≤ T)
    (hjl : (c.task j.task).level = l) {m : Fin n} {t : Nat} (hE : ∀ z w, E z w → z.task ≠ m)
    (ht : (startAt c r j m a b t && decide (P.pass t ≠ P.pass a)) = true) :
    ∃ e, (∃ s, P.pass s = P.pass t ∧ s ≤ e) ∧ e < t ∧ finishAt c r j a b e = true := by
  simp only [Bool.and_eq_true, decide_eq_true_eq] at ht
  obtain ⟨hst, hpa⟩ := ht
  obtain ⟨hat, htb, x, hx, hxb, hxm⟩ := cdec.mp hst
  have hxl := (hb.behind_level h hx hat htb hxb).trans hjl
  have hlt : P.pass a < P.pass t := Nat.lt_of_le_of_ne (P.mono hat) (Ne.symm hpa)
  obtain ⟨s, w, has, hsu, hps, hw, hrel, hpend, hdone⟩ :=
    Busy.front_job h P hb hbT hjl hx hxb hxl htb hlt (fun z v hz hzx => hE z v hz (hzx.trans hxm))
  obtain ⟨e, hse, het, hne, hce⟩ := crossing (Q := r.schedule.completed_by w) hpend.2 hdone hsu
  refine ⟨e, ⟨s, hps, hse⟩, het, cdec.mpr ⟨by omega, by omega, w, hw, hrel, by have := hpend.1; omega,
    runs_of_completes hne hce, hce⟩⟩

/-- So starts in later passes are no more than the finishes. -/
theorem later_passes_le {T : Nat} (h : ObeysCut c r U) {E : Job n → Nat → Prop} {slot : Fin n → Nat} (P : Passes c r l T E slot) (hb : Busy c r j a b)
    (hbT : b ≤ T)
    (hjl : (c.task j.task).level = l) {m : Fin n} (hE : ∀ z w, E z w → z.task ≠ m) :
    countTo (fun t => startAt c r j m a b t && decide (P.pass t ≠ P.pass a)) b ≤
      countTo (finishAt c r j a b) b := by
  refine count_le_of_inj (g := fun t => if ht : (startAt c r j m a b t && decide (P.pass t ≠ P.pass a)) = true then
      Classical.choose (later_pass_finish h P hb hbT hjl hE ht) else 0) b
    (fun t htb ht => ?_) (fun t t' _ _ ht ht' he => ?_)
  · simp only [ht, ↓reduceDIte]
    obtain ⟨_, het, hf⟩ := Classical.choose_spec (later_pass_finish h P hb hbT hjl hE ht)
    exact ⟨hf, by omega⟩
  · simp only [ht, ht', ↓reduceDIte] at he
    obtain ⟨⟨s, hps, hse⟩, het, _⟩ := Classical.choose_spec (later_pass_finish h P hb hbT hjl hE ht)
    obtain ⟨⟨s', hps', hse'⟩, het', _⟩ := Classical.choose_spec (later_pass_finish h P hb hbT hjl hE ht')
    rw [he] at hse het
    have hst := (Bool.and_eq_true _ _).mp ht
    have hst' := (Bool.and_eq_true _ _).mp ht'
    apply Classical.byContradiction
    intro hne
    have hdiff := passes_differ h P hb hbT hjl hst.1 hst'.1 hne hE
    rcases Nat.lt_or_gt_of_ne hne with hlt | hlt
    · have h₁ := P.mono (Nat.le_of_lt hlt)
      have h₂ := P.mono (Nat.le_of_lt (Nat.lt_of_le_of_lt hse' het))
      omega
    · have h₁ := P.mono (Nat.le_of_lt hlt)
      have h₂ := P.mono (Nat.le_of_lt (Nat.lt_of_le_of_lt hse het'))
      omega

/-- A job runs for the last time once, so finishes of `p`'s jobs are no more
than its releases in the interval. -/
theorem finishes_le_releases (h : ObeysCut c r U) (hab : a ≤ b) (p : Fin n)
    (hp : (c.task p).level ≤ U) :
    countTo (finishOf r p a b) b ≤ countTo (releasedIn r p a (b - a)) b := by
  refine count_le_of_inj (g := fun t => if ht : finishOf r p a b t = true then
      Classical.choose (cdec.mp ht) else 0) b (fun t _ ht => ?_) (fun t t' _ _ ht ht' he => ?_)
  · simp only [ht, ↓reduceDIte]
    obtain ⟨h₁, h₂, _, _⟩ := Classical.choose_spec (cdec.mp ht)
    refine ⟨decide_eq_true ⟨h₁, by omega⟩, ?_⟩
    have := index_le_release h p hp (Classical.choose (cdec.mp ht))
    omega
  · simp only [ht, ht', ↓reduceDIte] at he
    obtain ⟨_, _, hr, hc⟩ := Classical.choose_spec (cdec.mp ht)
    obtain ⟨_, _, hr', hc'⟩ := Classical.choose_spec (cdec.mp ht')
    rw [he] at hr hc
    apply Classical.byContradiction
    intro hne
    rcases Nat.lt_or_gt_of_ne hne with hlt | hlt
    · exact (h.only_pending _ t' hr').2 (completed_mono hlt hc)
    · exact (h.only_pending _ t hr).2 (completed_mono hlt hc')

/-- The finishes, task by task. -/
theorem finishes_le (h : ObeysCut c r U) (hU : (c.task j.task).level ≤ U) (hab : a ≤ b) {L : Nat}
    (hbL : b ≤ a + L) :
    countTo (finishAt c r j a b) b ≤
      sumOver n (competes c j.task) fun p => eta (c.task p).period (c.task p).jitter L := by
  rw [countTo_eq_cnt]
  refine Nat.le_trans (cnt_cover (List.finRange n)
    (fun p t => competes c j.task p && finishOf r p a b t) b fun e _ he => ?_) ?_
  · obtain ⟨_, _, w, hw, hrel, hrb, hr, hc⟩ := cdec.mp he
    exact ⟨w.task, List.mem_finRange _, by
      rw [competes_of_competing hw, Bool.true_and]
      exact cdec.mpr ⟨w.index, hrel, hrb, hr, hc⟩⟩
  · unfold sumOver
    refine sum_le _ fun p => ?_
    cases hK : competes c j.task p with
    | false => simp [cnt_none]
    | true =>
      simp only [Bool.true_and, ite_true]
      rw [← countTo_eq_cnt]
      have hp := Nat.le_trans (level_le_of_competes hK) hU
      refine Nat.le_trans (finishes_le_releases h hab p hp)
        (Nat.le_trans ?_ (eta_mono _ _ (by omega : b - a ≤ L)))
      exact (h.releases p hp).releases_in_window (c.period_pos p) a (b - a) b

end Count

/-- **The count for a level that works in passes**: a task behind `i` on its
level runs at most its cost once more than there are competing jobs over `L`;
no other task starts behind `i` inside its busy interval. -/
def passCount (c : Core n) (i : Fin n) (L : Nat) (m : Fin n) : Nat :=
  if (c.task m).level = (c.task i).level ∧ (c.task i).rank < (c.task m).rank then
    (1 + sumOver n (competes c i) fun p => eta (c.task p).period (c.task p).jitter L) * (c.task m).cost
  else 0

/-- **What passes give `Order`**: in a busy interval of a job of `i`, a task
behind it on its level starts at most once more than the competing jobs
released in the interval, and those are at most `eta` of each competing task
over `L`.

The count needs `once` and `front` only for the task it counts: a start that
`E` allows is one of a task `B` marks, and such a task is counted by `W`,
whatever bounds it (nano-ros #7464, #7528: under option C a subscription runs
several of its waiting messages in one pass). -/
theorem order_of_passes_with {T : Nat} (h : ObeysCut c r U) {i : Fin n} (hU : (c.task i).level ≤ U)
    {E : Job n → Nat → Prop}
    {slot : Fin n → Nat} (P : Passes c r (c.task i).level T E slot) (L : Nat) (B : Fin n → Bool)
    (hE : ∀ y v, E y v → B y.task = true) (W : Fin n → Nat)
    (hW : ∀ (j : Job n) a b, j.task = i → Busy c r j a b → b ≤ a + L → b ≤ T →
      ∀ m, B m = true → cnt (lateBehind c r j a m) a (b - a) ≤ W m) :
    Order c r i L (fun m => if B m = true then W m else passCount c i L m) T := by
  refine ⟨P.own i rfl, fun j a b hj hb hbL hbT m => ?_⟩
  by_cases hBm : B m = true
  · simp only [hBm, ↓reduceIte]
    exact hW j a b hj hb hbL hbT m hBm
  simp only [hBm]
  have hEm : ∀ z w, E z w → z.task ≠ m := fun z w hz hzm => hBm (hzm ▸ hE z w hz)
  subst hj
  by_cases hm : (c.task m).level = (c.task j.task).level ∧ (c.task j.task).rank < (c.task m).rank
  rotate_left
  · rw [passCount, ite_eq_right hm]
    refine Nat.le_of_eq (cnt_none _ fun e he => Bool.eq_false_iff.mpr fun hl => ?_)
    obtain ⟨k, hs, _⟩ := late_starts m e he hl
    obtain ⟨u, hau, hub, hS, hB⟩ := startsIn_iff.mp hs
    have hl := hb.behind_level h hS hau hub hB
    unfold Behind at hB
    dsimp only at hB hl
    exact hm ⟨hl, by omega⟩
  rw [passCount, ite_eq_left hm]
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
    have h₂ := later_passes_le h P hb hbT rfl (m := m) hEm
    have h₃ := finishes_le h hU (Nat.le_of_lt hab) hbL (j := j)
    have h₄ := indices_le_starts (c := c) (r := r) (j := j) (m := m) (a := a) (b := b)
    omega
  · have : b - a = 0 := by omega
    rw [this]
    exact Nat.zero_le _

/-- **What passes give `Order`**, where no start is an exception. -/
theorem order_of_passes {T : Nat} (h : ObeysCut c r U) {i : Fin n} (hU : (c.task i).level ≤ U) {slot : Fin n → Nat} (P : Passes c r (c.task i).level T (fun _ _ => False) slot)
    (L : Nat) : Order c r i L (passCount c i L) T := by
  have o := order_of_passes_with h hU P L (fun _ => false) (fun _ _ hf => hf.elim) (fun _ => 0)
    (fun _ _ _ _ _ _ _ _ hm => Bool.noConfusion hm)
  exact ⟨o.own, fun j a b hj hb hbL hbT m => by simpa using o.behind j a b hj hb hbL hbT m⟩

/-- **From the nominal release, on a level that works in passes.** Assumes
that the executor schedules by rules 1 to 4 and 6 (`Obeys`) and by `Passes`
inside the task's level. -/
theorem response_from_nominal_passes {i : Fin n} (h : ObeysCut c r (c.task i).level) {k R : Nat}
    {slot : Fin n → Nat} (P : Passes c r (c.task i).level (r.nominal i k + R) (fun _ _ => False) slot)
    {B L : Nat} {s f : Nat → Nat} (hs : SolvesShared c i B (passCount c i L) L s f)
    (hR : ∀ q < eta (c.task i).period (c.task i).jitter L,
      f q + (c.task i).jitter ≤ R + q * (c.task i).period) :
    r.schedule.completed_by ⟨i, k⟩ (r.nominal i k + R) :=
  response_from_nominal_shared h (order_of_passes h (Nat.le_refl _) P L) hs hR

/-- **From the actual release, on a level that works in passes.** Assumes the
same. -/
theorem response_from_release_passes {i : Fin n} (h : ObeysCut c r (c.task i).level) {k R : Nat}
    {slot : Fin n → Nat} (P : Passes c r (c.task i).level (r.release i k + R) (fun _ _ => False) slot)
    {B L : Nat} {s f : Nat → Nat} (hs : SolvesShared c i B (passCount c i L) L s f)
    (hR : ∀ q < eta (c.task i).period (c.task i).jitter L,
      f q ≤ R + (q * (c.task i).period - (c.task i).jitter)) :
    r.schedule.completed_by ⟨i, k⟩ (r.release i k + R) :=
  response_from_release_shared h (order_of_passes h (Nat.le_refl _) P L) hs hR

end RlmProofs.Rta
