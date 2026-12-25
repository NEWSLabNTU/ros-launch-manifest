import RlmProofs.Check.OwnTailBursts

/-!
# Tasks whose releases are not proved (format 5)

A callback released by messages has no period anyone has proved: its
publisher's rate is a claim about another program. `Obeys.releases` asks a
period and a jitter of every task of the core, so one such task used to leave
every bound on its core unproved, a timer more urgent than all of them
included.

**Only the claim's level and the more urgent ones are read.** A bound for a
task of level `l` rests on `ObeysCut` at `l` (`answer_sound_cut` and its
siblings): the releases of the tasks of level `l` or a more urgent one. A less
urgent task holds the claim up only by blocking, bounded by its cost and its
critical sections, never by how often it is released. So a timer more urgent
than every message-released callback gets a proved bound whatever those
callbacks' periods.

The cut is by level, not by rank: a task on the claim's level ranked behind
it is read too. On a level that works in passes the proof bounds the index of
each of its jobs that starts in the busy interval by its releases
(`late_covered`), and `answerAll` reads the bounds of every task of a level
with a burst.

**The check.** `rel m` says whether task `m`'s releases are proved to keep
its period and jitter (format 5's `releases`, absent meaning proved). A claim
about task `i` is refused `releases` when some task of `i`'s level or a more
urgent one is not; a less urgent one refuses nothing. A core that is
`invalid` stays so first, then `releases`, then every other refusal in its
order (`withReleases`).

**What `bounded` means** (`answerTaskTailRel_sound` and its siblings): every
task the bound reads the releases of is stated proved, and the bound holds in
every run that keeps the rules and the releases of those tasks (`RunsCut` at
the claim's level). An unproved task's releases are never assumed.
-/

namespace RlmProofs.Check

open RlmProofs.Rta

variable {n : Nat}

/-- The facts make no core: tasks of one queue that differ in level or rank,
a period of 0, or a threshold less urgent than its level. -/
def invalidFacts (f : CoreFacts n) : Bool := !slotsValid f || f.core?.isNone

/-- Every task of `i`'s level or a more urgent one has its releases proved. -/
def releasesKept (f : CoreFacts n) (rel : Fin n → Bool) (i : Fin n) : Bool :=
  decide (∀ m, (f.task m).level ≤ (f.task i).level → rel m = true)

/-- **The answer `a` of a check, with the releases stated per task**:
`invalid` first, then `releases`, then `a`. -/
def withReleases (f : CoreFacts n) (rel : Fin n → Bool) (i : Fin n) (a : Answer) : Answer :=
  if invalidFacts f then .unanalysable .invalid
  else if releasesKept f rel i then a else .unanalysable .releases

theorem withReleases_bounded {f : CoreFacts n} {rel : Fin n → Bool} {i : Fin n} {a : Answer}
    (h : withReleases f rel i a = .bounded) :
    a = .bounded ∧ ∀ m, (f.task m).level ≤ (f.task i).level → rel m = true := by
  unfold withReleases at h
  split at h
  · exact absurd h (by simp)
  · split at h
    · next hk => exact ⟨h, of_decide_eq_true hk⟩
    · exact absurd h (by simp)

/-- With every task proved, `withReleases` is the answer it wraps, unless the
facts are invalid. -/
theorem withReleases_all {f : CoreFacts n} {i : Fin n} {a : Answer} (hv : invalidFacts f = false) :
    withReleases f (fun _ => true) i a = a := by
  unfold withReleases releasesKept
  simp [hv]

/-- Format 5's `answerTaskTail` (`r_ends: "tail"`). -/
def answerTaskTailRel (f : CoreFacts n) (rel : Fin n → Bool) (tc : Option (Fin n → Nat))
    (tl : Option (TailLock n)) (i : Fin n) (w : Found) (o : Origin) (R : Nat) : Answer :=
  withReleases f rel i (answerTaskTail f tc tl i w o R)

/-- Format 5's `answerOwnTail` (`r_ends: "callback"`). -/
def answerOwnTailRel (f : CoreFacts n) (rel : Fin n → Bool) (tc : Option (Fin n → Nat))
    (tl : Option (TailLock n)) (i : Fin n) (w : Found) (o : Origin) (R : Nat) : Answer :=
  withReleases f rel i (answerOwnTail f tc tl i w o R)

/-- Format 5's `answerAllTaskTail`: each claim with its own cut. -/
def answerAllTaskTailRel (f : CoreFacts n) (rel : Fin n → Bool) (tc : Option (Fin n → Nat))
    (tl : Option (TailLock n)) (w : Fin n → Found) (o : Origin) (R : Fin n → Nat) (i : Fin n) :
    Answer :=
  withReleases f rel i (answerAllTaskTail f tc tl w o R i)

/-- Format 5's `answerAllOwnTail`: each claim with its own cut. -/
def answerAllOwnTailRel (f : CoreFacts n) (rel : Fin n → Bool) (tc : Option (Fin n → Nat))
    (tl : Option (TailLock n)) (w : Fin n → Found) (o : Origin) (R : Fin n → Nat) (i : Fin n) :
    Answer :=
  withReleases f rel i (answerAllOwnTail f tc tl w o R i)

/-- **What `bounded` of `answerTaskTailRel` means**: every task of `i`'s level
or a more urgent one is stated proved, and every job of the callback, its tail
included, is done within `R` of the release the claim counts from, in every
run that keeps the releases of those tasks only (`RunsCut` of the charged
facts at `i`'s level). -/
theorem answerTaskTailRel_sound {f : CoreFacts n} {rel : Fin n → Bool} {tc : Option (Fin n → Nat)}
    {tl : Option (TailLock n)} {i : Fin n} {w : Found} {o : Origin} {R : Nat}
    (ha : answerTaskTailRel f rel tc tl i w o R = .bounded) :
    (∀ m, (f.task m).level ≤ (f.task i).level → rel m = true) ∧
    ∃ c : Core n, c.task = (effectiveTask f tc).task ∧
      ∀ r, RunsCut (effectiveTask f tc) c r (c.task i).level → ∀ k,
        r.schedule.completed_by ⟨i, k⟩ (o.of r i k + R) :=
  let ⟨h, hrel⟩ := withReleases_bounded ha
  ⟨hrel, answerTaskTail_sound_cut h⟩

/-- **What `bounded` of `answerOwnTailRel` means**: as
`answerTaskTailRel_sound`, the callback of every job ended within `R`
(`answerOwnTail_sound_cut`). -/
theorem answerOwnTailRel_sound {f : CoreFacts n} {rel : Fin n → Bool} {tc : Option (Fin n → Nat)}
    {tl : Option (TailLock n)} {i : Fin n} {w : Found} {o : Origin} {R : Nat}
    (ha : answerOwnTailRel f rel tc tl i w o R = .bounded) :
    (∀ m, (f.task m).level ≤ (f.task i).level → rel m = true) ∧
    ∃ c : Core n, c.task = (effectiveTask f tc).task ∧
      ∀ r, RunsCut (effectiveTask f tc) c r (c.task i).level →
        ∀ S : TailSplit f (tc.getD fun _ => 0) r, ∀ k, S.callbackDone ⟨i, k⟩ (o.of r i k + R) :=
  let ⟨h, hrel⟩ := withReleases_bounded ha
  ⟨hrel, answerOwnTail_sound_cut h⟩

/-- `answerTaskTailRel_sound` over the whole core, per claim: the claim about
`i` reads the releases of `i`'s level and the more urgent ones only. -/
theorem answerAllTaskTailRel_sound {f : CoreFacts n} {rel : Fin n → Bool}
    {tc : Option (Fin n → Nat)} {tl : Option (TailLock n)} {w : Fin n → Found} {o : Origin}
    {R : Fin n → Nat} {i : Fin n} (ha : answerAllTaskTailRel f rel tc tl w o R i = .bounded) :
    (∀ m, (f.task m).level ≤ (f.task i).level → rel m = true) ∧
    ∃ c : Core n, c.task = (effectiveTask f tc).task ∧
      ∀ r, RunsAllCut (effectiveTask f tc) c r (c.task i).level → ∀ k,
        r.schedule.completed_by ⟨i, k⟩ (o.of r i k + R i) :=
  let ⟨h, hrel⟩ := withReleases_bounded ha
  ⟨hrel, answerAllTaskTail_sound_cut h⟩

/-- `answerOwnTailRel_sound` over the whole core, per claim. -/
theorem answerAllOwnTailRel_sound {f : CoreFacts n} {rel : Fin n → Bool}
    {tc : Option (Fin n → Nat)} {tl : Option (TailLock n)} {w : Fin n → Found} {o : Origin}
    {R : Fin n → Nat} {i : Fin n} (ha : answerAllOwnTailRel f rel tc tl w o R i = .bounded) :
    (∀ m, (f.task m).level ≤ (f.task i).level → rel m = true) ∧
    ∃ c : Core n, c.task = (effectiveTask f tc).task ∧
      ∀ r, RunsAllCut (effectiveTask f tc) c r (c.task i).level →
        ∀ S : TailSplit f (tc.getD fun _ => 0) r, ∀ k, S.callbackDone ⟨i, k⟩ (o.of r i k + R i) :=
  let ⟨h, hrel⟩ := withReleases_bounded ha
  ⟨hrel, answerAllOwnTail_sound_cut h⟩

end RlmProofs.Check
