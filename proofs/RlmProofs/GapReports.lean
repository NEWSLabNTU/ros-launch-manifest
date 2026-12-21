import RlmProofs.Analysis.Verdict

/-!
# C2: honest gap reports

Companion theorem C2 of the proof plan: every Unbounded result names at least
one missing fact, and no Bounded result depends on a fact that was never
stated. `Honest` is that statement for one analysis. It is a structure of
obligations, so the real analysis's model is held to the same definition as
the toy one of `Analysis/Toy.lean`.
-/

namespace RlmProofs.Analysis

variable {K V α : Type}

/-- C2 for the analysis `A`. -/
structure Honest (A : Analysis K V α) : Prop where
  /-- Every fact reported missing is one nobody stated. -/
  missing_absent : ∀ env ms h, A env = .unbounded ms h → ∀ k ∈ ms, env.Absent k
  /-- Every fact a bound rests on was stated. -/
  used_stated : ∀ env v used, A env = .bounded v used → ∀ k ∈ used, env.Stated k
  /-- A bound depends on those facts only: whatever the other keys hold,
  stated or not, the answer is the same. An analysis that fills in a default
  for an absent fact without naming it fails here. -/
  used_suffices : ∀ env env' v used, A env = .bounded v used →
    Env.AgreeOn used env env' → A env' = .bounded v used

namespace Honest

/-- The first half of C2, as the plan words it. -/
theorem names_a_missing_fact {A : Analysis K V α} (hA : Honest A) {env : Env K V} {ms : List K}
    {h : ms ≠ []} (hu : A env = .unbounded ms h) : ∃ k ∈ ms, env.Absent k := by
  obtain ⟨k, hk⟩ := List.exists_mem_of_ne_nil ms h
  exact ⟨k, hk, hA.missing_absent env ms h hu k hk⟩

/-- The second half: changing what an absent key holds never changes a bound.
`env'` is any environment that agrees with `env` wherever `env` states a
value. So no bound rests on a fact that was never stated. -/
theorem bound_ignores_absent {A : Analysis K V α} (hA : Honest A) {env env' : Env K V} {v : α}
    {used : List K} (hb : A env = .bounded v used) (hext : Env.Extends env' env) :
    A env' = .bounded v used := by
  refine hA.used_suffices env env' v used hb ?_
  intro k hk
  obtain ⟨x, hx⟩ := hA.used_stated env v used hb k hk
  rw [hx, hext k x hx]

end Honest

/-! ## The definition refuses a silent default -/

/-- The mistake C2 forbids: an absent fact read as zero, and not reported. -/
def zeroDefault : Analysis Unit Nat Nat := fun env => .bounded ((env ()).getD 0) []

theorem zeroDefault_not_honest : ¬ Honest zeroDefault := by
  intro h
  have := h.used_suffices (fun _ => none) (fun _ => some 1) 0 [] rfl (by intro k hk; cases hk)
  simp [zeroDefault] at this

/-- The same default, with the key listed as used: caught by `used_stated`. -/
def zeroDefaultNamed : Analysis Unit Nat Nat := fun env => .bounded ((env ()).getD 0) [()]

theorem zeroDefaultNamed_not_honest : ¬ Honest zeroDefaultNamed := by
  intro h
  obtain ⟨v, hv⟩ := h.used_stated (fun _ => none) 0 [()] rfl () (by simp)
  cases hv

end RlmProofs.Analysis
