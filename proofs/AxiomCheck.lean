import Lean
import RlmProofs

/-!
Fails the build when any declaration under `RlmProofs` depends on `sorryAx`,
directly or through what it uses. Asking each declaration for its axioms is
stronger than searching the sources for `sorry`: it also catches a `sorry`
reached through another declaration or produced by a tactic or macro.

Run: `lake env lean AxiomCheck.lean`.
-/

open Lean Elab Command

#eval show CommandElabM Unit from do
  let env ← getEnv
  let mut bad : Array Name := #[]
  let mut n : Nat := 0
  for (name, _) in env.constants.toList do
    if (`RlmProofs).isPrefixOf name && !name.isInternal then
      n := n + 1
      let axs ← collectAxioms name
      if axs.contains ``sorryAx then
        bad := bad.push name
  if n = 0 then
    throwError "axiom check: no RlmProofs declarations found"
  if bad.isEmpty then
    logInfo m!"axiom check: {toString n} RlmProofs declarations, none depends on sorryAx"
  else
    throwError m!"axiom check: sorryAx reached from {toString bad}"
