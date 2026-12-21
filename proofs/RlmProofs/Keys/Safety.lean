import RlmProofs.Keys.Gaps

/-!
# Modes and safety: `modes.dwell`, `hazards.ftti`, `fault_reaction.within`

Each is judged up to a horizon `h`. A bound on how long something may take
is judged once its whole window has elapsed inside the prefix, so a
violation is decided by the prefix and no later event undoes it.
-/

namespace RlmProofs.Keys

open Trace

/-- Some mode is entered at `t`. -/
def ModeEventAt (σ : Trace) (t : Time) : Prop := ∃ M, σ.Has (.mode M) t

/-- `modes.dwell { min, max }` on mode `M` (a Design), judged up to `h`: a
visit to `M` from its entry `tᵢ` to the next mode event `tₒ` lasts at least
`min` and, where `max` is stated, at most `max`. A visit still open at `h`
is judged against `max` as it grows; `min` waits for its end. An absent
`max` is no ceiling (register K29). -/
def Dwell (σ : Trace) (M : ModeName) (min : Duration) (max : Option Duration) (h : Time) : Prop :=
  ∀ tᵢ tₒ, σ.Has (.mode M) tᵢ → tᵢ ≤ h → tᵢ < tₒ → GapEndAt (ModeEventAt σ) h tₒ →
    Silent (ModeEventAt σ) tᵢ tₒ →
    (ModeEventAt σ tₒ → min ≤ tₒ - tᵢ) ∧ (∀ mx, max = some mx → tₒ - tᵢ ≤ mx)

/-- `hazards.ftti` for hazard `H` (a Requirement), with the safe state's
`settle` (a Fact), judged up to `h`: after each fault, a reaction occurs
early enough that the safe state is reached within `ftti` of the fault. -/
def Ftti (σ : Trace) (H : HazardName) (ftti settle : Duration) (h : Time) : Prop :=
  ∀ t₀, σ.Has (.fault H) t₀ → t₀ + ftti ≤ h →
    ∃ t₂, σ.Has (.react H) t₂ ∧ t₀ ≤ t₂ ∧ t₂ + settle ≤ t₀ + ftti

/-- `fault_reaction.within` for hazard `H` (a Requirement), judged up to
`h`: each detected violation is followed by a reaction within `within`. -/
def ReactionWithin (σ : Trace) (H : HazardName) (within : Duration) (h : Time) : Prop :=
  ∀ t, σ.Has (.detect H) t → t + within ≤ h →
    ∃ t₂, σ.Has (.react H) t₂ ∧ t ≤ t₂ ∧ t₂ ≤ t + within

/-! ## Checkers -/

def modeEventTimes (ft : FTrace) : List Time :=
  ft.events.filterMap fun te => match te.ev with | .mode _ => some te.t | _ => none

def modeEntries (ft : FTrace) (M : ModeName) : List Time :=
  ft.events.filterMap fun te => match te.ev with
    | .mode M' => if M' == M then some te.t else none
    | _ => none

/-- The instants hazard events of one kind happen at. -/
def hazardTimes (ft : FTrace) (k : HazardName → Event) (H : HazardName) : List Time :=
  ft.events.filterMap fun te => if te.ev == k H then some te.t else none

theorem mem_modeEventTimes (ft : FTrace) (t : Time) :
    t ∈ modeEventTimes ft ↔ ModeEventAt ft.toTrace t := by
  simp only [modeEventTimes, List.mem_filterMap, ModeEventAt, Trace.Has, FTrace.toTrace]
  constructor
  · rintro ⟨⟨ev, t'⟩, hmem, h⟩
    cases ev <;> simp at h
    rename_i M
    cases h
    exact ⟨M, hmem⟩
  · rintro ⟨M, hmem⟩
    exact ⟨⟨.mode M, t⟩, hmem, rfl⟩

theorem mem_modeEntries (ft : FTrace) (M : ModeName) (t : Time) :
    t ∈ modeEntries ft M ↔ ft.toTrace.Has (.mode M) t := by
  simp only [modeEntries, List.mem_filterMap, Trace.Has, FTrace.toTrace]
  constructor
  · rintro ⟨⟨ev, t'⟩, hmem, h⟩
    cases ev <;> simp at h
    obtain ⟨rfl, rfl⟩ := h
    exact hmem
  · intro hmem
    exact ⟨⟨.mode M, t⟩, hmem, by simp⟩

theorem mem_hazardTimes (ft : FTrace) (k : HazardName → Event) (H : HazardName) (t : Time) :
    t ∈ hazardTimes ft k H ↔ ft.toTrace.Has (k H) t := by
  simp only [hazardTimes, List.mem_filterMap, Trace.Has, FTrace.toTrace]
  constructor
  · rintro ⟨⟨ev, t'⟩, hmem, h⟩
    by_cases he : ev = k H
    · subst he; simp at h; subst h; exact hmem
    · simp [he] at h
  · intro hmem
    exact ⟨⟨k H, t⟩, hmem, by simp⟩

def dwellB (ft : FTrace) (M : ModeName) (min : Duration) (max : Option Duration) (h : Time) : Bool :=
  let ms := modeEventTimes ft
  (modeEntries ft M).all fun tᵢ => (gapEndList ms h).all fun tₒ =>
    !(decide (tᵢ ≤ h) && decide (tᵢ < tₒ) && noneStrictlyBetween ms tᵢ tₒ) ||
      ((!(ms.contains tₒ) || decide (min ≤ tₒ - tᵢ)) &&
        (match max with | some mx => decide (tₒ - tᵢ ≤ mx) | none => true))

def fttiB (ft : FTrace) (H : HazardName) (ftti settle : Duration) (h : Time) : Bool :=
  (hazardTimes ft .fault H).all fun t₀ =>
    !decide (t₀ + ftti ≤ h) ||
      (hazardTimes ft .react H).any fun t₂ => decide (t₀ ≤ t₂) && decide (t₂ + settle ≤ t₀ + ftti)

def reactionWithinB (ft : FTrace) (H : HazardName) (within : Duration) (h : Time) : Bool :=
  (hazardTimes ft .detect H).all fun t =>
    !decide (t + within ≤ h) ||
      (hazardTimes ft .react H).any fun t₂ => decide (t ≤ t₂) && decide (t₂ ≤ t + within)

theorem fttiB_iff (ft : FTrace) (H : HazardName) (ftti settle : Duration) (h : Time) :
    fttiB ft H ftti settle h = true ↔ Ftti ft.toTrace H ftti settle h := by
  simp only [fttiB, Ftti, List.all_eq_true, List.any_eq_true, Bool.or_eq_true, Bool.not_eq_true',
    Bool.and_eq_true, decide_eq_true_eq, decide_eq_false_iff_not, mem_hazardTimes]
  constructor
  · intro H' t₀ hf hw
    rcases H' t₀ hf with e | ⟨t₂, hr, h1, h2⟩
    · exact absurd hw e
    · exact ⟨t₂, hr, h1, h2⟩
  · intro H' t₀ hf
    by_cases hw : t₀ + ftti ≤ h
    · obtain ⟨t₂, hr, h1, h2⟩ := H' t₀ hf hw
      exact Or.inr ⟨t₂, hr, h1, h2⟩
    · exact Or.inl hw

theorem reactionWithinB_iff (ft : FTrace) (H : HazardName) (within : Duration) (h : Time) :
    reactionWithinB ft H within h = true ↔ ReactionWithin ft.toTrace H within h := by
  simp only [reactionWithinB, ReactionWithin, List.all_eq_true, List.any_eq_true, Bool.or_eq_true,
    Bool.not_eq_true', Bool.and_eq_true, decide_eq_true_eq, decide_eq_false_iff_not, mem_hazardTimes]
  constructor
  · intro H' t hd hw
    rcases H' t hd with e | ⟨t₂, hr, h1, h2⟩
    · exact absurd hw e
    · exact ⟨t₂, hr, h1, h2⟩
  · intro H' t hd
    by_cases hw : t + within ≤ h
    · obtain ⟨t₂, hr, h1, h2⟩ := H' t hd hw
      exact Or.inr ⟨t₂, hr, h1, h2⟩
    · exact Or.inl hw

theorem dwellB_iff (ft : FTrace) (M : ModeName) (min : Duration) (max : Option Duration) (h : Time) :
    dwellB ft M min max h = true ↔ Dwell ft.toTrace M min max h := by
  have hP : ∀ t, ModeEventAt ft.toTrace t ↔ t ∈ modeEventTimes ft := fun t => (mem_modeEventTimes ..).symm
  simp only [dwellB, Dwell, List.all_eq_true, Bool.or_eq_true, Bool.not_eq_true', Bool.and_eq_true,
    Bool.and_eq_false_iff, decide_eq_true_eq, decide_eq_false_iff_not]
  constructor
  · intro H' tᵢ tₒ he hih hlt hend hs
    rcases H' tᵢ ((mem_modeEntries ..).mpr he) tₒ ((mem_gapEndList _ _ hP h tₒ).mpr hend) with
      ((e | e) | e) | ⟨hmin, hmax⟩
    · exact absurd hih e
    · exact absurd hlt e
    · exact absurd ((silent_iff _ _ hP tᵢ tₒ).mpr hs) (by simp [e])
    · refine ⟨fun hm => ?_, fun mx hmx => ?_⟩
      · rcases hmin with e | e
        · exact absurd ((hP tₒ).mp hm) (by simpa using e)
        · exact e
      · subst hmx; simpa using hmax
  · intro H' tᵢ he tₒ hend
    have he' := (mem_modeEntries ..).mp he
    have hend' := (mem_gapEndList _ _ hP h tₒ).mp hend
    by_cases hih : tᵢ ≤ h
    · by_cases hlt : tᵢ < tₒ
      · by_cases hs : noneStrictlyBetween (modeEventTimes ft) tᵢ tₒ = true
        · obtain ⟨hmin, hmax⟩ := H' tᵢ tₒ he' hih hlt hend' ((silent_iff _ _ hP tᵢ tₒ).mp hs)
          refine Or.inr ⟨?_, ?_⟩
          · by_cases hm : tₒ ∈ modeEventTimes ft
            · exact Or.inr (hmin ((hP tₒ).mpr hm))
            · exact Or.inl (by simpa using hm)
          · cases hmx : max with
            | none => rfl
            | some mx => simpa using hmax mx hmx
        · exact Or.inl (Or.inr (by simpa using hs))
      · exact Or.inl (Or.inl (Or.inr hlt))
    · exact Or.inl (Or.inl (Or.inl hih))

end RlmProofs.Keys
