import RlmProofs.Trace

/-!
# Value kinds

Every value a contract carries has one kind (contract-semantics.md 2.1):
a Requirement is the user's goal, a Design a choice made to reach it, a Fact
a measurement or a property of the platform or plant, and a Consequence is
derived from the others.

The kinds are distinct types, not one type with a tag, so that a definition
or theorem says in its signature which kind it takes. The proof plan's main
theorem has the shape

  certify ok → (∀ facts hold of σ) → (∀ requirements hold of σ)

and the types keep a requirement out of the premises by accident: a theorem
whose hypotheses are `Fact.Holds` cannot be handed a `Requirement`. They do
not yet stop a deliberate conversion. These are structures of a key and a
predicate, so `Fact.mk r.key r.holds` type-checks, and so would any public
function that builds a `Fact` from an arbitrary predicate. The next M0 step
closes this: each kind becomes a closed set of the keys 4.3 defines, one
constructor per key carrying the stated number, and the predicate is that
key's definition, so no predicate can be passed in from outside. Designs are
premises only as what the build realised (`Design.Realised`), never as the
goal they serve; the same change closes `Design.realised`.

Each kind wraps a predicate over traces, the key's meaning from 4.3, rather
than a bare number, so the number and its meaning cannot drift apart: the
predicate is built from the number by the key's definition.
-/

namespace RlmProofs

/-- A Requirement: the user's goal, a property every admissible run must
have. Concluded by theorems, never assumed. -/
structure Requirement where
  /-- The key it comes from, for reports, e.g. `sub.max_latency`. -/
  key : String
  /-- Its meaning over σ (4.3). -/
  holds : Trace → Prop

/-- A Fact: a measurement or a property of the target or the plant. Assumed
by theorems; a monitor checks it at run time (companion C1). -/
structure Fact where
  key : String
  holds : Trace → Prop

/-- A Design value: a choice made to reach the goals. The build realises it;
what it promises about runs is `realised`. -/
structure Design where
  key : String
  realised : Trace → Prop

/-- A Consequence: derived from the other kinds, never written. It carries
no meaning of its own beyond the derivation that produced it. -/
structure Consequence (α : Type) where
  key : String
  value : α

namespace Fact
def Holds (f : Fact) (σ : Trace) : Prop := f.holds σ
end Fact

namespace Requirement
def Holds (r : Requirement) (σ : Trace) : Prop := r.holds σ
end Requirement

namespace Design
def Realised (d : Design) (σ : Trace) : Prop := d.realised σ
end Design

/-- A contract's runtime content, split by kind. The main theorem is stated
over this: every fact holds and every design is realised, therefore every
requirement holds. -/
structure Obligations where
  facts : List Fact
  designs : List Design
  requirements : List Requirement

namespace Obligations

/-- What a run must satisfy for the theorem's premises: the facts and the
realised designs. -/
def Assumed (o : Obligations) (σ : Trace) : Prop :=
  (∀ f ∈ o.facts, f.Holds σ) ∧ (∀ d ∈ o.designs, d.Realised σ)

/-- What the theorem concludes. -/
def Guaranteed (o : Obligations) (σ : Trace) : Prop :=
  ∀ r ∈ o.requirements, r.Holds σ

end Obligations

end RlmProofs
