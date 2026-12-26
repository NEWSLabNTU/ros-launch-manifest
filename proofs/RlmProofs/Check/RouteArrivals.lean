import RlmProofs.Check.Arrivals
import RlmProofs.Check.Releases

/-!
# Arrivals along a route: what a run meets (rlm #140)

`Arrivals.lean` checks that claimed arrivals bound the least solution of the
propagation equations, and says it does not prove that a run's arrivals meet
them. This file proves it for a route whose streams can be ordered so that
each is fed only by streams before it (no cycle of streams; a cycle through
one core's levels stays open, see below).

* `Meets`: a stream's releases in a run keep its period, a jitter and a least
  distance, the reading of an `Arrival` (`Releases` of `Rta/Arrivals.lean`, the
  releases kept in order, and the distance).
* `meets_downstream`, **one hop**: a task whose releases meet `a`, and whose
  job `σ k` emits the message that releases job `k` downstream between
  `best` after its release and the bound `R` after the release the bound
  counts from, delivered within `[dmin, dmax]`, releases a downstream stream
  that meets `a` loosened by `(R + dmax) - (best + dmin)`, jitter and
  distance alike. That is `Streams.propagate`'s step, with the trigger-to-
  trigger worst case `R + dmax` and best case `best + dmin`. `σ` is any
  strictly increasing map, so a job that emits nothing (a lost message, a
  callback that publishes only sometimes) costs nothing: downstream job `k`
  is released by upstream job `σ k`.
* `meets_of_check`, **a route**: if every stated stream meets its stated
  arrivals, and each hop turns its upstream's checked arrivals into the
  propagated ones for its own, then arrivals that pass `Streams.check` are
  met by every stream of the run.

So a publisher whose releases are proved (a timer) gives its subscriber
proved releases: the subscriber's jitter is the publisher's plus its response
spread and the delivery's.

**Not proved here: a cycle.** Where a stream's worst case depends on a stream
downstream of it (a subscriber more urgent than its publisher on one core, or
two chains crossing two cores both ways), the hop premise of stream `i` reads
arrivals that are themselves derived from `i`'s. The way out is an induction
over time (each release depends only on earlier ones), which needs a response
bound that reads only the releases before a job's end. Not done.
-/

namespace RlmProofs.Check

open RlmProofs.Rta

/-- A stream's releases in a run meet the arrival `a` at period `T`: the
period and jitter (`Releases`), the order of the releases, and their least
distance `T - a.closer` (`Arrival.minDistance`). -/
structure Meets (T : Nat) (a : Arrival) (nominal release : Nat → Nat) : Prop where
  releases : Releases T a.jitter nominal release
  in_order : ∀ k, release k ≤ release (k + 1)
  distance : ∀ k, release k + a.minDistance T ≤ release (k + 1)

/-- A looser arrival is met by whatever meets a tighter one. -/
theorem Meets.mono {T : Nat} {a b : Arrival} {nom rel : Nat → Nat} (h : Meets T a nom rel)
    (hab : a.LE b) : Meets T b nom rel := by
  obtain ⟨⟨hap, hne, hlate⟩, hord, hdist⟩ := h
  refine ⟨⟨hap, hne, fun k => Nat.le_trans (hlate k) (Nat.add_le_add_left hab.1 _)⟩, hord, fun k => ?_⟩
  have := Arrival.minDistance_anti hab T
  have := hdist k
  omega

/-- Releases kept in order stay in order over any gap. -/
theorem le_of_in_order {rel : Nat → Nat} (h : ∀ k, rel k ≤ rel (k + 1)) {a b : Nat} (hab : a ≤ b) :
    rel a ≤ rel b := by
  induction b with
  | zero => rw [Nat.le_zero.mp hab]; exact Nat.le_refl _
  | succ b ih =>
    rcases Nat.eq_or_lt_of_le hab with he | hl
    · rw [he]; exact Nat.le_refl _
    · exact Nat.le_trans (ih (by omega)) (h b)

/-- Nominal releases at least `T` apart are at least `T` apart over any gap. -/
theorem nominal_apart {T J : Nat} {nom rel : Nat → Nat} (h : Releases T J nom rel) {a b : Nat}
    (hab : a < b) : nom a + T ≤ nom b := by
  induction b with
  | zero => omega
  | succ b ih =>
    rcases Nat.eq_or_lt_of_le (Nat.le_of_lt_succ hab) with he | hl
    · rw [he]; exact h.apart b
    · have := ih hl
      have := h.apart b
      omega

/-- **One hop.** Upstream releases `rel` meet `a` at period `T`. Downstream
job `k` is released by the message upstream job `σ k` emits: at `e k`, no
sooner than `best` after that job's release and no later than `R` after
`org (σ k)`, the release the bound counts from: no later than the actual
release, and at most `Jo` after the nominal one. The
message takes `d k ∈ [dmin, dmax]` and is delivered in order. Then the
downstream releases meet `a` loosened by `s = (R + dmax) - (best + dmin)` on
top of `Jo - a.jitter`, nominally `best + dmin` after upstream's.

With `org` the actual release, `Jo = a.jitter` and the jitter grows by `s`
alone, `Streams.propagate`'s step. With `org` the nominal release,
`Jo = 0`: the bound already holds from the nominal instant, and the jitter
is `s` whatever the upstream jitter was. -/
theorem meets_downstream {T Jo best R dmin dmax : Nat} {a : Arrival}
    {nom rel org relB : Nat → Nat} {σ e d : Nat → Nat}
    (hA : Meets T a nom rel)
    (horg_hi : ∀ k, org k ≤ nom k + Jo) (horg_rel : ∀ k, org k ≤ rel k)
    (hσ : ∀ k, σ k < σ (k + 1))
    (hbest : ∀ k, rel (σ k) + best ≤ e k) (hR : ∀ k, e k ≤ org (σ k) + R)
    (hdmin : ∀ k, dmin ≤ d k) (hdmax : ∀ k, d k ≤ dmax)
    (hB : ∀ k, relB k = e k + d k) (hfifo : ∀ k, relB k ≤ relB (k + 1)) :
    Meets T ⟨Jo + ((R + dmax) - (best + dmin)), a.closer + ((R + dmax) - (best + dmin))⟩
      (fun k => nom (σ k) + best + dmin) relB := by
  -- the best case is below the bound, and the delivery's range is not empty
  have hbR : best ≤ R := by
    have := hbest 0; have := hR 0; have := horg_rel (σ 0); omega
  have hdd : dmin ≤ dmax := Nat.le_trans (hdmin 0) (hdmax 0)
  refine ⟨⟨fun k => ?_, fun k => ?_, fun k => ?_⟩, hfifo, fun k => ?_⟩
  · -- nominal releases stay `T` apart
    have := nominal_apart hA.releases (hσ k)
    show nom (σ k) + best + dmin + T ≤ nom (σ (k + 1)) + best + dmin
    omega
  · -- not early
    have := hA.releases.not_early (σ k); have := hbest k; have := hdmin k; rw [hB k]
    show nom (σ k) + best + dmin ≤ e k + d k
    omega
  · -- late by at most the new jitter
    have := hR k; have := horg_hi (σ k); have := hdmax k; rw [hB k]
    show e k + d k ≤ nom (σ k) + best + dmin + (Jo + ((R + dmax) - (best + dmin)))
    omega
  · -- the least distance shrinks by the same spread
    have hgap : rel (σ k + 1) ≤ rel (σ (k + 1)) := le_of_in_order hA.in_order (hσ k)
    have hd := hA.distance (σ k)
    have := hbest (k + 1); have := hR k; have := horg_rel (σ k)
    have := hdmin (k + 1); have := hdmax k
    have hf := hfifo k
    rw [hB k, hB (k + 1)] at hf
    have hsp : (R + dmax) - (best + dmin) + (best + dmin) = R + dmax := by omega
    generalize (R + dmax) - (best + dmin) = sp at hsp ⊢
    rw [hB k, hB (k + 1)]
    show e k + d k + (T - (a.closer + sp)) ≤ e (k + 1) + d (k + 1)
    unfold Arrival.minDistance at hd
    omega

/-- The release a bound counts from lies between the nominal and the actual
release, at most `Jo` after the nominal one: `0` for a bound from the nominal
release, the jitter for one from the actual release. -/
def Origin.jitter (o : Origin) (J : Nat) : Nat :=
  match o with
  | .nominal => 0
  | .actual => J

theorem Origin.of_bounds {n : Nat} (o : Origin) {r : CoreRun n} {i : Fin n} {T J : Nat}
    (h : Releases T J (r.nominal i) (r.release i)) (k : Nat) :
    r.nominal i k ≤ o.of r i k ∧ o.of r i k ≤ r.nominal i k + o.jitter J ∧ o.of r i k ≤ r.release i k := by
  cases o with
  | nominal => exact ⟨Nat.le_refl _, by simp [Origin.of, Origin.jitter], h.not_early k⟩
  | actual => exact ⟨h.not_early k, h.late_by k, Nat.le_refl _⟩

/-- **One hop from a checked claim.** Task `i` of a core run `r` meets `a`,
and `done k t` holds once job `k` has done what releases downstream (its
callback, `TailSplit.callbackDone`, or the whole job) by `t`, which every job
does by `o.of r i k + R`: what a `bounded` answer gives
(`answerOwnTailRel_sound`). Job `σ k` emits the message at `e k`, no sooner
than `best` after its release and not after it is done. Then the downstream
releases meet the propagated arrival. -/
theorem meets_of_bound {n : Nat} {r : CoreRun n} {i : Fin n} {T best R dmin dmax : Nat}
    {a : Arrival} {o : Origin} {done : Nat → Nat → Prop} {σ e d relB : Nat → Nat}
    (hA : Meets T a (r.nominal i) (r.release i))
    (hbound : ∀ k, done k (o.of r i k + R))
    (hemit : ∀ k t, done (σ k) t → e k ≤ t)
    (hσ : ∀ k, σ k < σ (k + 1))
    (hbest : ∀ k, r.release i (σ k) + best ≤ e k)
    (hdmin : ∀ k, dmin ≤ d k) (hdmax : ∀ k, d k ≤ dmax)
    (hB : ∀ k, relB k = e k + d k) (hfifo : ∀ k, relB k ≤ relB (k + 1)) :
    Meets T ⟨o.jitter a.jitter + ((R + dmax) - (best + dmin)), a.closer + ((R + dmax) - (best + dmin))⟩
      (fun k => r.nominal i (σ k) + best + dmin) relB :=
  meets_downstream hA (fun k => (o.of_bounds hA.releases k).2.1)
    (fun k => (o.of_bounds hA.releases k).2.2) hσ hbest (fun k => hemit k _ (hbound (σ k)))
    hdmin hdmax hB hfifo

/-! ## A poll as a delivery -/

/-- **A poll sees an arrival within one period and its jitter.** Polls are
released on a grid of period `P` from `o`, each at most `Jp` late. A message
that arrives at `t`, not before the grid starts, is seen by a poll released
at or after `t` and before `t + P + Jp`. So a callback that a poll releases is
a hop of `meets_downstream` whose delivery takes `d ∈ [0, P + Jp + Rp]`, `Rp`
being the poll's own response up to the release: polling needs no term of
its own. Where `P + Jp + Rp` reaches the input's least distance, two arrivals
can be released by one poll, which is a burst. -/
theorem poll_within {P Jp o t : Nat} {poll : Nat → Nat} (hP : 0 < P)
    (hlo : ∀ i, o + i * P ≤ poll i) (hhi : ∀ i, poll i ≤ o + i * P + Jp) (ht : o ≤ t) :
    ∃ i, t ≤ poll i ∧ poll i < t + P + Jp := by
  refine ⟨(t - o + P - 1) / P, ?_, ?_⟩
  · have h1 := hlo ((t - o + P - 1) / P)
    have h2 : t - o ≤ (t - o + P - 1) / P * P := by
      have := Nat.div_add_mod (t - o + P - 1) P
      have := Nat.mod_lt (t - o + P - 1) hP
      have hc : (t - o + P - 1) / P * P = P * ((t - o + P - 1) / P) := Nat.mul_comm _ _
      omega
    omega
  · have h1 := hhi ((t - o + P - 1) / P)
    have h2 : (t - o + P - 1) / P * P ≤ t - o + P - 1 := Nat.div_mul_le_self _ _
    omega

/-! ## A route -/

/-- What a run of a system of streams gives each stream: its nominal and
actual releases. -/
structure StreamRun (n : Nat) where
  nominal : Fin n → Nat → Nat
  release : Fin n → Nat → Nat

/-- Each stream comes after the streams that feed it: the order a route
without a cycle can be written in. -/
def Streams.FeedForward {n : Nat} (s : Streams n) : Prop :=
  ∀ i j best, s.source i = .after j best → j.val < i.val

/-- **A route meets checked arrivals.** The streams feed forward; each has a
period `P`, propagation keeps it (`P i = P j` along a hop); each stated stream
meets its stated arrival in the run; and each hop is sound at `x`: where its
upstream meets `x j`, the stream meets `x j` loosened by `s.worst x i - best`,
which is what `meets_of_bound` gives with `R + dmax` at most `s.worst x i`
(`Meets.mono` takes up the slack). Then arrivals that pass `Streams.check` are
met by every stream of the run. -/
theorem meets_of_check {n : Nat} (s : Streams n) (P : Fin n → Nat) (run : StreamRun n)
    (hff : s.FeedForward) (x : Arrivals n) (hcheck : s.check x = true)
    (hper : ∀ i j best, s.source i = .after j best → P i = P j)
    (hstated : ∀ i a, s.source i = .stated a → Meets (P i) a (run.nominal i) (run.release i))
    (hhop : ∀ i j best, s.source i = .after j best →
      Meets (P j) (x j) (run.nominal j) (run.release j) →
      Meets (P i) ⟨(x j).jitter + (s.worst x i - best), (x j).closer + (s.worst x i - best)⟩
        (run.nominal i) (run.release i)) :
    ∀ i, Meets (P i) (x i) (run.nominal i) (run.release i) := by
  have hle : (s.propagate x).LE x := of_decide_eq_true (Bool.and_eq_true_iff.mp hcheck).2
  -- strong induction on the stream's place in the order
  suffices h : ∀ m, ∀ i : Fin n, i.val < m → Meets (P i) (x i) (run.nominal i) (run.release i) by
    exact fun i => h (i.val + 1) i (Nat.lt_succ_self _)
  intro m
  induction m with
  | zero => intro i hi; omega
  | succ m ih =>
    intro i hi
    have hxi := hle i
    unfold Streams.propagate at hxi
    cases hs : s.source i with
    | stated a =>
      rw [hs] at hxi
      exact (hstated i a hs).mono hxi
    | after j best =>
      rw [hs] at hxi
      have hj := ih j (by have := hff i j best hs; omega)
      rw [← hper i j best hs] at hj
      exact (hhop i j best hs (by rw [← hper i j best hs]; exact hj)).mono hxi

/-! ## Example: a timer feeds a subscriber -/

namespace RouteExample

/-- A timer, period 10, no jitter, released at `10 k`. Its callback emits
between 2 and 5 after its release; the message takes 1 to 3. Then the
subscriber's releases have jitter `(5 + 3) - (2 + 1) = 5` from `10 k + 3`. -/
example (e d relB : Nat → Nat)
    (hbest : ∀ k, 10 * k + 2 ≤ e k) (hR : ∀ k, e k ≤ 10 * k + 5)
    (hdmin : ∀ k, 1 ≤ d k) (hdmax : ∀ k, d k ≤ 3)
    (hB : ∀ k, relB k = e k + d k) (hfifo : ∀ k, relB k ≤ relB (k + 1)) :
    Meets 10 ⟨5, 5⟩ (fun k => 10 * k + 2 + 1) relB := by
  have hA : Meets 10 ⟨0, 0⟩ (fun k => 10 * k) (fun k => 10 * k) :=
    ⟨⟨fun k => by omega, fun _ => Nat.le_refl _, fun _ => Nat.le_refl _⟩, fun k => by omega,
      fun k => by simp [Arrival.minDistance]; omega⟩
  exact meets_downstream (Jo := 0) (org := fun k => 10 * k) (σ := id) hA
    (fun _ => Nat.le_refl _) (fun _ => Nat.le_refl _) (fun k => Nat.lt_succ_self k) hbest hR hdmin hdmax hB hfifo

end RouteExample

end RlmProofs.Check
