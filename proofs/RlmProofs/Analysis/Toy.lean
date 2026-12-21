import RlmProofs.GapReports
import RlmProofs.Time

/-!
# A toy analysis with the real one's shape

Series sums and fork-join maxima over stated facts, the arithmetic of chain
composition without its scheduling content. It says nothing about traces:
that the sum bounds a chain's latency is milestone M2's theorem. What it
fixes is the interface, and that an analysis built from these combinators is
honest by construction.
-/

namespace RlmProofs.Analysis

variable {K : Type}

/-- A bound's arithmetic, before any fact is looked up. -/
inductive Term (K : Type) where
  /-- A number the contract's structure gives, e.g. a merge window. -/
  | lit (d : Duration)
  /-- The value of a fact. -/
  | fact (k : K)
  /-- In series. -/
  | seq (a b : Term K)
  /-- In parallel, joined. -/
  | join (a b : Term K)
  /-- A construct no rule covers. -/
  | unruled (why : String)

namespace Term

/-- The facts a term reads. -/
def keys : Term K → List K
  | lit _ => []
  | fact k => [k]
  | seq a b | join a b => a.keys ++ b.keys
  | unruled _ => []

/-- Every construct in the term has a rule. -/
def Covered : Term K → Prop
  | lit _ | fact _ => True
  | seq a b | join a b => a.Covered ∧ b.Covered
  | unruled _ => False

end Term

/-- Combine two answers. A missing fact on either side is kept, so one run
names every one of them; a construct with no rule wins over a gap, because
stating the missing facts would not give a bound. -/
def Verdict.combine (f : Duration → Duration → Duration) :
    Verdict K Duration → Verdict K Duration → Verdict K Duration
  | .bounded v u, .bounded v' u' => .bounded (f v v') (u ++ u')
  | .bounded _ _, .unbounded m h => .unbounded m h
  | .unbounded m h, .bounded _ _ => .unbounded m h
  | .unbounded m h, .unbounded m' _ => .unbounded (m ++ m') (by simp [h])
  | .unanalysable w m, .unanalysable _ m' => .unanalysable w (m ++ m')
  | .unanalysable w m, .unbounded m' _ => .unanalysable w (m ++ m')
  | .unbounded m _, .unanalysable w m' => .unanalysable w (m ++ m')
  | .unanalysable w m, .bounded _ _ => .unanalysable w m
  | .bounded _ _, .unanalysable w m => .unanalysable w m

/-- The toy analysis. It executes, so it is also a test oracle. -/
def analyse : Term K → Analysis K Duration Duration
  | .lit d, _ => .bounded d []
  | .fact k, env =>
    match env k with
    | some v => .bounded v [k]
    | none => .unbounded [k] (by simp)
  | .seq a b, env => .combine (· + ·) (analyse a env) (analyse b env)
  | .join a b, env => .combine max (analyse a env) (analyse b env)
  | .unruled w, _ => .unanalysable w []

/-! ## C2 for the toy analysis -/

/-- What each answer says about the facts the term reads. The three parts
of `Honest`, and completeness, all follow from it. -/
private def Explains (env : Env K Duration) (ks : List K) : Verdict K Duration → Prop
  | .bounded _ used => used = ks ∧ ∀ k ∈ ks, env.Stated k
  | .unbounded ms _ => ∀ k, k ∈ ms ↔ k ∈ ks ∧ env.Absent k
  | .unanalysable _ ms => ∀ k, k ∈ ms ↔ k ∈ ks ∧ env.Absent k

private theorem combine_explains {env : Env K Duration} {ks ks' : List K}
    (f : Duration → Duration → Duration) {x y : Verdict K Duration}
    (hx : Explains env ks x) (hy : Explains env ks' y) :
    Explains env (ks ++ ks') (Verdict.combine f x y) := by
  have none_absent : ∀ {l : List K}, (∀ k ∈ l, env.Stated k) → ∀ k, ¬ (k ∈ l ∧ env.Absent k) :=
    fun h k ⟨hk, ha⟩ => Env.not_stated_of_absent ha (h k hk)
  cases x <;> cases y <;>
    simp only [Verdict.combine, Explains, List.mem_append, or_and_right] at hx hy ⊢
  case bounded.bounded =>
    exact ⟨by rw [hx.1, hy.1], fun k hk => hk.elim (hx.2 k) (hy.2 k)⟩
  case bounded.unbounded | bounded.unanalysable =>
    intro k; rw [hy k]; exact ⟨Or.inr, fun h => h.resolve_left (none_absent hx.2 k)⟩
  case unbounded.bounded | unanalysable.bounded =>
    intro k; rw [hx k]; exact ⟨Or.inl, fun h => h.resolve_right (none_absent hy.2 k)⟩
  all_goals intro k; rw [hx k, hy k]

private theorem analyse_explains (t : Term K) (env : Env K Duration) :
    Explains env t.keys (analyse t env) := by
  induction t with
  | lit d => simp [analyse, Explains, Term.keys]
  | fact k =>
    unfold analyse
    split
    · next v hv => simp [Explains, Term.keys, Env.Stated, hv]
    · next hn => simp [Explains, Term.keys, Env.Absent, hn]
  | seq a b iha ihb => exact combine_explains _ iha ihb
  | join a b iha ihb => exact combine_explains _ iha ihb
  | unruled w => simp [analyse, Explains, Term.keys]

/-- The analysis reads the environment at the term's keys and nowhere else. -/
theorem analyse_congr (t : Term K) {env env' : Env K Duration}
    (h : Env.AgreeOn t.keys env env') : analyse t env = analyse t env' := by
  induction t with
  | lit d => rfl
  | fact k => simp [analyse, h k (by simp [Term.keys])]
  | seq a b iha ihb | join a b iha ihb =>
    have ha := iha fun k hk => h k (by simp [Term.keys, hk])
    have hb := ihb fun k hk => h k (by simp [Term.keys, hk])
    simp [analyse, ha, hb]
  | unruled w => rfl

/-- **C2** for the toy analysis. -/
theorem analyse_honest (t : Term K) : Honest (analyse t) where
  missing_absent env ms h hu k hk := by
    have he := analyse_explains t env
    rw [hu] at he
    exact ((he k).1 hk).2
  used_stated env v used hb k hk := by
    have he := analyse_explains t env
    rw [hb] at he
    exact he.2 k (he.1 ▸ hk)
  used_suffices env env' v used hb hag := by
    have he := analyse_explains t env
    rw [hb] at he
    rw [← analyse_congr t (he.1 ▸ hag), hb]

/-! ## Stronger than C2: the report is complete, and it is enough -/

/-- One run names every missing fact the term reads, not only the first. -/
theorem analyse_names_every_gap {t : Term K} {env : Env K Duration} {ms : List K} {h : ms ≠ []}
    (hu : analyse t env = .unbounded ms h) (k : K) : k ∈ ms ↔ k ∈ t.keys ∧ env.Absent k := by
  have he := analyse_explains t env
  rw [hu] at he
  exact he k

private theorem combine_unbounded {f : Duration → Duration → Duration} {x y : Verdict K Duration}
    (hx : ∀ w ms, x ≠ .unanalysable w ms) (hy : ∀ w ms, y ≠ .unanalysable w ms) (w : String)
    (ms : List K) : Verdict.combine f x y ≠ .unanalysable w ms := by
  cases x <;> cases y <;> simp_all [Verdict.combine]

/-- A covered term is never called unanalysable. -/
theorem analyse_covered {t : Term K} (hc : t.Covered) (env : Env K Duration) (w : String)
    (ms : List K) : analyse t env ≠ .unanalysable w ms := by
  induction t generalizing w ms with
  | lit d => simp [analyse]
  | fact k => unfold analyse; split <;> simp
  | seq a b iha ihb => exact combine_unbounded (iha hc.1) (ihb hc.2) w ms
  | join a b iha ihb => exact combine_unbounded (iha hc.1) (ihb hc.2) w ms
  | unruled w' => exact hc.elim

/-- Stating the reported facts, and changing nothing already stated, gives a
bound: the report is a to-do list that ends. -/
theorem analyse_bounded_once_stated {t : Term K} (hc : t.Covered) {env env' : Env K Duration}
    {ms : List K} {h : ms ≠ []} (hu : analyse t env = .unbounded ms h)
    (hext : Env.Extends env' env) (hst : ∀ k ∈ ms, env'.Stated k) :
    ∃ v used, analyse t env' = .bounded v used := by
  have stated : ∀ k ∈ t.keys, env'.Stated k := by
    intro k hk
    cases hv : env k with
    | none => exact hst k ((analyse_names_every_gap hu k).2 ⟨hk, hv⟩)
    | some v => exact ⟨v, hext k v hv⟩
  cases hr : analyse t env' with
  | bounded v used => exact ⟨v, used, rfl⟩
  | unbounded ms' h' =>
    obtain ⟨k, hk⟩ := List.exists_mem_of_ne_nil ms' h'
    obtain ⟨hkt, ha⟩ := (analyse_names_every_gap hr k).1 hk
    exact (Env.not_stated_of_absent ha (stated k hkt)).elim
  | unanalysable w ms' => exact (analyse_covered hc env' w ms' hr).elim

/-! ## It runs -/

section Examples

private def chain : Term String := .seq (.fact "a") (.join (.fact "b") (.seq (.lit 5) (.fact "c")))

private def someStated : Env String Duration := fun k => if k = "a" then some 10 else none

private def allStated : Env String Duration
  | "a" => some 10
  | "b" => some 20
  | "c" => some 30
  | _ => none

example : analyse chain someStated = .unbounded ["b", "c"] (by simp) := by
  simp [analyse, chain, someStated, Verdict.combine]

example : analyse chain allStated = .bounded 45 ["a", "b", "c"] := by
  simp [analyse, chain, allStated, Verdict.combine]

end Examples

end RlmProofs.Analysis
