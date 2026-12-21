import RlmProofs.Keys.Gaps
import RlmProofs.Keys.Outage

/-!
# Rates: `qos.deadline` and `min_rate`

Both bound one endpoint's gaps, in the shapes of Gaps.lean, judged up to a
horizon so that a silence is caught while it lasts. A publisher's events are
its publishes; a subscriber's are one instance's takes (#55), every take,
late or not: lateness is `max_latency`'s business (#58).

* `min_rate` (#58): no gap between consecutive events accrues more than the
  window `w` (`1/f + tol` in whole nanoseconds, from the key and the
  target's tolerance facts). It is a rate once flowing, so it starts at the
  first event: a publisher that never starts is `max_outage`'s to catch,
  from creation. Gaps accrue as outage does, only in a mode that expects the
  events.
* `qos.deadline: d` (#58): consecutive events at most `d` apart on the
  clock, and the first one within `d` of the instance's creation (plus the
  discovery allowance on the requested side).
-/

namespace RlmProofs.Keys

open Trace

/-- Publisher `E` of `N` publishes at `t`. -/
def PubAt (σ : Trace) (N : NodeName) (E : EndpointName) (t : Time) : Prop :=
  ∃ T m s, σ.Has (.pub N E T m s) t

/-- Instance `i` of subscriber `E` of `N` takes a sample at `t`. -/
def TakeAt (σ : Trace) (N : NodeName) (E : EndpointName) (i : Nat) (t : Time) : Prop :=
  ∃ m, σ.Has (.take N E i m) t

/-- The clock span from `x` to `y`. -/
def clockSpan (x y : Time) : Duration := y - x

/-- `qos.deadline: d` on a publisher (offered), judged up to `h`: from each
instance's creation, the first publish within `d`, and consecutive
publishes at most `d` apart. -/
def QosDeadlinePub (σ : Trace) (N : NodeName) (E : EndpointName) (d : Duration) (h : Time) : Prop :=
  (∀ i c, σ.Has (.create N E i) c → FirstGapBounded (PubAt σ N E) c clockSpan d h) ∧
  GapsBounded (PubAt σ N E) clockSpan d h

/-- `qos.deadline: d` on a subscriber (requested), judged up to `h`: per
instance, the first take within `d` plus the discovery `allowance` of its
creation, and consecutive takes at most `d` apart. -/
def QosDeadlineSub (σ : Trace) (N : NodeName) (E : EndpointName) (d : Duration)
    (allowance : Option Duration) (h : Time) : Prop :=
  ∀ i c, σ.Has (.create N E i) c →
    FirstGapBounded (TakeAt σ N E i) c clockSpan (d + allowance.getD 0) h ∧
    GapsBounded (TakeAt σ N E i) clockSpan d h

/-- `min_rate` on a publisher (a Design), judged up to `h`: no gap between
its publishes accrues more than `w` in an expecting mode. -/
def MinRatePub (σ : Trace) (tl : ModeTimeline) (expected : ModeName → Bool)
    (N : NodeName) (E : EndpointName) (w : Duration) (h : Time) : Prop :=
  GapsBounded (PubAt σ N E) (tl.accrued expected) w h

/-- `min_rate` on a subscriber (a Requirement), judged up to `h`: per
instance, no gap between its takes accrues more than `w`. -/
def MinRateSub (σ : Trace) (tl : ModeTimeline) (expected : ModeName → Bool)
    (N : NodeName) (E : EndpointName) (w : Duration) (h : Time) : Prop :=
  ∀ i, GapsBounded (TakeAt σ N E i) (tl.accrued expected) w h

/-! ## Checkers -/

def pubTimes (ft : FTrace) (N : NodeName) (E : EndpointName) : List Time :=
  ft.events.filterMap fun te =>
    match te.ev with
    | .pub N' E' _ _ _ => if N' == N && E' == E then some te.t else none
    | _ => none

def takeTimes (ft : FTrace) (N : NodeName) (E : EndpointName) (i : Nat) : List Time :=
  ft.events.filterMap fun te =>
    match te.ev with
    | .take N' E' i' _ => if N' == N && E' == E && i' == i then some te.t else none
    | _ => none

/-- The instances any take at `(N, E)` names. -/
def takeInsts (ft : FTrace) (N : NodeName) (E : EndpointName) : List Nat :=
  ft.events.filterMap fun te =>
    match te.ev with
    | .take N' E' i _ => if N' == N && E' == E then some i else none
    | _ => none

theorem mem_pubTimes (ft : FTrace) (N : NodeName) (E : EndpointName) (t : Time) :
    t ∈ pubTimes ft N E ↔ PubAt ft.toTrace N E t := by
  simp only [pubTimes, List.mem_filterMap, PubAt, Trace.Has, FTrace.toTrace]
  constructor
  · rintro ⟨⟨ev, t'⟩, hmem, h⟩
    cases ev <;> simp at h
    rename_i N' E' T m s
    obtain ⟨⟨rfl, rfl⟩, rfl⟩ := h
    exact ⟨T, m, s, hmem⟩
  · rintro ⟨T, m, s, hmem⟩
    exact ⟨⟨.pub N E T m s, t⟩, hmem, by simp⟩

theorem mem_takeTimes (ft : FTrace) (N : NodeName) (E : EndpointName) (i : Nat) (t : Time) :
    t ∈ takeTimes ft N E i ↔ TakeAt ft.toTrace N E i t := by
  simp only [takeTimes, List.mem_filterMap, TakeAt, Trace.Has, FTrace.toTrace]
  constructor
  · rintro ⟨⟨ev, t'⟩, hmem, h⟩
    cases ev <;> simp at h
    rename_i N' E' i' m
    obtain ⟨⟨⟨rfl, rfl⟩, rfl⟩, rfl⟩ := h
    exact ⟨m, hmem⟩
  · rintro ⟨m, hmem⟩
    exact ⟨⟨.take N E i m, t⟩, hmem, by simp⟩

theorem takeAt_inst (ft : FTrace) (N : NodeName) (E : EndpointName) (i : Nat) (t : Time)
    (h : TakeAt ft.toTrace N E i t) : i ∈ takeInsts ft N E := by
  obtain ⟨m, hmem⟩ := h
  simp only [takeInsts, List.mem_filterMap]
  exact ⟨⟨.take N E i m, t⟩, hmem, by simp⟩

def qosDeadlinePubB (ft : FTrace) (N : NodeName) (E : EndpointName) (d : Duration) (h : Time) : Bool :=
  (creations ft N E).all (fun (_, c) => firstGapBoundedB (pubTimes ft N E) c clockSpan d h) &&
  gapsBoundedB (pubTimes ft N E) clockSpan d h

def qosDeadlineSubB (ft : FTrace) (N : NodeName) (E : EndpointName) (d : Duration)
    (allowance : Option Duration) (h : Time) : Bool :=
  (creations ft N E).all fun (i, c) =>
    firstGapBoundedB (takeTimes ft N E i) c clockSpan (d + allowance.getD 0) h &&
    gapsBoundedB (takeTimes ft N E i) clockSpan d h

def minRatePubB (ft : FTrace) (tl : ModeTimeline) (expected : ModeName → Bool)
    (N : NodeName) (E : EndpointName) (w : Duration) (h : Time) : Bool :=
  gapsBoundedB (pubTimes ft N E) (tl.accrued expected) w h

def minRateSubB (ft : FTrace) (tl : ModeTimeline) (expected : ModeName → Bool)
    (N : NodeName) (E : EndpointName) (w : Duration) (h : Time) : Bool :=
  (takeInsts ft N E).all fun i => gapsBoundedB (takeTimes ft N E i) (tl.accrued expected) w h

theorem qosDeadlinePubB_iff (ft : FTrace) (N : NodeName) (E : EndpointName) (d : Duration) (h : Time) :
    qosDeadlinePubB ft N E d h = true ↔ QosDeadlinePub ft.toTrace N E d h := by
  have hP := fun t => (mem_pubTimes ft N E t).symm
  simp only [qosDeadlinePubB, QosDeadlinePub, Bool.and_eq_true, List.all_eq_true, Prod.forall,
    gapsBoundedB_iff _ _ hP]
  constructor
  · rintro ⟨H, hg⟩
    exact ⟨fun i c hc => (firstGapBoundedB_iff _ _ hP ..).mp (H i c ((mem_creations ..).mpr hc)), hg⟩
  · rintro ⟨H, hg⟩
    exact ⟨fun i c hc => (firstGapBoundedB_iff _ _ hP ..).mpr (H i c ((mem_creations ..).mp hc)), hg⟩

theorem qosDeadlineSubB_iff (ft : FTrace) (N : NodeName) (E : EndpointName) (d : Duration)
    (allowance : Option Duration) (h : Time) :
    qosDeadlineSubB ft N E d allowance h = true ↔ QosDeadlineSub ft.toTrace N E d allowance h := by
  simp only [qosDeadlineSubB, QosDeadlineSub, Bool.and_eq_true, List.all_eq_true, Prod.forall]
  constructor
  · intro H i c hc
    have hP := fun t => (mem_takeTimes ft N E i t).symm
    obtain ⟨h1, h2⟩ := H i c ((mem_creations ..).mpr hc)
    exact ⟨(firstGapBoundedB_iff _ _ hP ..).mp h1, (gapsBoundedB_iff _ _ hP ..).mp h2⟩
  · intro H i c hc
    have hP := fun t => (mem_takeTimes ft N E i t).symm
    obtain ⟨h1, h2⟩ := H i c ((mem_creations ..).mp hc)
    exact ⟨(firstGapBoundedB_iff _ _ hP ..).mpr h1, (gapsBoundedB_iff _ _ hP ..).mpr h2⟩

theorem minRatePubB_iff (ft : FTrace) (tl : ModeTimeline) (expected : ModeName → Bool)
    (N : NodeName) (E : EndpointName) (w : Duration) (h : Time) :
    minRatePubB ft tl expected N E w h = true ↔ MinRatePub ft.toTrace tl expected N E w h :=
  gapsBoundedB_iff _ _ (fun t => (mem_pubTimes ft N E t).symm) _ _ _

theorem minRateSubB_iff (ft : FTrace) (tl : ModeTimeline) (expected : ModeName → Bool)
    (N : NodeName) (E : EndpointName) (w : Duration) (h : Time) :
    minRateSubB ft tl expected N E w h = true ↔ MinRateSub ft.toTrace tl expected N E w h := by
  simp only [minRateSubB, MinRateSub, List.all_eq_true]
  constructor
  · intro H i
    by_cases hi : i ∈ takeInsts ft N E
    · exact (gapsBoundedB_iff _ _ (fun t => (mem_takeTimes ft N E i t).symm) ..).mp (H i hi)
    · intro x _ _ hx
      exact absurd (takeAt_inst ft N E i x hx) hi
  · intro H i _
    exact (gapsBoundedB_iff _ _ (fun t => (mem_takeTimes ft N E i t).symm) ..).mpr (H i)

/-! ## `max_rate`

The user's ruling (#58): `max_rate: f` allows at most `1 + f·Δ` events in
any interval of length `Δ`, a token bucket of depth 1 at rate `f`, with no
burst. That is the same as any two distinct events being at least `1/f`
apart: `k` events within `Δ` need `(k − 1)/f ≤ Δ`, and two events closer than
`1/f` are two events in an interval with room for one. So the definition is
the spacing form, which needs no counting. Two events at one instant are two
events in an interval of length 0, so they breach it.

`f` is given as `n` events per `d` nanoseconds, so that a rate in hertz needs
no rounding: `1/f` apart is `(t₂ − t₁) · n ≥ d`. -/

/-- `max_rate` on a publisher (a Design): any two of its publishes, of
distinct messages, are at least `d / n` apart. -/
def MaxRatePub (σ : Trace) (N : NodeName) (E : EndpointName) (n : Nat) (d : Duration) : Prop :=
  ∀ T₁ T₂ m₁ m₂ s₁ s₂ t₁ t₂, σ.Has (.pub N E T₁ m₁ s₁) t₁ → σ.Has (.pub N E T₂ m₂ s₂) t₂ →
    m₁ ≠ m₂ → t₁ ≤ t₂ → d ≤ (t₂ - t₁) * n

/-- `max_rate` on a subscriber (a Requirement): per instance, any two takes
of distinct messages are at least `d / n` apart. -/
def MaxRateSub (σ : Trace) (N : NodeName) (E : EndpointName) (n : Nat) (d : Duration) : Prop :=
  ∀ i m₁ m₂ t₁ t₂, σ.Has (.take N E i m₁) t₁ → σ.Has (.take N E i m₂) t₂ →
    m₁ ≠ m₂ → t₁ ≤ t₂ → d ≤ (t₂ - t₁) * n

/-- The publishes of `(N, E)`, as (message, instant). -/
def pubMsgs (ft : FTrace) (N : NodeName) (E : EndpointName) : List (MsgId × Time) :=
  ft.events.filterMap fun te => match te.ev with
    | .pub N' E' _ m _ => if N' == N && E' == E then some (m, te.t) else none
    | _ => none

/-- The takes of `(N, E)`, as (instance, message, instant). -/
def takeMsgs (ft : FTrace) (N : NodeName) (E : EndpointName) : List (Nat × MsgId × Time) :=
  ft.events.filterMap fun te => match te.ev with
    | .take N' E' i m => if N' == N && E' == E then some (i, m, te.t) else none
    | _ => none

theorem mem_pubMsgs (ft : FTrace) (N : NodeName) (E : EndpointName) (m : MsgId) (t : Time) :
    (m, t) ∈ pubMsgs ft N E ↔ ∃ T s, ft.toTrace.Has (.pub N E T m s) t := by
  simp only [pubMsgs, List.mem_filterMap, Trace.Has, FTrace.toTrace]
  constructor
  · rintro ⟨⟨ev, t'⟩, hmem, h⟩
    cases ev <;> simp at h
    rename_i N' E' T m' s
    obtain ⟨⟨rfl, rfl⟩, rfl, rfl⟩ := h
    exact ⟨T, s, hmem⟩
  · rintro ⟨T, s, hmem⟩
    exact ⟨⟨.pub N E T m s, t⟩, hmem, by simp⟩

theorem mem_takeMsgs (ft : FTrace) (N : NodeName) (E : EndpointName) (i : Nat) (m : MsgId) (t : Time) :
    (i, m, t) ∈ takeMsgs ft N E ↔ ft.toTrace.Has (.take N E i m) t := by
  simp only [takeMsgs, List.mem_filterMap, Trace.Has, FTrace.toTrace]
  constructor
  · rintro ⟨⟨ev, t'⟩, hmem, h⟩
    cases ev <;> simp at h
    obtain ⟨⟨rfl, rfl⟩, rfl, rfl, rfl⟩ := h
    exact hmem
  · intro hmem
    exact ⟨⟨.take N E i m, t⟩, hmem, by simp⟩

def maxRatePubB (ft : FTrace) (N : NodeName) (E : EndpointName) (n : Nat) (d : Duration) : Bool :=
  let ps := pubMsgs ft N E
  ps.all fun (m₁, t₁) => ps.all fun (m₂, t₂) =>
    !(m₁ != m₂ && decide (t₁ ≤ t₂)) || decide (d ≤ (t₂ - t₁) * n)

def maxRateSubB (ft : FTrace) (N : NodeName) (E : EndpointName) (n : Nat) (d : Duration) : Bool :=
  let ts := takeMsgs ft N E
  ts.all fun (i₁, m₁, t₁) => ts.all fun (i₂, m₂, t₂) =>
    !(i₁ == i₂ && m₁ != m₂ && decide (t₁ ≤ t₂)) || decide (d ≤ (t₂ - t₁) * n)

theorem maxRatePubB_iff (ft : FTrace) (N : NodeName) (E : EndpointName) (n : Nat) (d : Duration) :
    maxRatePubB ft N E n d = true ↔ MaxRatePub ft.toTrace N E n d := by
  simp only [maxRatePubB, MaxRatePub, List.all_eq_true, Prod.forall, Bool.or_eq_true,
    Bool.not_eq_true', Bool.and_eq_false_iff, bne_eq_false_iff_eq, decide_eq_true_eq,
    decide_eq_false_iff_not]
  constructor
  · intro H T₁ T₂ m₁ m₂ s₁ s₂ t₁ t₂ h₁ h₂ hne hle
    rcases H m₁ t₁ ((mem_pubMsgs ..).mpr ⟨T₁, s₁, h₁⟩) m₂ t₂ ((mem_pubMsgs ..).mpr ⟨T₂, s₂, h₂⟩)
      with (e | e) | e
    · exact absurd e hne
    · exact absurd hle e
    · exact e
  · intro H m₁ t₁ h₁ m₂ t₂ h₂
    obtain ⟨T₁, s₁, h₁⟩ := (mem_pubMsgs ..).mp h₁
    obtain ⟨T₂, s₂, h₂⟩ := (mem_pubMsgs ..).mp h₂
    by_cases hne : m₁ = m₂
    · exact Or.inl (Or.inl hne)
    · by_cases hle : t₁ ≤ t₂
      · exact Or.inr (H T₁ T₂ m₁ m₂ s₁ s₂ t₁ t₂ h₁ h₂ hne hle)
      · exact Or.inl (Or.inr hle)

theorem maxRateSubB_iff (ft : FTrace) (N : NodeName) (E : EndpointName) (n : Nat) (d : Duration) :
    maxRateSubB ft N E n d = true ↔ MaxRateSub ft.toTrace N E n d := by
  simp only [maxRateSubB, MaxRateSub, List.all_eq_true, Prod.forall, Bool.or_eq_true,
    Bool.not_eq_true', Bool.and_eq_false_iff, bne_eq_false_iff_eq, beq_eq_false_iff_ne,
    decide_eq_true_eq, decide_eq_false_iff_not]
  constructor
  · intro H i m₁ m₂ t₁ t₂ h₁ h₂ hne hle
    rcases H i m₁ t₁ ((mem_takeMsgs ..).mpr h₁) i m₂ t₂ ((mem_takeMsgs ..).mpr h₂)
      with ((e | e) | e) | e
    · exact absurd rfl e
    · exact absurd e hne
    · exact absurd hle e
    · exact e
  · intro H i₁ m₁ t₁ h₁ i₂ m₂ t₂ h₂
    have h₁ := (mem_takeMsgs ..).mp h₁
    have h₂ := (mem_takeMsgs ..).mp h₂
    by_cases hi : i₁ = i₂
    · subst hi
      by_cases hne : m₁ = m₂
      · exact Or.inl (Or.inl (Or.inr hne))
      · by_cases hle : t₁ ≤ t₂
        · exact Or.inr (H i₁ m₁ m₂ t₁ t₂ h₁ h₂ hne hle)
        · exact Or.inl (Or.inr hle)
    · exact Or.inl (Or.inl (Or.inl hi))

end RlmProofs.Keys
