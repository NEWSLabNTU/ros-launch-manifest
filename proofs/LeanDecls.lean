import AxiomAudit
import RlmProofs

/-!
Writes the name of every declaration defined in an `RlmProofs` module to
`.lake/lean-decls.txt`, one per line. `scripts/check_guarantees.py
--lean-decls` resolves the guarantees ledger's `lean-decl` pointers against
it, so a renamed or deleted theorem cannot leave a dead citation behind.
Run: `lake env lean LeanDecls.lean`.
-/

#eval AxiomAudit.writeDecls `RlmProofs ".lake/lean-decls.txt"
