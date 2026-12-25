import RlmProofs.Check.OwnTail
import RlmProofs.Rta.OptionCExample

/-!
# Each task's own tail on a level whose callbacks burst (rlm #142)

`answerOwnTail` and `answerAllOwnTail` (`Check/OwnTail.lean`) bound a job to
the end of its callback, every job that can delay it charged its tail. Both
refused a level where a callback may take several messages in one dispatch
(`unanalysable burst`), and every nano-ros subscription does. This file
judges such a level in the form over every claim, `answerAllOwnTail`, as
`answerAll` judges one for a bound to the end of the job.

## What the burst theorems already give, and what they lack

A burst breaks rank order (whole drain, `RankOrderUnlessBurst`) or the pass
rules (`Passes` with the exception `BurstAt`) only while two jobs of one
bursting task wait together. `answerAll`'s argument (`Rta/Bursts.lean`:
`response_from_nominal_bursts`, `response_from_nominal_passes_bursts`) is an
induction on the instant each job is due by: a job of a bursting task that is
**done**, its whole job, before the next of its task is released leaves no
two waiting, so rank order (or the pass rules with no exception) holds before
that instant, so the next job's bound holds. Two things in that argument do
not carry over to a bound to the end of the callback:

* It reads **done** (`completed_by`), the callback and its tail. A bound to
  the end of the callback leaves the tail out, and a tail still running when
  the next message arrives is a job still pending, which is exactly what lets
  the drain take that message in the same dispatch.
* It reads the bound of **every** task of the level, while only the jobs of a
  task that bursts can make a start out of turn.

The second is a matter of the hypotheses: `no_burst_of`, `no_two_waiting_of`,
`passes_drop_of` and `bounded_by_due_on` (`Rta/Bursts.lean`) read only the
jobs of a task that bursts; the old names are their corollaries. The first
needs a bound to the end of the job of each task that bursts, and format 4
with `r_ends: "callback"` states none. The check derives it.

## The statement proved once

`bursters_rank_order` (whole drain, a level where no callback waits one more
pass) and `bursters_passes` (a level that works in passes): every task of the
level that bursts solves the check **to the end of its job** with a bound `D`
strictly below its period, counted from the nominal release. Then every job of
those tasks is done within `D`, and the level is in rank order (or keeps the
pass rules with no exception) **before every instant**. After that the level
is an orderly one, and any claim on it, to the end of the callback or of the
job, is checked as on such a level: the own-tail finish (`SolvesUpTo`) with
nothing behind where no callback waits one more pass, the pass count where one
does.

## The two executor models

* **Whole drain** (nano-ros today): one dispatch runs a subscription for every
  message that waits. Its premises are `RunsAll`'s `in_bursts`
  (`RankOrderUnlessBurst`) and `in_burst_passes` (`Passes` except `BurstAt`),
  which the theorems above take as they are.
* **Option C** (nano-ros after 2027-01-05): a dispatch runs only the messages
  that waited when it began, giving way by rank. Its exception `OptionCAt`
  (a second start of a bursting task in the dispatch another job of it began,
  the job released by then) is a `BurstAt`: the dispatch's first job was
  pending when it began and the second was released by then
  (`burstAt_of_optionCAt`). So option C's pass rules imply whole drain's
  (`Passes.weaken`, `passes_burst_of_optionC`), and the same for rank order
  (`rankOrderUnlessBurst_of_optionC`); `RunsAllCut.of_optionC` builds
  `RunsAllCut` from them. **One statement serves both**, and a bound proved
  with it holds of a run of either executor (`answerAllOwnTail_sound_optionC`).

  How the pass theorems relate: `response_from_nominal_passes_option_c` takes
  any exception that names only a task that bursts, `BurstAt` among them, so
  it applies to whole-drain runs too; neither theorem is a special case of the
  other, since they charge differently: the option C theorem charges a burster
  by Bertogna and Cirinei's window bound from its own bound (`within`), needs
  that bound only to be at least its cost, and so judges a backlog; the whole
  drain one keeps the pass count and needs the bound below the period. The
  check here uses the second, so on an option C run it judges a level only
  where no backlog forms (every burster done before its next message), where
  option C makes no start out of turn at all. An own-tail form of the window
  bound (the full-job bound of each burster read by `within`) is not proved
  here, and no check uses the option C count yet.

## The check

`answerAllUpTo` is `answerAll` with the analysed job's finish asked for `p`
units of service. On a level with a burst it asks:
* the claim's own finish, `solvesUpTo`, with `burstCount` (nothing behind
  where no callback waits one more pass, the pass count where one does), from
  the claim's own origin;
* for each task of the level that may burst, its own numbers with the ends
  moved to the end of the job (`tailFound`: each end raised by iterating the
  finish with the task's charged cost until it holds, at most a bounded number
  of steps), checked by `solves` from the nominal release with the bound
  `tailBound` they give, and that bound below its period (`burstersDone`).
  The iteration is a search, not trusted: what it returns is checked like any
  number the analysis gives.

`answerAllOwnTail` with a tail charged is `answerAllUpTo` of the charged facts
for the callback's cost, and so judges a burst level; on a level with no burst
it answers what it answered before (`answerAllUpTo_of_noneOn`). The single-claim
form `answerOwnTail` still refuses a burst level (`unanalysable burst`), as
`answer` does: it needs the numbers of every task of the level that bursts.

A core whose numbers make none (`invalid`) on a burst level is refused
`invalid` before the burst is looked at, as `answerAll` does; the old
`answerAllOwnTail` answered `burst` there first.
-/

namespace RlmProofs.Rta

variable {n : Nat} {c : Core n} {r : CoreRun n}

/-! ## The bursting tasks done, the level back in order -/

/-- **Whole drain, a level where no callback waits one more pass** (rlm #142):
every task of level `l` that `bursts` solves the check to the end of its job,
with a bound `D` below its period, from the nominal release. Then each of its
jobs is done within `D`, and the level is in rank order before every instant.
Assumes `Obeys` up to `l` and `RankOrderUnlessBurst`. -/
theorem bursters_rank_order {l : Nat} (h : ObeysCut c r l) {bursts : Fin n → Bool}
    (hrun : RankOrderUnlessBurst c r bursts l) {B L D : Fin n → Nat} {s f : Fin n → Nat → Nat}
    (hs : ∀ m, (c.task m).level = l → bursts m = true →
      SolvesShared c m (B m) (fun _ => 0) (L m) (s m) (f m))
    (hD : ∀ m, (c.task m).level = l → bursts m = true →
      ∀ q < eta (c.task m).period (c.task m).jitter (L m),
        f m q + (c.task m).jitter ≤ D m + q * (c.task m).period)
    (hbelow : ∀ m, (c.task m).level = l → bursts m = true → D m < (c.task m).period) :
    (∀ x : Job n, (c.task x.task).level = l → bursts x.task = true →
      r.schedule.completed_by x (due r D x)) ∧ ∀ T, InRankOrderBefore c r l T := by
  have hdone : ∀ x : Job n, (c.task x.task).level = l ∧ bursts x.task = true →
      r.schedule.completed_by x (due r D x) :=
    bounded_by_due_on (S := fun m => (c.task m).level = l ∧ bursts m = true)
      (fun T => InRankOrderBefore c r l T)
      (fun T hd => no_two_waiting_of h (Nat.le_refl _) hrun hbelow
        fun x hx hb hdx => hd x ⟨hx, hb⟩ hdx)
      (fun x ⟨hx, hb⟩ ho => by
        have ho' : InRankOrderBefore c r (c.task x.task).level (due r D x) := hx ▸ ho
        exact response_from_nominal_shared (hx ▸ h) (order_of_rank h ho') (hs x.task hx hb)
          (hD x.task hx hb))
  exact ⟨fun x hx hb => hdone x ⟨hx, hb⟩, fun T =>
    no_two_waiting_of h (Nat.le_refl _) hrun hbelow fun x hx hb _ => hdone x ⟨hx, hb⟩⟩

/-- **Whole drain, a level that works in passes** (rlm #142): as
`bursters_rank_order`, with the pass count, and the pass rules with the
exception `BurstAt` before every instant. Then the pass rules hold with no
exception before every instant. -/
theorem bursters_passes {l : Nat} (h : ObeysCut c r l) {bursts : Fin n → Bool}
    {slot : Fin n → Nat} (P : ∀ T, Passes c r l T (BurstAt r bursts) slot)
    {B L D : Fin n → Nat} {s f : Fin n → Nat → Nat}
    (hs : ∀ m, (c.task m).level = l → bursts m = true →
      SolvesShared c m (B m) (passCountMin c m (L m)) (L m) (s m) (f m))
    (hD : ∀ m, (c.task m).level = l → bursts m = true →
      ∀ q < eta (c.task m).period (c.task m).jitter (L m),
        f m q + (c.task m).jitter ≤ D m + q * (c.task m).period)
    (hbelow : ∀ m, (c.task m).level = l → bursts m = true → D m < (c.task m).period) :
    (∀ x : Job n, (c.task x.task).level = l → bursts x.task = true →
      r.schedule.completed_by x (due r D x)) ∧
      ∀ T, Nonempty (Passes c r l T (fun _ _ => False) slot) := by
  have hdone : ∀ x : Job n, (c.task x.task).level = l ∧ bursts x.task = true →
      r.schedule.completed_by x (due r D x) :=
    bounded_by_due_on (S := fun m => (c.task m).level = l ∧ bursts m = true)
      (fun T => Nonempty (Passes c r l T (fun _ _ => False) slot))
      (fun T hd => ⟨passes_drop_of h (Nat.le_refl _) (P T) hbelow
        fun x hx hb hdx => hd x ⟨hx, hb⟩ hdx⟩)
      (fun x ⟨hx, hb⟩ ⟨Q⟩ => by
        subst hx
        exact response_from_nominal_passes_min h Q (hs x.task rfl hb) (hD x.task rfl hb))
  exact ⟨fun x hx hb => hdone x ⟨hx, hb⟩, fun T =>
    ⟨passes_drop_of h (Nat.le_refl _) (P T) hbelow fun x hx hb _ => hdone x ⟨hx, hb⟩⟩⟩

/-! ## Option C's premises are whole drain's -/

/-- `Passes` with a larger exception. -/
def Passes.weaken {l T : Nat} {E E' : Job n → Nat → Prop} {slot : Fin n → Nat}
    (P : Passes c r l T E slot) (hE : ∀ y v, E y v → E' y v) : Passes c r l T E' slot where
  pass := P.pass
  slot_same := P.slot_same
  mono := P.mono
  once := fun hx hy huv hvT hl ht hp => hE _ _ (P.once hx hy huv hvT hl ht hp)
  own := P.own
  front := fun hx huT hl hfu hfp hfirst hpend hns hz hbeh =>
    hE _ _ (P.front hx huT hl hfu hfp hfirst hpend hns hz hbeh)

/-- **An option C start out of turn is a burst start** (rlm #142): the job
that began the dispatch was pending then, and the second was released by
then. Needs only that a job runs while it is pending. -/
theorem burstAt_of_optionCAt (hop : ∀ j t, r.runs t = some j → r.pending j t)
    {bursts : Fin n → Bool} {pass : Nat → Nat} {y : Job n} {v : Nat}
    (hy : OptionCAt r bursts pass y v) : BurstAt r bursts y v := by
  obtain ⟨hb, z, u, hzt, hne, hzu, huv, _, hrel⟩ := hy
  exact ⟨hb, z, u, hzt, hne, by omega, huv, hop z u hzu.1⟩

/-- Option C's pass rules are whole drain's. -/
def passes_burst_of_optionC (hop : ∀ j t, r.runs t = some j → r.pending j t)
    {bursts : Fin n → Bool} {pass : Nat → Nat} {l T : Nat} {slot : Fin n → Nat}
    (P : Passes c r l T (OptionCAt r bursts pass) slot) : Passes c r l T (BurstAt r bursts) slot :=
  P.weaken fun _ _ hy => burstAt_of_optionCAt hop hy

/-- **Option C inside level `l`, where no callback waits one more pass**: a
job that starts out of rank order does so in a dispatch another job of its
task began, as `OptionCAt` allows. -/
def RankOrderUnlessOptionC (c : Core n) (r : CoreRun n) (bursts : Fin n → Bool)
    (pass : Nat → Nat) (l : Nat) : Prop :=
  ∀ j j' t, r.runs t = some j → ¬ r.started j t → r.pending j' t →
    (c.task j.task).level = l → (c.task j'.task).level = l → ahead c j' j →
    OptionCAt r bursts pass j t

theorem rankOrderUnlessBurst_of_optionC (hop : ∀ j t, r.runs t = some j → r.pending j t)
    {bursts : Fin n → Bool} {pass : Nat → Nat} {l : Nat}
    (h : RankOrderUnlessOptionC c r bursts pass l) : RankOrderUnlessBurst c r bursts l := by
  intro j j' t hr hns hp hl hl' hah
  obtain ⟨hb, z, u, hzt, hne, hzu, huv, _, hrel⟩ := h j j' t hr hns hp hl hl' hah
  exact ⟨hb, z, u, hzt, hne, by omega, huv, hop z u hzu.1⟩

end RlmProofs.Rta

namespace RlmProofs.Check

open RlmProofs.Rta

variable {n : Nat}

/-! ## The ends of a bursting task's jobs, from its own numbers -/

/-- The finish of a job of task `m` that starts by `s`, at `x`: its cost and
what preempts it, released after `s`. -/
def finishAt (c : Core n) (m : Fin n) (s x : Nat) : Nat :=
  s + (c.task m).cost + sumOver n (preempts c m) (fun p => demand c p x - demand c p (s + 1))

/-- Iterate `g` from `x`, at most `k` times, until `g x ≤ x`. -/
def settle (g : Nat → Nat) : Nat → Nat → Nat
  | 0, x => x
  | k + 1, x => if g x ≤ x then x else settle g k (g x)

/-- The end of job `q` of task `m`, its whole job, from the numbers `w` found
for the end of its callback: the callback's end, raised until the finish
holds with the task's cost. A search; the check reads only what it returns. -/
def tailEnd (c : Core n) (m : Fin n) (w : Found) (q : Nat) : Nat :=
  let s := w.starts.getD q 0
  settle (finishAt c m s) (w.length + s + (c.task m).cost + 1) (w.ends.getD q 0)

/-- `w` with each end moved to the end of the job. -/
def tailFound (c : Core n) (m : Fin n) (w : Found) : Found :=
  { w with ends := (List.range (eta (c.task m).period (c.task m).jitter w.length)).map (tailEnd c m w) }

/-- The bound to the end of the job that those ends give, from the nominal
release. -/
def tailBound (c : Core n) (m : Fin n) (w : Found) : Nat :=
  ((List.range (eta (c.task m).period (c.task m).jitter w.length)).map fun q =>
    tailEnd c m w q + (c.task m).jitter - q * (c.task m).period).foldl max 0

/-- **On a level `l` with a burst** (rlm #142): every task of it that may
burst passes the check to the end of its job from the nominal release, with
the ends `tailFound` and the bound `tailBound`, and that bound is below its
period. -/
def burstersDone (c : Core n) (f : CoreFacts n) (w : Fin n → Found) (l : Nat) : Bool :=
  (List.finRange n).all fun m => !(decide ((c.task m).level = l) && maybeBursts f m) ||
    (solves c m (burstCount f c m (w m).length) (tailFound c m (w m)) .nominal (tailBound c m (w m)) &&
      decide (tailBound c m (w m) < (c.task m).period))

/-- **`answerAll` with the analysed job's finish asked for `p` units of
service** (rlm #142). On a level with no burst it is `answerUpTo`; on one with
a burst it asks the claim's own finish with `burstCount`, and `burstersDone`. -/
def answerAllUpTo (f : CoreFacts n) (w : Fin n → Found) (o : Origin) (R : Fin n → Nat) (p : Nat)
    (i : Fin n) : Answer :=
  match excludedAll f i with
  | some why => .unanalysable why
  | none => match f.core? with
    | none => .unanalysable .invalid
    | some c =>
      if noneOn f.task f.bursts (f.task i).level then
        if solvesUpTo c i (behindCount f c i (w i).length) (w i) o (R i) p then .bounded
        else .not_shown
      else if burstersDone c f w (c.task i).level &&
          solvesUpTo c i (burstCount f c i (w i).length) (w i) o (R i) p then .bounded
      else .not_shown

theorem excluded_eq_all {f : CoreFacts n} {i : Fin n}
    (hb : noneOn f.task f.bursts (f.task i).level = true) : excluded f i = excludedAll f i := by
  unfold excluded excludedAll
  simp [hb]

/-- On a level with no burst, `answerAllUpTo` is `answerUpTo`. -/
theorem answerAllUpTo_of_noneOn {f : CoreFacts n} {w : Fin n → Found} {o : Origin}
    {R : Fin n → Nat} {p : Nat} {i : Fin n} (hb : noneOn f.task f.bursts (f.task i).level = true) :
    answerAllUpTo f w o R p i = answerUpTo f i (w i) o (R i) p := by
  unfold answerAllUpTo answerUpTo
  rw [excluded_eq_all hb]
  rcases excludedAll f i with _ | why
  · rcases f.core? with _ | c
    · rfl
    · simp only [hb, ↓reduceIte]
  · rfl

/-- **What `bounded` of `answerAllUpTo` means**: every job of task `i` is done
within `R i` of the release the claim counts from, or has had `p` units of
service by then, in every run of that core. Assumes `RunsAllCut` at the
callback's level. -/
theorem answerAllUpTo_sound_cut {f : CoreFacts n} {w : Fin n → Found} {o : Origin}
    {R : Fin n → Nat} {p : Nat} {i : Fin n} (ha : answerAllUpTo f w o R p i = .bounded) :
    ∃ c : Core n, c.task = f.task ∧ ∀ r, RunsAllCut f c r (c.task i).level → ∀ k,
      r.schedule.completed_by ⟨i, k⟩ (o.of r i k + R i) ∨
        p ≤ r.schedule.service ⟨i, k⟩ (o.of r i k + R i) := by
  by_cases hnb : noneOn f.task f.bursts (f.task i).level = true
  · rw [answerAllUpTo_of_noneOn hnb] at ha
    obtain ⟨c, hc, hall⟩ := answerUpTo_sound_cut ha
    exact ⟨c, hc, fun r hr => hall r hr.toRunsCut⟩
  unfold answerAllUpTo at ha
  split at ha
  · exact absurd ha (by simp)
  · next hex =>
    split at ha
    · exact absurd ha (by simp)
    · next c hc =>
      have htask : c.task = f.task := by
        unfold CoreFacts.core? at hc
        split at hc
        · rw [← Option.some.inj hc]
        · exact absurd hc (by simp)
      have hnb' : noneOn f.task f.bursts (f.task i).level = false := by simpa using hnb
      simp only [hnb', Bool.false_eq_true, ↓reduceIte] at ha
      split at ha
      · next hpass =>
        rw [Bool.and_eq_true] at hpass
        obtain ⟨hbd, hsolb⟩ := hpass
        refine ⟨c, htask, fun r hr k => ?_⟩
        have hrun : ObeysCut c r (c.task i).level := by
          unfold excludedAll at hex
          (repeat' split at hex) <;> first | (cases hex; done) | skip
          next h₁ h₂ h₃ h₄ _ _ =>
          exact hr.rules (Classical.not_not.mp h₁) (Classical.not_not.mp h₂)
            (by simpa using h₃) (Classical.not_not.mp h₄)
        have hlev : ∀ m, (c.task m).level = (c.task i).level → maybeBursts f m = true →
            solves c m (burstCount f c m (w m).length) (tailFound c m (w m)) .nominal
              (tailBound c m (w m)) = true ∧ tailBound c m (w m) < (c.task m).period :=
          fun m hm hb => by
            have := List.all_eq_true.mp hbd m (List.mem_finRange m)
            simp only [hm, hb, decide_true, Bool.and_true, Bool.not_true, Bool.false_or,
              Bool.and_eq_true, decide_eq_true_eq] at this
            exact this
        have hbelow : ∀ m, (c.task m).level = (c.task i).level → maybeBursts f m = true →
            tailBound c m (w m) < (c.task m).period := fun m hm hb => (hlev m hm hb).2
        have hD : ∀ m, (c.task m).level = (c.task i).level → maybeBursts f m = true →
            ∀ q < eta (c.task m).period (c.task m).jitter (tailFound c m (w m)).length,
              (tailFound c m (w m)).ends.getD q 0 + (c.task m).jitter ≤
                tailBound c m (w m) + q * (c.task m).period :=
          fun m hm hb q hq => (solves_iff (hlev m hm hb).1).2 q hq
        have hbl : noneOn f.task f.bursts (c.task i).level = false := by
          rw [htask]
          simpa using hnb
        by_cases hwaits : calm f (c.task i).level = true
        · have hcount : ∀ m, (c.task m).level = (c.task i).level →
              burstCount f c m (w m).length = fun _ => 0 := fun m hm => by
            unfold burstCount
            rw [hm]
            simp [hwaits]
          obtain ⟨_, ho⟩ := bursters_rank_order hrun (hr.in_bursts (c.task i).level hbl hwaits)
            (B := fun m => (tailFound c m (w m)).blocking) (L := fun m => (tailFound c m (w m)).length)
            (s := fun m q => (tailFound c m (w m)).starts.getD q 0)
            (f := fun m q => (tailFound c m (w m)).ends.getD q 0)
            (fun m hm hb => hcount m hm ▸ (solves_iff (hlev m hm hb).1).1) hD hbelow
          obtain ⟨hsol, hR⟩ := solvesUpTo_iff hsolb
          rw [hcount i rfl] at hsol
          cases o with
          | nominal => exact response_from_nominal_upto hrun (order_of_rank hrun (ho _)) hsol hR
          | actual => exact response_from_release_upto hrun (order_of_rank hrun (ho _)) hsol hR
        · have hcount : ∀ m, (c.task m).level = (c.task i).level →
              burstCount f c m (w m).length = passCountMin c m (w m).length := fun m hm => by
            unfold burstCount
            rw [hm]
            simp [hwaits]
          have hP := hr.in_burst_passes (c.task i).level hbl (by simpa using hwaits)
          obtain ⟨_, hQ⟩ := bursters_passes hrun (fun T => Classical.choice (hP T))
            (B := fun m => (tailFound c m (w m)).blocking) (L := fun m => (tailFound c m (w m)).length)
            (s := fun m q => (tailFound c m (w m)).starts.getD q 0)
            (f := fun m q => (tailFound c m (w m)).ends.getD q 0)
            (fun m hm hb => hcount m hm ▸ (solves_iff (hlev m hm hb).1).1) hD hbelow
          obtain ⟨hsol, hR⟩ := solvesUpTo_iff hsolb
          rw [hcount i rfl] at hsol
          cases o with
          | nominal =>
            exact response_from_nominal_upto hrun
              (order_of_passes_min hrun (Nat.le_refl _) (Classical.choice (hQ _)) _) hsol hR
          | actual =>
            exact response_from_release_upto hrun
              (order_of_passes_min hrun (Nat.le_refl _) (Classical.choice (hQ _)) _) hsol hR
      · exact absurd ha (by simp)

/-- `answerAllUpTo_sound_cut` under `RunsAll`. -/
theorem answerAllUpTo_sound {f : CoreFacts n} {w : Fin n → Found} {o : Origin}
    {R : Fin n → Nat} {p : Nat} {i : Fin n} (ha : answerAllUpTo f w o R p i = .bounded) :
    ∃ c : Core n, c.task = f.task ∧ ∀ r, RunsAll f c r → ∀ k,
      r.schedule.completed_by ⟨i, k⟩ (o.of r i k + R i) ∨
        p ≤ r.schedule.service ⟨i, k⟩ (o.of r i k + R i) :=
  let ⟨c, hc, hall⟩ := answerAllUpTo_sound_cut ha
  ⟨c, hc, fun r hr => hall r (hr.cut _)⟩

/-! ## Each task's own tail, over the whole core -/

/-- `answerOwnTail` over the whole core. With a tail charged it is
`answerAllUpTo` of the charged facts for the callback's cost, which judges a
level with a burst (rlm #142); with no tail it is `answerAll`, whose bound to
the end of the job is one to the end of the callback. -/
def answerAllOwnTail (f : CoreFacts n) (tc : Option (Fin n → Nat)) (tl : Option (TailLock n))
    (w : Fin n → Found) (o : Origin) (R : Fin n → Nat) (i : Fin n) : Answer :=
  match f.tail, tc with
  | some true, some t =>
    if tailsHeld f t tl then answerAllUpTo (f.withTaskTail t) w o R (f.task i).cost i
    else .unanalysable .tail
  | _, _ => answerAll f w o R i

/-- On a level with no burst, `answerAllOwnTail` with a tail charged is
`answerOwnTail` claim by claim, as it was before rlm #142. -/
theorem answerAllOwnTail_of_noneOn {f : CoreFacts n} {tc : Option (Fin n → Nat)}
    {tl : Option (TailLock n)} {w : Fin n → Found} {o : Origin} {R : Fin n → Nat} {i : Fin n}
    (ht : f.tail = some true) (htc : tc.isSome) (hb : noneOn f.task f.bursts (f.task i).level = true) :
    answerAllOwnTail f tc tl w o R i = answerOwnTail f tc tl i (w i) o (R i) := by
  obtain ⟨t, rfl⟩ := Option.isSome_iff_exists.mp htc
  unfold answerAllOwnTail answerOwnTail
  rw [ht]
  simp only
  split
  · exact answerAllUpTo_of_noneOn hb
  · rfl

/-- `answerOwnTail_sound_cut` over the whole core. Assumes `RunsAllCut` of the
charged facts at the callback's level and `TailSplit`. On a level with a
burst, every task of the level that may burst is bounded to the end of its
job below its period, which restores rank order (`bursters_rank_order`,
`bursters_passes`). -/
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
  · obtain ⟨c, hc, hall⟩ := answerAllUpTo_sound_cut ha
    exact ⟨c, hc, fun r hr S k => S.done_of (hall r hr k)⟩
  · exact absurd ha (by simp)

/-- `answerAllOwnTail_sound_cut` under `RunsAll`. -/
theorem answerAllOwnTail_sound {f : CoreFacts n} {tc : Option (Fin n → Nat)} {tl : Option (TailLock n)}
    {w : Fin n → Found} {o : Origin} {R : Fin n → Nat} {i : Fin n}
    (ha : answerAllOwnTail f tc tl w o R i = .bounded) :
    ∃ c : Core n, c.task = (effectiveTask f tc).task ∧ ∀ r, RunsAll (effectiveTask f tc) c r →
      ∀ S : TailSplit f (tc.getD fun _ => 0) r, ∀ k, S.callbackDone ⟨i, k⟩ (o.of r i k + R i) :=
  let ⟨c, hc, hall⟩ := answerAllOwnTail_sound_cut ha
  ⟨c, hc, fun r hr => hall r (hr.cut _)⟩

/-! ## The option C executor -/

/-- **`RunsAllCut` from option C's premises** (rlm #142): on each level with a
burst, rank order except as `OptionCAt` allows where no callback waits one more
pass, and the pass rules except as `OptionCAt` allows where one does. -/
theorem RunsAllCut.of_optionC {f : CoreFacts n} {c : Core n} {r : CoreRun n} {U : Nat}
    (hr : RunsCut f c r U) (hop : ∀ j t, r.runs t = some j → r.pending j t) (pass : Nat → Nat)
    (hcalm : ∀ l, noneOn f.task f.bursts l = false → calm f l = true →
      RankOrderUnlessOptionC c r (maybeBursts f) pass l)
    (hpass : ∀ l, noneOn f.task f.bursts l = false → calm f l = false →
      ∀ T, Nonempty (Passes c r l T (OptionCAt r (maybeBursts f) pass) f.slotFn)) :
    RunsAllCut f c r U where
  toRunsCut := hr
  in_bursts l hb hc := rankOrderUnlessBurst_of_optionC hop (hcalm l hb hc)
  in_burst_passes l hb hc T := ⟨passes_burst_of_optionC hop (Classical.choice (hpass l hb hc T))⟩

/-- **What `bounded` of `answerAllOwnTail` means under option C** (rlm #142):
the same bound, in every run of the charged facts that keeps option C's
premises in place of whole drain's. -/
theorem answerAllOwnTail_sound_optionC {f : CoreFacts n} {tc : Option (Fin n → Nat)}
    {tl : Option (TailLock n)} {w : Fin n → Found} {o : Origin} {R : Fin n → Nat} {i : Fin n}
    (ha : answerAllOwnTail f tc tl w o R i = .bounded) :
    ∃ c : Core n, c.task = (effectiveTask f tc).task ∧
      ∀ r, RunsCut (effectiveTask f tc) c r (c.task i).level →
        (∀ j t, r.runs t = some j → r.pending j t) → ∀ pass : Nat → Nat,
        (∀ l, noneOn (effectiveTask f tc).task (effectiveTask f tc).bursts l = false →
          calm (effectiveTask f tc) l = true →
          RankOrderUnlessOptionC c r (maybeBursts (effectiveTask f tc)) pass l) →
        (∀ l, noneOn (effectiveTask f tc).task (effectiveTask f tc).bursts l = false →
          calm (effectiveTask f tc) l = false → ∀ T,
          Nonempty (Passes c r l T (OptionCAt r (maybeBursts (effectiveTask f tc)) pass)
            (effectiveTask f tc).slotFn)) →
        ∀ S : TailSplit f (tc.getD fun _ => 0) r, ∀ k, S.callbackDone ⟨i, k⟩ (o.of r i k + R i) := by
  obtain ⟨c, hc, hall⟩ := answerAllOwnTail_sound_cut ha
  exact ⟨c, hc, fun r hr hop pass hcalm hpass =>
    hall r (RunsAllCut.of_optionC hr hop pass hcalm hpass)⟩

end RlmProofs.Check
