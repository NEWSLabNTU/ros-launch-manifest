import RlmProofs.Keys.Latency

/-!
# Outage: `sub.max_outage` and what it accrues over

4.3: on the receiver's monotonic clock, no interval with no on-time take
accrues more than `max_outage`. The clock starts at the subscription's
creation; the target's discovery allowance is added to the first interval
only. Outage accrues only while the current mode's contract has a path
publishing the topic active.

Two inputs beyond σ, both read from the contract, not the run:
* `expected : ModeName → Bool`, the modes whose contract has a path
  publishing the topic active;
* the mode the system is in before the first `mode` event, a field of the
  mode timeline.

All times are on the reference time line; the receiver's own clock is
related to it by a later clock model (see Trace.lean).
-/

namespace RlmProofs.Keys

open Trace

/-- The mode history of a run: the mode before the first change, and each
change `(t, M)` in time order. -/
structure ModeTimeline where
  initial : ModeName
  changes : List (Time × ModeName)
  deriving Repr

/-- `tl` is the mode history of `σ`: its changes are exactly σ's `mode`
events, in time order. -/
def ModeTimeline.Of (tl : ModeTimeline) (σ : Trace) : Prop :=
  (∀ M t, σ.Has (.mode M) t ↔ (t, M) ∈ tl.changes) ∧
  tl.changes.Pairwise (fun a b => a.1 ≤ b.1)

/-- The time in `[x, y)` spent in a mode `expected` holds of, given the
current mode `cur` and the changes still to come. `cur` lasts until the next
change; `Nat` subtraction makes an empty overlap zero. -/
def accruedFrom (expected : ModeName → Bool) : ModeName → List (Time × ModeName) → Time → Time → Duration
  | cur, [], x, y => if expected cur then y - x else 0
  | cur, (t, M) :: rest, x, y =>
      (if expected cur then min y t - x else 0) + accruedFrom expected M rest (max x t) y

/-- The outage time that accrues in `[x, y)`. -/
def ModeTimeline.accrued (tl : ModeTimeline) (expected : ModeName → Bool) (x y : Time) : Duration :=
  accruedFrom expected tl.initial tl.changes x y

/-- Instance `i` of `(N, E)` takes a sample on time against `L` at `t`. -/
def OnTimeTakeAt (σ : Trace) (N : NodeName) (E : EndpointName) (i : Nat) (L : Duration) (t : Time) : Prop :=
  ∃ m, σ.Has (.take N E i m) t ∧ OnTime σ L m t

/-- No on-time take at instance `i` of `(N, E)` strictly between `x` and `y`. -/
def NoOnTimeTakeBetween (σ : Trace) (N : NodeName) (E : EndpointName) (i : Nat) (L : Duration)
    (x y : Time) : Prop :=
  ∀ t, x < t → t < y → ¬ OnTimeTakeAt σ N E i L t

/-- An instant a gap of instance `i` may end at, judged up to `h`: an
on-time take, or `h` itself (the gap still open at the end of the judged
prefix). -/
def GapEnd (σ : Trace) (N : NodeName) (E : EndpointName) (i : Nat) (L : Duration) (h y : Time) : Prop :=
  y ≤ h ∧ (y = h ∨ OnTimeTakeAt σ N E i L y)

/-- `sub.max_outage` (4.3), judged up to `h`, for the subscription `(N, E)`
with on-time bound `L` (its `max_latency`), outage bound `O` and the
target's discovery `allowance` (none stated: zero). Each instance is judged
on its own (#55): every gap between its on-time takes accrues at most `O`;
its first gap runs from its own creation and may accrue `O` plus the
allowance. -/
def MaxOutage (σ : Trace) (tl : ModeTimeline) (expected : ModeName → Bool)
    (N : NodeName) (E : EndpointName) (L O : Duration) (allowance : Option Duration) (h : Time) : Prop :=
  (∀ i c y, σ.Has (.create N E i) c → c ≤ y → GapEnd σ N E i L h y →
      NoOnTimeTakeBetween σ N E i L c y → tl.accrued expected c y ≤ O + allowance.getD 0) ∧
  (∀ i x y, x ≤ h → OnTimeTakeAt σ N E i L x → x ≤ y → GapEnd σ N E i L h y →
      NoOnTimeTakeBetween σ N E i L x y → tl.accrued expected x y ≤ O)

/-- Down-time (4.3, a Consequence), for one gap `[x, y)` with the outage
bound `bound` (`max_outage`, plus the allowance in the first gap): the time
that accrues in the gap beyond the bound (#53). -/
def ModeTimeline.downTime (tl : ModeTimeline) (expected : ModeName → Bool) (bound : Duration)
    (x y : Time) : Duration :=
  tl.accrued expected x y - bound

/-- A gap has no down-time exactly when it does not breach its bound: down
exactly while in breach of `max_outage`. -/
theorem ModeTimeline.downTime_eq_zero_iff (tl : ModeTimeline) (expected : ModeName → Bool)
    (bound : Duration) (x y : Time) :
    tl.downTime expected bound x y = 0 ↔ tl.accrued expected x y ≤ bound := by
  unfold ModeTimeline.downTime
  exact Nat.sub_eq_zero_iff_le

/-! ## The checker over a finite trace -/

/-- A finite trace lists its events in time order. -/
def _root_.RlmProofs.FTrace.Ordered (ft : FTrace) : Prop :=
  ft.events.Pairwise (fun a b => a.t ≤ b.t)

instance (ft : FTrace) : Decidable ft.Ordered := by
  unfold FTrace.Ordered; exact inferInstance

/-- The mode changes of a finite trace, in the order listed. -/
def modeChanges (ft : FTrace) : List (Time × ModeName) :=
  ft.events.filterMap fun te =>
    match te.ev with
    | .mode M => some (te.t, M)
    | _ => none

/-- The mode timeline of a finite trace, given the mode before the first
change (the contract's initial mode). -/
def modeTimeline (ft : FTrace) (initial : ModeName) : ModeTimeline :=
  ⟨initial, modeChanges ft⟩

theorem modeTimeline_of (ft : FTrace) (initial : ModeName) (ord : ft.Ordered) :
    (modeTimeline ft initial).Of ft.toTrace := by
  refine ⟨fun M t => ?_, ?_⟩
  · simp only [modeTimeline, modeChanges, List.mem_filterMap, Trace.Has, FTrace.toTrace]
    constructor
    · intro hmem
      exact ⟨⟨.mode M, t⟩, hmem, rfl⟩
    · rintro ⟨⟨ev, t'⟩, hmem, h⟩
      cases ev <;> simp at h
      obtain ⟨rfl, rfl⟩ := h
      exact hmem
  · apply List.Pairwise.filterMap _ _ ord
    intro a a' hle b hb b' hb'
    cases ha : a.ev <;> simp [ha] at hb
    cases ha' : a'.ev <;> simp [ha'] at hb'
    subst hb; subst hb'
    exact hle


/-- The on-time takes at `(N, E)`, as (instance, instant). -/
def onTimeTakes (ft : FTrace) (N : NodeName) (E : EndpointName) (L : Duration) : List (Nat × Time) :=
  ft.events.filterMap fun te =>
    match te.ev with
    | .take N' E' i m => if N' == N && E' == E && onTimeB ft L m te.t then some (i, te.t) else none
    | _ => none

/-- The creations of `(N, E)`, as (instance, instant). -/
def creations (ft : FTrace) (N : NodeName) (E : EndpointName) : List (Nat × Time) :=
  ft.events.filterMap fun te =>
    match te.ev with
    | .create N' E' i => if N' == N && E' == E then some (i, te.t) else none
    | _ => none

/-- The on-time take instants of instance `i`. -/
def instTimes (ts : List (Nat × Time)) (i : Nat) : List Time :=
  ts.filterMap fun p => if p.1 == i then some p.2 else none

theorem mem_onTimeTakes (ft : FTrace) (N : NodeName) (E : EndpointName) (L : Duration) (i : Nat) (t : Time) :
    (i, t) ∈ onTimeTakes ft N E L ↔ OnTimeTakeAt ft.toTrace N E i L t := by
  simp only [onTimeTakes, List.mem_filterMap, OnTimeTakeAt, Trace.Has, FTrace.toTrace]
  constructor
  · rintro ⟨⟨ev, t'⟩, hmem, h⟩
    cases ev <;> simp at h
    rename_i N' E' i' m
    obtain ⟨⟨⟨rfl, rfl⟩, hon⟩, rfl, rfl⟩ := h
    exact ⟨m, hmem, (onTimeB_iff ..).mp hon⟩
  · rintro ⟨m, hmem, hon⟩
    exact ⟨⟨.take N E i m, t⟩, hmem, by simp [(onTimeB_iff ..).mpr hon]⟩

theorem mem_instTimes (ts : List (Nat × Time)) (i : Nat) (t : Time) :
    t ∈ instTimes ts i ↔ (i, t) ∈ ts := by
  simp only [instTimes, List.mem_filterMap]
  constructor
  · rintro ⟨⟨i', t'⟩, hmem, h⟩
    simp at h
    obtain ⟨rfl, rfl⟩ := h
    exact hmem
  · intro hmem
    exact ⟨(i, t), hmem, by simp⟩

theorem mem_creations (ft : FTrace) (N : NodeName) (E : EndpointName) (i : Nat) (c : Time) :
    (i, c) ∈ creations ft N E ↔ ft.toTrace.Has (.create N E i) c := by
  simp only [creations, List.mem_filterMap, Trace.Has, FTrace.toTrace]
  constructor
  · rintro ⟨⟨ev, t'⟩, hmem, h⟩
    cases ev <;> simp at h
    obtain ⟨⟨rfl, rfl⟩, rfl, rfl⟩ := h
    exact hmem
  · intro hmem
    exact ⟨⟨.create N E i, c⟩, hmem, by simp⟩

/-- No element of `ts` strictly between `x` and `y`. -/
def noneBetweenB (ts : List Time) (x y : Time) : Bool :=
  ts.all fun t => !(decide (x < t) && decide (t < y))

/-- The instants a gap may end at, judged up to `h`. -/
def gapEndTimes (ts : List Time) (h : Time) : List Time :=
  h :: ts.filter (fun y => decide (y ≤ h))

def maxOutageB (ft : FTrace) (tl : ModeTimeline) (expected : ModeName → Bool)
    (N : NodeName) (E : EndpointName) (L O : Duration) (allowance : Option Duration) (h : Time) : Bool :=
  let all := onTimeTakes ft N E L
  (creations ft N E).all (fun (i, c) =>
    let ts := instTimes all i
    (gapEndTimes ts h).all fun y =>
      !(decide (c ≤ y) && noneBetweenB ts c y) ||
        decide (tl.accrued expected c y ≤ O + allowance.getD 0)) &&
  all.all (fun (i, x) =>
    let ts := instTimes all i
    (gapEndTimes ts h).all fun y =>
      !(decide (x ≤ h) && decide (x ≤ y) && noneBetweenB ts x y) ||
        decide (tl.accrued expected x y ≤ O))

theorem noneBetweenB_iff (ft : FTrace) (N : NodeName) (E : EndpointName) (i : Nat) (L : Duration)
    (x y : Time) :
    noneBetweenB (instTimes (onTimeTakes ft N E L) i) x y = true ↔
      NoOnTimeTakeBetween ft.toTrace N E i L x y := by
  simp only [noneBetweenB, List.all_eq_true, NoOnTimeTakeBetween, mem_instTimes, ← mem_onTimeTakes]
  constructor
  · intro h t hx hy hmem
    have := h t hmem
    simp [hx, hy] at this
  · intro h t hmem
    by_cases hx : x < t
    · by_cases hy : t < y
      · exact absurd hmem (h t hx hy)
      · simp [hy]
    · simp [hx]

theorem mem_gapEndTimes (ft : FTrace) (N : NodeName) (E : EndpointName) (i : Nat) (L : Duration)
    (h y : Time) :
    y ∈ gapEndTimes (instTimes (onTimeTakes ft N E L) i) h ↔ GapEnd ft.toTrace N E i L h y := by
  simp only [gapEndTimes, List.mem_cons, List.mem_filter, GapEnd, mem_instTimes,
    ← mem_onTimeTakes, decide_eq_true_eq]
  constructor
  · rintro (rfl | ⟨hm, hle⟩)
    · exact ⟨Nat.le_refl _, Or.inl rfl⟩
    · exact ⟨hle, Or.inr hm⟩
  · rintro ⟨hle, rfl | hm⟩
    · exact Or.inl rfl
    · exact Or.inr ⟨hm, hle⟩

theorem maxOutageB_iff (ft : FTrace) (tl : ModeTimeline) (expected : ModeName → Bool)
    (N : NodeName) (E : EndpointName) (L O : Duration) (allowance : Option Duration) (h : Time) :
    maxOutageB ft tl expected N E L O allowance h = true ↔
      MaxOutage ft.toTrace tl expected N E L O allowance h := by
  simp only [maxOutageB, MaxOutage, Bool.and_eq_true, List.all_eq_true, Bool.or_eq_true,
    Bool.not_eq_true', Bool.and_eq_false_iff, decide_eq_true_eq, decide_eq_false_iff_not,
    Prod.forall]
  constructor
  · rintro ⟨h1, h2⟩
    refine ⟨fun i c y hc hcy hend hnb => ?_, fun i x y hxh hx hxy hend hnb => ?_⟩
    · rcases h1 i c ((mem_creations ..).mpr hc) y ((mem_gapEndTimes ..).mpr hend) with
        (h | h) | h
      · exact absurd hcy h
      · exact absurd ((noneBetweenB_iff ..).mpr hnb) (by simp [h])
      · exact h
    · rcases h2 i x ((mem_onTimeTakes ..).mpr hx) y ((mem_gapEndTimes ..).mpr hend) with
        ((h | h) | h) | h
      · exact absurd hxh h
      · exact absurd hxy h
      · exact absurd ((noneBetweenB_iff ..).mpr hnb) (by simp [h])
      · exact h
  · rintro ⟨h1, h2⟩
    refine ⟨fun i c hc y hy => ?_, fun i x hx y hy => ?_⟩
    · by_cases hcy : c ≤ y
      · by_cases hnb : noneBetweenB (instTimes (onTimeTakes ft N E L) i) c y = true
        · exact Or.inr (h1 i c y ((mem_creations ..).mp hc) hcy ((mem_gapEndTimes ..).mp hy)
            ((noneBetweenB_iff ..).mp hnb))
        · exact Or.inl (Or.inr (by simpa using hnb))
      · exact Or.inl (Or.inl hcy)
    · have hx' := (mem_onTimeTakes ..).mp hx
      by_cases hxh : x ≤ h
      · by_cases hxy : x ≤ y
        · by_cases hnb : noneBetweenB (instTimes (onTimeTakes ft N E L) i) x y = true
          · exact Or.inr (h2 i x y hxh hx' hxy ((mem_gapEndTimes ..).mp hy)
              ((noneBetweenB_iff ..).mp hnb))
          · exact Or.inl (Or.inr (by simpa using hnb))
        · exact Or.inl (Or.inl (Or.inr hxy))
      · exact Or.inl (Or.inl (Or.inl hxh))

end RlmProofs.Keys
