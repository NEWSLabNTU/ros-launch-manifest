import RlmProofs.Rta.PassesLevel

/-!
# A level whose subscriptions take every waiting message in one dispatch

nano-ros's executor today runs one subscription's callback for every message
that waits, one after the other, before anything else of its level (nano-ros
#7449). So a job can start out of rank order: the second message of a burst
starts while a more urgent callback of the level waits.

`RankOrderUnlessBurst` states only that much: a job that starts out of rank
order belongs to a task that bursts, and another job of its task was waiting
when it was released, or finished just then. It names no dispatch, so it holds
of any executor that breaks rank order no other way.

`no_two_waiting` shows that rank order then holds before an instant `T`
whenever every job of a bursting task due before `T` meets a bound below its
period, counted from the nominal release: such a job is done before the next
one is released, so no two ever wait together. The bound is strict: a job
done exactly when the next is released lets the drain take the next at once.

`bounded_with_bursts` closes the circle by induction on the instant each job
is due by. A job's bound needs rank order only before its own due instant
(`finish`), and rank order there needs only the bounds of jobs due earlier.
-/

namespace RlmProofs.Rta

variable {n : Nat} {c : Core n} {r : CoreRun n} {U : Nat}

/-- **Today's drain, inside level `l`**: a job that starts out of rank order
is one of a task that `bursts`, and another job of its task was waiting at an
instant no earlier than one before its release, and before its start. -/
def RankOrderUnlessBurst (c : Core n) (r : CoreRun n) (bursts : Fin n → Bool) (l : Nat) : Prop :=
  ∀ j j' t, r.runs t = some j → ¬ r.started j t → r.pending j' t →
    (c.task j.task).level = l → (c.task j'.task).level = l → ahead c j' j →
    bursts j.task = true ∧ ∃ y u, y.task = j.task ∧ y ≠ j ∧
      r.release j.task j.index ≤ u + 1 ∧ u < t ∧ r.pending y u

theorem nominal_apart (h : ObeysCut c r U) (m : Fin n) (hm : (c.task m).level ≤ U) {k k' : Nat}
    (hk : k < k') :
    r.nominal m k + (c.task m).period ≤ r.nominal m k' := by
  induction k' with
  | zero => exact absurd hk (Nat.not_lt_zero _)
  | succ k' ih =>
    have := (h.releases m hm).apart k'
    rcases Nat.lt_or_eq_of_le (Nat.le_of_lt_succ hk) with hlt | rfl
    · have := ih hlt
      have : r.nominal m k ≤ r.nominal m k' + (c.task m).period := by omega
      omega
    · exact this

/-- The instant job `x` is due by, for bounds `R`. -/
def due (r : CoreRun n) (R : Fin n → Nat) (x : Job n) : Nat := r.nominal x.task x.index + R x.task

/-- **A start the drain allows out of turn**: job `y` of a task that `bursts`
starts at `v` while another job of its task was waiting at an instant no
earlier than one before `y`'s release. -/
def BurstAt (r : CoreRun n) (bursts : Fin n → Bool) (y : Job n) (v : Nat) : Prop :=
  bursts y.task = true ∧ ∃ z u, z.task = y.task ∧ z ≠ y ∧
    r.release y.task y.index ≤ u + 1 ∧ u < v ∧ r.pending z u

/-- **No such start before `T`**, when each job of a bursting task due before
`T` meets a bound below its period, counted from the nominal release, and is
done by then. Only the jobs of a task that bursts are read (rlm #142): a job of
any other task of the level may end later. -/
theorem no_burst_of (h : ObeysCut c r U) {bursts : Fin n → Bool} {l T : Nat} (hlU : l ≤ U)
    {R : Fin n → Nat}
    (hbelow : ∀ m, (c.task m).level = l → bursts m = true → R m < (c.task m).period)
    (hdone : ∀ x : Job n, (c.task x.task).level = l → bursts x.task = true → due r R x < T →
      r.schedule.completed_by x (due r R x))
    {j : Job n} {t : Nat} (htT : t < T) (hl : (c.task j.task).level = l) (hr : r.runs t = some j) :
    ¬ BurstAt r bursts j t := by
  rintro ⟨hb, y, u, hyt, hne, hrel, hut, hpy⟩
  have hR := hbelow j.task hl hb
  have hjU : (c.task j.task).level ≤ U := hl ▸ hlU
  have hjr := (h.releases j.task hjU).not_early j.index
  rcases Nat.lt_trichotomy y.index j.index with hlt | heq | hgt
  · -- `y` came first, so it is due before `j` was released
    have hap := nominal_apart h j.task hjU hlt
    rw [← hyt] at hap
    have hdy : due r R y ≤ u := by
      unfold due
      rw [hyt] at hap ⊢
      omega
    exact hpy.2 (completed_mono hdy (hdone y (by rw [hyt]; exact hl) (by rw [hyt]; exact hb)
      (by omega)))
  · exact hne (by cases y; cases j; simp_all)
  · -- `j` came first, so it is due before `y` was released, and has not run out
    have hap := nominal_apart h j.task hjU hgt
    have hyr := (h.releases y.task (hyt ▸ hjU)).not_early y.index
    rw [hyt] at hyr
    have hdj : due r R j < t := by
      unfold due
      have := hpy.1
      rw [hyt] at this
      omega
    exact (h.only_pending j t hr).2 (completed_mono (Nat.le_of_lt hdj) (hdone j hl hb (by omega)))

/-- **No such start before `T`**, when each job of a bursting task due before
`T` meets a bound below its period, counted from the nominal release. -/
theorem no_burst (h : ObeysCut c r U) {bursts : Fin n → Bool} {l T : Nat} (hlU : l ≤ U)
    {R : Fin n → Nat}
    (hbelow : ∀ m, (c.task m).level = l → bursts m = true → R m < (c.task m).period)
    (hdone : ∀ x : Job n, (c.task x.task).level = l → due r R x < T →
      r.schedule.completed_by x (due r R x))
    {j : Job n} {t : Nat} (htT : t < T) (hl : (c.task j.task).level = l) (hr : r.runs t = some j) :
    ¬ BurstAt r bursts j t :=
  no_burst_of h hlU hbelow (fun x hx _ hd => hdone x hx hd) htT hl hr

/-- `no_two_waiting`, reading only the jobs of a task that bursts (rlm #142). -/
theorem no_two_waiting_of (h : ObeysCut c r U) {bursts : Fin n → Bool} {l T : Nat} (hlU : l ≤ U)
    (hrun : RankOrderUnlessBurst c r bursts l) {R : Fin n → Nat}
    (hbelow : ∀ m, (c.task m).level = l → bursts m = true → R m < (c.task m).period)
    (hdone : ∀ x : Job n, (c.task x.task).level = l → bursts x.task = true → due r R x < T →
      r.schedule.completed_by x (due r R x)) :
    InRankOrderBefore c r l T := by
  intro j j' t htT hr hns hp hl hl' hah
  exact no_burst_of h hlU hbelow hdone htT hl hr (hrun j j' t hr hns hp hl hl' hah)

/-- **No two jobs of a bursting task wait together before `T`**, when each
one due before `T` meets a bound below its period. So rank order holds. -/
theorem no_two_waiting (h : ObeysCut c r U) {bursts : Fin n → Bool} {l T : Nat} (hlU : l ≤ U)
    (hrun : RankOrderUnlessBurst c r bursts l) {R : Fin n → Nat}
    (hbelow : ∀ m, (c.task m).level = l → bursts m = true → R m < (c.task m).period)
    (hdone : ∀ x : Job n, (c.task x.task).level = l → due r R x < T →
      r.schedule.completed_by x (due r R x)) :
    InRankOrderBefore c r l T := by
  intro j j' t htT hr hns hp hl hl' hah
  exact no_burst h hlU hbelow hdone htT hl hr (hrun j j' t hr hns hp hl hl' hah)

/-- **Induction on the instant a job is due by**, over the jobs of the tasks
`S` names: each meets its bound if it does whenever `Q` holds before its due
instant, and `Q` holds before an instant once every such job due earlier meets
its own (rlm #142). -/
theorem bounded_by_due_on {S : Fin n → Prop} {R : Fin n → Nat} (Q : Nat → Prop)
    (hQ : ∀ T, (∀ x : Job n, S x.task → due r R x < T →
      r.schedule.completed_by x (due r R x)) → Q T)
    (hstep : ∀ x : Job n, S x.task → Q (due r R x) →
      r.schedule.completed_by x (due r R x)) :
    ∀ x : Job n, S x.task → r.schedule.completed_by x (due r R x) := by
  suffices hall : ∀ d, ∀ x : Job n, S x.task → due r R x < d →
      r.schedule.completed_by x (due r R x) from
    fun x hx => hall _ x hx (Nat.lt_succ_self _)
  intro d
  induction d with
  | zero => exact fun _ _ h0 => absurd h0 (Nat.not_lt_zero _)
  | succ d ih =>
    intro x hx hxd
    rcases Nat.lt_or_eq_of_le (Nat.le_of_lt_succ hxd) with hlt | heq
    · exact ih x hx hlt
    · exact hstep x hx (hQ _ fun y hy hyd => ih y hy (by omega))

/-- **Induction on the instant a job is due by**: every job of level `l`
meets its bound if it does whenever `Q` holds before its due instant, and `Q`
holds before an instant once every job of the level due earlier meets its own. -/
theorem bounded_by_due {l : Nat} {R : Fin n → Nat} (Q : Nat → Prop)
    (hQ : ∀ T, (∀ x : Job n, (c.task x.task).level = l → due r R x < T →
      r.schedule.completed_by x (due r R x)) → Q T)
    (hstep : ∀ x : Job n, (c.task x.task).level = l → Q (due r R x) →
      r.schedule.completed_by x (due r R x)) :
    ∀ x : Job n, (c.task x.task).level = l → r.schedule.completed_by x (due r R x) :=
  bounded_by_due_on (S := fun m => (c.task m).level = l) Q hQ hstep

/-- **Every job of level `l` meets its bound**, when each one does given rank
order before its own due instant, and every task that bursts has a bound
below its period. -/
theorem bounded_with_bursts (h : ObeysCut c r U) {bursts : Fin n → Bool} {l : Nat} (hlU : l ≤ U)
    (hrun : RankOrderUnlessBurst c r bursts l) {R : Fin n → Nat}
    (hbelow : ∀ m, (c.task m).level = l → bursts m = true → R m < (c.task m).period)
    (hstep : ∀ x : Job n, (c.task x.task).level = l → InRankOrderBefore c r l (due r R x) →
      r.schedule.completed_by x (due r R x)) :
    ∀ x : Job n, (c.task x.task).level = l → r.schedule.completed_by x (due r R x) :=
  bounded_by_due _ (fun _ hd => no_two_waiting h hlU hrun hbelow hd) hstep

/-- **From the nominal release, on a level whose subscriptions burst.** Every
task of level `l` solves the check with its own numbers (`Solves.shared` gives
them from `Solves`), and every task that
bursts has a bound below its period: then every job of the level meets its
bound. Assumes that the executor schedules by rules 1 to 4 and 6 (`Obeys`) and,
inside level `l`, by rank except as `RankOrderUnlessBurst` allows. -/
theorem response_from_nominal_bursts {l : Nat} (h : ObeysCut c r l) {bursts : Fin n → Bool}
    (hrun : RankOrderUnlessBurst c r bursts l) {B L R : Fin n → Nat} {s f : Fin n → Nat → Nat}
    (hs : ∀ i, (c.task i).level = l → SolvesShared c i (B i) (fun _ => 0) (L i) (s i) (f i))
    (hR : ∀ i, (c.task i).level = l → ∀ q < eta (c.task i).period (c.task i).jitter (L i),
      f i q + (c.task i).jitter ≤ R i + q * (c.task i).period)
    (hbelow : ∀ m, (c.task m).level = l → bursts m = true → R m < (c.task m).period) :
    ∀ i k, (c.task i).level = l → r.schedule.completed_by ⟨i, k⟩ (r.nominal i k + R i) := by
  intro i k hi
  refine bounded_with_bursts h (Nat.le_refl _) hrun hbelow (fun x hx ho => ?_) ⟨i, k⟩ hi
  have ho' : InRankOrderBefore c r (c.task x.task).level (due r R x) := hx ▸ ho
  exact response_from_nominal_shared (hx ▸ h) (order_of_rank h ho') (hs x.task hx) (hR x.task hx)

/-! ## A level that works in passes, with bursts

On a level a timer shares, nano-ros works in passes (`Passes.lean`). With a
subscription that takes every waiting message, a pass can start a second job
of that callback, and a later message can overtake a job at the front of the
pass. `Passes` allows exactly those starts as its exception `E`, and here `E`
is `BurstAt`; `passes_drop` shows it never fires before `T` under the same
condition as above, so the pass count holds there. -/

/-- The pass rules, with no exception, before `T`, reading only the jobs of a
task that bursts (rlm #142). -/
def passes_drop_of (h : ObeysCut c r U) {bursts : Fin n → Bool} {l T : Nat} (hlU : l ≤ U)
    {R : Fin n → Nat}
    {slot : Fin n → Nat} (P : Passes c r l T (BurstAt r bursts) slot)
    (hbelow : ∀ m, (c.task m).level = l → bursts m = true → R m < (c.task m).period)
    (hdone : ∀ x : Job n, (c.task x.task).level = l → bursts x.task = true → due r R x < T →
      r.schedule.completed_by x (due r R x)) :
    Passes c r l T (fun _ _ => False) slot where
  pass := P.pass
  slot_same := P.slot_same
  mono := P.mono
  once := fun hx hy huv hvT hl ht hp =>
    no_burst_of h hlU hbelow hdone hvT (ht ▸ hl) hy.1 (P.once hx hy huv hvT hl ht hp)
  own := P.own
  front := fun hx huT hl hfu hfp hfirst hpend hns hz hbeh =>
    no_burst_of h hlU hbelow hdone huT hl hx.1 (P.front hx huT hl hfu hfp hfirst hpend hns hz hbeh)

/-- The pass rules, with no exception, before `T`. -/
def passes_drop (h : ObeysCut c r U) {bursts : Fin n → Bool} {l T : Nat} (hlU : l ≤ U)
    {R : Fin n → Nat}
    {slot : Fin n → Nat} (P : Passes c r l T (BurstAt r bursts) slot)
    (hbelow : ∀ m, (c.task m).level = l → bursts m = true → R m < (c.task m).period)
    (hdone : ∀ x : Job n, (c.task x.task).level = l → due r R x < T →
      r.schedule.completed_by x (due r R x)) :
    Passes c r l T (fun _ _ => False) slot :=
  passes_drop_of h hlU P hbelow fun x hx _ hd => hdone x hx hd

/-- **From the nominal release, on a level that works in passes and whose
subscriptions burst.** Every task of level `l` solves the pass check, and
every task that bursts has a bound below its period. Assumes that the
executor schedules by rules 1 to 4 and 6 (`Obeys`) and, inside level `l`, by
`Passes` except as `BurstAt` allows, before every instant. -/
theorem response_from_nominal_passes_bursts {l : Nat} (h : ObeysCut c r l) {bursts : Fin n → Bool}
    {slot : Fin n → Nat} (P : ∀ T, Passes c r l T (BurstAt r bursts) slot)
    {B L R : Fin n → Nat} {s f : Fin n → Nat → Nat}
    (hs : ∀ i, (c.task i).level = l → SolvesShared c i (B i) (passCountMin c i (L i)) (L i) (s i) (f i))
    (hR : ∀ i, (c.task i).level = l → ∀ q < eta (c.task i).period (c.task i).jitter (L i),
      f i q + (c.task i).jitter ≤ R i + q * (c.task i).period)
    (hbelow : ∀ m, (c.task m).level = l → bursts m = true → R m < (c.task m).period) :
    ∀ i k, (c.task i).level = l → r.schedule.completed_by ⟨i, k⟩ (r.nominal i k + R i) := by
  intro i k hi
  refine bounded_by_due (fun T => Nonempty (Passes c r l T (fun _ _ => False) slot))
    (fun T hd => ⟨passes_drop h (Nat.le_refl _) (P T) hbelow hd⟩) (fun x hx ⟨Q⟩ => ?_) ⟨i, k⟩ hi
  subst hx
  exact response_from_nominal_passes_min h Q (hs x.task rfl) (hR x.task rfl)

end RlmProofs.Rta
