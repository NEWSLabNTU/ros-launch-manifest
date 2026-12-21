import RlmProofs.Keys.Gaps
import RlmProofs.Keys.Outage

/-!
# Rates: `qos.deadline` and `min_rate`

Both bound how far apart one endpoint's events are, on the shapes of
Gaps.lean. A publisher's events are its publishes; a subscriber's are the
takes of one instance (#55).

`min_rate: f` is stated with its window `w`, the length `1/f + tol` in
whole nanoseconds, computed from the key and the target's tolerance facts.
The window's span starts at the instance's creation.
-/

namespace RlmProofs.Keys

open Trace

/-- Publisher `E` of `N` publishes at `t`. -/
def PubAt (σ : Trace) (N : NodeName) (E : EndpointName) (t : Time) : Prop :=
  ∃ T m s, σ.Has (.pub N E T m s) t

/-- Instance `i` of subscriber `E` of `N` takes a sample at `t`. -/
def TakeAt (σ : Trace) (N : NodeName) (E : EndpointName) (i : Nat) (t : Time) : Prop :=
  ∃ m, σ.Has (.take N E i m) t

/-- `qos.deadline: d` on a publisher (offered): consecutive publishes at most
`d` apart. -/
def QosDeadlinePub (σ : Trace) (N : NodeName) (E : EndpointName) (d : Duration) : Prop :=
  GapsWithin (PubAt σ N E) d

/-- `qos.deadline: d` on a subscriber (requested): each instance's
consecutive takes at most `d` apart. -/
def QosDeadlineSub (σ : Trace) (N : NodeName) (E : EndpointName) (d : Duration) : Prop :=
  ∀ i, GapsWithin (TakeAt σ N E i) d

/-- `min_rate` on a publisher (a Design): from the creation of each instance
of the endpoint up to `h`, every window of length `w` holds a publish. -/
def MinRatePub (σ : Trace) (N : NodeName) (E : EndpointName) (w : Duration) (h : Time) : Prop :=
  ∀ i c, σ.Has (.create N E i) c → EveryWindowHas (PubAt σ N E) w c h

/-- `min_rate` on a subscriber (a Requirement): from each instance's
creation up to `h`, every window of length `w` holds a take by it. -/
def MinRateSub (σ : Trace) (N : NodeName) (E : EndpointName) (w : Duration) (h : Time) : Prop :=
  ∀ i c, σ.Has (.create N E i) c → EveryWindowHas (TakeAt σ N E i) w c h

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

def qosDeadlinePubB (ft : FTrace) (N : NodeName) (E : EndpointName) (d : Duration) : Bool :=
  gapsWithinB (pubTimes ft N E) d

def qosDeadlineSubB (ft : FTrace) (N : NodeName) (E : EndpointName) (d : Duration) : Bool :=
  (takeInsts ft N E).all fun i => gapsWithinB (takeTimes ft N E i) d

def minRatePubB (ft : FTrace) (N : NodeName) (E : EndpointName) (w : Duration) (h : Time) : Bool :=
  (creations ft N E).all fun (_, c) => everyWindowHasB (pubTimes ft N E) w c h

def minRateSubB (ft : FTrace) (N : NodeName) (E : EndpointName) (w : Duration) (h : Time) : Bool :=
  (creations ft N E).all fun (i, c) => everyWindowHasB (takeTimes ft N E i) w c h

theorem qosDeadlinePubB_iff (ft : FTrace) (N : NodeName) (E : EndpointName) (d : Duration) :
    qosDeadlinePubB ft N E d = true ↔ QosDeadlinePub ft.toTrace N E d :=
  gapsWithinB_iff _ _ (fun _ => (mem_pubTimes ..).symm) d

theorem qosDeadlineSubB_iff (ft : FTrace) (N : NodeName) (E : EndpointName) (d : Duration) :
    qosDeadlineSubB ft N E d = true ↔ QosDeadlineSub ft.toTrace N E d := by
  simp only [qosDeadlineSubB, QosDeadlineSub, List.all_eq_true]
  constructor
  · intro H i
    by_cases hi : i ∈ takeInsts ft N E
    · exact (gapsWithinB_iff _ _ (fun _ => (mem_takeTimes ..).symm) d).mp (H i hi)
    · intro t₁ _ h₁
      exact absurd (takeAt_inst ft N E i t₁ h₁) hi
  · intro H i _
    exact (gapsWithinB_iff _ _ (fun _ => (mem_takeTimes ..).symm) d).mpr (H i)

theorem minRatePubB_iff (ft : FTrace) (N : NodeName) (E : EndpointName) (w : Duration) (h : Time) :
    minRatePubB ft N E w h = true ↔ MinRatePub ft.toTrace N E w h := by
  simp only [minRatePubB, MinRatePub, List.all_eq_true, Prod.forall]
  constructor
  · intro H i c hc
    exact (everyWindowHasB_iff _ _ (fun _ => (mem_pubTimes ..).symm) w c h).mp
      (H i c ((mem_creations ..).mpr hc))
  · intro H i c hc
    exact (everyWindowHasB_iff _ _ (fun _ => (mem_pubTimes ..).symm) w c h).mpr
      (H i c ((mem_creations ..).mp hc))

theorem minRateSubB_iff (ft : FTrace) (N : NodeName) (E : EndpointName) (w : Duration) (h : Time) :
    minRateSubB ft N E w h = true ↔ MinRateSub ft.toTrace N E w h := by
  simp only [minRateSubB, MinRateSub, List.all_eq_true, Prod.forall]
  constructor
  · intro H i c hc
    exact (everyWindowHasB_iff _ _ (fun _ => (mem_takeTimes ..).symm) w c h).mp
      (H i c ((mem_creations ..).mpr hc))
  · intro H i c hc
    exact (everyWindowHasB_iff _ _ (fun _ => (mem_takeTimes ..).symm) w c h).mpr
      (H i c ((mem_creations ..).mp hc))

end RlmProofs.Keys
