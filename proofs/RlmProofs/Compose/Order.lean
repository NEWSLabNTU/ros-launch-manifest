import RlmProofs.Compose.Latency

/-!
# When a cache keeps the change

Theorem 2 needs `KeepsNew`: once a value that reflects the change is in the
cache, no value taken after it fails to. Here that follows from premises
about each path and each hop between the change and the cache, when one route
feeds the cache:

* `ReadsOnly`: the path makes its output from this input alone;
* `PathOrder`: a later output is made from an input taken no earlier;
* `OnlyFrom`: the hop's subscription gets nothing but this path's output;
* `InOrder`: the hop does not swap two messages.

**No contract key promises any of the last three.** A best-effort link may
swap messages, and so may a path whose activations run in parallel. They are
premises of whoever uses the theorem. `PathOrder.of_releases` and
`PathOrder.of_reads` give the second one from simpler statements.

Two events at one instant count as being in both orders, so two publishes of
one path at one instant must come from inputs of one instant.
-/

namespace RlmProofs.Compose.Latency

open RlmProofs RlmProofs.Keys

/-- After a value that reflects the change, every value taken at `(N, E)`
does. `KeepsNew` for every window. -/
def Keeps (σ : Trace) (New : MsgId → Prop) (N : NodeName) (E : EndpointName) : Prop :=
  ∀ W, KeepsNew σ New N E W

/-- The path uses no message but those of this input. -/
def ReadsOnly (σ : Trace) (l : Leg) : Prop :=
  ∀ a E i m t, σ.Has (.read l.node l.path a E i m) t → E = l.ep

/-- What the path publishes is not itself an input message of the change. -/
def Outside (σ : Trace) (New : MsgId → Prop) (l : Leg) : Prop :=
  ∀ a m t, σ.Has (.emit l.node l.path a l.out m) t → ¬ New m

/-- A later output of the path is made from an input taken no earlier. -/
def PathOrder (σ : Trace) (l : Leg) : Prop :=
  ∀ a m u a' m' u', σ.Has (.emit l.node l.path a l.out m) u →
    σ.Has (.emit l.node l.path a' l.out m') u' → u ≤ u' →
    ∀ i m₁ v t, σ.Has (.read l.node l.path a l.ep i m₁) v → σ.Has (.take l.node l.ep i m₁) t → t ≤ v →
      ∃ i' m₁' v' t', σ.Has (.read l.node l.path a' l.ep i' m₁') v' ∧ v' ≤ u' ∧
        σ.Has (.take l.node l.ep i' m₁') t' ∧ t ≤ t'

/-- The next leg's input gets nothing but this leg's output. -/
def OnlyFrom (σ : Trace) (l l' : Leg) : Prop :=
  ∀ i m t, σ.Has (.take l'.node l'.ep i m) t → ∃ a u, σ.Has (.emit l.node l.path a l.out m) u

/-- The hop keeps the order: what is taken later was published no earlier. -/
def InOrder (σ : Trace) (l l' : Leg) : Prop :=
  ∀ a m u a' m' u', σ.Has (.emit l.node l.path a l.out m) u →
    σ.Has (.emit l.node l.path a' l.out m') u' → ∀ i t i' t', σ.Has (.take l'.node l'.ep i m) t →
      σ.Has (.take l'.node l'.ep i' m') t' → t ≤ t' → u ≤ u'

/-- Nothing else has a part in what the next leg takes: the path uses only
this input, and the subscription gets only this path's output. -/
structure Alone (σ : Trace) (New : MsgId → Prop) (l l' : Leg) : Prop where
  readsOnly : ReadsOnly σ l
  outside : Outside σ New l
  onlyFrom : OnlyFrom σ l l'

/-- The path and the hop after it keep the order. -/
structure Ordered (σ : Trace) (l l' : Leg) : Prop where
  pathOrder : PathOrder σ l
  inOrder : InOrder σ l l'

/-- **One leg and one hop keep the change.** -/
theorem Keeps.next {σ : Trace} {New : MsgId → Prop} {l l' : Leg} (hc : σ.Causal)
    (hk : Keeps σ New l.node l.ep) (alone : Alone σ New l l') (h : Ordered σ l l') : Keeps σ New l'.node l'.ep := by
  intro _ i m t i' m' t' ht hm ht' hle _
  obtain ⟨a, u, he⟩ := alone.onlyFrom i m t ht
  obtain ⟨a', u', he'⟩ := alone.onlyFrom i' m' t' ht'
  have hu := h.inOrder a m u a' m' u' he he' i t i' t' ht ht' hle
  -- what `m` was made from reflects the change
  obtain ⟨m₀, hnew, hcar⟩ := hm
  cases hcar with
  | refl => exact absurd hnew (alone.outside a _ u he)
  | step hcar hs =>
    rename_i m₁
    obtain ⟨N, P, b, E, j, E', v, w, hr, hb, _⟩ := hs
    obtain ⟨rfl, rfl, rfl⟩ := hc.2.2.2 _ _ _ _ _ _ _ _ _ _ _ hb he
    obtain rfl := alone.readsOnly _ _ _ _ _ hr
    obtain ⟨_, t₁, hv, htk⟩ := hc.2.1 _ _ _ _ _ _ _ hr
    obtain ⟨j', m₁', v', t₁', hr', hv', htk', hle'⟩ :=
      h.pathOrder _ m u a' m' u' he he' hu j m₁ v t₁ hr htk hv
    have hm₁' : Reflects σ New m₁' :=
      hk (t₁' - t₁) j m₁ t₁ j' m₁' t₁' htk ⟨m₀, hnew, hcar⟩ htk' hle'
        (Nat.le_of_eq (Nat.add_sub_cancel' hle').symm)
    exact hm₁'.madeFrom ⟨_, _, _, _, _, _, _, _, hr', he', hv'⟩

/-! ## Where `PathOrder` comes from -/

/-- On a path that `l.ep` alone triggers: later outputs come from later
releases. -/
theorem PathOrder.of_releases {σ : Trace} {l : Leg} (hc : σ.Causal)
    (htrig : InputTriggered σ l.node l.path [l.ep])
    (hord : ∀ a m u a' m' u' r r', σ.Has (.emit l.node l.path a l.out m) u →
      σ.Has (.emit l.node l.path a' l.out m') u' → u ≤ u' →
      σ.Has (.release l.node l.path a) r → σ.Has (.release l.node l.path a') r' → r ≤ r')
    (honce : ∀ i m t t', σ.Has (.take l.node l.ep i m) t → σ.Has (.take l.node l.ep i m) t' → t = t') :
    PathOrder σ l := by
  intro a m u a' m' u' he he' hle i m₁ v t hr ht _
  obtain ⟨⟨r, _, hrel⟩, _⟩ := hc.2.2.1 _ _ _ _ _ _ he
  obtain ⟨⟨r', hr'u, hrel'⟩, _⟩ := hc.2.2.1 _ _ _ _ _ _ he'
  obtain ⟨E, hE, i₂, m₂, ht₂, hu₂⟩ := htrig.2.1 a r hrel
  obtain ⟨E', hE', i₃, m₃, ht₃, hu₃⟩ := htrig.2.1 a' r' hrel'
  obtain rfl := List.mem_singleton.mp hE
  obtain rfl := List.mem_singleton.mp hE'
  obtain ⟨_, rfl, rfl⟩ := htrig.2.2 a _ (by simp) _ (by simp) _ _ _ _ _ _ hr hu₂
  obtain rfl := honce _ _ _ _ ht ht₂
  exact ⟨i₃, m₃, r', r', hu₃, hr'u, ht₃, hord _ _ _ _ _ _ _ _ he he' hle hrel hrel'⟩

/-- On a path that reads the last value of a cache: a later output has read
it no earlier. -/
theorem PathOrder.of_reads {σ : Trace} {l : Leg} (hread : ReadsLatest σ l.node l.path l.ep)
    (hord : ∀ a m u a' m' u', σ.Has (.emit l.node l.path a l.out m) u →
      σ.Has (.emit l.node l.path a' l.out m') u' → u ≤ u' →
      ∀ i m₁ v, σ.Has (.read l.node l.path a l.ep i m₁) v →
        ∃ i' m₁' v', σ.Has (.read l.node l.path a' l.ep i' m₁') v' ∧ v ≤ v' ∧ v' ≤ u') :
    PathOrder σ l := by
  intro a m u a' m' u' he he' hle i m₁ v t hr ht htv
  obtain ⟨i', m₁', v', hr', hvv', hv'⟩ := hord _ _ _ _ _ _ he he' hle i m₁ v hr
  obtain ⟨t', _, ht', hlast⟩ := hread.1 a' i' m₁' v' hr'
  exact ⟨i', m₁', v', t', hr', hv', ht',
    Nat.not_lt.mp fun hlt => hlast i m₁ t ht hlt (Nat.le_trans htv hvv')⟩

end RlmProofs.Compose.Latency
