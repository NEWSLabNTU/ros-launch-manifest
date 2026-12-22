import RlmProofs.Rta.Response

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

variable {n : Nat} {c : Core n} {r : CoreRun n}

/-- **Today's drain, inside level `l`**: a job that starts out of rank order
is one of a task that `bursts`, and another job of its task was waiting at an
instant no earlier than one before its release, and before its start. -/
def RankOrderUnlessBurst (c : Core n) (r : CoreRun n) (bursts : Fin n → Bool) (l : Nat) : Prop :=
  ∀ j j' t, r.runs t = some j → ¬ r.started j t → r.pending j' t →
    (c.task j.task).level = l → (c.task j'.task).level = l → ahead c j' j →
    bursts j.task = true ∧ ∃ y u, y.task = j.task ∧ y ≠ j ∧
      r.release j.task j.index ≤ u + 1 ∧ u < t ∧ r.pending y u

theorem nominal_apart (h : Obeys c r) (m : Fin n) {k k' : Nat} (hk : k < k') :
    r.nominal m k + (c.task m).period ≤ r.nominal m k' := by
  induction k' with
  | zero => exact absurd hk (Nat.not_lt_zero _)
  | succ k' ih =>
    have := (h.releases m).apart k'
    rcases Nat.lt_or_eq_of_le (Nat.le_of_lt_succ hk) with hlt | rfl
    · have := ih hlt
      have : r.nominal m k ≤ r.nominal m k' + (c.task m).period := by omega
      omega
    · exact this

/-- The instant job `x` is due by, for bounds `R`. -/
def due (r : CoreRun n) (R : Fin n → Nat) (x : Job n) : Nat := r.nominal x.task x.index + R x.task

/-- **No two jobs of a bursting task wait together before `T`**, when each
one due before `T` meets a bound below its period. So rank order holds. -/
theorem no_two_waiting (h : Obeys c r) {bursts : Fin n → Bool} {l T : Nat}
    (hrun : RankOrderUnlessBurst c r bursts l) {R : Fin n → Nat}
    (hbelow : ∀ m, (c.task m).level = l → bursts m = true → R m < (c.task m).period)
    (hdone : ∀ x : Job n, (c.task x.task).level = l → due r R x < T →
      r.schedule.completed_by x (due r R x)) :
    InRankOrderBefore c r l T := by
  intro j j' t htT hr hns hp hl hl' hah
  obtain ⟨hb, y, u, hyt, hne, hrel, hut, hpy⟩ := hrun j j' t hr hns hp hl hl' hah
  have hR := hbelow j.task hl hb
  have hjr := (h.releases j.task).not_early j.index
  rcases Nat.lt_trichotomy y.index j.index with hlt | heq | hgt
  · -- `y` came first, so it is due before `j` was released
    have hap := nominal_apart h j.task hlt
    rw [← hyt] at hap
    have hdy : due r R y ≤ u := by
      unfold due
      rw [hyt] at hap ⊢
      omega
    exact hpy.2 (completed_mono hdy (hdone y (by rw [hyt]; exact hl) (by omega)))
  · exact hne (by cases y; cases j; simp_all)
  · -- `j` came first, so it is due before `y` was released, and has not started
    have hap := nominal_apart h j.task hgt
    have hyr := (h.releases y.task).not_early y.index
    rw [hyt] at hyr
    have hdj : due r R j < t := by
      unfold due
      have := hpy.1
      rw [hyt] at this
      omega
    exact (h.only_pending j t hr).2 (completed_mono (Nat.le_of_lt hdj) (hdone j hl (by omega)))

/-- **Every job of level `l` meets its bound**, when each one does given rank
order before its own due instant, and every task that bursts has a bound
below its period. By induction on the instant each job is due by. -/
theorem bounded_with_bursts (h : Obeys c r) {bursts : Fin n → Bool} {l : Nat}
    (hrun : RankOrderUnlessBurst c r bursts l) {R : Fin n → Nat}
    (hbelow : ∀ m, (c.task m).level = l → bursts m = true → R m < (c.task m).period)
    (hstep : ∀ x : Job n, (c.task x.task).level = l → InRankOrderBefore c r l (due r R x) →
      r.schedule.completed_by x (due r R x)) :
    ∀ x : Job n, (c.task x.task).level = l → r.schedule.completed_by x (due r R x) := by
  suffices hall : ∀ d, ∀ x : Job n, (c.task x.task).level = l → due r R x < d →
      r.schedule.completed_by x (due r R x) from
    fun x hx => hall _ x hx (Nat.lt_succ_self _)
  intro d
  induction d with
  | zero => exact fun _ _ h0 => absurd h0 (Nat.not_lt_zero _)
  | succ d ih =>
    intro x hx hxd
    rcases Nat.lt_or_eq_of_le (Nat.le_of_lt_succ hxd) with hlt | heq
    · exact ih x hx hlt
    · refine hstep x hx (no_two_waiting h hrun hbelow fun y hy hyd => ih y hy (by omega))

/-- **From the nominal release, on a level whose subscriptions burst.** Every
task of level `l` solves the check with its own numbers (`Solves.shared` gives
them from `Solves`), and every task that
bursts has a bound below its period: then every job of the level meets its
bound. Assumes that the executor schedules by rules 1 to 4 and 6 (`Obeys`) and,
inside level `l`, by rank except as `RankOrderUnlessBurst` allows. -/
theorem response_from_nominal_bursts (h : Obeys c r) {bursts : Fin n → Bool} {l : Nat}
    (hrun : RankOrderUnlessBurst c r bursts l) {B L R : Fin n → Nat} {s f : Fin n → Nat → Nat}
    (hs : ∀ i, (c.task i).level = l → SolvesShared c i (B i) (fun _ => 0) (L i) (s i) (f i))
    (hR : ∀ i, (c.task i).level = l → ∀ q < eta (c.task i).period (c.task i).jitter (L i),
      f i q + (c.task i).jitter ≤ R i + q * (c.task i).period)
    (hbelow : ∀ m, (c.task m).level = l → bursts m = true → R m < (c.task m).period) :
    ∀ i k, (c.task i).level = l → r.schedule.completed_by ⟨i, k⟩ (r.nominal i k + R i) := by
  intro i k hi
  refine bounded_with_bursts h hrun hbelow (fun x hx ho => ?_) ⟨i, k⟩ hi
  have ho' : InRankOrderBefore c r (c.task x.task).level (due r R x) := hx ▸ ho
  exact response_from_nominal_shared h (order_of_rank h ho') (hs x.task hx) (hR x.task hx)

end RlmProofs.Rta
