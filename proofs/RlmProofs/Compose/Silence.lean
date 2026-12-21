import RlmProofs.Kinds

/-!
# Silence along a chain does not compose from what each hop does alone

A chain `src → mid → end`: `mid` publishes on each take, at once. Each hop's
link loses every other sample of a publisher that keeps its period, so each
hop *on its own*, behind a healthy publisher, meets a `max_outage` of two
periods. The two links take turns: what the first lets through, the second
loses. Joined, the chain's end never takes anything.

* `each_hop_alone_meets_max_outage`: both hops, each behind a healthy
  publisher.
* `first_hop_in_chain_meets_max_outage`: the first one inside the chain too.
* `end_takes_nothing`, `end_fails_every_max_outage`: in the chain, the end
  has no take, so it fails every `max_outage`, whatever the bound.

**What this does and does not refute.** The end's own `max_outage` bounds the
end's silence by definition, so in this run that requirement *fails*; the
hops are not "each within its own `max_outage`" once joined. What fails to
compose is the evidence about a hop: that it goes silent for at most `O`
behind a healthy publisher (a link's test report, a hop judged alone) says
nothing about it behind a publisher that is itself sometimes silent. So a
rule may not conclude the end's `max_outage` from such per-hop bounds. The
sufficient condition (M9, rlm #36) needs a premise about the hop that holds
under any traffic.

Transport and the node take no time here. That only helps the chain, so
nothing rests on a late sample.
-/

namespace RlmProofs.Compose.Silence

open RlmProofs RlmProofs.Keys

/-- One hop: a publisher, a topic and its one subscription. -/
structure Hop where
  pubNode : NodeName
  pubEp : EndpointName
  topic : TopicName
  subNode : NodeName
  subEp : EndpointName

/-- The hop's run, given what is sent into it and when its link is up: a
sample sent while the link is up is taken at once, any other is lost. The
same hop, with the same link, is used alone and in the chain. -/
def Hop.run (h : Hop) (sends : MsgId → Time → Prop) (up : Time → Prop) : Trace := fun e =>
  e = ⟨.create h.subNode h.subEp 0, 0⟩ ∨
  (∃ m t, sends m t ∧ e = ⟨.pub h.pubNode h.pubEp h.topic m t, t⟩) ∨
  (∃ m t, sends m t ∧ up t ∧ e = ⟨.take h.subNode h.subEp 0 m, t⟩)

/-- A healthy publisher: message `2k + tag` at each `k * P`. The tag keeps
the messages of the two topics apart. -/
def healthy (P tag : Nat) (m : MsgId) (t : Time) : Prop := ∃ k, m = 2 * k + tag ∧ t = k * P

/-- A link up at every other period: the even ones (`b = 0`) or the odd ones
(`b = 1`). -/
def upAt (P b : Nat) (t : Time) : Prop := ∃ j, t = (2 * j + b) * P

def first : Hop := ⟨"src", "out", "a", "mid", "in"⟩
def second : Hop := ⟨"mid", "out", "b", "end", "in"⟩

/-- What `mid` publishes in the chain: a sample at each instant the first
hop delivers one. -/
def forwarded (P : Nat) (m : MsgId) (t : Time) : Prop := healthy P 1 m t ∧ upAt P 0 t

/-- The chain: the first hop behind a healthy publisher, the second behind
what the first lets through. -/
def chain (P : Nat) : Trace := fun e =>
  first.run (healthy P 0) (upAt P 0) e ∨ second.run (forwarded P) (upAt P 1) e

/-! ## A hop with on-time takes often enough meets `max_outage` -/

theorem accrued_le {ex : ModeName → Bool} {cur : ModeName} {changes : List (Time × ModeName)}
    (x y : Nat) : accruedFrom ex cur changes x y ≤ y - x := by
  induction changes generalizing cur x with
  | nil =>
    simp only [accruedFrom]
    split
    · exact Nat.le_refl _
    · exact Nat.zero_le _
  | cons c rest ih =>
    obtain ⟨t, M⟩ := c
    have on : ∀ a t : Nat, a ≤ y - max x t → min y t - x + a ≤ y - x := by omega
    have off : ∀ a t : Nat, a ≤ y - max x t → 0 + a ≤ y - x := by omega
    simp only [accruedFrom]
    split
    · exact on _ t (ih _)
    · exact off _ t (ih _)

/-- Every window of length `O` after any instant holds an on-time take of
instance 0, and there is no other instance: `max_outage: O` holds. -/
theorem maxOutage_of_dense {σ : Trace} {N : NodeName} {E : EndpointName} {L O : Duration}
    {expected : List ModeName} {a : Option Duration}
    (honly : ∀ i t, σ.Has (.create N E i) t ∨ OnTimeTakeAt σ N E i L t → i = 0)
    (hd : ∀ x : Nat, ∃ t : Nat, x < t ∧ t ≤ x + O ∧ OnTimeTakeAt σ N E 0 L t) :
    (Requirement.maxOutage N E L O expected a).Holds σ := by
  have gap : ∀ (tl : ModeTimeline) (x y : Nat), NoOnTimeTakeBetween σ N E 0 L x y →
      tl.accrued (expectedIn expected) x y ≤ O := by
    intro tl x y hno
    obtain ⟨t, hxt, htO, ht⟩ := hd x
    have hty : ¬ t < y := fun h => hno t hxt h ht
    exact Nat.le_trans (accrued_le x y) (Nat.sub_le_iff_le_add'.mpr
      (Nat.le_trans (Nat.not_lt.mp hty) htO))
  intro h tl _ _
  refine ⟨fun i c y hc _ _ hno => ?_, fun i x y _ hx _ _ hno => ?_⟩
  · obtain rfl := honly i c (Or.inl hc)
    exact Nat.le_trans (gap tl c y hno) (Nat.le_add_right _ _)
  · obtain rfl := honly i x (Or.inr hx)
    exact gap tl x y hno

/-- After any instant the link is up within two periods. -/
theorem up_within {P b : Nat} (hP : 0 < P) (hb : b ≤ 1) (x : Nat) :
    ∃ j, x < (2 * j + b) * P ∧ (2 * j + b) * P ≤ x + 2 * P := by
  rcases Nat.le_one_iff_eq_zero_or_eq_one.mp hb with rfl | rfl
  · refine ⟨x / (2 * P) + 1, ?_⟩
    have h₁ := Nat.div_add_mod x (2 * P)
    have h₂ := Nat.mod_lt x (show 0 < 2 * P by omega)
    have h₃ : (2 * (x / (2 * P) + 1) + 0) * P = 2 * P * (x / (2 * P)) + 2 * P := by
      rw [Nat.add_zero, Nat.mul_add, Nat.add_mul, Nat.mul_right_comm]
    omega
  · refine ⟨(x + P) / (2 * P), ?_⟩
    have h₁ := Nat.div_add_mod (x + P) (2 * P)
    have h₂ := Nat.mod_lt (x + P) (show 0 < 2 * P by omega)
    have h₃ : (2 * ((x + P) / (2 * P)) + 1) * P = 2 * P * ((x + P) / (2 * P)) + P := by
      rw [Nat.add_mul, Nat.mul_right_comm, Nat.one_mul]
    omega

/-- A hop behind a healthy publisher has an on-time take within two periods
of any instant, in any run that contains the hop's own. -/
theorem Hop.dense (h : Hop) {P tag b : Nat} (L : Duration) (hP : 0 < P) (hb : b ≤ 1) {σ : Trace}
    (hσ : ∀ e, h.run (healthy P tag) (upAt P b) e → σ e) (x : Nat) :
    ∃ t : Nat, x < t ∧ t ≤ x + 2 * P ∧ OnTimeTakeAt σ h.subNode h.subEp 0 L t := by
  obtain ⟨j, h₁, h₂⟩ := up_within hP hb x
  have hs : healthy P tag (2 * (2 * j + b) + tag) ((2 * j + b) * P) := ⟨_, rfl, rfl⟩
  refine ⟨_, h₁, h₂, 2 * (2 * j + b) + tag, hσ _ (Or.inr (Or.inr ⟨_, _, hs, ⟨j, rfl⟩, rfl⟩)),
    h.topic, _, (2 * j + b) * P, ⟨h.pubNode, h.pubEp, hσ _ (Or.inr (Or.inl ⟨_, _, hs, rfl⟩))⟩,
    Nat.le_refl _, ?_⟩
  simp

/-! ## Each hop alone, and the chain -/

/-- Each hop behind a healthy publisher, with either link, meets a
`max_outage` of two periods, whatever its `max_latency`. -/
theorem each_hop_alone_meets_max_outage (h : Hop) {P tag b : Nat} (L : Duration) (hP : 0 < P)
    (hb : b ≤ 1) : (Requirement.maxOutage h.subNode h.subEp L (2 * P) [baseMode] none).Holds
      (h.run (healthy P tag) (upAt P b)) := by
  refine maxOutage_of_dense ?_ (h.dense L hP hb fun _ he => he)
  rintro i t (h | ⟨m, h, _⟩) <;> rcases h with h | ⟨_, _, _, h⟩ | ⟨_, _, _, _, h⟩ <;> simp_all

/-- In the chain the first hop still meets it: nothing upstream changed. -/
theorem first_hop_in_chain_meets_max_outage {P : Nat} (L : Duration) (hP : 0 < P) :
    (Requirement.maxOutage "mid" "in" L (2 * P) [baseMode] none).Holds (chain P) := by
  refine maxOutage_of_dense ?_ (first.dense L hP (Nat.zero_le 1) fun _ he => Or.inl he)
  rintro i t (h | ⟨m, h, _⟩) <;>
    rcases h with (h | ⟨_, _, _, h⟩ | ⟨_, _, _, _, h⟩) | (h | ⟨_, _, _, h⟩ | ⟨_, _, _, _, h⟩) <;>
    simp_all [first, second]

/-- `mid` forwards: it publishes exactly when it takes. -/
theorem mid_forwards (P : Nat) (t : Time) :
    (∃ m s, (chain P).Has (.pub "mid" "out" "b" m s) t) ↔ ∃ i m, (chain P).Has (.take "mid" "in" i m) t := by
  constructor
  · rintro ⟨m, s, (h | ⟨_, _, _, h⟩ | ⟨_, _, _, _, h⟩) | (h | ⟨m', t', ⟨⟨k, _, hk⟩, hup⟩, h⟩ | ⟨_, _, _, _, h⟩)⟩ <;>
      simp [first, second] at h
    obtain ⟨_, rfl⟩ := h
    exact ⟨0, 2 * k + 0, Or.inl (Or.inr (Or.inr ⟨_, _, ⟨k, rfl, hk⟩, hup, rfl⟩))⟩
  · rintro ⟨i, m, (h | ⟨_, _, _, h⟩ | ⟨m', t', ⟨k, _, hk⟩, hup, h⟩) | (h | ⟨_, _, _, h⟩ | ⟨_, _, _, _, h⟩)⟩ <;>
      simp [first, second] at h
    obtain ⟨_, rfl⟩ := h
    exact ⟨2 * k + 1, t, Or.inr (Or.inr (Or.inl ⟨_, _, ⟨⟨k, rfl, hk⟩, hup⟩, rfl⟩))⟩

/-- **The chain's end never takes anything**: the first link is up at the
even periods, the second at the odd ones. -/
theorem end_takes_nothing {P : Nat} (hP : 0 < P) (i : Nat) (m : MsgId) (t : Time) :
    ¬ (chain P).Has (.take "end" "in" i m) t := by
  rintro ((h | ⟨_, _, _, h⟩ | ⟨_, _, _, _, h⟩) | (h | ⟨_, _, _, h⟩ | ⟨m', t', ⟨_, j, hj⟩, ⟨j', hj'⟩, h⟩)) <;>
    simp [first, second] at h
  have := Nat.eq_of_mul_eq_mul_right hP (hj.symm.trans hj')
  omega

/-- The run is well-formed, so the failure is not an artefact of a run
`Obligations.Assumed` would exclude. -/
theorem chain_wellFormed (P : Nat) : (chain P).WellFormed := by
  have pubs : ∀ T (m : Nat) s t, (chain P).Published T m s t →
      s = t ∧ ∃ k, t = k * P ∧ ((T = "a" ∧ m = 2 * k) ∨ (T = "b" ∧ m = 2 * k + 1)) := by
    rintro T m s t ⟨N, E, (h | ⟨_, _, ⟨k, hm, ht⟩, h⟩ | ⟨_, _, _, _, h⟩) |
      (h | ⟨_, _, ⟨⟨k, hm, ht⟩, _⟩, h⟩ | ⟨_, _, _, _, h⟩)⟩ <;> simp [first, second] at h
    · obtain ⟨⟨_, _, rfl, rfl, rfl⟩, rfl⟩ := h
      exact ⟨rfl, k, ht, Or.inl ⟨rfl, hm⟩⟩
    · obtain ⟨⟨_, _, rfl, rfl, rfl⟩, rfl⟩ := h
      exact ⟨rfl, k, ht, Or.inr ⟨rfl, hm⟩⟩
  refine ⟨fun T₁ T₂ m s₁ s₂ t₁ t₂ h₁ h₂ => ?_, fun M M' t h _ => ?_,
    Trace.causal_of_none (fun _ _ _ _ h => ?_) (fun _ _ _ _ _ _ _ h => ?_) (fun _ _ _ _ _ _ h => ?_)⟩
  · obtain ⟨rfl, k₁, ht₁, c₁⟩ := pubs _ _ _ _ h₁
    obtain ⟨rfl, k₂, ht₂, c₂⟩ := pubs _ _ _ _ h₂
    have even : ∀ n k k' : Nat, n = 2 * k → n = 2 * k' → k = k' := by omega
    have odd : ∀ n k k' : Nat, n = 2 * k + 1 → n = 2 * k' + 1 → k = k' := by omega
    have mixed : ∀ n k k' : Nat, n = 2 * k → ¬ n = 2 * k' + 1 := by omega
    rcases c₁ with ⟨rfl, e₁⟩ | ⟨rfl, e₁⟩ <;> rcases c₂ with ⟨rfl, e₂⟩ | ⟨rfl, e₂⟩
    · obtain rfl := even _ _ _ e₁ e₂
      exact ⟨rfl, ht₁.trans ht₂.symm, ht₁.trans ht₂.symm⟩
    · exact absurd e₂ (mixed _ _ _ e₁)
    · exact absurd e₁ (mixed _ _ _ e₂)
    · obtain rfl := odd _ _ _ e₁ e₂
      exact ⟨rfl, ht₁.trans ht₂.symm, ht₁.trans ht₂.symm⟩
  all_goals rcases h with (h | ⟨_, _, _, h⟩ | ⟨_, _, _, _, h⟩) | (h | ⟨_, _, _, h⟩ | ⟨_, _, _, _, h⟩) <;> simp at h

/-- **So the end meets no `max_outage` at all**, however large the bound, the
on-time test or the discovery allowance. -/
theorem end_fails_every_max_outage {P : Nat} (hP : 0 < P) (L O : Duration) (a : Option Duration) :
    ¬ (Requirement.maxOutage "end" "in" L O [baseMode] a).Holds (chain P) := by
  intro hout
  have quiet : ∀ M t, ¬ (chain P).Has (.mode M) t := by
    rintro M t ((h | ⟨_, _, _, h⟩ | ⟨_, _, _, _, h⟩) | (h | ⟨_, _, _, h⟩ | ⟨_, _, _, _, h⟩)) <;> simp at h
  let y : Nat := O + a.getD 0 + 1
  have hgap := (hout y ⟨baseMode, []⟩ rfl
    ⟨fun M t _ => ⟨fun h => (quiet M t h).elim, fun h => by simp at h⟩, by simp, by simp⟩).1 0 0 y
    (Or.inr (Or.inl rfl)) (Nat.zero_le _) ⟨Nat.le_refl _, Or.inl rfl⟩
    (fun t _ _ ⟨m, hm, _⟩ => end_takes_nothing hP 0 m t hm)
  have hle : y ≤ O + a.getD 0 := by
    simpa [ModeTimeline.accrued, accruedFrom, expectedIn] using hgap
  exact Nat.not_succ_le_self _ hle

end RlmProofs.Compose.Silence
