import RlmProofs.Finite

/-!
# Gaps and windows over a set of instants

Several 4.3 keys bound how far apart events are: `qos.deadline`
(consecutive publishes or takes at most `d` apart), `min_rate` (every window
of a length holds an event). This file states both forms once, over an
arbitrary set of instants, with checkers over a list of instants and the
theorems that they agree. Each key instantiates them with its own events.
-/

namespace RlmProofs.Keys

/-- Consecutive instants of `P` are at most `d` apart: for `t₁ < t₂` both in
`P` with none of `P` strictly between, `t₂ − t₁ ≤ d`. -/
def GapsWithin (P : Time → Prop) (d : Duration) : Prop :=
  ∀ t₁ t₂, P t₁ → P t₂ → t₁ < t₂ → (∀ t, t₁ < t → t < t₂ → ¬ P t) → t₂ - t₁ ≤ d

/-- Every half-open window `[s, s + w)` inside `[a, b]` holds an instant of
`P`. -/
def EveryWindowHas (P : Time → Prop) (w : Duration) (a b : Time) : Prop :=
  ∀ s, a ≤ s → s + w ≤ b → ∃ t, P t ∧ s ≤ t ∧ t < s + w

/-- No element of `ts` strictly between `x` and `y`. -/
def noneStrictlyBetween (ts : List Time) (x y : Time) : Bool :=
  ts.all fun t => !(decide (x < t) && decide (t < y))

def gapsWithinB (ts : List Time) (d : Duration) : Bool :=
  ts.all fun t₁ => ts.all fun t₂ =>
    !(decide (t₁ < t₂) && noneStrictlyBetween ts t₁ t₂) || decide (t₂ - t₁ ≤ d)

theorem noneStrictlyBetween_iff (ts : List Time) (x y : Time) :
    noneStrictlyBetween ts x y = true ↔ ∀ t, x < t → t < y → t ∉ ts := by
  simp only [noneStrictlyBetween, List.all_eq_true]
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

theorem gapsWithinB_iff (ts : List Time) (P : Time → Prop) (hP : ∀ t, P t ↔ t ∈ ts) (d : Duration) :
    gapsWithinB ts d = true ↔ GapsWithin P d := by
  simp only [gapsWithinB, GapsWithin, List.all_eq_true, Bool.or_eq_true, Bool.not_eq_true',
    Bool.and_eq_false_iff, decide_eq_true_eq, decide_eq_false_iff_not]
  constructor
  · intro h t₁ t₂ h₁ h₂ hlt hnb
    rcases h t₁ ((hP t₁).mp h₁) t₂ ((hP t₂).mp h₂) with (h | h) | h
    · exact absurd hlt h
    · have : noneStrictlyBetween ts t₁ t₂ = true :=
        (noneStrictlyBetween_iff ..).mpr fun t hx hy hm => hnb t hx hy ((hP t).mpr hm)
      simp [this] at h
    · exact h
  · intro h t₁ h₁ t₂ h₂
    by_cases hlt : t₁ < t₂
    · by_cases hnb : noneStrictlyBetween ts t₁ t₂ = true
      · refine Or.inr (h t₁ t₂ ((hP t₁).mpr h₁) ((hP t₂).mpr h₂) hlt fun t hx hy hp => ?_)
        exact (noneStrictlyBetween_iff ..).mp hnb t hx hy ((hP t).mp hp)
      · exact Or.inl (Or.inr (by simpa using hnb))
    · exact Or.inl (Or.inl hlt)

/-! ## Bounded gaps, judged up to a horizon

A gap runs from an instant of `P` to the next one, or to the horizon `h` when
none comes: a gap still open at the end of the judged prefix already breaches
its bound once it is long enough, so a silence is caught without waiting for
the next event. Its length is measured by `len`, the clock span `y − x` or
the outage time accrued in a mode that expects the events. -/

/-- No instant of `P` strictly between `x` and `y`. -/
def Silent (P : Time → Prop) (x y : Time) : Prop := ∀ t, x < t → t < y → ¬ P t

/-- An instant a gap may end at, judged up to `h`. -/
def GapEndAt (P : Time → Prop) (h y : Time) : Prop := y ≤ h ∧ (y = h ∨ P y)

/-- Every gap that starts at an instant of `P` (at or before `h`) is at most
`d` long. -/
def GapsBounded (P : Time → Prop) (len : Time → Time → Duration) (d : Duration) (h : Time) : Prop :=
  ∀ x y, x ≤ h → P x → x ≤ y → GapEndAt P h y → Silent P x y → len x y ≤ d

/-- The gap from `c` (a creation) to the first instant of `P`, or to `h`, is
at most `d` long. -/
def FirstGapBounded (P : Time → Prop) (c : Time) (len : Time → Time → Duration) (d : Duration)
    (h : Time) : Prop :=
  ∀ y, c ≤ y → GapEndAt P h y → Silent P c y → len c y ≤ d

def gapEndList (ts : List Time) (h : Time) : List Time :=
  h :: ts.filter (fun y => decide (y ≤ h))

def gapsBoundedB (ts : List Time) (len : Time → Time → Duration) (d : Duration) (h : Time) : Bool :=
  ts.all fun x => (gapEndList ts h).all fun y =>
    !(decide (x ≤ h) && decide (x ≤ y) && noneStrictlyBetween ts x y) || decide (len x y ≤ d)

def firstGapBoundedB (ts : List Time) (c : Time) (len : Time → Time → Duration) (d : Duration)
    (h : Time) : Bool :=
  (gapEndList ts h).all fun y =>
    !(decide (c ≤ y) && noneStrictlyBetween ts c y) || decide (len c y ≤ d)

theorem mem_gapEndList (ts : List Time) (P : Time → Prop) (hP : ∀ t, P t ↔ t ∈ ts) (h y : Time) :
    y ∈ gapEndList ts h ↔ GapEndAt P h y := by
  simp only [gapEndList, List.mem_cons, List.mem_filter, GapEndAt, decide_eq_true_eq, hP]
  constructor
  · rintro (rfl | ⟨hm, hle⟩)
    · exact ⟨Nat.le_refl _, Or.inl rfl⟩
    · exact ⟨hle, Or.inr hm⟩
  · rintro ⟨hle, rfl | hm⟩
    · exact Or.inl rfl
    · exact Or.inr ⟨hm, hle⟩

theorem silent_iff (ts : List Time) (P : Time → Prop) (hP : ∀ t, P t ↔ t ∈ ts) (x y : Time) :
    noneStrictlyBetween ts x y = true ↔ Silent P x y := by
  rw [noneStrictlyBetween_iff]
  simp only [Silent, hP]

theorem gapsBoundedB_iff (ts : List Time) (P : Time → Prop) (hP : ∀ t, P t ↔ t ∈ ts)
    (len : Time → Time → Duration) (d : Duration) (h : Time) :
    gapsBoundedB ts len d h = true ↔ GapsBounded P len d h := by
  simp only [gapsBoundedB, GapsBounded, List.all_eq_true, Bool.or_eq_true, Bool.not_eq_true',
    Bool.and_eq_false_iff, decide_eq_true_eq, decide_eq_false_iff_not]
  constructor
  · intro H x y hxh hx hxy hend hs
    rcases H x ((hP x).mp hx) y ((mem_gapEndList ts P hP h y).mpr hend) with ((e | e) | e) | e
    · exact absurd hxh e
    · exact absurd hxy e
    · exact absurd ((silent_iff ts P hP x y).mpr hs) (by simp [e])
    · exact e
  · intro H x hx y hy
    by_cases hxh : x ≤ h
    · by_cases hxy : x ≤ y
      · by_cases hs : noneStrictlyBetween ts x y = true
        · exact Or.inr (H x y hxh ((hP x).mpr hx) hxy ((mem_gapEndList ts P hP h y).mp hy)
            ((silent_iff ts P hP x y).mp hs))
        · exact Or.inl (Or.inr (by simpa using hs))
      · exact Or.inl (Or.inl (Or.inr hxy))
    · exact Or.inl (Or.inl (Or.inl hxh))

theorem firstGapBoundedB_iff (ts : List Time) (P : Time → Prop) (hP : ∀ t, P t ↔ t ∈ ts)
    (c : Time) (len : Time → Time → Duration) (d : Duration) (h : Time) :
    firstGapBoundedB ts c len d h = true ↔ FirstGapBounded P c len d h := by
  simp only [firstGapBoundedB, FirstGapBounded, List.all_eq_true, Bool.or_eq_true,
    Bool.not_eq_true', Bool.and_eq_false_iff, decide_eq_true_eq, decide_eq_false_iff_not]
  constructor
  · intro H y hcy hend hs
    rcases H y ((mem_gapEndList ts P hP h y).mpr hend) with (e | e) | e
    · exact absurd hcy e
    · exact absurd ((silent_iff ts P hP c y).mpr hs) (by simp [e])
    · exact e
  · intro H y hy
    by_cases hcy : c ≤ y
    · by_cases hs : noneStrictlyBetween ts c y = true
      · exact Or.inr (H y hcy ((mem_gapEndList ts P hP h y).mp hy) ((silent_iff ts P hP c y).mp hs))
      · exact Or.inl (Or.inr (by simpa using hs))
    · exact Or.inl (Or.inl hcy)

/-! ## Windows, checked at their candidate starts

If some window `[s, s + w)` in `[a, b]` is empty, so is the one starting at
`s'`, the later of `a` and one past the last instant before `s`: nothing of
`ts` lies in `[s', s)` by the choice of `s'`, and nothing in `[s, s + w)`.
And `s' ≤ s`, so it still fits in `[a, b]`. So checking the windows that
start at `a` or one past an instant decides every window. -/

/-- The window `[s, s + w)` holds an element of `ts`. -/
def windowHasB (ts : List Time) (w : Duration) (s : Time) : Bool :=
  ts.any fun t => decide (s ≤ t) && decide (t < s + w)

/-- The candidate starts: `a`, and one past each instant. -/
def windowStarts (ts : List Time) (a : Time) : List Time :=
  a :: ts.map (· + 1)

def everyWindowHasB (ts : List Time) (w : Duration) (a b : Time) : Bool :=
  (windowStarts ts a).all fun s => !(decide (a ≤ s) && decide (s + w ≤ b)) || windowHasB ts w s

theorem windowHasB_iff (ts : List Time) (w : Duration) (s : Time) :
    windowHasB ts w s = true ↔ ∃ t ∈ ts, s ≤ t ∧ t < s + w := by
  simp [windowHasB]

/-- The last element of `ts` below `s`, if any. -/
def lastBelow (ts : List Time) (s : Time) : Option Time :=
  ts.foldl (fun acc t => if t < s then (match acc with | some u => some (max u t) | none => some t) else acc) none

theorem lastBelow_spec_aux (ts : List Time) (s : Time) (acc : Option Time)
    (hacc : ∀ u, acc = some u → u < s) :
    let r := ts.foldl (fun acc t => if t < s then (match acc with | some u => some (max u t) | none => some t) else acc) acc
    (∀ u, r = some u → u < s ∧ (u ∈ ts ∨ acc = some u) ∧ (∀ t ∈ ts, t < s → t ≤ u) ∧
        (∀ v, acc = some v → v ≤ u)) ∧
    (r = none → acc = none ∧ ∀ t ∈ ts, ¬ t < s) := by
  induction ts generalizing acc with
  | nil =>
    simp only [List.foldl_nil]
    refine ⟨fun u hu => ⟨hacc u hu, Or.inr hu, by simp, fun v hv => ?_⟩, fun h => ⟨h, by simp⟩⟩
    rw [hu] at hv; cases hv; exact Nat.le_refl _
  | cons x xs ih =>
    simp only [List.foldl_cons]
    by_cases hx : x < s
    · simp only [hx, ite_true]
      cases acc with
      | none =>
        obtain ⟨h1, h2⟩ := ih (some x) (fun u hu => by cases hu; exact hx)
        refine ⟨fun u hu => ?_, fun hn => ?_⟩
        · obtain ⟨hus, hmem, hmax, hacc'⟩ := h1 u hu
          refine ⟨hus, ?_, ?_, by simp⟩
          · rcases hmem with h | h
            · exact Or.inl (List.mem_cons_of_mem _ h)
            · cases h; exact Or.inl (List.mem_cons_self ..)
          · intro t ht hts
            rcases List.mem_cons.mp ht with rfl | ht
            · exact hacc' t rfl
            · exact hmax t ht hts
        · exact absurd (h2 hn).1 (by simp)
      | some v =>
        obtain ⟨h1, h2⟩ := ih (some (max v x))
          (fun u hu => by cases hu; exact Nat.max_lt.mpr ⟨hacc v rfl, hx⟩)
        refine ⟨fun u hu => ?_, fun hn => ?_⟩
        · obtain ⟨hus, hmem, hmax, hacc'⟩ := h1 u hu
          have hmv := hacc' (max v x) rfl
          refine ⟨hus, ?_, ?_, fun w hw => ?_⟩
          · rcases hmem with h | h
            · exact Or.inl (List.mem_cons_of_mem _ h)
            · cases h
              by_cases hvx : v ≤ x
              · exact Or.inl (by rw [Nat.max_eq_right hvx]; exact List.mem_cons_self ..)
              · exact Or.inr (by rw [Nat.max_eq_left (Nat.le_of_lt (Nat.lt_of_not_le hvx))])
          · intro t ht hts
            rcases List.mem_cons.mp ht with rfl | ht
            · exact Nat.le_trans (Nat.le_max_right _ _) hmv
            · exact hmax t ht hts
          · cases hw; exact Nat.le_trans (Nat.le_max_left _ _) hmv
        · exact absurd (h2 hn).1 (by simp)
    · simp only [hx, ite_false]
      obtain ⟨h1, h2⟩ := ih acc hacc
      refine ⟨fun u hu => ?_, fun hn => ?_⟩
      · obtain ⟨hus, hmem, hmax, hacc'⟩ := h1 u hu
        refine ⟨hus, ?_, ?_, hacc'⟩
        · rcases hmem with h | h
          · exact Or.inl (List.mem_cons_of_mem _ h)
          · exact Or.inr h
        · intro t ht hts
          rcases List.mem_cons.mp ht with rfl | ht
          · exact absurd hts hx
          · exact hmax t ht hts
      · obtain ⟨h3, h4⟩ := h2 hn
        refine ⟨h3, fun t ht => ?_⟩
        rcases List.mem_cons.mp ht with rfl | ht
        · exact hx
        · exact h4 t ht

theorem lastBelow_some (ts : List Time) (s u : Time) (h : lastBelow ts s = some u) :
    u < s ∧ u ∈ ts ∧ ∀ t ∈ ts, t < s → t ≤ u := by
  obtain ⟨h1, _⟩ := lastBelow_spec_aux ts s none (by simp)
  obtain ⟨hus, hmem, hmax, _⟩ := h1 u h
  rcases hmem with hm | hm
  · exact ⟨hus, hm, hmax⟩
  · cases hm

theorem lastBelow_none (ts : List Time) (s : Time) (h : lastBelow ts s = none) :
    ∀ t ∈ ts, ¬ t < s :=
  ((lastBelow_spec_aux ts s none (by simp)).2 h).2

theorem everyWindowHasB_iff (ts : List Time) (P : Time → Prop) (hP : ∀ t, P t ↔ t ∈ ts)
    (w : Duration) (a b : Time) :
    everyWindowHasB ts w a b = true ↔ EveryWindowHas P w a b := by
  simp only [everyWindowHasB, List.all_eq_true, Bool.or_eq_true, Bool.not_eq_true',
    Bool.and_eq_false_iff, decide_eq_false_iff_not, windowHasB_iff]
  constructor
  · intro H s has hsb
    -- Any candidate start `s' ≤ s` with nothing of `ts` in `[s', s)` will do.
    have key : ∀ s', s' ∈ windowStarts ts a → a ≤ s' → s' ≤ s →
        (∀ t ∈ ts, t < s → t < s') → ∃ t, P t ∧ s ≤ t ∧ t < s + w := by
      intro s' hm ha hle hbelow
      rcases H s' hm with (h | h) | ⟨t, htm, hst, hts⟩
      · exact absurd ha h
      · exact absurd (Nat.le_trans (Nat.add_le_add_right hle w) hsb) h
      · refine ⟨t, (hP t).mpr htm, ?_, Nat.lt_of_lt_of_le hts (Nat.add_le_add_right hle w)⟩
        apply Nat.le_of_not_lt
        intro hlt
        exact absurd hst (Nat.not_le.mpr (hbelow t htm hlt))
    cases hl : lastBelow ts s with
    | none =>
      exact key a (List.mem_cons_self ..) (Nat.le_refl _) has
        (fun t ht hlt => absurd hlt (lastBelow_none ts s hl t ht))
    | some u =>
      obtain ⟨hus, hum, hmax⟩ := lastBelow_some ts s u hl
      refine key (max a (u + 1)) ?_ (Nat.le_max_left _ _) (Nat.max_le.mpr ⟨has, hus⟩)
        (fun t ht hlt => ?_)
      · by_cases hau : a ≤ u + 1
        · rw [Nat.max_eq_right hau]
          exact List.mem_cons_of_mem _ (List.mem_map.mpr ⟨u, hum, rfl⟩)
        · rw [Nat.max_eq_left (Nat.le_of_lt (Nat.lt_of_not_le hau))]
          exact List.mem_cons_self ..
      · exact Nat.lt_of_lt_of_le (Nat.lt_succ_of_le (hmax t ht hlt)) (Nat.le_max_right _ _)
  · intro H s _
    by_cases has : a ≤ s
    · by_cases hsb : s + w ≤ b
      · obtain ⟨t, hp, h1, h2⟩ := H s has hsb
        exact Or.inr ⟨t, (hP t).mp hp, h1, h2⟩
      · exact Or.inl (Or.inr hsb)
    · exact Or.inl (Or.inl has)

end RlmProofs.Keys
