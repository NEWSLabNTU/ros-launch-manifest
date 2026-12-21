import Lean

/-!
# Axiom audit

Every declaration defined in a module under a given root (for the proofs,
`RlmProofs`) may depend only on Lean's three standard axioms: `propext`,
`Quot.sound` and `Classical.choice`. Anything else fails the audit:

* `sorryAx`, which a `sorry` leaves behind, also when reached through another
  declaration or produced by a tactic;
* a user `axiom`, which is an unproved assumption;
* `Lean.ofReduceBool` and `Lean.trustCompiler`, which `native_decide` adds:
  they trust the compiler, not the kernel.

Declarations are selected by the module that defines them, not by name. A
name prefix would skip a private declaration (its name is mangled) and any
declaration placed outside the root namespace.

`AxiomCheck.lean` runs the audit over `RlmProofs` and must find nothing.
`AxiomProbe.lean` runs it over `AxiomProbes`, which holds one declaration
for each forbidden axiom, and must find exactly those: the negative control.
-/

namespace AxiomAudit

open Lean Elab Command

/-- The axioms a declaration may depend on. -/
def allowed : List Name := [``propext, ``Quot.sound, ``Classical.choice]

/-- Each declaration defined in a module under `root`, with the axioms it
depends on beyond `allowed`. Also returns how many declarations it read. -/
def audit (root : Name) : CommandElabM (Nat × Array (Name × Array Name)) := do
  let env ← getEnv
  let modules := env.header.moduleNames
  let mut bad : Array (Name × Array Name) := #[]
  let mut n : Nat := 0
  for (name, _) in env.constants.toList do
    let some idx := env.getModuleIdxFor? name | continue
    let some mod := modules[idx.toNat]? | continue
    unless root.isPrefixOf mod do continue
    n := n + 1
    let axs ← collectAxioms name
    let extra := axs.filter (fun a => !allowed.contains a)
    unless extra.isEmpty do
      bad := bad.push (name, extra)
  return (n, bad)

/-- Fails unless every declaration under `root` uses only `allowed`. -/
def check (root : Name) : CommandElabM Unit := do
  let (n, bad) ← audit root
  if n = 0 then
    throwError m!"axiom audit: no declarations found in modules under {root}"
  if bad.isEmpty then
    logInfo m!"axiom audit: {n} declarations in {root}, none uses an axiom beyond {allowed}"
  else
    throwError m!"axiom audit: {bad.size} declaration(s) in {root} use a forbidden axiom: {bad}"

/-- The negative control: succeeds only if the audit flags every name in
`expected`, and flags nothing else. -/
def probe (root : Name) (expected : List Name) : CommandElabM Unit := do
  let (_, bad) ← audit root
  -- Compare by user-facing name: a private declaration's real name is mangled.
  let flagged := bad.map (fun (n, _) => (privateToUserName? n).getD n)
  let missed := expected.filter (fun e => !flagged.contains e)
  -- An auxiliary declaration a probe generates (for example the axiom
  -- `native_decide` adds, `<probe>._native...`) counts as that probe's.
  let extra := flagged.filter (fun f => !expected.any (fun e => e.isPrefixOf f))
  unless missed.isEmpty && extra.isEmpty do
    throwError m!"axiom probe: the audit missed {missed} and flagged unexpected {extra}; it found {bad}"
  logInfo m!"axiom probe: the audit flagged all {expected.length} probes: {bad}"

end AxiomAudit
