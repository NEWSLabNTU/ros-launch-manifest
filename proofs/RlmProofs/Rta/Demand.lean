import RlmProofs.Rta.Busy

/-!
# How long the tasks of a core can keep the CPU

What each task can run in a window of a busy interval, and from that: a busy
interval is no longer than an `L` that covers the blocking and what all
competing tasks release in `L` (`exists_busy`).
-/

namespace RlmProofs.Rta

variable {n : Nat} {c : Core n} {r : CoreRun n} {U : Nat}

/-- Tasks whose jobs may start before a job of `i`, other than `i` itself. -/
def before (c : Core n) (i m : Fin n) : Bool :=
  decide (m ≠ i ∧ ((c.task m).level < (c.task i).level ∨
    (c.task m).level = (c.task i).level ∧ (c.task m).rank ≤ (c.task i).rank))

/-- **A task of `i`'s level and rank counts as ahead of it** (rlm #139): its
jobs are in what may start before a job of `i`, as those of a task ranked
ahead are, so a bound holds whichever of the two the executor serves first. -/
theorem before_of_equal_rank (c : Core n) {i m : Fin n} (hne : m ≠ i)
    (hl : (c.task m).level = (c.task i).level) (hr : (c.task m).rank = (c.task i).rank) :
    before c i m = true := by
  unfold before
  exact decide_eq_true ⟨hne, Or.inr ⟨hl, Nat.le_of_eq hr⟩⟩

/-- Tasks that preempt a started job of `i`. -/
def preempts (c : Core n) (i m : Fin n) : Bool :=
  decide (m ≠ i ∧ (c.task m).level < (c.task i).threshold)

/-- `Σ g m` over the tasks `K` holds for. -/
def sumOver (n : Nat) (K : Fin n → Bool) (g : Fin n → Nat) : Nat :=
  ((List.finRange n).map fun m => if K m then g m else 0).sum

/-- What the jobs of task `m` released in a window of length `Δ` cost. -/
def demand (c : Core n) (m : Fin n) (Δ : Nat) : Nat :=
  eta (c.task m).period (c.task m).jitter Δ * (c.task m).cost

theorem demand_mono (m : Fin n) {a b : Nat} (h : a ≤ b) : demand c m a ≤ demand c m b :=
  Nat.mul_le_mul_right _ (eta_mono _ _ h)

/-- **What a job of task `m`, behind `i`'s, can run of `i`'s busy interval**
having started before it (rlm #124): its cost, if `m` blocks `i` by its
threshold; else its longest section on a lock whose ceiling is `i`'s level or
more urgent. -/
def share (c : Core n) (i m : Fin n) : Nat :=
  if (c.task m).threshold ≤ (c.task i).level then (c.task m).cost else c.critical m (c.task i).level

/-- Task `m` comes after task `i` by level and rank. -/
def behindTask (c : Core n) (i m : Fin n) : Bool :=
  decide ((c.task i).level < (c.task m).level ∨
    (c.task i).level = (c.task m).level ∧ (c.task i).rank < (c.task m).rank)

/-- And not behind it (rlm #139). -/
theorem behindTask_of_equal_rank (c : Core n) {i m : Fin n}
    (hl : (c.task m).level = (c.task i).level) (hr : (c.task m).rank = (c.task i).rank) :
    behindTask c i m = false := by
  unfold behindTask
  exact decide_eq_false (by omega)

/-- **What a blocking term `B` covers** for task `i`: the cost of a task that
blocks, and the longest section, on a lock whose ceiling is `i`'s level or
more urgent, of a task that blocks only from inside one. Where a lock is
priority-inheriting, several jobs behind can block, one per task, so `B`
covers the sum of every task's `share` (rlm #124). -/
def Blocking (c : Core n) (i : Fin n) (B : Nat) : Prop :=
  (∀ m, blocks c i m → (c.task m).cost ≤ B) ∧
    (∀ m, lockBlocks c i m → c.critical m (c.task i).level ≤ B) ∧
    (c.inherit = true → sumOver n (behindTask c i) (share c i) ≤ B)

/-- Job `k` is released no earlier than `k`. -/
theorem index_le_release (h : ObeysCut c r U) (m : Fin n) (hm : (c.task m).level ≤ U) (k : Nat) :
    k ≤ r.release m k := by
  have h₁ := (h.releases m hm).nominal_apart 0 k
  have h₂ := (h.releases m hm).not_early k
  have h₃ := Nat.le_mul_of_pos_right k (c.period_pos m)
  rw [Nat.zero_add] at h₁
  omega

theorem release_mono (h : ObeysCut c r U) (m : Fin n) {k k' : Nat} (hk : k ≤ k') :
    r.release m k ≤ r.release m k' := by
  induction hk with
  | refl => exact Nat.le_refl _
  | step _ ih => exact Nat.le_trans ih (h.in_order m _)

/-- Whether `x` has the CPU. -/
def isRun (r : CoreRun n) (x : Job n) (t : Nat) : Bool := decide (r.runs t = some x)

theorem cnt_isRun_le_service (x : Job n) (a Δ : Nat) :
    cnt (isRun r x) a Δ ≤ r.schedule.service x (a + Δ) := cnt_le_countTo _ _ _

theorem cnt_isRun_le_cost (h : ObeysCut c r U) (x : Job n) (a Δ : Nat) :
    cnt (isRun r x) a Δ ≤ (c.task x.task).cost :=
  Nat.le_trans (cnt_isRun_le_service x a Δ) (Nat.le_trans (service_le_cost h x _) (h.cost_le x))

/-- What `x` runs in `[a, a + Δ)` is the service it gets there. -/
theorem cnt_isRun_add_service (x : Job n) (a Δ : Nat) :
    cnt (isRun r x) a Δ + r.schedule.service x a = r.schedule.service x (a + Δ) := by
  have h₁ := countIn_eq_cnt (isRun r x) a Δ
  have h₂ : countTo (isRun r x) a ≤ countTo (isRun r x) (a + Δ) :=
    sumTo_mono _ (Nat.le_add_right a Δ)
  unfold countIn at h₁
  have : r.schedule.service x a = countTo (isRun r x) a := rfl
  have : r.schedule.service x (a + Δ) = countTo (isRun r x) (a + Δ) := rfl
  omega

/-- **A job behind `j` that had started** runs at most its task's `share` in
the first `Δ` of the interval, under any lock protocol: its cost, if its task
blocks `j`'s; else it runs there only holding `j`'s level or a more urgent
one, so inside one critical section (rlm #124). -/
theorem Busy.early_behind_share (h : ObeysCut c r U) {j : Job n} {a b Δ : Nat} (hb : Busy c r j a b)
    (hΔ : a + Δ ≤ b) {l : Job n} (_hl : Behind c j l) (hs : r.started l a) :
    cnt (isRun r l) a Δ ≤ share c j.task l.task := by
  unfold share
  split
  · exact cnt_isRun_le_cost h l a Δ
  · next hth =>
    have hheld : ∀ t, a ≤ t → t < a + Δ → r.runs t = some l → held c r l t ≤ (c.task j.task).level :=
      fun t h₁ h₂ hr => by
        obtain ⟨p, hp, _, hpend⟩ := hb.waiting h h₁ (by omega)
        have := h.preempt l p t hr (started_mono h₁ hs) hpend
        have := level_le_of_competing hp
        omega
    have hwait : ∀ t, a ≤ t → t < a + Δ → ∃ p : Job n, r.pending p t ∧
        (c.task p.task).level ≤ (c.task j.task).level := fun t h₁ h₂ => by
      obtain ⟨p, hp, _, hpend⟩ := hb.waiting h h₁ (by omega)
      exact ⟨p, hpend, level_le_of_competing hp⟩
    have hsec := h.sections l (c.task j.task).level a (a + Δ) (by omega) hheld hwait
    have := cnt_isRun_add_service (r := r) l a Δ
    omega

/-- Under the ceiling protocol that is at most the blocking. -/
theorem Busy.early_behind_count (h : ObeysCut c r U) {j : Job n} {a b Δ B : Nat} (hb : Busy c r j a b)
    (hΔ : a + Δ ≤ b) {l : Job n} (hl : Behind c j l) (hs : r.started l a)
    (hB : Blocking c j.task B) : cnt (isRun r l) a Δ ≤ B := by
  refine Nat.le_trans (hb.early_behind_share h hΔ hl hs) ?_
  unfold share
  unfold Behind at hl
  dsimp only at hl
  split
  · exact hB.1 _ ⟨by omega, by omega⟩
  · exact hB.2.1 _ ⟨by omega, by omega⟩

theorem task_count (h : ObeysCut c r U) (m : Fin n) (K : Nat → Bool) (N : Nat) {p : Nat → Bool} {a Δ : Nat}
    (hp : ∀ e < Δ, p (a + e) = true → ∃ k < N, K k = true ∧ r.runs (a + e) = some ⟨m, k⟩) :
    cnt p a Δ ≤ countTo K N * (c.task m).cost ∧
      ((∃ k < N, K k = true ∧ cnt (isRun r ⟨m, k⟩) a Δ < (c.task m).cost) →
        cnt p a Δ + 1 ≤ countTo K N * (c.task m).cost) := by
  have hcover := cnt_cover (List.range N) (fun k t => K k && isRun r ⟨m, k⟩ t) (p := p) (a := a) Δ
    fun e he hpe => by
      obtain ⟨k, hk, hK, hr⟩ := hp e he hpe
      exact ⟨k, List.mem_range.mpr hk, by simp [hK, isRun, hr]⟩
  have hle : ∀ k, cnt (fun t => K k && isRun r ⟨m, k⟩ t) a Δ ≤ if K k then (c.task m).cost else 0 := by
    intro k
    cases hK : K k with
    | false => simp [cnt_none]
    | true => simpa [hK] using cnt_isRun_le_cost h ⟨m, k⟩ a Δ
  rw [← sum_range_const]
  refine ⟨Nat.le_trans hcover (sum_le _ hle), fun ⟨k, hk, hK, hlt⟩ => ?_⟩
  exact Nat.le_trans (Nat.succ_le_succ hcover)
    (sum_step _ _ _ hle (List.mem_range.mpr hk) (by simpa [hK] using hlt))

/-- Indices released in `[a, a + Δ)`. -/
def releasedIn (r : CoreRun n) (m : Fin n) (a Δ k : Nat) : Bool :=
  decide (a ≤ r.release m k ∧ r.release m k < a + Δ)

theorem released_count (h : ObeysCut c r U) (m : Fin n) (hm : (c.task m).level ≤ U) (a Δ N : Nat) :
    countTo (releasedIn r m a Δ) N * (c.task m).cost ≤ demand c m Δ :=
  Nat.mul_le_mul_right _ ((h.releases m hm).releases_in_window (c.period_pos m) a Δ N)

/-- Tasks whose jobs compete with a job of `i`: `i` itself and `before`. -/
def competes (c : Core n) (i m : Fin n) : Bool := decide (m = i) || before c i m

theorem competes_of_competing {j p : Job n} (h : ¬ Behind c j p) : competes c j.task p.task = true := by
  unfold Behind at h
  unfold competes before
  dsimp only at h
  by_cases he : p.task = j.task
  · simp [he]
  · simp only [he, decide_false, Bool.false_or, ne_eq, not_false_eq_true, true_and, decide_eq_true_eq]
    omega

/-- A competing task is of `i`'s level or a more urgent one. -/
theorem level_le_of_competes {i m : Fin n} (h : competes c i m = true) :
    (c.task m).level ≤ (c.task i).level := by
  unfold competes before at h
  by_cases he : m = i
  · subst he
    exact Nat.le_refl _
  · simp only [he, decide_false, Bool.false_or, decide_eq_true_eq] at h
    omega

/-- The job `x` has the CPU for some `x` that `P` holds for. -/
noncomputable def runsSome (r : CoreRun n) (P : Job n → Prop) (t : Nat) : Bool :=
  @decide (∃ x, r.runs t = some x ∧ P x) (Classical.propDecidable _)

theorem runsSome_iff {P : Job n → Prop} {t : Nat} :
    runsSome r P t = true ↔ ∃ x, r.runs t = some x ∧ P x := by
  unfold runsSome
  exact @decide_eq_true_iff _ (Classical.propDecidable _)

theorem runsSome_of {P : Job n → Prop} {t : Nat} {x : Job n} (hr : r.runs t = some x) (hx : P x) :
    runsSome r P t = true := runsSome_iff.mpr ⟨x, hr, hx⟩

/-- The sum of `X` over every task. -/
def total (X : Fin n → Nat) : Nat := ((List.finRange n).map X).sum

/-- A task's own jobs start in the order of their index. -/
def OwnInOrder (r : CoreRun n) (i : Fin n) : Prop :=
  ∀ (x y : Job n) t, r.runs t = some x → ¬ r.started x t → r.pending y t →
    x.task = i → y.task = i → ¬ y.index < x.index

/-- The same before the instant `T` only. -/
def OwnInOrderBefore (r : CoreRun n) (i : Fin n) (T : Nat) : Prop :=
  ∀ (x y : Job n) t, t < T → r.runs t = some x → ¬ r.started x t → r.pending y t →
    x.task = i → y.task = i → ¬ y.index < x.index

theorem OwnInOrder.before {i : Fin n} (h : OwnInOrder r i) (T : Nat) : OwnInOrderBefore r i T :=
  fun x y t _ => h x y t

/-- A job of task `m` behind `j` that had not started at `a` runs. -/
noncomputable def lateBehind (c : Core n) (r : CoreRun n) (j : Job n) (a : Nat) (m : Fin n) :
    Nat → Bool :=
  runsSome r fun y => Behind c j y ∧ ¬ r.started y a ∧ y.task = m

/-- **What replaces rank order** for task `i`, with `X` the dispatch rule's
count for a busy interval no longer than `L`, before the instant `T`. A bound
for a job due by `T` needs it no later (`finish`), which is what lets one
task's bound rest on another's earlier ones. -/
structure Order (c : Core n) (r : CoreRun n) (i : Fin n) (L : Nat) (X : Fin n → Nat) (T : Nat) :
    Prop where
  own : OwnInOrderBefore r i T
  behind : ∀ (j : Job n) a b, j.task = i → Busy c r j a b → b ≤ a + L → b ≤ T →
    ∀ m, cnt (lateBehind c r j a m) a (b - a) ≤ X m


/-- **Rank order is a dispatch rule with nothing behind**: under
`InRankOrder`, a task's jobs start in order and no job behind one of them
starts inside its busy interval, so `X` is 0. -/
theorem order_of_rank (h : ObeysCut c r U) {i : Fin n} {L T : Nat}
    (ho : InRankOrderBefore c r (c.task i).level T) : Order c r i L (fun _ => 0) T := by
  refine ⟨fun x y t htT hr hns hp hx hy hlt => ?_, fun j a b hj hb _ hbT m => ?_⟩
  · refine ho x y t htT hr hns hp (by rw [hx]) (by rw [hy]) ?_
    unfold ahead
    dsimp only
    rw [hx, hy]
    exact Or.inr ⟨rfl, Or.inr ⟨rfl, hlt⟩⟩
  · subst hj
    refine Nat.le_of_eq (cnt_none _ fun e he => Bool.eq_false_iff.mpr fun hl => ?_)
    obtain ⟨y, hr, hy, hns, _⟩ := runsSome_iff.mp hl
    exact hns (hb.behind_started h ho hbT (Nat.le_add_right a e) (by omega) hr hy)

theorem total_zero : total (fun _ : Fin n => 0) = 0 := by
  unfold total
  induction (List.finRange n) with
  | nil => rfl
  | cons x l ih => simp [ih]

/-- What runs behind `j` in a busy interval takes at most the blocking and the
dispatch rule's count. -/
theorem behind_count (h : ObeysCut c r U) {j : Job n} {L T : Nat} {X : Fin n → Nat}
    (ho : Order c r j.task L X T)
    {a b B Δ : Nat} (hb : Busy c r j a b) (hbL : b ≤ a + L) (hbT : b ≤ T) (hΔ : a + Δ ≤ b)
    (hB : Blocking c j.task B) {p : Nat → Bool}
    (hp : ∀ e < Δ, p (a + e) = true → ∃ l, r.runs (a + e) = some l ∧ Behind c j l) :
    cnt p a Δ ≤ B + total X := by
  let early : Nat → Bool := runsSome r fun y => Behind c j y ∧ r.started y a
  let late : Nat → Bool := runsSome r fun y => Behind c j y ∧ ¬ r.started y a
  have hsplit : cnt p a Δ ≤ cnt (fun t => early t || late t) a Δ := cnt_mono Δ fun e he hpe => by
    obtain ⟨l, hr, hl⟩ := hp e he hpe
    by_cases hs : r.started l a
    · have : early (a + e) = true := runsSome_of hr ⟨hl, hs⟩
      simp [this]
    · have : late (a + e) = true := runsSome_of hr ⟨hl, hs⟩
      simp [this]
  have hor := cnt_or early late a Δ
  have hearly : cnt early a Δ ≤ B := by
    cases hc : c.inherit with
    | true =>
      -- one job per task, each its task's share (rlm #124)
      have hcover := cnt_cover (List.finRange n)
        (fun m => runsSome r fun y => Behind c j y ∧ r.started y a ∧ y.task = m)
        (p := early) (a := a) Δ fun e _ he => by
          obtain ⟨y, hr, hy, hs⟩ := runsSome_iff.mp he
          exact ⟨y.task, List.mem_finRange _, runsSome_of hr ⟨hy, hs, rfl⟩⟩
      refine Nat.le_trans hcover (Nat.le_trans ?_ (hB.2.2 hc))
      unfold sumOver
      refine sum_le _ fun m => ?_
      by_cases hex : ∃ e, e < Δ ∧
          (runsSome r fun y => Behind c j y ∧ r.started y a ∧ y.task = m) (a + e) = true
      · obtain ⟨e, he, hpe⟩ := hex
        obtain ⟨l, hr, hl, hs, hm⟩ := runsSome_iff.mp hpe
        have hsame : cnt (runsSome r fun y => Behind c j y ∧ r.started y a ∧ y.task = m) a Δ ≤
            cnt (isRun r l) a Δ := cnt_mono Δ fun e' he' hpe' => by
          obtain ⟨l', hr', _, hs', hm'⟩ := runsSome_iff.mp hpe'
          have := hb.one_early_of_task h (Nat.le_add_right a e) (Nat.le_add_right a e') hr hr'
            (hm.trans hm'.symm) hs hs'
          simp [isRun, hr', this]
        have hbt : behindTask c j.task m = true := by
          unfold behindTask
          unfold Behind at hl
          rw [← hm]
          simpa using hl
        rw [ite_eq_left hbt]
        have hsh := hb.early_behind_share h hΔ hl hs
        rw [hm] at hsh
        exact Nat.le_trans hsame hsh
      · rw [cnt_none Δ fun e he => by
          cases hpe : (runsSome r fun y => Behind c j y ∧ r.started y a ∧ y.task = m) (a + e) with
          | false => rfl
          | true => exact absurd ⟨e, he, hpe⟩ hex]
        exact Nat.zero_le _
    | false =>
    by_cases hex : ∃ e, e < Δ ∧ early (a + e) = true
    · obtain ⟨e, he, hpe⟩ := hex
      obtain ⟨l, hr, hl, hs⟩ := runsSome_iff.mp hpe
      have hsame : cnt early a Δ ≤ cnt (isRun r l) a Δ := cnt_mono Δ fun e' he' hpe' => by
        obtain ⟨l', hr', hl', hs'⟩ := runsSome_iff.mp hpe'
        have := hb.one_early_behind h hc (Nat.le_add_right a e) (by omega) (Nat.le_add_right a e')
          (by omega) hr hr' hl hl' hs hs'
        simp [isRun, hr', this]
      exact Nat.le_trans hsame (hb.early_behind_count h hΔ hl hs hB)
    · rw [cnt_none Δ fun e he => by
        cases hpe : early (a + e) with
        | false => rfl
        | true => exact absurd ⟨e, he, hpe⟩ hex]
      exact Nat.zero_le _
  have hlate : cnt late a Δ ≤ total X := by
    have hcover := cnt_cover (List.finRange n) (fun m => lateBehind c r j a m) (p := late) (a := a) Δ
      fun e _ he => by
        obtain ⟨y, hr, hy, hs⟩ := runsSome_iff.mp he
        exact ⟨y.task, List.mem_finRange _, runsSome_of hr ⟨hy, hs, rfl⟩⟩
    refine Nat.le_trans hcover (sum_le _ fun m => ?_)
    exact Nat.le_trans (cnt_prefix _ a (by omega)) (ho.behind j a b rfl hb hbL hbT m)
  omega

/-- **A busy interval ends by `L`**, when `L` covers the blocking, the
dispatch rule's count and all that competing tasks release in it. -/
theorem quiet_by (h : ObeysCut c r U) {j : Job n} (hU : (c.task j.task).level ≤ U)
    {X : Fin n → Nat} {a B L T : Nat}
    (ho : Order c r j.task L X T) (hT : a + L ≤ T)
    (hB : Blocking c j.task B)
    (hL : B + total X + sumOver n (competes c j.task) (fun m => demand c m L) ≤ L)
    (hb : Busy c r j a (a + L)) : Quiet c r j (a + L) := by
  apply Classical.byContradiction
  intro hnq
  obtain ⟨x, hx⟩ := Classical.not_forall.mp hnq
  obtain ⟨hcomp, hx⟩ := Classical.not_imp.mp hx
  obtain ⟨hrel, hnc⟩ := Classical.not_imp.mp hx
  have hsince : a ≤ r.release x.task x.index := Nat.not_lt.mp fun hlt =>
    hnc (completed_mono (Nat.le_add_right a L) (hb.quiet x hcomp hlt))
  have hall := cnt_all (p := fun _ => true) (a := a) L fun _ _ => rfl
  have hsplit := cnt_mono (p := fun _ => true)
    (q := fun t => runsSome r (Behind c j) t || runsSome r (fun y => ¬ Behind c j y) t)
    (a := a) L fun e he _ => by
      obtain ⟨y, _, _, hy⟩ := hb.waiting h (Nat.le_add_right a e) (Nat.add_lt_add_left he a)
      cases hr : r.runs (a + e) with
      | none => exact absurd hr (h.never_idle y _ hy)
      | some z =>
        by_cases hz : Behind c j z
        · rw [runsSome_of hr hz, Bool.true_or]
        · rw [runsSome_of (P := fun y => ¬ Behind c j y) hr hz, Bool.or_true]
  have hor := cnt_or (fun t => runsSome r (Behind c j) t)
    (fun t => runsSome r (fun y => ¬ Behind c j y) t) a L
  have hbehind := behind_count h ho hb (Nat.le_refl _) hT (Nat.le_refl _) hB
    (p := fun t => runsSome r (Behind c j) t) fun e _ he => runsSome_iff.mp he
  have hcover := cnt_cover (List.finRange n)
    (fun m t => runsSome r (fun y => ¬ Behind c j y ∧ y.task = m) t)
    (p := fun t => runsSome r (fun y => ¬ Behind c j y) t) (a := a) L fun e _ he => by
      obtain ⟨y, hr, hy⟩ := runsSome_iff.mp he
      exact ⟨y.task, List.mem_finRange _, runsSome_of hr ⟨hy, rfl⟩⟩
  have hindex : ∀ {e : Nat} {y : Job n}, e < L → r.runs (a + e) = some y → ¬ Behind c j y →
      y.index < a + L ∧ releasedIn r y.task a L y.index = true := fun {e y} he hr hy => by
    have h₁ := hb.released_since h (Nat.le_add_right a e) hr hy
    have h₂ := (h.only_pending y _ hr).1
    have h₃ := index_le_release h y.task
      (Nat.le_trans (level_le_of_competing hy) hU) y.index
    exact ⟨by omega, decide_eq_true ⟨h₁, by omega⟩⟩
  have htask : ∀ m, _ := fun m => task_count h m (releasedIn r m a L) (a + L)
    (p := fun t => runsSome r (fun y => ¬ Behind c j y ∧ y.task = m) t) (a := a) (Δ := L)
    fun e he hpe => by
      obtain ⟨y, hr, hy, rfl⟩ := runsSome_iff.mp hpe
      exact ⟨y.index, (hindex he hr hy).1, (hindex he hr hy).2, hr⟩
  have hle : ∀ m, cnt (fun t => runsSome r (fun y => ¬ Behind c j y ∧ y.task = m) t) a L ≤
      if competes c j.task m then demand c m L else 0 := fun m => by
    cases hm : competes c j.task m with
    | true =>
      exact Nat.le_trans (htask m).1
        (released_count h m (Nat.le_trans (level_le_of_competes hm) hU) a L _)
    | false =>
      refine Nat.le_of_eq (cnt_none L fun e _ => Bool.eq_false_iff.mpr fun hrun => ?_)
      obtain ⟨y, _, hy, rfl⟩ := runsSome_iff.mp hrun
      rw [competes_of_competing hy] at hm
      exact absurd hm (by decide)
  have hstrict : cnt (fun t => runsSome r (fun y => ¬ Behind c j y ∧ y.task = x.task) t) a L <
      if competes c j.task x.task then demand c x.task L else 0 := by
    rw [competes_of_competing hcomp]
    refine Nat.lt_of_lt_of_le ((htask x.task).2 ⟨x.index, ?_, decide_eq_true ⟨hsince, hrel⟩, ?_⟩)
      (released_count h x.task (Nat.le_trans (level_le_of_competing hcomp) hU) a L _)
    · have := index_le_release h x.task (Nat.le_trans (level_le_of_competing hcomp) hU) x.index
      omega
    · have h₁ := cnt_isRun_le_service (r := r) x a L
      have h₂ := h.cost_le x
      have h₃ : ¬ r.cost x ≤ r.schedule.service x (a + L) := hnc
      show cnt (isRun r x) a L < _
      omega
  have hsum := sum_step _ _ _ hle (List.mem_finRange x.task) hstrict
  unfold sumOver at hL
  dsimp only at hL
  omega

/-- The last instant up to `m` at which `P` holds. -/
theorem last_upto {P : Nat → Prop} (h0 : P 0) (m : Nat) :
    ∃ a ≤ m, P a ∧ ∀ t, a < t → t ≤ m → ¬ P t := by
  induction m with
  | zero => exact ⟨0, Nat.le_refl _, h0, fun t h₁ h₂ => by omega⟩
  | succ m ih =>
    by_cases hP : P (m + 1)
    · exact ⟨m + 1, Nat.le_refl _, hP, fun t h₁ h₂ => by omega⟩
    · obtain ⟨a, ha, hPa, hno⟩ := ih
      refine ⟨a, Nat.le_succ_of_le ha, hPa, fun t h₁ h₂ => ?_⟩
      by_cases ht : t = m + 1
      · exact ht ▸ hP
      · exact hno t h₁ (by omega)

/-- The first instant from `a + 1` to `a + L` at which `P` holds, if none
before `a + L` means that it holds there. -/
theorem first_within {P : Nat → Prop} {a : Nat} : ∀ (L : Nat), 0 < L →
    ((∀ t, a < t → t < a + L → ¬ P t) → P (a + L)) →
    ∃ b, a < b ∧ b ≤ a + L ∧ P b ∧ ∀ t, a < t → t < b → ¬ P t := by
  intro L hL hlast
  by_cases hnone : ∀ t, a < t → t < a + L → ¬ P t
  · exact ⟨a + L, by omega, Nat.le_refl _, hlast hnone, hnone⟩
  · obtain ⟨t, ht⟩ := Classical.not_forall.mp hnone
    obtain ⟨h₁, h₂, hP⟩ : a < t ∧ t < a + L ∧ P t := by
      obtain ⟨h₁, h'⟩ := Classical.not_imp.mp ht
      obtain ⟨h₂, h₃⟩ := Classical.not_imp.mp h'
      exact ⟨h₁, h₂, Classical.not_not.mp h₃⟩
    clear hnone ht hlast
    -- the least such `t`
    induction t using Nat.strongRecOn with
    | ind t ih =>
      by_cases hl : ∃ u, a < u ∧ u < t ∧ P u
      · obtain ⟨u, h₄, h₅, h₆⟩ := hl
        exact ih u h₅ h₄ (by omega) h₆
      · exact ⟨t, h₁, Nat.le_of_lt h₂, hP, fun u h₄ h₅ h₆ => hl ⟨u, h₄, h₅, h₆⟩⟩

end RlmProofs.Rta
