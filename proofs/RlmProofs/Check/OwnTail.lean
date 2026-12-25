import RlmProofs.Check.Tail

/-!
# A bound to the end of the callback, with each task's own tail (rlm #129)

`answerTail` (`Check/Tail.lean`) bounds a job **with** the tail that may
follow it: every job of a level carries the longest tail any pass of that
level can end with. nano-ros reports a callback's deadline at the end of the
callback itself, and charges each tail to the component whose callback causes
it. This file states that second event, and the per-task charge it rests on.

**The tail moves from the level to the task.** The facts give each task `m`
the tail its job causes, `tc m`: its component's tick, plus the executor's
hold work. A job of `m` then carries `C_m + tc m` (`CoreFacts.withTaskTail`),
and the check of that core is the check of this one, as in `Check/Tail.lean`.
A component that ticks once for several of its callbacks in one pass is
charged once per callback, which is more than it does and so passes.

**Two events.**
* `answerTaskTail`: `R` ends at the end of the job's tail. It is `answerTail`
  with the cost per task (`answerTail_eq_taskTail`).
* `answerOwnTail`: `R` ends at the end of the callback. Every job that can
  delay the analysed job carries its tail: a more urgent one, one of a less
  urgent rank that blocks it through its threshold, and an earlier job of the
  analysed task itself, which still counts at `C_i + tc i` in the job's start.
  The analysed job alone is charged `C_i` in its finish (`SolvesUpTo`): its
  own tail runs after its callback ends, so it cannot delay that end.

**The premises this adds** (nothing proves them):
* A job of task `m` causes at most `tc m` of tail work, kernel overheads
  included (`TailSplit.tail_le`), and the job's callback costs at most
  `C_m` (`TailSplit.callback_le`).
* The tail runs on the worker of the job that caused it, right after that
  callback, and the worker takes no other job before it is done: the job in
  `Runs` of the charged facts is the callback followed by its tail
  (`TailSplit.split`), so the scheduler's rules hold of the two together.
* While the tail runs, the worker holds the level the callback held, or the
  ceiling of the lock the facts name as the tails' lock while inside it. With
  no such lock the check asks that every task with a tail cost has its
  threshold at its level, so that held level is its own (`taskTailsHold`); a
  task that holds a more urgent level is refused (`unanalysable tail`).
* The callback runs first in its job, so it has ended once the job has had as
  much service as the callback needs (`TailSplit.callbackDone`).

A release that arrives while a tail of its own level is under way waits for
it: that tail's job is ahead of it (an earlier job of a more urgent rank, or
of its own task) and counts in its start, or is behind it in rank and counts
in the blocking, at `C_m + tc m`.

**A tail under the executor's lock** (D5). On an executor whose levels share
one lock, a less urgent level's tail, run under that lock, blocks a more
urgent level's dispatch. The facts state that lock as an ordinary lock of
`CoreFacts.lockFacts`, ceiling at the most urgent level sharing it, each task
whose jobs cause a tail among its takers, and name it as the tails' lock
(`TailLock`), with how it is held. The lock rules of `Obeys` (rlm #124) then
charge its blocking: once per busy period, the longest stated section of a
less urgent taker. That section is the hold work plus one piece when the
lock is let go per piece with a handoff to the most urgent waiter, which
`Obeys.sections` takes as: while such a waiter waits, a stretch of pieces
back to back is one section. Otherwise the callback in progress and the whole
tail are one hold, and `tailLockOk` asks the section to cover `C_m + tc m`.
How the lock is held and whether a release hands off are stated or the core
is refused. Under such a lock the tail holds the lock's ceiling, so a task's
threshold need not be its level, only no more urgent than the ceiling
(`tailLockOk` in place of `taskTailsHold`).

A task whose tail cost is not listed is charged nothing: `tc m = 0` says its
jobs cause no tail. A tail stated (`tail = some true`) with no costs at all
stays `unanalysable tail`.

**What is not covered.** A level whose callbacks take several messages in one
dispatch is refused (`unanalysable burst`) by both `answerOwnTail` and
`answerAllOwnTail`: `answerAll`'s argument for such a level rests on every
job of the level being done by its bound, and a bound to the end of the
callback says nothing of the tail after it.
-/

namespace RlmProofs.Check

open RlmProofs.Rta

variable {n : Nat}

/-! ## The finish for part of a job -/

/-- `solves`, with `p` in place of the task's cost in the finish only: job `q`
has had `p` units of service by `f q`. Every earlier job of the task still
counts at the task's cost. -/
def solvesUpTo (c : Core n) (i : Fin n) (X : Fin n → Nat) (w : Found) (o : Origin) (R p : Nat) :
    Bool :=
  let s q := w.starts.getD q 0
  let f q := w.ends.getD q 0
  let t := c.task i
  decide (0 < w.length) &&
  (List.finRange n).all (fun m => !(decide ((c.task m).threshold ≤ t.level ∧
    (t.level < (c.task m).level ∨ t.level = (c.task m).level ∧ t.rank < (c.task m).rank))) ||
    decide ((c.task m).cost ≤ w.blocking)) &&
  (List.finRange n).all (fun m => !(decide (t.level < (c.task m).threshold ∧
    (t.level < (c.task m).level ∨ t.level = (c.task m).level ∧ t.rank < (c.task m).rank))) ||
    decide (c.critical m t.level ≤ w.blocking)) &&
  (!c.inherit || decide (sumOver n (behindTask c i) (share c i) ≤ w.blocking)) &&
  decide (w.blocking + total X + sumOver n (competes c i) (fun m => demand c m w.length) ≤ w.length) &&
  (List.range (eta t.period t.jitter w.length)).all fun q =>
    decide (w.blocking + total X + q * t.cost + sumOver n (before c i) (fun m => demand c m (s q + 1)) ≤ s q) &&
    decide (s q + p +
      sumOver n (preempts c i) (fun m => demand c m (f q) - demand c m (s q + 1)) ≤ f q) &&
    decide (covers o t R q (f q))

theorem solvesUpTo_iff {c : Core n} {i : Fin n} {X : Fin n → Nat} {w : Found} {o : Origin}
    {R p : Nat} (h : solvesUpTo c i X w o R p = true) :
    SolvesUpTo c i w.blocking X w.length (fun q => w.starts.getD q 0) (fun q => w.ends.getD q 0) p ∧
    ∀ q < eta (c.task i).period (c.task i).jitter w.length,
      covers o (c.task i) R q (w.ends.getD q 0) := by
  simp only [solvesUpTo, Bool.and_eq_true, List.all_eq_true, List.mem_range, List.mem_finRange,
    forall_const, decide_eq_true_eq, Bool.or_eq_true, Bool.not_eq_true', decide_eq_false_iff_not] at h
  obtain ⟨⟨⟨⟨⟨h₁, h₂⟩, h₂'⟩, h₂''⟩, h₃⟩, h₄⟩ := h
  exact ⟨⟨⟨fun m hm => (h₂ m).resolve_left fun hn => hn hm,
    fun m hm => (h₂' m).resolve_left fun hn => hn hm,
    fun hc => h₂''.resolve_left fun hn => by rw [hc] at hn; exact absurd hn (by decide)⟩, h₁, h₃,
    fun q hq => (h₄ q hq).1.1, fun q hq => (h₄ q hq).1.2⟩, fun q hq => (h₄ q hq).2⟩

/-- `answer`, with the finish of task `i`'s job asked for `p` units of service
only. -/
def answerUpTo (f : CoreFacts n) (i : Fin n) (w : Found) (o : Origin) (R p : Nat) : Answer :=
  match excluded f i with
  | some why => .unanalysable why
  | none => match f.core? with
    | none => .unanalysable .invalid
    | some c => if solvesUpTo c i (behindCount f c i w.length) w o R p then .bounded else .not_shown

/-- **What `bounded` of `answerUpTo` means**: every job of the callback is done
within `R` of the release the claim counts from, or has had `p` units of
service by then, in every run of that core. Assumes `RunsCut` at the
callback's level. -/
theorem answerUpTo_sound_cut {f : CoreFacts n} {i : Fin n} {w : Found} {o : Origin} {R p : Nat}
    (ha : answerUpTo f i w o R p = .bounded) :
    ∃ c : Core n, c.task = f.task ∧ ∀ r, RunsCut f c r (c.task i).level → ∀ k,
      r.schedule.completed_by ⟨i, k⟩ (o.of r i k + R) ∨
        p ≤ r.schedule.service ⟨i, k⟩ (o.of r i k + R) := by
  unfold answerUpTo at ha
  split at ha
  · exact absurd ha (by simp)
  · next hex =>
    split at ha
    · exact absurd ha (by simp)
    · next c hc =>
      split at ha
      · next hs =>
        have htask : c.task = f.task := by
          unfold CoreFacts.core? at hc
          split at hc
          · rw [← Option.some.inj hc]
          · exact absurd hc (by simp)
        obtain ⟨hsol, hR⟩ := solvesUpTo_iff hs
        unfold excluded at hex
        (repeat' split at hex) <;> first | (cases hex; done) | skip
        next h₁ h₂ h₃ h₄ _ _ h₅ =>
        refine ⟨c, htask, fun r hr k => ?_⟩
        have hrun := hr.rules (Classical.not_not.mp h₁) (Classical.not_not.mp h₂)
          (by simpa using h₃) (Classical.not_not.mp h₄)
        have hnb : noneOn f.task f.bursts (c.task i).level = true := by
          rw [htask]
          simpa using h₅
        cases hor : orderly f (c.task i).level with
        | true =>
          have hX : behindCount f c i w.length = fun _ => 0 := by
            unfold behindCount
            rw [hor]
            rfl
          rw [hX] at hsol
          have ho := fun T => order_of_rank (L := w.length) (T := T) hrun ((hr.in_order _ hor).before T)
          cases o with
          | nominal => exact response_from_nominal_upto hrun (ho _) hsol hR
          | actual => exact response_from_release_upto hrun (ho _) hsol hR
        | false =>
          have hX : behindCount f c i w.length = passCountMin c i w.length := by
            unfold behindCount
            rw [hor]
            rfl
          rw [hX] at hsol
          cases o with
          | nominal =>
            obtain ⟨P⟩ := hr.in_passes _ hnb hor (r.nominal i k + R)
            exact response_from_nominal_upto hrun (order_of_passes_min hrun (Nat.le_refl _) P _) hsol hR
          | actual =>
            obtain ⟨P⟩ := hr.in_passes _ hnb hor (r.release i k + R)
            exact response_from_release_upto hrun (order_of_passes_min hrun (Nat.le_refl _) P _) hsol hR
      · exact absurd ha (by simp)

/-- `answerUpTo_sound_cut` under `Runs`. -/
theorem answerUpTo_sound {f : CoreFacts n} {i : Fin n} {w : Found} {o : Origin} {R p : Nat}
    (ha : answerUpTo f i w o R p = .bounded) :
    ∃ c : Core n, c.task = f.task ∧ ∀ r, Runs f c r → ∀ k,
      r.schedule.completed_by ⟨i, k⟩ (o.of r i k + R) ∨
        p ≤ r.schedule.service ⟨i, k⟩ (o.of r i k + R) :=
  let ⟨c, hc, hall⟩ := answerUpTo_sound_cut ha
  ⟨c, hc, fun r hr => hall r (hr.cut _)⟩

/-! ## Each task's own tail -/

/-- The facts of the same core with each task's own tail charged to its cost,
and so with no tail left over. -/
def CoreFacts.withTaskTail (f : CoreFacts n) (tc : Fin n → Nat) : CoreFacts n :=
  { f with task := fun m => { f.task m with cost := (f.task m).cost + tc m }, tail := some false }

/-- Every task with a tail cost has its threshold at its level, so the level
its tail holds is its own. -/
def taskTailsHold (f : CoreFacts n) (tc : Fin n → Nat) : Bool :=
  (List.finRange n).all fun m =>
    decide (tc m = 0) || decide ((f.task m).threshold = (f.task m).level)

/-- How the executor holds its lock over a tail (rlm #129, D5). -/
inductive TailHold where
  /-- The lock is let go after each piece of the tail. -/
  | perPiece
  /-- The lock is held over the whole tail. -/
  | wholeTail
  deriving DecidableEq, Repr

/-- **The lock a core's tails run under** (rlm #129, D5): one executor's lock,
shared by the levels it serves, stated as one of `CoreFacts.lockFacts` with
its ceiling at the most urgent level that shares it and each task whose jobs
cause a tail among its takers. A field that is `none` is not stated. -/
structure TailLock (n : Nat) where
  /-- Its place in `CoreFacts.lockFacts`. -/
  lock : Nat
  /-- Per piece, or the whole tail. -/
  hold : Option TailHold
  /-- Whether letting the lock go hands it to the most urgent job that waits
  for it. -/
  handoff : Option Bool

/-- Each task's longest hold of the tail lock is covered by its stated section:
with the lock let go per piece and a handoff, the section is the hold work
plus one piece, which the facts state; otherwise the job's whole tail and the
callback in progress are one hold, and the section must cover `C_m + tc m`.
Every task with a tail cost is a taker, and holds the lock's ceiling (as the
check analyses it, `LockFacts.ceilingIn`), as
urgent as its threshold or more, while it runs its tail; `hold` and `handoff`
are stated. -/
def tailLockOk (f : CoreFacts n) (tc : Fin n → Nat) (tl : TailLock n) : Bool :=
  match f.lockFacts[tl.lock]?, tl.hold, tl.handoff with
  | some K, some hold, some handoff =>
    (List.finRange n).all fun m =>
      decide (tc m = 0) ||
        match (K.takers.find? fun p => decide (p.1 = m)).bind (·.2) with
        | none => false
        | some sec => decide (K.ceilingIn f.task ≤ (f.task m).threshold) &&
          (decide (hold = .perPiece ∧ handoff = true) || decide ((f.task m).cost + tc m ≤ sec))
  | _, _, _ => false

/-- The tails are held as the check can judge them: each at its own task's
level, or, where the facts state the lock the tails run under, under that
lock as `tailLockOk` asks. -/
def tailsHeld (f : CoreFacts n) (tc : Fin n → Nat) : Option (TailLock n) → Bool
  | none => taskTailsHold f tc
  | some tl => tailLockOk f tc tl

/-- The facts the per-task checks judge: with each task's tail charged where a
tail is stated with its costs, as given otherwise. -/
def effectiveTask (f : CoreFacts n) (tc : Option (Fin n → Nat)) : CoreFacts n :=
  match f.tail, tc with
  | some true, some t => f.withTaskTail t
  | _, _ => f

/-- **The check with each task's own tail, `R` to the end of the tail.** -/
def answerTaskTail (f : CoreFacts n) (tc : Option (Fin n → Nat)) (tl : Option (TailLock n)) (i : Fin n) (w : Found)
    (o : Origin) (R : Nat) : Answer :=
  match f.tail, tc with
  | some true, some t =>
    if tailsHeld f t tl then answer (f.withTaskTail t) i w o R else .unanalysable .tail
  | _, _ => answer f i w o R

/-- `answerAll` with each task's own tail, `R` to the end of the tail. -/
def answerAllTaskTail (f : CoreFacts n) (tc : Option (Fin n → Nat)) (tl : Option (TailLock n)) (w : Fin n → Found)
    (o : Origin) (R : Fin n → Nat) (i : Fin n) : Answer :=
  match f.tail, tc with
  | some true, some t =>
    if tailsHeld f t tl then answerAll (f.withTaskTail t) w o R i else .unanalysable .tail
  | _, _ => answerAll f w o R i

/-- **The check with each task's own tail, `R` to the end of the callback.**
Every job is charged its tail, and the analysed job's finish asks only for its
callback's cost. -/
def answerOwnTail (f : CoreFacts n) (tc : Option (Fin n → Nat)) (tl : Option (TailLock n)) (i : Fin n) (w : Found)
    (o : Origin) (R : Nat) : Answer :=
  match f.tail, tc with
  | some true, some t =>
    if tailsHeld f t tl then answerUpTo (f.withTaskTail t) i w o R (f.task i).cost
    else .unanalysable .tail
  | _, _ => answer f i w o R

/-- `answerOwnTail` over the whole core. With a tail charged it is
`answerOwnTail` claim by claim, and a level with a burst is refused; with no
tail it is `answerAll`, whose bound to the end of the job is one to the end of
the callback. -/
def answerAllOwnTail (f : CoreFacts n) (tc : Option (Fin n → Nat)) (tl : Option (TailLock n)) (w : Fin n → Found)
    (o : Origin) (R : Fin n → Nat) (i : Fin n) : Answer :=
  match f.tail, tc with
  | some true, some t =>
    if tailsHeld f t tl then answerUpTo (f.withTaskTail t) i (w i) o (R i) (f.task i).cost
    else .unanalysable .tail
  | _, _ => answerAll f w o R i

/-- `answerTail` is `answerTaskTail` with each task charged its level's tail. -/
theorem answerTail_eq_taskTail (f : CoreFacts n) (tc : Option (Nat → Nat)) (i : Fin n) (w : Found)
    (o : Origin) (R : Nat) :
    answerTail f tc i w o R = answerTaskTail f (tc.map fun t m => t (f.task m).level) none i w o R := by
  unfold answerTail answerTaskTail
  rcases f.tail with _ | _ | _ <;> rcases tc with _ | t <;> rfl

/-- `answerAllTail` is `answerAllTaskTail` with each task charged its level's
tail. -/
theorem answerAllTail_eq_taskTail (f : CoreFacts n) (tc : Option (Nat → Nat)) (w : Fin n → Found)
    (o : Origin) (R : Fin n → Nat) (i : Fin n) :
    answerAllTail f tc w o R i = answerAllTaskTail f (tc.map fun t m => t (f.task m).level) none w o R i := by
  unfold answerAllTail answerAllTaskTail
  rcases f.tail with _ | _ | _ <;> rcases tc with _ | t <;> rfl

/-- **How a job's work splits** into its callback and the tail it causes: the
premises of the per-task checks that `Runs` does not carry. A job of task `m`
in the run is its callback, of at most `C_m`, followed by its tail, of at most
`tc m`. -/
structure TailSplit (f : CoreFacts n) (tc : Fin n → Nat) (r : CoreRun n) where
  /-- The service the job's callback needs. -/
  callback : Job n → Nat
  /-- The service the tail it causes needs. -/
  tail : Job n → Nat
  /-- The job is its callback and its tail, run on one worker with nothing
  between them. -/
  split : ∀ j, r.cost j = callback j + tail j
  callback_le : ∀ j, callback j ≤ (f.task j.task).cost
  /-- A job causes at most its task's tail cost. -/
  tail_le : ∀ j, tail j ≤ tc j.task

/-- Job `j`'s callback has ended by `t`: it runs first in its job, so it has
ended once the job has had the service it needs. -/
def TailSplit.callbackDone {f : CoreFacts n} {tc : Fin n → Nat} {r : CoreRun n}
    (S : TailSplit f tc r) (j : Job n) (t : Nat) : Prop :=
  S.callback j ≤ r.schedule.service j t

theorem TailSplit.done_of {f : CoreFacts n} {tc : Fin n → Nat} {r : CoreRun n}
    (S : TailSplit f tc r) {j : Job n} {t : Nat}
    (h : r.schedule.completed_by j t ∨ (f.task j.task).cost ≤ r.schedule.service j t) :
    S.callbackDone j t := by
  unfold callbackDone
  rcases h with hc | hs
  · exact Nat.le_trans (show S.callback j ≤ r.cost j by rw [S.split j]; exact Nat.le_add_right _ _) hc
  · exact Nat.le_trans (S.callback_le j) hs

/-- A `bounded` of `answerTaskTail` is a `bounded` of `answer` over the facts
it judged. -/
theorem answerTaskTail_effective {f : CoreFacts n} {tc : Option (Fin n → Nat)} {tl : Option (TailLock n)} {i : Fin n}
    {w : Found} {o : Origin} {R : Nat} (ha : answerTaskTail f tc tl i w o R = .bounded) :
    answer (effectiveTask f tc) i w o R = .bounded := by
  unfold answerTaskTail at ha
  unfold effectiveTask
  revert ha
  generalize f.tail = x
  intro ha
  rcases x with _ | _ | _ <;> rcases tc with _ | t <;> simp only at ha ⊢ <;> try exact ha
  split at ha
  · exact ha
  · exact absurd ha (by simp)

theorem answerAllTaskTail_effective {f : CoreFacts n} {tc : Option (Fin n → Nat)} {tl : Option (TailLock n)}
    {w : Fin n → Found} {o : Origin} {R : Fin n → Nat} {i : Fin n}
    (ha : answerAllTaskTail f tc tl w o R i = .bounded) :
    answerAll (effectiveTask f tc) w o R i = .bounded := by
  unfold answerAllTaskTail at ha
  unfold effectiveTask
  revert ha
  generalize f.tail = x
  intro ha
  rcases x with _ | _ | _ <;> rcases tc with _ | t <;> simp only at ha ⊢ <;> try exact ha
  split at ha
  · exact ha
  · exact absurd ha (by simp)

/-- **What `bounded` of `answerTaskTail` means**: every job of the callback,
the tail it causes included, is done within `R` of the release the claim
counts from, in every run of the core whose costs carry each task's tail.
Assumes `RunsCut` of the charged facts at the callback's level. -/
theorem answerTaskTail_sound_cut {f : CoreFacts n} {tc : Option (Fin n → Nat)} {tl : Option (TailLock n)}
    {i : Fin n} {w : Found} {o : Origin} {R : Nat} (ha : answerTaskTail f tc tl i w o R = .bounded) :
    ∃ c : Core n, c.task = (effectiveTask f tc).task ∧
      ∀ r, RunsCut (effectiveTask f tc) c r (c.task i).level → ∀ k,
        r.schedule.completed_by ⟨i, k⟩ (o.of r i k + R) :=
  answer_sound_cut (answerTaskTail_effective ha)

/-- `answerTaskTail_sound_cut` under `Runs`. -/
theorem answerTaskTail_sound {f : CoreFacts n} {tc : Option (Fin n → Nat)} {tl : Option (TailLock n)} {i : Fin n}
    {w : Found} {o : Origin} {R : Nat} (ha : answerTaskTail f tc tl i w o R = .bounded) :
    ∃ c : Core n, c.task = (effectiveTask f tc).task ∧ ∀ r, Runs (effectiveTask f tc) c r → ∀ k,
      r.schedule.completed_by ⟨i, k⟩ (o.of r i k + R) :=
  answer_sound (answerTaskTail_effective ha)

/-- `answerAll_sound_cut` with each task's own tail. -/
theorem answerAllTaskTail_sound_cut {f : CoreFacts n} {tc : Option (Fin n → Nat)}
    {tl : Option (TailLock n)} {w : Fin n → Found} {o : Origin} {R : Fin n → Nat} {i : Fin n}
    (ha : answerAllTaskTail f tc tl w o R i = .bounded) :
    ∃ c : Core n, c.task = (effectiveTask f tc).task ∧
      ∀ r, RunsAllCut (effectiveTask f tc) c r (c.task i).level → ∀ k,
        r.schedule.completed_by ⟨i, k⟩ (o.of r i k + R i) :=
  answerAll_sound_cut (answerAllTaskTail_effective ha)

/-- `answerAll_sound` with each task's own tail. -/
theorem answerAllTaskTail_sound {f : CoreFacts n} {tc : Option (Fin n → Nat)} {tl : Option (TailLock n)}
    {w : Fin n → Found} {o : Origin} {R : Fin n → Nat} {i : Fin n}
    (ha : answerAllTaskTail f tc tl w o R i = .bounded) :
    ∃ c : Core n, c.task = (effectiveTask f tc).task ∧ ∀ r, RunsAll (effectiveTask f tc) c r → ∀ k,
      r.schedule.completed_by ⟨i, k⟩ (o.of r i k + R i) :=
  answerAll_sound (answerAllTaskTail_effective ha)

/-- A `bounded` of `answerOwnTail`: done, or the analysed task's callback cost
served, in every run of the facts it judged. -/
theorem answerOwnTail_progress_cut {f : CoreFacts n} {tc : Option (Fin n → Nat)}
    {tl : Option (TailLock n)} {i : Fin n}
    {w : Found} {o : Origin} {R : Nat} (ha : answerOwnTail f tc tl i w o R = .bounded) :
    ∃ c : Core n, c.task = (effectiveTask f tc).task ∧
      ∀ r, RunsCut (effectiveTask f tc) c r (c.task i).level → ∀ k,
        r.schedule.completed_by ⟨i, k⟩ (o.of r i k + R) ∨
          (f.task i).cost ≤ r.schedule.service ⟨i, k⟩ (o.of r i k + R) := by
  unfold answerOwnTail at ha
  unfold effectiveTask
  revert ha
  generalize f.tail = x
  intro ha
  have plain : answer f i w o R = .bounded → ∃ c : Core n, c.task = f.task ∧
      ∀ r, RunsCut f c r (c.task i).level → ∀ k,
        r.schedule.completed_by ⟨i, k⟩ (o.of r i k + R) ∨
          (f.task i).cost ≤ r.schedule.service ⟨i, k⟩ (o.of r i k + R) := fun h => by
    obtain ⟨c, hc, hall⟩ := answer_sound_cut h
    exact ⟨c, hc, fun r hr k => Or.inl (hall r hr k)⟩
  rcases x with _ | _ | _ <;> rcases tc with _ | t <;> simp only at ha ⊢ <;> try exact plain ha
  split at ha
  · exact answerUpTo_sound_cut ha
  · exact absurd ha (by simp)

/-- `answerOwnTail_progress_cut` under `Runs`. -/
theorem answerOwnTail_progress {f : CoreFacts n} {tc : Option (Fin n → Nat)} {tl : Option (TailLock n)} {i : Fin n}
    {w : Found} {o : Origin} {R : Nat} (ha : answerOwnTail f tc tl i w o R = .bounded) :
    ∃ c : Core n, c.task = (effectiveTask f tc).task ∧ ∀ r, Runs (effectiveTask f tc) c r → ∀ k,
      r.schedule.completed_by ⟨i, k⟩ (o.of r i k + R) ∨
        (f.task i).cost ≤ r.schedule.service ⟨i, k⟩ (o.of r i k + R) :=
  let ⟨c, hc, hall⟩ := answerOwnTail_progress_cut ha
  ⟨c, hc, fun r hr => hall r (hr.cut _)⟩

/-- **What `bounded` of `answerOwnTail` means**: the callback of every job of
task `i` has ended within `R` of the release the claim counts from, in every
run of the core whose costs carry each task's tail, and in which each job is
its callback followed by the tail it causes. Assumes `Runs` of the charged
facts, at the callback's level, and `TailSplit`: the premises in this file's
header. -/
theorem answerOwnTail_sound_cut {f : CoreFacts n} {tc : Option (Fin n → Nat)} {tl : Option (TailLock n)} {i : Fin n}
    {w : Found} {o : Origin} {R : Nat} (ha : answerOwnTail f tc tl i w o R = .bounded) :
    ∃ c : Core n, c.task = (effectiveTask f tc).task ∧
      ∀ r, RunsCut (effectiveTask f tc) c r (c.task i).level →
        ∀ S : TailSplit f (tc.getD fun _ => 0) r, ∀ k, S.callbackDone ⟨i, k⟩ (o.of r i k + R) := by
  obtain ⟨c, hc, hall⟩ := answerOwnTail_progress_cut ha
  exact ⟨c, hc, fun r hr S k => S.done_of (hall r hr k)⟩

/-- `answerOwnTail_sound_cut` under `Runs`. -/
theorem answerOwnTail_sound {f : CoreFacts n} {tc : Option (Fin n → Nat)} {tl : Option (TailLock n)} {i : Fin n}
    {w : Found} {o : Origin} {R : Nat} (ha : answerOwnTail f tc tl i w o R = .bounded) :
    ∃ c : Core n, c.task = (effectiveTask f tc).task ∧ ∀ r, Runs (effectiveTask f tc) c r →
      ∀ S : TailSplit f (tc.getD fun _ => 0) r, ∀ k, S.callbackDone ⟨i, k⟩ (o.of r i k + R) :=
  let ⟨c, hc, hall⟩ := answerOwnTail_sound_cut ha
  ⟨c, hc, fun r hr => hall r (hr.cut _)⟩

/-- `answerOwnTail_sound_cut` over the whole core. Assumes `RunsAllCut` of the
charged facts at the callback's level and `TailSplit`. -/
theorem answerAllOwnTail_sound_cut {f : CoreFacts n} {tc : Option (Fin n → Nat)}
    {tl : Option (TailLock n)} {w : Fin n → Found} {o : Origin} {R : Fin n → Nat} {i : Fin n}
    (ha : answerAllOwnTail f tc tl w o R i = .bounded) :
    ∃ c : Core n, c.task = (effectiveTask f tc).task ∧
      ∀ r, RunsAllCut (effectiveTask f tc) c r (c.task i).level →
        ∀ S : TailSplit f (tc.getD fun _ => 0) r, ∀ k, S.callbackDone ⟨i, k⟩ (o.of r i k + R i) := by
  unfold answerAllOwnTail at ha
  unfold effectiveTask
  revert ha
  generalize f.tail = x
  intro ha
  have plain : answerAll f w o R i = .bounded → ∃ c : Core n, c.task = f.task ∧
      ∀ r, RunsAllCut f c r (c.task i).level →
        ∀ S : TailSplit f (tc.getD fun _ => 0) r, ∀ k, S.callbackDone ⟨i, k⟩ (o.of r i k + R i) :=
    fun h => by
      obtain ⟨c, hc, hall⟩ := answerAll_sound_cut h
      exact ⟨c, hc, fun r hr S k => S.done_of (Or.inl (hall r hr k))⟩
  rcases x with _ | _ | _ <;> rcases tc with _ | t <;> simp only at ha ⊢ <;> try exact plain ha
  split at ha
  · obtain ⟨c, hc, hall⟩ := answerUpTo_sound_cut ha
    exact ⟨c, hc, fun r hr S k => S.done_of (hall r hr.toRunsCut k)⟩
  · exact absurd ha (by simp)

/-- `answerAllOwnTail_sound_cut` under `RunsAll`. -/
theorem answerAllOwnTail_sound {f : CoreFacts n} {tc : Option (Fin n → Nat)} {tl : Option (TailLock n)}
    {w : Fin n → Found} {o : Origin} {R : Fin n → Nat} {i : Fin n}
    (ha : answerAllOwnTail f tc tl w o R i = .bounded) :
    ∃ c : Core n, c.task = (effectiveTask f tc).task ∧ ∀ r, RunsAll (effectiveTask f tc) c r →
      ∀ S : TailSplit f (tc.getD fun _ => 0) r, ∀ k, S.callbackDone ⟨i, k⟩ (o.of r i k + R i) :=
  let ⟨c, hc, hall⟩ := answerAllOwnTail_sound_cut ha
  ⟨c, hc, fun r hr => hall r (hr.cut _)⟩

end RlmProofs.Check
