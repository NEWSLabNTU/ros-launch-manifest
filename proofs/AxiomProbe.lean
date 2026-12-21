import AxiomAudit
import AxiomProbes

/-!
The axiom audit's negative control: succeeds only if the audit flags every
probe in `AxiomProbes` and nothing else. Run: `lake env lean AxiomProbe.lean`
after `lake build AxiomProbes`.
-/

#eval AxiomAudit.probe `AxiomProbes
  [`AxiomProbes.bySorry, `AxiomProbes.throughSorry, `AxiomProbes.userAxiom,
   `AxiomProbes.byUserAxiom, `AxiomProbes.byNativeDecide, `AxiomProbes.privateSorry,
   `axiomProbeOutside]
