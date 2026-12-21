/-!
# What an analysis is given

A fact environment says, for each fact key, the value the contract states, or
that nobody stated one. `none` is "never stated". It is not zero, and nothing
here turns it into a number.

The key type `K` and the value type `V` are parameters: the 4.3 fact keys of
`Kinds.lean` instantiate them, and so can a rule's own small key set.
-/

namespace RlmProofs.Analysis

/-- The stated facts: a value for each key somebody stated, `none` otherwise. -/
def Env (K V : Type) := K → Option V

namespace Env
variable {K V : Type}

/-- `k` has a stated value. -/
def Stated (env : Env K V) (k : K) : Prop := ∃ v, env k = some v

/-- Nobody stated `k`. -/
def Absent (env : Env K V) (k : K) : Prop := env k = none

/-- The two environments give every key of `ks` the same answer. -/
def AgreeOn (ks : List K) (env env' : Env K V) : Prop := ∀ k ∈ ks, env k = env' k

/-- `env'` keeps every stated value of `env`, and may state more. -/
def Extends (env' env : Env K V) : Prop := ∀ k v, env k = some v → env' k = some v

theorem not_stated_of_absent {env : Env K V} {k : K} (h : env.Absent k) : ¬ env.Stated k := by
  rintro ⟨v, hv⟩
  rw [Absent] at h
  rw [h] at hv
  cases hv

end Env

end RlmProofs.Analysis
