import RlmProofs.Finite

/-!
# Node paths: activations, timers and what a path reads

A path's activation is released, uses messages its node took, and publishes
(`release`, `read` and `emit` of `Trace.lean`). The keys here are the ones a
chain is composed from (composition-proofs.md theorems 1 to 3):

* `PathLatency`: a node path's `max_latency`, release to publish;
* `TimerPeriod` and `TimerJitter`: the nominal ticks (Design) and how late a
  tick is released (Fact), kept apart because they come from different files;
* `InputTriggered`: a take on a trigger input releases one activation, which
  uses that message;
* `ReadsLatest`: a `reads:` subscription, used as a cache of its last take.

Not here: a `sync:` path (its activation is released by the take that
completes a set), `in_mode`, and activations a node decides to end without
publishing, which 4.3 does not allow for (`PathLatency` counts them as
breaches, as its wording does; open in #69).
-/

namespace RlmProofs.Keys

open Trace

/-- `paths.<p>.max_latency` on a node path (4.3), judged up to `h`: each
activation publishes on each of the path's outputs within `L` of its
release. -/
def PathLatency (σ : Trace) (N : NodeName) (P : PathName) (outs : List EndpointName) (L : Duration)
    (h : Time) : Prop :=
  ∀ a r, σ.Has (.release N P a) r → r + L ≤ h →
    ∀ E ∈ outs, ∃ m t, σ.Has (.emit N P a E m) t ∧ r ≤ t ∧ t ≤ r + L

/-- `trigger.timer.period` (a Design), with phase `φ`, up to `h`: tick `k`
is at `φ + k * T`, and there is no other. -/
def TimerPeriod (σ : Trace) (N : NodeName) (P : PathName) (T : Duration) (φ h : Time) : Prop :=
  (∀ k, φ + k * T ≤ h → σ.Has (.tick N P k) (φ + k * T)) ∧
  ∀ k t, σ.Has (.tick N P k) t → t = φ + k * T

/-- A timer's release jitter (`measured.timers`, a Fact), up to `h`: tick `k`
releases activation `k`, at most `J` later, and nothing else releases the
path. -/
def TimerJitter (σ : Trace) (N : NodeName) (P : PathName) (J : Duration) (h : Time) : Prop :=
  (∀ k t, σ.Has (.tick N P k) t → t + J ≤ h → ∃ r, σ.Has (.release N P k) r ∧ t ≤ r ∧ r ≤ t + J) ∧
  ∀ k r, σ.Has (.release N P k) r → ∃ t, σ.Has (.tick N P k) t ∧ t ≤ r ∧ r ≤ t + J

/-- `trigger.input` without `sync:` (a Design): each take on a trigger input
releases an activation that uses the message, at that instant; each
activation comes from such a take; and it uses one trigger message, so there
are as many activations as takes. -/
def InputTriggered (σ : Trace) (N : NodeName) (P : PathName) (ins : List EndpointName) : Prop :=
  (∀ E ∈ ins, ∀ i m t, σ.Has (.take N E i m) t →
    ∃ a, σ.Has (.release N P a) t ∧ σ.Has (.read N P a E i m) t) ∧
  (∀ a t, σ.Has (.release N P a) t →
    ∃ E ∈ ins, ∃ i m, σ.Has (.take N E i m) t ∧ σ.Has (.read N P a E i m) t) ∧
  ∀ a, ∀ E₁ ∈ ins, ∀ E₂ ∈ ins, ∀ i₁ i₂ m₁ m₂ t₁ t₂, σ.Has (.read N P a E₁ i₁ m₁) t₁ →
    σ.Has (.read N P a E₂ i₂ m₂) t₂ → E₁ = E₂ ∧ i₁ = i₂ ∧ m₁ = m₂

/-- `paths.reads` on a sampled subscription `E` (a Fact): what the path reads
there is the last message taken; and an activation released once there is one
has read it by the time it publishes. -/
def ReadsLatest (σ : Trace) (N : NodeName) (P : PathName) (E : EndpointName) : Prop :=
  (∀ a i m t, σ.Has (.read N P a E i m) t → ∃ t₀, t₀ ≤ t ∧ σ.Has (.take N E i m) t₀ ∧
    ∀ i' m' t', σ.Has (.take N E i' m') t' → t₀ < t' → ¬ t' ≤ t) ∧
  ∀ a O m t r, σ.Has (.emit N P a O m) t → σ.Has (.release N P a) r →
    (∃ i' m' t', σ.Has (.take N E i' m') t' ∧ t' ≤ r) →
    ∃ i' m' t', σ.Has (.read N P a E i' m') t' ∧ r ≤ t' ∧ t' ≤ t

/-! ## The events of one path -/

def ticks (ft : FTrace) (N : NodeName) (P : PathName) : List (Nat × Time) :=
  ft.events.filterMap fun te => match te.ev with
    | .tick N' P' k => if N' == N && P' == P then some (k, te.t) else none
    | _ => none

def releases (ft : FTrace) (N : NodeName) (P : PathName) : List (Nat × Time) :=
  ft.events.filterMap fun te => match te.ev with
    | .release N' P' a => if N' == N && P' == P then some (a, te.t) else none
    | _ => none

def reads (ft : FTrace) (N : NodeName) (P : PathName) :
    List (Nat × EndpointName × Nat × MsgId × Time) :=
  ft.events.filterMap fun te => match te.ev with
    | .read N' P' a E i m => if N' == N && P' == P then some (a, E, i, m, te.t) else none
    | _ => none

def emits (ft : FTrace) (N : NodeName) (P : PathName) : List (Nat × EndpointName × MsgId × Time) :=
  ft.events.filterMap fun te => match te.ev with
    | .emit N' P' a E m => if N' == N && P' == P then some (a, E, m, te.t) else none
    | _ => none

def takesOf (ft : FTrace) (N : NodeName) : List (EndpointName × Nat × MsgId × Time) :=
  ft.events.filterMap fun te => match te.ev with
    | .take N' E i m => if N' == N then some (E, i, m, te.t) else none
    | _ => none

theorem mem_ticks (ft : FTrace) (N : NodeName) (P : PathName) (k : Nat) (t : Time) :
    (k, t) ∈ ticks ft N P ↔ ft.toTrace.Has (.tick N P k) t := by
  simp only [ticks, List.mem_filterMap, Trace.Has, FTrace.toTrace]
  constructor
  · rintro ⟨⟨ev, t'⟩, hmem, h⟩
    cases ev <;> simp at h
    obtain ⟨⟨rfl, rfl⟩, rfl, rfl⟩ := h
    exact hmem
  · intro hmem
    exact ⟨_, hmem, by simp⟩

theorem mem_releases (ft : FTrace) (N : NodeName) (P : PathName) (a : Nat) (t : Time) :
    (a, t) ∈ releases ft N P ↔ ft.toTrace.Has (.release N P a) t := by
  simp only [releases, List.mem_filterMap, Trace.Has, FTrace.toTrace]
  constructor
  · rintro ⟨⟨ev, t'⟩, hmem, h⟩
    cases ev <;> simp at h
    obtain ⟨⟨rfl, rfl⟩, rfl, rfl⟩ := h
    exact hmem
  · intro hmem
    exact ⟨_, hmem, by simp⟩

theorem mem_reads (ft : FTrace) (N : NodeName) (P : PathName) (a : Nat) (E : EndpointName) (i : Nat)
    (m : MsgId) (t : Time) :
    (a, E, i, m, t) ∈ reads ft N P ↔ ft.toTrace.Has (.read N P a E i m) t := by
  simp only [reads, List.mem_filterMap, Trace.Has, FTrace.toTrace]
  constructor
  · rintro ⟨⟨ev, t'⟩, hmem, h⟩
    cases ev <;> simp at h
    obtain ⟨⟨rfl, rfl⟩, rfl, rfl, rfl, rfl, rfl⟩ := h
    exact hmem
  · intro hmem
    exact ⟨_, hmem, by simp⟩

theorem mem_emits (ft : FTrace) (N : NodeName) (P : PathName) (a : Nat) (E : EndpointName)
    (m : MsgId) (t : Time) :
    (a, E, m, t) ∈ emits ft N P ↔ ft.toTrace.Has (.emit N P a E m) t := by
  simp only [emits, List.mem_filterMap, Trace.Has, FTrace.toTrace]
  constructor
  · rintro ⟨⟨ev, t'⟩, hmem, h⟩
    cases ev <;> simp at h
    obtain ⟨⟨rfl, rfl⟩, rfl, rfl, rfl, rfl⟩ := h
    exact hmem
  · intro hmem
    exact ⟨_, hmem, by simp⟩

theorem mem_takesOf (ft : FTrace) (N : NodeName) (E : EndpointName) (i : Nat) (m : MsgId) (t : Time) :
    (E, i, m, t) ∈ takesOf ft N ↔ ft.toTrace.Has (.take N E i m) t := by
  simp only [takesOf, List.mem_filterMap, Trace.Has, FTrace.toTrace]
  constructor
  · rintro ⟨⟨ev, t'⟩, hmem, h⟩
    cases ev <;> simp at h
    obtain ⟨rfl, rfl, rfl, rfl, rfl⟩ := h
    exact hmem
  · intro hmem
    exact ⟨_, hmem, by simp⟩

/-! ## Checkers -/

def pathLatencyB (ft : FTrace) (N : NodeName) (P : PathName) (outs : List EndpointName)
    (L : Duration) (h : Time) : Bool :=
  (releases ft N P).all fun (a, r) => !decide (r + L ≤ h) || outs.all fun E =>
    (emits ft N P).any fun (a', E', _, t) => a' == a && E' == E && decide (r ≤ t) && decide (t ≤ r + L)

/-- Tick `k` is at `φ + k * T ≤ h` only for `k ≤ h / T`, so those are the
only ones to look for. -/
def timerPeriodB (ft : FTrace) (N : NodeName) (P : PathName) (T : Duration) (φ h : Time) : Bool :=
  ((List.range (h / T + 1)).all fun k =>
    !decide (φ + k * T ≤ h) || decide ((k, φ + k * T) ∈ ticks ft N P)) &&
  (ticks ft N P).all fun (k, t) => decide (t = φ + k * T)

def timerJitterB (ft : FTrace) (N : NodeName) (P : PathName) (J : Duration) (h : Time) : Bool :=
  ((ticks ft N P).all fun (k, t) => !decide (t + J ≤ h) ||
    (releases ft N P).any fun (a, r) => a == k && decide (t ≤ r) && decide (r ≤ t + J)) &&
  (releases ft N P).all fun (a, r) =>
    (ticks ft N P).any fun (k, t) => k == a && decide (t ≤ r) && decide (r ≤ t + J)

def inputTriggeredB (ft : FTrace) (N : NodeName) (P : PathName) (ins : List EndpointName) : Bool :=
  ((takesOf ft N).all fun (E, i, m, t) => !decide (E ∈ ins) ||
    (releases ft N P).any fun (a, r) => r == t && decide ((a, E, i, m, t) ∈ reads ft N P)) &&
  ((releases ft N P).all fun (a, t) => (takesOf ft N).any fun (E, i, m, t') =>
    decide (E ∈ ins) && t' == t && decide ((a, E, i, m, t) ∈ reads ft N P)) &&
  (reads ft N P).all fun (a₁, E₁, i₁, m₁, _) => (reads ft N P).all fun (a₂, E₂, i₂, m₂, _) =>
    !(a₁ == a₂ && decide (E₁ ∈ ins) && decide (E₂ ∈ ins)) || (E₁ == E₂ && i₁ == i₂ && m₁ == m₂)

def readsLatestB (ft : FTrace) (N : NodeName) (P : PathName) (E : EndpointName) : Bool :=
  ((reads ft N P).all fun (_, E', i, m, t) => !(E' == E) ||
    (takesOf ft N).any fun (E₀, i₀, m₀, t₀) => E₀ == E && i₀ == i && m₀ == m && decide (t₀ ≤ t) &&
      (takesOf ft N).all fun (E₁, _, _, t₁) => !(E₁ == E && decide (t₀ < t₁)) || !decide (t₁ ≤ t)) &&
  (emits ft N P).all fun (a, _, _, t) => (releases ft N P).all fun (a', r) =>
    !(a' == a && (takesOf ft N).any fun (E₁, _, _, t₁) => E₁ == E && decide (t₁ ≤ r)) ||
      (reads ft N P).any fun (a₂, E₂, _, _, t₂) => a₂ == a && E₂ == E && decide (r ≤ t₂) && decide (t₂ ≤ t)

theorem pathLatencyB_iff (ft : FTrace) (N : NodeName) (P : PathName) (outs : List EndpointName)
    (L : Duration) (h : Time) :
    pathLatencyB ft N P outs L h = true ↔ PathLatency ft.toTrace N P outs L h := by
  simp only [pathLatencyB, PathLatency, List.all_eq_true, List.any_eq_true, Prod.forall, Prod.exists,
    Bool.or_eq_true, Bool.not_eq_true', Bool.and_eq_true, decide_eq_true_eq, decide_eq_false_iff_not,
    beq_iff_eq, mem_releases, mem_emits]
  constructor
  · intro H a r hr hh E hE
    rcases H a r hr with e | e
    · exact absurd hh e
    · obtain ⟨_, _, m, t, he, ⟨⟨rfl, rfl⟩, h₁⟩, h₂⟩ := e E hE
      exact ⟨m, t, he, h₁, h₂⟩
  · intro H a r hr
    by_cases hh : r + L ≤ h
    · refine Or.inr fun E hE => ?_
      obtain ⟨m, t, he, h₁, h₂⟩ := H a r hr hh E hE
      exact ⟨a, E, m, t, he, ⟨⟨rfl, rfl⟩, h₁⟩, h₂⟩
    · exact Or.inl hh

theorem timerPeriodB_iff (ft : FTrace) (N : NodeName) (P : PathName) (T : Duration) (hT : 0 < T)
    (φ h : Time) : timerPeriodB ft N P T φ h = true ↔ TimerPeriod ft.toTrace N P T φ h := by
  simp only [timerPeriodB, TimerPeriod, Bool.and_eq_true, List.all_eq_true, List.mem_range,
    Prod.forall, Bool.or_eq_true, Bool.not_eq_true', decide_eq_true_eq, decide_eq_false_iff_not,
    mem_ticks]
  refine and_congr ⟨fun H k hk => ?_, fun H k _ => ?_⟩ Iff.rfl
  · have : k ≤ h / T := (Nat.le_div_iff_mul_le hT).mpr (Nat.le_trans (Nat.le_add_left _ _) hk)
    exact (H k (Nat.lt_succ_of_le this)).resolve_left fun e => e hk
  · by_cases hk : φ + k * T ≤ h
    · exact Or.inr (H k hk)
    · exact Or.inl hk

theorem timerJitterB_iff (ft : FTrace) (N : NodeName) (P : PathName) (J : Duration) (h : Time) :
    timerJitterB ft N P J h = true ↔ TimerJitter ft.toTrace N P J h := by
  simp only [timerJitterB, TimerJitter, Bool.and_eq_true, List.all_eq_true, List.any_eq_true,
    Prod.forall, Prod.exists, Bool.or_eq_true, Bool.not_eq_true', decide_eq_true_eq,
    decide_eq_false_iff_not, beq_iff_eq, mem_ticks, mem_releases]
  refine and_congr ⟨fun H k t ht hh => ?_, fun H k t ht => ?_⟩ ⟨fun H k r hr => ?_, fun H k r hr => ?_⟩
  · obtain ⟨_, r, hr, ⟨rfl, h₁⟩, h₂⟩ := (H k t ht).resolve_left fun e => e hh
    exact ⟨r, hr, h₁, h₂⟩
  · by_cases hh : t + J ≤ h
    · obtain ⟨r, hr, h₁, h₂⟩ := H k t ht hh
      exact Or.inr ⟨k, r, hr, ⟨rfl, h₁⟩, h₂⟩
    · exact Or.inl hh
  · obtain ⟨_, t, ht, ⟨rfl, h₁⟩, h₂⟩ := H k r hr
    exact ⟨t, ht, h₁, h₂⟩
  · obtain ⟨t, ht, h₁, h₂⟩ := H k r hr
    exact ⟨k, t, ht, ⟨rfl, h₁⟩, h₂⟩

theorem inputTriggeredB_iff (ft : FTrace) (N : NodeName) (P : PathName) (ins : List EndpointName) :
    inputTriggeredB ft N P ins = true ↔ InputTriggered ft.toTrace N P ins := by
  simp only [inputTriggeredB, InputTriggered, Bool.and_eq_true, List.all_eq_true, List.any_eq_true,
    Prod.forall, Prod.exists, Bool.or_eq_true, Bool.not_eq_true', decide_eq_true_eq,
    decide_eq_false_iff_not, beq_iff_eq, mem_takesOf, mem_releases, mem_reads, and_assoc]
  refine and_congr ⟨fun H E hE i m t ht => ?_, fun H E i m t ht => ?_⟩
    (and_congr ⟨fun H a t hr => ?_, fun H a t hr => ?_⟩
      ⟨fun H a E₁ h₁ E₂ h₂ i₁ i₂ m₁ m₂ t₁ t₂ hr₁ hr₂ => ?_, fun H a₁ E₁ i₁ m₁ t₁ hr₁ a₂ E₂ i₂ m₂ t₂ hr₂ => ?_⟩)
  · obtain ⟨a, _, hr, rfl, hu⟩ := (H E i m t ht).resolve_left fun e => e hE
    exact ⟨a, hr, hu⟩
  · by_cases hE : E ∈ ins
    · obtain ⟨a, hr, hu⟩ := H E hE i m t ht
      exact Or.inr ⟨a, t, hr, rfl, hu⟩
    · exact Or.inl hE
  · obtain ⟨E, i, m, _, ht, hE, rfl, hu⟩ := H a t hr
    exact ⟨E, hE, i, m, ht, hu⟩
  · obtain ⟨E, hE, i, m, ht, hu⟩ := H a t hr
    exact ⟨E, i, m, t, ht, hE, rfl, hu⟩
  · have := H a E₁ i₁ m₁ t₁ hr₁ a E₂ i₂ m₂ t₂ hr₂
    simpa [h₁, h₂] using this
  · by_cases hc : a₁ = a₂ ∧ E₁ ∈ ins ∧ E₂ ∈ ins
    · obtain ⟨rfl, h₁, h₂⟩ := hc
      exact Or.inr (H a₁ E₁ h₁ E₂ h₂ i₁ i₂ m₁ m₂ t₁ t₂ hr₁ hr₂)
    · refine Or.inl ?_
      simp only [← Bool.not_eq_true, Bool.and_eq_true, beq_iff_eq, decide_eq_true_eq, and_assoc]
      exact hc

theorem readsLatestB_iff (ft : FTrace) (N : NodeName) (P : PathName) (E : EndpointName) :
    readsLatestB ft N P E = true ↔ ReadsLatest ft.toTrace N P E := by
  simp only [readsLatestB, ReadsLatest, Bool.and_eq_true, List.all_eq_true, List.any_eq_true,
    Prod.forall, Prod.exists, Bool.or_eq_true, ← Bool.not_eq_true, Bool.not_eq_eq_eq_not,
    Bool.not_true, decide_eq_true_eq, beq_iff_eq, mem_takesOf, mem_releases, mem_reads, mem_emits,
    and_assoc]
  refine and_congr ⟨fun H a i m t hr => ?_, fun H a E' i m t hr => ?_⟩
    ⟨fun H a O m t r he hrel => ?_, fun H a O m t he a' r hrel => ?_⟩
  · obtain ⟨_, _, _, t₀, ht, rfl, rfl, rfl, hle, hall⟩ := (H a E i m t hr).resolve_left (by simp)
    refine ⟨t₀, hle, ht, fun i' m' t' ht' hlt => ?_⟩
    rcases hall _ i' m' t' ht' with e | e
    · exact absurd ⟨rfl, hlt⟩ e
    · exact e
  · by_cases hE : E' = E
    · subst hE
      obtain ⟨t₀, hle, ht, hall⟩ := H a i m t hr
      refine Or.inr ⟨_, i, m, t₀, ht, rfl, rfl, rfl, hle, fun E₁ i' m' t' ht' => ?_⟩
      by_cases hc : E₁ = E' ∧ t₀ < t'
      · obtain ⟨rfl, hlt⟩ := hc
        exact Or.inr (hall i' m' t' ht' hlt)
      · exact Or.inl hc
    · exact Or.inl hE
  · rintro ⟨i', m', t', ht', hle⟩
    obtain ⟨_, _, i₂, m₂, t₂, hr₂, rfl, rfl, h₁, h₂⟩ :=
      (H a O m t he a r hrel).resolve_left fun e => e ⟨rfl, E, i', m', t', ht', rfl, hle⟩
    exact ⟨i₂, m₂, t₂, hr₂, h₁, h₂⟩
  · by_cases hc : a' = a ∧ ∃ E₁ i₁ m₁ t₁, ft.toTrace.Has (.take N E₁ i₁ m₁) t₁ ∧ E₁ = E ∧ t₁ ≤ r
    · obtain ⟨rfl, _, i₁, m₁, t₁, ht₁, rfl, hle⟩ := hc
      obtain ⟨i₂, m₂, t₂, hr₂, h₁, h₂⟩ := H a' O m t r he hrel ⟨i₁, m₁, t₁, ht₁, hle⟩
      exact Or.inr ⟨a', _, i₂, m₂, t₂, hr₂, rfl, rfl, h₁, h₂⟩
    · exact Or.inl hc

end RlmProofs.Keys
