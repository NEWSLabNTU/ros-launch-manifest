import RlmProofs.Rta.Demand

/-!
# The response-time bound of nano-ros's analysis

`rta::busy_period_jobs` computes, for a callback `i`, the length `L` of the
longest busy period and, for each job `q` of it, a start `s q` and a finish
`f q`. `Solves` states the inequalities those numbers meet. A checker tests
them; how they were found does not matter.

`finish` then gives, for every job of a run that obeys the scheduler's rules,
its place `q` in a busy period and its end. Two bounds follow:
* `response_from_release`: from the actual release. A path's `max_latency` is
  judged from there, and chains add the jitter of a timer themselves.
* `response_from_nominal`: from the nominal release, the bound nano-ros
  reports: the largest `f q + J - q * T`.

Every result here assumes that **the executor schedules by rules 1 to 6** of
`Levels.lean` (`Obeys`), and the other premises named there. Inside the task's
own level the general bounds (`*_shared`) ask only for `Order`: its own jobs
in order, and a count `X` of what starts behind it, which `SolvesShared` adds
beside the blocking. With `InRankOrder` that count is 0 (`order_of_rank`),
which gives `response_from_release` and `response_from_nominal`.

`Order` is asked only before an instant `T`, and the bound of a job due by `T`
needs it no later (`finish`): nothing of the run after the job's own bound is
read. That is what lets one task's bound rest on the bounds of others due
earlier (`Bursts.lean`).
-/

namespace RlmProofs.Rta

variable {n : Nat} {c : Core n} {r : CoreRun n} {U : Nat}

/-- What `L`, `s` and `f` have to meet for task `i`, with blocking `B`. -/
structure Solves (c : Core n) (i : Fin n) (B L : Nat) (s f : Nat → Nat) : Prop where
  /-- `B` covers every task that may block. -/
  blocking : Blocking c i B
  length_pos : 0 < L
  /-- The busy period. -/
  length : B + sumOver n (competes c i) (fun m => demand c m L) ≤ L
  /-- The start of job `q`: everything ahead of it, released up to and at `s q`. -/
  start : ∀ q < eta (c.task i).period (c.task i).jitter L,
    B + q * (c.task i).cost + sumOver n (before c i) (fun m => demand c m (s q + 1)) ≤ s q
  /-- Its finish: once it runs, only what preempts it, released after `s q`. -/
  finish : ∀ q < eta (c.task i).period (c.task i).jitter L,
    s q + (c.task i).cost +
      sumOver n (preempts c i) (fun m => demand c m (f q) - demand c m (s q + 1)) ≤ f q

/-- What `L`, `s` and `f` have to meet for task `i`, with blocking `B` and the dispatch
rule's count `X`. -/
structure SolvesShared (c : Core n) (i : Fin n) (B : Nat) (X : Fin n → Nat) (L : Nat) (s f : Nat → Nat) :
    Prop where
  /-- `B` covers every task that may block. -/
  blocking : Blocking c i B
  length_pos : 0 < L
  /-- The busy period. -/
  length : B + total X + sumOver n (competes c i) (fun m => demand c m L) ≤ L
  /-- The start of job `q`: everything ahead of it, released up to and at `s q`. -/
  start : ∀ q < eta (c.task i).period (c.task i).jitter L,
    B + total X + q * (c.task i).cost + sumOver n (before c i) (fun m => demand c m (s q + 1)) ≤ s q
  /-- Its finish: once it runs, only what preempts it, released after `s q`. -/
  finish : ∀ q < eta (c.task i).period (c.task i).jitter L,
    s q + (c.task i).cost +
      sumOver n (preempts c i) (fun m => demand c m (f q) - demand c m (s q + 1)) ≤ f q

/-- Today's conditions are the general ones with nothing behind. -/
theorem Solves.shared {i : Fin n} {B L : Nat} {s f : Nat → Nat} (hs : Solves c i B L s f) :
    SolvesShared c i B (fun _ => 0) L s f where
  blocking := hs.blocking
  length_pos := hs.length_pos
  length := by rw [total_zero, Nat.add_zero]; exact hs.length
  start q hq := by rw [total_zero, Nat.add_zero]; exact hs.start q hq
  finish := hs.finish

/-- What `L`, `s` and `f` have to meet for task `i` to have had `p` units of
service by `f q` (rlm #129): `SolvesShared`, with `p` in place of the task's
cost in the finish only. Every earlier job of the task still counts at the
task's full cost in the start. -/
structure SolvesUpTo (c : Core n) (i : Fin n) (B : Nat) (X : Fin n → Nat) (L : Nat) (s f : Nat → Nat)
    (p : Nat) : Prop where
  blocking : Blocking c i B
  length_pos : 0 < L
  length : B + total X + sumOver n (competes c i) (fun m => demand c m L) ≤ L
  start : ∀ q < eta (c.task i).period (c.task i).jitter L,
    B + total X + q * (c.task i).cost + sumOver n (before c i) (fun m => demand c m (s q + 1)) ≤ s q
  finish : ∀ q < eta (c.task i).period (c.task i).jitter L,
    s q + p + sumOver n (preempts c i) (fun m => demand c m (f q) - demand c m (s q + 1)) ≤ f q

/-- `SolvesShared` is `SolvesUpTo` with the task's own cost. -/
theorem SolvesShared.upTo {i : Fin n} {B : Nat} {X : Fin n → Nat} {L : Nat} {s f : Nat → Nat}
    (hs : SolvesShared c i B X L s f) : SolvesUpTo c i B X L s f (c.task i).cost :=
  ⟨hs.blocking, hs.length_pos, hs.length, hs.start, hs.finish⟩

/-! ## The run as the abstract theorem sees it -/

section Abstract

open Classical in
/-- 1 while a competing job other than `j` is left over from before `t`. -/
noncomputable def leftover (c : Core n) (r : CoreRun n) (j : Job n) (t : Nat) : Nat :=
  if ∃ p, p ≠ j ∧ ¬ Behind c j p ∧ r.release p.task p.index < t ∧ ¬ r.schedule.completed_by p t
  then 1 else 0

/-- `j` is delayed whenever it does not have the CPU. -/
def delayed (r : CoreRun n) (j : Job n) (t : Nat) : Bool := !(r.schedule.served j t)

/-- The delay so far, plus one while more is to come. The abstract theorem
uses the interfering workload only to tell quiet instants, so its size does
not matter. -/
noncomputable def workload (c : Core n) (r : CoreRun n) (j : Job n) (t : Nat) : Nat :=
  countTo (delayed r j) t + leftover c r j t

noncomputable def delays (c : Core n) (r : CoreRun n) : Delays (Job n) where
  interference := delayed r
  interfering_workload j t := workload c r j (t + 1) - workload c r j t

theorem workload_step (j : Job n) (t : Nat) :
    workload c r j t ≤ workload c r j (t + 1) := by
  unfold workload
  have hs : countTo (delayed r j) (t + 1) = countTo (delayed r j) t + (delayed r j t).toNat := rfl
  rw [hs]
  by_cases hd : delayed r j t = true
  · have : leftover c r j t ≤ 1 := by
      unfold leftover
      split <;> omega
    rw [hd, Bool.toNat_true]
    omega
  · -- `j` runs, so nothing that is left over gets done
    have hr : r.runs t = some j := by simpa [delayed, CoreRun.schedule] using hd
    have : leftover c r j t ≤ leftover c r j (t + 1) := by
      unfold leftover
      split
      · next hex =>
        obtain ⟨p, hne, hp, hrel, hnc⟩ := hex
        have hsame : r.schedule.service p (t + 1) = r.schedule.service p t := by
          rw [service_succ, hr, ite_eq_right (fun he => hne (Option.some.inj he).symm)]
          rfl
        rw [ite_eq_left ⟨p, hne, hp, Nat.lt_succ_of_lt hrel, fun hc => hnc (by
          unfold Schedule.completed_by at hc ⊢
          rwa [hsame] at hc)⟩]
        exact Nat.le_refl _
      · exact Nat.zero_le _
    omega

theorem sum_workload (j : Job n) (t : Nat) :
    sumTo ((delays c r).interfering_workload j) t = workload c r j t := by
  induction t with
  | zero => simp [sumTo, workload, countTo, leftover]
  | succ t ih =>
    have := workload_step (c := c) (r := r) j t
    simp only [sumTo, ih]
    simp only [delays]
    omega

theorem quiet_iff (j : Job n) (t : Nat) :
    quiet_time r.schedule (delays c r) j t ↔ Quiet c r j t := by
  unfold quiet_time
  rw [sum_workload]
  constructor
  · rintro ⟨h₁, h₂⟩ p hp hrel
    apply Classical.byContradiction
    intro hnc
    by_cases he : p = j
    · exact h₂ ⟨he ▸ hrel, he ▸ hnc⟩
    · have : leftover c r j t = 1 := by
        unfold leftover
        exact ite_eq_left ⟨p, he, hp, hrel, hnc⟩
      have h₃ : countTo (delayed r j) t = workload c r j t := h₁
      unfold workload at h₃
      omega
  · intro hq
    refine ⟨?_, fun ⟨h₁, h₂⟩ => h₂ (hq j (not_behind_self j) h₁)⟩
    have : leftover c r j t = 0 := by
      unfold leftover
      exact ite_eq_right fun ⟨p, _, hp, hrel, hnc⟩ => hnc (hq p hp hrel)
    show countTo (delayed r j) t = workload c r j t
    unfold workload
    omega

theorem work_conserving_run : work_conserving r.schedule (delays c r) fun _ => True := by
  intro j _ _ t _ _ _ _ _
  simp [delays, delayed]

end Abstract

/-! ## What delays a job -/

/-- Its task's jobs released from `a` on, before `j` in order. -/
def earlierOwn (r : CoreRun n) (j : Job n) (a k : Nat) : Bool :=
  decide (a ≤ r.release j.task k ∧ k < j.index)

/-- An earlier job of a task is ahead of `j`, and stays so: while `j` waits or
runs, no later one of its task runs. -/
theorem own_is_earlier {T : Nat} (h : ObeysCut c r U) {j x : Job n} (ho : OwnInOrderBefore r j.task T)
    {t : Nat} (htT : t < T) (hr : r.runs t = some x) (hne : x ≠ j)
    (htask : x.task = j.task) (hnd : ¬ r.schedule.completed_by j t) : x.index < j.index := by
  apply Classical.byContradiction
  intro hge
  have hlt : j.index < x.index := by
    rcases Nat.lt_or_eq_of_le (Nat.not_lt.mp hge) with h₁ | h₁
    · exact h₁
    · exact absurd (by cases x; cases j; simp_all) hne
  have hrel : r.release j.task j.index ≤ r.release x.task x.index := by
    rw [htask]
    exact release_mono h j.task (Nat.le_of_lt hlt)
  have hpend : r.pending j t := ⟨Nat.le_trans hrel (h.only_pending x t hr).1, hnd⟩
  -- `x` had not started before `j`: it would have started while `j` waits, or
  -- before `j`'s release, which is no later than its own
  by_cases hs : r.started x t
  · obtain ⟨u, _, hut, hu, hnu⟩ := first_service (a := 0) (Nat.lt_irrefl _) hs
    exact ho x j u (by omega) hu hnu ⟨Nat.le_trans hrel (h.only_pending x u hu).1,
      fun hc => hnd (completed_mono (Nat.le_of_lt hut) hc)⟩ htask rfl hlt
  · exact ho x j t htT hr hs hpend htask rfl hlt

theorem before_of_competing {j x : Job n} (h : ¬ Behind c j x) (hne : x.task ≠ j.task) :
    before c j.task x.task = true := by
  have := competes_of_competing h
  simpa [competes, hne] using this

/-- **What delays `j`** in the first `Δ` of its busy interval, while it is not
done: at most one job behind it that had started, what starts behind it, `q` earlier jobs of its own task, and what
the tasks `before` it can run, `W m` each. -/
theorem delay_bound (h : ObeysCut c r U) {j : Job n} {L T : Nat} {X : Fin n → Nat}
    (ho : Order c r j.task L X T)
    {a b B Δ : Nat} (hb : Busy c r j a b) (hbL : b ≤ a + L) (hbT : b ≤ T)
    (hΔ : a + Δ ≤ b)
    (hnd : ¬ r.schedule.completed_by j (a + Δ))
    (hB : Blocking c j.task B) {W : Fin n → Nat}
    (hW : ∀ m, before c j.task m = true →
      cnt (runsSome r fun y => ¬ Behind c j y ∧ y.task = m) a Δ ≤ W m) :
    cnt (delayed r j) a Δ ≤
      B + total X + countTo (earlierOwn r j a) j.index * (c.task j.task).cost + sumOver n (before c j.task) W := by
  have hnd' : ∀ e < Δ, ¬ r.schedule.completed_by j (a + e) := fun e he hc =>
    hnd (completed_mono (by omega) hc)
  let own : Nat → Bool := runsSome r fun y => y ≠ j ∧ ¬ Behind c j y ∧ y.task = j.task
  let others : Nat → Bool := runsSome r fun y => ¬ Behind c j y ∧ y.task ≠ j.task
  have hsplit : cnt (delayed r j) a Δ ≤
      cnt (fun t => runsSome r (Behind c j) t || (own t || others t)) a Δ := by
    refine cnt_mono Δ fun e he hd => ?_
    obtain ⟨y, _, _, hy⟩ := hb.waiting h (Nat.le_add_right a e) (by omega)
    cases hr : r.runs (a + e) with
    | none => exact absurd hr (h.never_idle y _ hy)
    | some z =>
      have hne : z ≠ j := by
        rintro rfl
        simp [delayed, CoreRun.schedule, hr] at hd
      by_cases hz : Behind c j z
      · simp [runsSome_of hr hz]
      · by_cases ht : z.task = j.task
        · have : own (a + e) = true := runsSome_of hr ⟨hne, hz, ht⟩
          simp [this]
        · have : others (a + e) = true := runsSome_of hr ⟨hz, ht⟩
          simp [this]
  have hor₁ := cnt_or (runsSome r (Behind c j)) (fun t => own t || others t) a Δ
  have hor₂ := cnt_or own others a Δ
  have hbehind := behind_count h ho hb hbL hbT hΔ hB (p := runsSome r (Behind c j))
    fun e _ he => runsSome_iff.mp he
  have hown := (task_count h j.task (earlierOwn r j a) j.index (p := own) (a := a) (Δ := Δ)
    fun e he hpe => by
      obtain ⟨y, hr, hne, hy, ht⟩ := runsSome_iff.mp hpe
      have hlt := own_is_earlier h ho.own (by omega) hr hne ht (hnd' e he)
      have hsince := hb.released_since h (Nat.le_add_right a e) hr hy
      refine ⟨y.index, hlt, decide_eq_true ⟨ht ▸ hsince, hlt⟩, ?_⟩
      rw [← ht]
      exact hr).1
  have hcover := cnt_cover (List.finRange n)
    (fun m t => before c j.task m && runsSome r (fun y => ¬ Behind c j y ∧ y.task = m) t)
    (p := others) (a := a) Δ fun e _ he => by
      obtain ⟨y, hr, hy, ht⟩ := runsSome_iff.mp he
      refine ⟨y.task, List.mem_finRange _, ?_⟩
      rw [before_of_competing hy ht, Bool.true_and]
      exact runsSome_of hr ⟨hy, rfl⟩
  have hothers : cnt others a Δ ≤ sumOver n (before c j.task) W := by
    refine Nat.le_trans hcover (sum_le _ fun m => ?_)
    cases hm : before c j.task m with
    | false => simp [cnt_none]
    | true => simpa using hW m hm
  omega

/-- What a task runs in a window is what it releases there. -/
theorem runs_le_demand (h : ObeysCut c r U) {j : Job n} {a b Δ E : Nat} (hb : Busy c r j a b) (m : Fin n)
    (hm : (c.task m).level ≤ U)
    (hE : ∀ e < Δ, ∀ y : Job n, r.runs (a + e) = some y → y.task = m → e < E) :
    cnt (runsSome r fun y => ¬ Behind c j y ∧ y.task = m) a Δ ≤ demand c m E := by
  refine Nat.le_trans (task_count h m (releasedIn r m a E) (a + E) fun e he hpe => ?_).1
    (released_count h m hm a E _)
  obtain ⟨y, hr, hy, rfl⟩ := runsSome_iff.mp hpe
  have h₁ := hb.released_since h (Nat.le_add_right a e) hr hy
  have h₂ := (h.only_pending y _ hr).1
  have h₃ := index_le_release h y.task hm y.index
  have h₄ := hE e he y hr rfl
  exact ⟨y.index, by omega, decide_eq_true ⟨h₁, by omega⟩, hr⟩

theorem before_of_preempts {i m : Fin n} (h : preempts c i m = true) : before c i m = true := by
  have h := of_decide_eq_true h
  have := c.threshold_le i
  exact decide_eq_true ⟨h.1, Or.inl (by omega)⟩

/-- A task `before` `i` is of `i`'s level or a more urgent one. -/
theorem level_le_of_before {i m : Fin n} (h : before c i m = true) :
    (c.task m).level ≤ (c.task i).level := by
  have h := of_decide_eq_true h
  omega

/-- The earlier jobs of its task released since `a` are the last `q` before
it, and `a + q * T` is at most `J` after its nominal release. -/
theorem own_count (h : ObeysCut c r U) {j : Job n} (hU : (c.task j.task).level ≤ U) {a : Nat}
    (hj : a ≤ r.release j.task j.index) :
    a + countTo (earlierOwn r j a) j.index * (c.task j.task).period ≤
      r.nominal j.task j.index + (c.task j.task).jitter := by
  -- by the first index released at `a` or later
  obtain ⟨k₀, hk₀, hrel, hfirst⟩ : ∃ k₀ ≤ j.index, a ≤ r.release j.task k₀ ∧
      ∀ k < k₀, ¬ a ≤ r.release j.task k := by
    have : ∀ m, a ≤ r.release j.task m → ∃ k₀ ≤ m, a ≤ r.release j.task k₀ ∧
        ∀ k < k₀, ¬ a ≤ r.release j.task k := by
      intro m
      induction m using Nat.strongRecOn with
      | ind m ih =>
        intro hm
        by_cases hex : ∃ k, k < m ∧ a ≤ r.release j.task k
        · obtain ⟨k, h₁, h₂⟩ := hex
          obtain ⟨k₀, h₃, h₄⟩ := ih k h₁ h₂
          exact ⟨k₀, by omega, h₄⟩
        · exact ⟨m, Nat.le_refl _, hm, fun k h₁ h₂ => hex ⟨k, h₁, h₂⟩⟩
    exact this _ hj
  have hcount : countTo (earlierOwn r j a) j.index ≤ j.index - k₀ := by
    refine countTo_le_span (fun k k' hk hk' => ?_) _
    have h₁ := of_decide_eq_true hk
    have h₂ := of_decide_eq_true hk'
    have : ¬ k < k₀ := fun hl => hfirst k hl h₁.1
    omega
  have h₁ := (h.releases j.task hU).nominal_apart k₀ (j.index - k₀)
  have h₂ := (h.releases j.task hU).late_by k₀
  have h₃ := Nat.mul_le_mul_right (c.task j.task).period hcount
  rw [Nat.add_sub_cancel' hk₀] at h₁
  omega

/-! ## The bound -/

/-- **Every job's progress** (rlm #129): it is the job `q` of a busy period
that starts at `a`, and by `a + f q` it is done or has had `p` units of
service, where `f q` is a finish for `p`. `finish` is the case `p = cost`.
Assumes `Obeys` and `Order` before `T`, where `T` is no earlier than the job's
release and than `a + f q`: so the run after the bound is never read, and a
bound may rest on others due earlier. -/
theorem finish_upto (h : ObeysCut c r U) {j : Job n} (hU : (c.task j.task).level ≤ U)
    {X : Fin n → Nat} {B L T : Nat}
    (ho : Order c r j.task L X T) {s f : Nat → Nat}
    {p : Nat} (hs : SolvesUpTo c j.task B X L s f p) (hpos : 0 < r.cost j)
    (hrT : r.release j.task j.index ≤ T)
    (hfT : ∀ a q, a ≤ r.release j.task j.index →
      q < eta (c.task j.task).period (c.task j.task).jitter L →
      a + q * (c.task j.task).period ≤ r.nominal j.task j.index + (c.task j.task).jitter →
      a + f q ≤ T) :
    ∃ a, ∃ q < eta (c.task j.task).period (c.task j.task).jitter L,
      a ≤ r.release j.task j.index ∧
      a + q * (c.task j.task).period ≤ r.nominal j.task j.index + (c.task j.task).jitter ∧
      (r.schedule.completed_by j (a + f q) ∨ p ≤ r.schedule.service j (a + f q)) := by
  obtain ⟨a, ha, hqa, hlast⟩ := last_upto (P := Quiet c r j) (quiet_zero j) (r.release j.task j.index)
  have hbeg : ∃ p, ¬ Behind c j p ∧ r.release p.task p.index = a ∧ 0 < r.cost p := by
    rcases Nat.lt_or_eq_of_le ha with hlt | heq
    · obtain ⟨p, hp⟩ := Classical.not_forall.mp (hlast (a + 1) (Nat.lt_succ_self _) hlt)
      obtain ⟨hcomp, hp⟩ := Classical.not_imp.mp hp
      obtain ⟨hrel, hnc⟩ := Classical.not_imp.mp hp
      have hsince : a ≤ r.release p.task p.index := Nat.not_lt.mp fun hl =>
        hnc (completed_mono (Nat.le_succ a) (hqa p hcomp hl))
      refine ⟨p, hcomp, by omega, Nat.pos_of_ne_zero fun h0 => hnc ?_⟩
      show r.cost p ≤ _
      rw [h0]
      exact Nat.zero_le _
    · exact ⟨j, not_behind_self j, heq.symm, hpos⟩
  have busy_of : ∀ b, (∀ t, a < t → t < b → ¬ Quiet c r j t) → Busy c r j a b :=
    fun _ hin => ⟨hqa, hin, fun _ => hbeg⟩
  have hL0 := hs.length_pos
  -- It is released within `L` of `a`: else the interval is quiet by `a + L`,
  -- before its release, and `a` was not the last quiet instant.
  have hrel : r.release j.task j.index < a + L := Nat.not_le.mp fun hle => by
    have hq := quiet_by h hU ho (by omega) hs.blocking hs.length
      (busy_of (a + L) fun t h₁ h₂ => hlast t h₁ (by omega))
    exact hlast (a + L) (by omega) hle hq
  have hown := own_count h hU ha
  have hnom := (h.releases j.task hU).not_early j.index
  have hq : countTo (earlierOwn r j a) j.index < eta (c.task j.task).period (c.task j.task).jitter L :=
    le_eta (c.period_pos _) (by omega)
  refine ⟨a, countTo (earlierOwn r j a) j.index, hq, ha, hown, ?_⟩
  have hstart := hs.start _ hq
  have hfinish := hs.finish _ hq
  have hfT' := hfT a _ ha hq hown
  generalize hqq : countTo (earlierOwn r j a) j.index = q at *
  -- A quiet instant by `a + f q` comes after its release, so it is done.
  by_cases hquiet : ∃ t, a < t ∧ t ≤ a + f q ∧ Quiet c r j t
  · obtain ⟨t, h₁, h₂, h₃⟩ := hquiet
    have hlt : r.release j.task j.index < t := Nat.not_le.mp fun hle => hlast t h₁ hle h₃
    exact Or.inl (completed_mono h₂ (h₃ j (not_behind_self j) hlt))
  have hnone : ∀ t, a < t → t ≤ a + f q → ¬ Quiet c r j t := fun t h₁ h₂ h₃ =>
    hquiet ⟨t, h₁, h₂, h₃⟩
  -- None, so `f q < L`: else the interval is quiet by `a + L`.
  have hfL : f q < L := Nat.not_le.mp fun hle => by
    have hq := quiet_by h hU ho (by omega) hs.blocking hs.length
      (busy_of (a + L) fun t h₁ h₂ => hnone t h₁ (by omega))
    exact hnone (a + L) (by omega) (by omega) hq
  -- Busy up to the later of its release and `a + f q`, which is before `T`.
  have hinside : ∀ t, a < t → t < max (a + f q) (r.release j.task j.index) + 1 →
      ¬ Quiet c r j t := fun t h₁ h₂ => by
    by_cases hle : t ≤ r.release j.task j.index
    · exact hlast t h₁ hle
    · exact hnone t h₁ (by omega)
  have hbusy := busy_of _ hinside
  have habs : busy_interval_prefix r.schedule (delays c r) j a
      (max (a + f q) (r.release j.task j.index) + 1) :=
    ⟨⟨ha, Nat.lt_succ_of_le (Nat.le_max_right _ _)⟩, (quiet_iff j a).mpr hqa, fun t h₁ h₂ hqt =>
      hinside t h₁ h₂ ((quiet_iff j t).mp hqt)⟩
  rcases Nat.eq_zero_or_pos p with hp0 | hp0
  · exact Or.inr (hp0 ▸ Nat.zero_le _)
  refine progress_in_busy_prefix (progress := p) (rtct := 1) (F := s q + 1)
    (ibfP := fun Δ => B + total X + q * (c.task j.task).cost + sumOver n (before c j.task) fun m => demand c m Δ)
    (ibfNP := fun Δ => s q +
      sumOver n (preempts c j.task) fun m => demand c m Δ - demand c m (s q + 1))
    work_conserving_run trivial hpos habs (by omega) (fun Δ hΔ hnd => ?_)
    (fun hserv Δ hΔ hnd => ?_) (by omega) (by omega) (by omega)
  · -- before its start: all that is ahead of it
    show countIn (delayed r j) a (a + Δ) ≤ _
    rw [countIn_eq_cnt, ← hqq]
    exact delay_bound h ho (hbusy.cut (b' := a + Δ) (by omega)) (by omega) (by omega)
      (Nat.le_refl _) hnd hs.blocking fun m hm => runs_le_demand h hbusy m (Nat.le_trans (level_le_of_before hm) hU)
        fun e he _ _ _ => he
  · -- after: only what preempts it is still released
    show countIn (delayed r j) a (a + Δ) ≤ _
    rw [countIn_eq_cnt]
    have hbound := delay_bound h ho (hbusy.cut (b' := a + Δ) (by omega)) (by omega) (by omega)
      (Nat.le_refl _) hnd hs.blocking
      (W := fun m => demand c m (s q + 1) +
        if preempts c j.task m then demand c m Δ - demand c m (s q + 1) else 0) fun m hm => by
      cases hp : preempts c j.task m with
      | true =>
        have := runs_le_demand h hbusy m (Nat.le_trans (level_le_of_before hm) hU) (Δ := Δ) (E := Δ)
          fun e he _ _ _ => he
        simp only [ite_true]
        omega
      | false =>
        -- it does not run once `j` has started, which is by `s q`
        simp only [Bool.false_eq_true, ite_false, Nat.add_zero]
        refine runs_le_demand h hbusy m (Nat.le_trans (level_le_of_before hm) hU)
          fun e he y hr hy => Nat.not_le.mp fun hle => ?_
        have hst : r.started j (a + e) := started_mono (by omega) hserv
        have hm' := of_decide_eq_true hm
        have hne : j ≠ y := by
          rintro rfl
          exact hm'.1 hy.symm
        have hhold := Nat.lt_of_lt_of_le (h.hold j y (a + e) hr hne hst
          ⟨Nat.le_of_lt (release_le_of_started h hst), fun hc => hnd (completed_mono (by omega) hc)⟩)
          (held_le_threshold c r j (a + e))
        rw [hy] at hhold
        have : preempts c j.task m = true := decide_eq_true ⟨hm'.1, hhold⟩
        rw [hp] at this
        exact absurd this (by decide)
    rw [hqq] at hbound
    have hsum : sumOver n (before c j.task) (fun m => demand c m (s q + 1) +
          if preempts c j.task m then demand c m Δ - demand c m (s q + 1) else 0) =
        sumOver n (before c j.task) (fun m => demand c m (s q + 1)) +
          sumOver n (preempts c j.task) fun m => demand c m Δ - demand c m (s q + 1) := by
      unfold sumOver
      rw [← sum_add]
      congr 1
      refine List.map_congr_left fun m _ => ?_
      cases hb : before c j.task m with
      | true => simp
      | false =>
        have : preempts c j.task m = false := by
          cases hp : preempts c j.task m with
          | false => rfl
          | true => rw [before_of_preempts hp] at hb; exact absurd hb (by decide)
        simp [this]
    rw [hsum] at hbound
    omega

/-- **Every job's end**: it is the job `q` of a busy period that starts at
`a`, and is done by `a + f q`. Assumes `Obeys` and `Order` before `T`, where
`T` is no earlier than the job's release and than `a + f q`: so the run after
the bound is never read, and a bound may rest on others due earlier. -/
theorem finish (h : ObeysCut c r U) {j : Job n} (hU : (c.task j.task).level ≤ U)
    {X : Fin n → Nat} {B L T : Nat}
    (ho : Order c r j.task L X T) {s f : Nat → Nat}
    (hs : SolvesShared c j.task B X L s f) (hpos : 0 < r.cost j)
    (hrT : r.release j.task j.index ≤ T)
    (hfT : ∀ a q, a ≤ r.release j.task j.index →
      q < eta (c.task j.task).period (c.task j.task).jitter L →
      a + q * (c.task j.task).period ≤ r.nominal j.task j.index + (c.task j.task).jitter →
      a + f q ≤ T) :
    ∃ a, ∃ q < eta (c.task j.task).period (c.task j.task).jitter L,
      a ≤ r.release j.task j.index ∧
      a + q * (c.task j.task).period ≤ r.nominal j.task j.index + (c.task j.task).jitter ∧
      r.schedule.completed_by j (a + f q) := by
  obtain ⟨a, q, hq, ha, hn, hdone⟩ := finish_upto h hU ho hs.upTo hpos hrT hfT
  refine ⟨a, q, hq, ha, hn, ?_⟩
  rcases hdone with hc | hserv
  · exact hc
  · exact Nat.le_trans (h.cost_le j) hserv

/-- **From the actual release**: `R` bounds every response when it is at least
`f q - (q * T - J)` for each job of the busy period, the inner difference cut
at 0. Assumes `Obeys` and `Order`. -/
theorem response_from_release_shared {i : Fin n} (h : ObeysCut c r (c.task i).level) {X : Fin n → Nat} {B L R k : Nat}
    (ho : Order c r i L X (r.release i k + R)) {s f : Nat → Nat}
    (hs : SolvesShared c i B X L s f)
    (hR : ∀ q < eta (c.task i).period (c.task i).jitter L,
      f q ≤ R + (q * (c.task i).period - (c.task i).jitter)) :
    r.schedule.completed_by ⟨i, k⟩ (r.release i k + R) := by
  rcases Nat.eq_zero_or_pos (r.cost ⟨i, k⟩) with h0 | hpos
  · show r.cost ⟨i, k⟩ ≤ _
    rw [h0]
    exact Nat.zero_le _
  have h₁ := (h.releases i (Nat.le_refl _)).not_early k
  obtain ⟨a, q, hq, ha, hn, hdone⟩ := finish h (j := ⟨i, k⟩) (Nat.le_refl _) ho hs hpos (Nat.le_add_right _ _)
    fun a q ha hq hn => by
      have := hR q hq
      dsimp only at ha hn
      omega
  have h₂ := hR q hq
  dsimp only at ha hn
  exact completed_mono (by omega) hdone

/-- **From the nominal release**: nano-ros's own bound, at least
`f q + J - q * T` for each job of the busy period. Assumes `Obeys` and `Order`. -/
theorem response_from_nominal_shared {i : Fin n} (h : ObeysCut c r (c.task i).level) {X : Fin n → Nat} {B L R k : Nat}
    (ho : Order c r i L X (r.nominal i k + R)) {s f : Nat → Nat}
    (hs : SolvesShared c i B X L s f)
    (hR : ∀ q < eta (c.task i).period (c.task i).jitter L,
      f q + (c.task i).jitter ≤ R + q * (c.task i).period) :
    r.schedule.completed_by ⟨i, k⟩ (r.nominal i k + R) := by
  rcases Nat.eq_zero_or_pos (r.cost ⟨i, k⟩) with h0 | hpos
  · show r.cost ⟨i, k⟩ ≤ _
    rw [h0]
    exact Nat.zero_le _
  have hJ := hR 0 (le_eta (m := 0) (c.period_pos i) (by have := hs.length_pos; omega))
  have hlate := (h.releases i (Nat.le_refl _)).late_by k
  obtain ⟨a, q, hq, _, hn, hdone⟩ := finish h (j := ⟨i, k⟩) (Nat.le_refl _) ho hs hpos (by dsimp only; omega)
    fun a q _ hq hn => by
      have := hR q hq
      dsimp only at hn
      omega
  have h₂ := hR q hq
  dsimp only at hn
  exact completed_mono (by omega) hdone

/-- **Progress from the actual release** (rlm #129): as
`response_from_release_shared`, with the finish of `SolvesUpTo` for `p`: job
`k` is done, or has had `p` units of service, within `R`. -/
theorem response_from_release_upto {i : Fin n} (h : ObeysCut c r (c.task i).level) {X : Fin n → Nat} {B L R k p : Nat}
    (ho : Order c r i L X (r.release i k + R)) {s f : Nat → Nat}
    (hs : SolvesUpTo c i B X L s f p)
    (hR : ∀ q < eta (c.task i).period (c.task i).jitter L,
      f q ≤ R + (q * (c.task i).period - (c.task i).jitter)) :
    r.schedule.completed_by ⟨i, k⟩ (r.release i k + R) ∨
      p ≤ r.schedule.service ⟨i, k⟩ (r.release i k + R) := by
  rcases Nat.eq_zero_or_pos (r.cost ⟨i, k⟩) with h0 | hpos
  · left
    show r.cost ⟨i, k⟩ ≤ _
    rw [h0]
    exact Nat.zero_le _
  have h₁ := (h.releases i (Nat.le_refl _)).not_early k
  obtain ⟨a, q, hq, ha, hn, hdone⟩ := finish_upto h (j := ⟨i, k⟩) (Nat.le_refl _) ho hs hpos (Nat.le_add_right _ _)
    fun a q ha hq hn => by
      have := hR q hq
      dsimp only at ha hn
      omega
  have h₂ := hR q hq
  dsimp only at ha hn
  have hle : a + f q ≤ r.release i k + R := by omega
  rcases hdone with hc | hserv
  · exact Or.inl (completed_mono hle hc)
  · exact Or.inr (Nat.le_trans hserv (sumTo_mono _ hle))

/-- **Progress from the nominal release** (rlm #129): as
`response_from_nominal_shared`, with the finish of `SolvesUpTo` for `p`. -/
theorem response_from_nominal_upto {i : Fin n} (h : ObeysCut c r (c.task i).level) {X : Fin n → Nat} {B L R k p : Nat}
    (ho : Order c r i L X (r.nominal i k + R)) {s f : Nat → Nat}
    (hs : SolvesUpTo c i B X L s f p)
    (hR : ∀ q < eta (c.task i).period (c.task i).jitter L,
      f q + (c.task i).jitter ≤ R + q * (c.task i).period) :
    r.schedule.completed_by ⟨i, k⟩ (r.nominal i k + R) ∨
      p ≤ r.schedule.service ⟨i, k⟩ (r.nominal i k + R) := by
  rcases Nat.eq_zero_or_pos (r.cost ⟨i, k⟩) with h0 | hpos
  · left
    show r.cost ⟨i, k⟩ ≤ _
    rw [h0]
    exact Nat.zero_le _
  have hJ := hR 0 (le_eta (m := 0) (c.period_pos i) (by have := hs.length_pos; omega))
  have hlate := (h.releases i (Nat.le_refl _)).late_by k
  obtain ⟨a, q, hq, _, hn, hdone⟩ := finish_upto h (j := ⟨i, k⟩) (Nat.le_refl _) ho hs hpos (by dsimp only; omega)
    fun a q _ hq hn => by
      have := hR q hq
      dsimp only at hn
      omega
  have h₂ := hR q hq
  dsimp only at hn
  have hle : a + f q ≤ r.nominal i k + R := by omega
  rcases hdone with hc | hserv
  · exact Or.inl (completed_mono hle hc)
  · exact Or.inr (Nat.le_trans hserv (sumTo_mono _ hle))

/-- **From the actual release, with rank order**: the general bound with
nothing behind. Assumes that the executor schedules by rules 1 to 6 (`Obeys`,
`InRankOrder`). -/
theorem response_from_release {i : Fin n} (h : ObeysCut c r (c.task i).level) (ho : InRankOrder c r (c.task i).level)
    {B L R : Nat} {s f : Nat → Nat}
    (hs : Solves c i B L s f)
    (hR : ∀ q < eta (c.task i).period (c.task i).jitter L,
      f q ≤ R + (q * (c.task i).period - (c.task i).jitter)) (k : Nat) :
    r.schedule.completed_by ⟨i, k⟩ (r.release i k + R) :=
  response_from_release_shared h (order_of_rank h (ho.before _)) hs.shared hR

/-- **From the nominal release, with rank order**: nano-ros's own bound.
Assumes that the executor schedules by rules 1 to 6 (`Obeys`,
`InRankOrder`). -/
theorem response_from_nominal {i : Fin n} (h : ObeysCut c r (c.task i).level) (ho : InRankOrder c r (c.task i).level)
    {B L R : Nat} {s f : Nat → Nat}
    (hs : Solves c i B L s f)
    (hR : ∀ q < eta (c.task i).period (c.task i).jitter L,
      f q + (c.task i).jitter ≤ R + q * (c.task i).period) (k : Nat) :
    r.schedule.completed_by ⟨i, k⟩ (r.nominal i k + R) :=
  response_from_nominal_shared h (order_of_rank h (ho.before _)) hs.shared hR

/-! ## An example with numbers -/

namespace Example

/-- Task 0 at the more urgent level: 1 every 4. Task 1: 2 every 10, released
up to 3 late. Task 2 at the same level as task 1 but a less urgent rank: 3
every 20. -/
def core : Core 3 where
  task
    | 0 => ⟨0, 0, 0, 1, 4, 0⟩
    | 1 => ⟨1, 0, 1, 2, 10, 3⟩
    | 2 => ⟨1, 1, 1, 3, 20, 0⟩
  period_pos := by decide
  threshold_le := by decide

/-- Task 1's first job waits for task 2 (3) and for task 0 twice, so it starts
by 5 and is done by 7. Lateness can bring its second job into the same busy
period of 10: that one starts by 7, is preempted once, and is done by 10. -/
theorem solved : Solves core 1 3 10 (fun q => if q = 0 then 5 else 7) (fun q => if q = 0 then 7 else 10) where
  blocking := ⟨by unfold blocks; decide, fun _ _ => Nat.zero_le _, fun h => absurd h (by decide)⟩
  length_pos := by decide
  length := by decide
  start := by decide
  finish := by decide

/-- So it is done within 7 of its release, however late that was. -/
example {r : CoreRun 3} (h : Obeys core r) (ho : InRankOrder core r 1) (k : Nat) :
    r.schedule.completed_by ⟨1, k⟩ (r.release 1 k + 7) :=
  response_from_release (i := 1) (h.cut 1) ho solved (by decide) k

/-- And within 10 of its nominal release. -/
example {r : CoreRun 3} (h : Obeys core r) (ho : InRankOrder core r 1) (k : Nat) :
    r.schedule.completed_by ⟨1, k⟩ (r.nominal 1 k + 10) :=
  response_from_nominal (i := 1) (h.cut 1) ho solved (by decide) k

/-- One task: 1 every 2. -/
def single : Core 1 where
  task _ := ⟨0, 0, 0, 1, 2, 0⟩
  period_pos := by decide
  threshold_le := by decide

/-- Each job runs as it is released. -/
def run : CoreRun 1 where
  nominal _ k := 2 * k
  release _ k := 2 * k
  cost _ := 1
  runs t := if t % 2 = 0 then some ⟨0, t / 2⟩ else none

theorem run_service (k t : Nat) : run.schedule.service ⟨0, k⟩ t = if 2 * k < t then 1 else 0 := by
  induction t with
  | zero => simp [Schedule.service, countTo, sumTo]
  | succ t ih =>
    rw [service_succ, ih]
    have : run.runs t = some ⟨0, k⟩ ↔ t = 2 * k := by
      simp only [run]
      split <;> simp <;> omega
    simp only [this]
    (repeat' split) <;> omega

theorem run_pending : ∀ (j : Job 1) t, run.pending j t → t = 2 * j.index := by
  rintro ⟨i, k⟩ t ⟨h₁, h₂⟩
  obtain rfl : i = 0 := Subsingleton.elim _ _
  unfold Schedule.completed_by at h₂
  rw [run_service] at h₂
  simp only [run, CoreRun.schedule] at h₁ h₂ ⊢
  split at h₂ <;> omega

theorem run_index : ∀ (j : Job 1) t, run.runs t = some j → t = 2 * j.index := by
  rintro ⟨i, k⟩ t h
  simp only [run] at h
  split at h
  · have := congrArg Job.index (Option.some.inj h)
    dsimp only at this ⊢
    omega
  · exact absurd h (by simp)

/-- The rules can be obeyed. -/
theorem run_obeys : Obeys single run := by
  have hpend := run_pending
  have hrun := run_index
  have huniq : ∀ (j j' : Job 1), j.index = j'.index → j = j' := by
    rintro ⟨i, k⟩ ⟨i', k'⟩ h
    obtain rfl : i = i' := Subsingleton.elim _ _
    simp_all
  refine ⟨fun _ => ⟨fun k => ?_, fun k => ?_, fun k => ?_⟩, fun _ k => ?_, fun _ => Nat.le_refl _, ?_, ?_, ?_, ?_, ?_,
    frozen_unelevated (fun _ _ => rfl), sections_unelevated (fun _ _ => rfl)⟩
  · simp only [run, single]; omega
  · exact Nat.le_refl _
  · exact Nat.le_add_right _ _
  · simp only [run]; omega
  · rintro ⟨i, k⟩ t h
    obtain rfl : i = 0 := Subsingleton.elim _ _
    have := hrun _ _ h
    dsimp only at this
    refine ⟨Nat.le_of_eq this.symm, fun hc => ?_⟩
    unfold Schedule.completed_by at hc
    rw [run_service] at hc
    simp only [run, CoreRun.schedule] at hc
    split at hc <;> omega
  · intro j t h hn
    have := hpend j t h
    simp [run, this] at hn
  · intro _ _ _ _ _ _
    simp [single]
  · intro _ _ _ _ _ _
    simp [single, held, run]
  · intro j j' t h hne _ hp
    exact absurd (huniq j j' (by have := hrun j' t h; have := hpend j t hp; omega)) hne

/-- And inside every level. -/
theorem run_in_rank_order (l : Nat) : InRankOrder single run l := by
  intro j j' t h _ hp _ _ ha
  have h₁ := run_index j t h
  have h₂ := run_pending j' t hp
  have h₃ : j.task = j'.task := Subsingleton.elim _ _
  simp only [ahead, single] at ha
  omega

end Example

end RlmProofs.Rta
