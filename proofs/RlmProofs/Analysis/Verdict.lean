import RlmProofs.Analysis.Premise

/-!
# What an analysis answers

Three answers, as in `shared-timing-analysis.md` section 3:

* `bounded`: a value, with the keys of the facts it rests on;
* `unbounded`: no value until the named facts are stated. The list carries a
  proof that it is not empty, so a gap report that names nothing cannot be
  written;
* `unanalysable`: no value, because no rule covers what is stated. Stating
  more does not help. Facts that are also missing are listed beside it.

There is no "bounded, with a fact missing": a `bounded` has no field for one.
-/

namespace RlmProofs.Analysis

inductive Verdict (K α : Type) where
  | bounded (value : α) (used : List K)
  | unbounded (missing : List K) (named : missing ≠ [])
  | unanalysable (why : String) (alsoMissing : List K)

/-- An analysis: a function of the stated facts and of nothing else. -/
abbrev Analysis (K V α : Type) := Env K V → Verdict K α

end RlmProofs.Analysis
