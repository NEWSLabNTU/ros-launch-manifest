/-!
# Axiom probes: the audit's negative control

Not part of `RlmProofs` and never imported by it. Each declaration here uses
one forbidden axiom, and `AxiomProbe.lean` checks that the audit flags every
one of them. They cover what a name-prefix check misses: a private
declaration, and one outside any namespace.
-/

namespace AxiomProbes

/-- A `sorry`. -/
theorem bySorry : 1 = 2 := by sorry

/-- Reaches `sorryAx` only through `bySorry`. -/
theorem throughSorry : 1 = 2 := bySorry

/-- A user axiom. -/
axiom userAxiom : False

theorem byUserAxiom : 1 = 2 := userAxiom.elim

/-- `native_decide` trusts the compiler (`Lean.ofReduceBool`). -/
theorem byNativeDecide : 2 + 2 = 4 := by native_decide

/-- A private declaration: its name is mangled. -/
private theorem privateSorry : 3 = 4 := by sorry

end AxiomProbes

/-- A declaration outside the namespace, still in the probe module. -/
theorem axiomProbeOutside : 5 = 6 := by sorry
