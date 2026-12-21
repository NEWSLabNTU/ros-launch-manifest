import AxiomAudit
import RlmProofs

/-!
Fails unless every declaration defined in an `RlmProofs` module depends only
on `propext`, `Quot.sound` and `Classical.choice` (see `AxiomAudit.lean`),
and unless every `.lean` file under `RlmProofs/` is imported, so built and
audited.
Run: `lake env lean AxiomCheck.lean`.
-/

#eval AxiomAudit.checkCoverage `RlmProofs
#eval AxiomAudit.check `RlmProofs
