import AxiomAudit
import RlmProofs

/-!
Fails unless every declaration defined in an `RlmProofs` module depends only
on `propext`, `Quot.sound` and `Classical.choice` (see `AxiomAudit.lean`).
Run: `lake env lean AxiomCheck.lean`.
-/

#eval AxiomAudit.check `RlmProofs
