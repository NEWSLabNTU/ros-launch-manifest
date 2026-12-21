import RlmProofs.Kinds

/-!
# Theorems 1 and 2: the latency of a route

composition-proofs.md, over the runs of `Trace.lean`. A route is a list of
node paths, each triggered by its input or by a timer that reads its input
from a cache, joined by hops.

* `Leg.output`: one node path. Triggered by its input, it publishes an output
  that reflects the change within `L` of the take; on a timer, within
  `P + J + L` (theorem 2).
* `route_output`: the whole route, within the sum of the legs and the hops
  (theorem 1, timers included).

**What "reflects" means.** `New` is a set of input messages: those of the
change and any later ones the reader counts as showing it. A message
reflects the change when it carries one of them (`Trace.Carries`).

**What a timer leg needs beyond the paper proof** (rlm #69):
* `KeepsNew`: once a value that reflects the change is in the cache, no value
  taken in the next `P + J + L` fails to reflect it. Without it the bound is
  wrong: `Example.stale` meets every other premise
  (`stale_meets_the_rest`) and no output ever reflects the change
  (`stale_never_reflects`). After that window it does not matter.
* `Started`: some tick comes by `P` after the take. The paper takes the first
  tick after the take to be within `P`, which a timer that starts late does
  not give.

**Loss.** `Delivered` says that what reflects the change is not lost on the
hop. `max_latency` alone bounds only the messages that are taken.
-/

namespace RlmProofs.Compose.Latency

open RlmProofs RlmProofs.Keys

/-- `m` carries one of the change's input messages. -/
def Reflects (σ : Trace) (New : MsgId → Prop) (m : MsgId) : Prop := ∃ m₀, New m₀ ∧ σ.Carries m₀ m

/-- What an activation makes from a message that reflects the change does
too. -/
theorem Reflects.madeFrom {σ : Trace} {New : MsgId → Prop} {m m' : MsgId} (h : Reflects σ New m)
    (hm : σ.MadeFrom m m') : Reflects σ New m' := by
  obtain ⟨m₀, h₀, hc⟩ := h
  exact ⟨m₀, h₀, .step hc hm⟩

/-- For `W` after the take of a value that reflects the change, every value
taken at `(N, E)` reflects it. -/
def KeepsNew (σ : Trace) (New : MsgId → Prop) (N : NodeName) (E : EndpointName) (W : Nat) : Prop :=
  ∀ i m t i' m' t', σ.Has (.take N E i m) t → Reflects σ New m →
    σ.Has (.take N E i' m') t' → t ≤ t' → t' ≤ t + W → Reflects σ New m'

/-- Within one period of the take of a value that reflects the change, the
timer has ticked. -/
def Started (σ : Trace) (New : MsgId → Prop) (N : NodeName) (P : PathName) (E : EndpointName)
    (T : Nat) : Prop :=
  ∀ i m t, σ.Has (.take N E i m) t → Reflects σ New m → ∃ k s, σ.Has (.tick N P k) s ∧ s ≤ t + T

/-- How a path is released. -/
inductive Trigger where
  /-- By a take on any of `ins`, without `sync:`. -/
  | input (ins : List EndpointName)
  /-- By a timer; it reads its input from the cache. -/
  | timer (period jitter : Nat)

/-- One node path of a route: where the change comes in and goes out. -/
structure Leg where
  node : NodeName
  path : PathName
  trigger : Trigger
  ep : EndpointName
  outs : List EndpointName
  out : EndpointName
  latency : Nat

/-- What the leg adds to the route. -/
def Leg.cost (l : Leg) : Nat :=
  match l.trigger with
  | .input _ => l.latency
  | .timer T J => T + J + l.latency

/-- The keys of 4.3 on the path, and for a timer the two premises above. -/
def Leg.Holds (σ : Trace) (New : MsgId → Prop) (l : Leg) : Prop :=
  l.out ∈ l.outs ∧ (∀ h, PathLatency σ l.node l.path l.outs l.latency h) ∧
    match l.trigger with
    | .input ins => l.ep ∈ ins ∧ InputTriggered σ l.node l.path ins
    | .timer T J => 0 < T ∧ (∃ φ, ∀ h, TimerPeriod σ l.node l.path T φ h) ∧
        (∀ h, TimerJitter σ l.node l.path J h) ∧ ReadsLatest σ l.node l.path l.ep ∧
        KeepsNew σ New l.node l.ep (T + J + l.latency) ∧ Started σ New l.node l.path l.ep T

/-- The least tick at or after `t` is before `t + T`, or is the first one. -/
theorem next_tick {T : Nat} (hT : 0 < T) (φ t : Nat) :
    ∃ k, t ≤ φ + k * T ∧ (φ + k * T < t + T ∨ k = 0) := by
  by_cases h : t ≤ φ
  · exact ⟨0, by omega, Or.inr rfl⟩
  · refine ⟨(t - φ + T - 1) / T, ?_⟩
    have h₁ := Nat.div_add_mod (t - φ + T - 1) T
    have h₂ := Nat.mod_lt (t - φ + T - 1) hT
    rw [Nat.mul_comm] at h₁
    omega

theorem timer_end {s r e t T J L : Nat} (h₁ : s ≤ t + T) (h₂ : r ≤ s + J) (h₃ : e ≤ r + L) :
    e ≤ t + (T + J + L) := by omega

theorem route_end {t t₁ t₂ e c D R : Nat} (h₁ : t₁ ≤ t + c) (h₂ : t₂ ≤ t₁ + D) (h₃ : e ≤ t₂ + R) :
    e ≤ t + (c + D + R) := by omega

/-- **Theorem 2**, for one take: a timer path that has ticked by `t + T`,
whose cache takes only values that reflect the change from `t` to the latest
read, publishes an output that reflects it by `t + T + J + L`. -/
theorem timer_output {σ : Trace} {New : MsgId → Prop} {N : NodeName} {P : PathName}
    {E O : EndpointName} {outs : List EndpointName} {T J L i t : Nat} {m : MsgId} (hT : 0 < T)
    (hper : ∃ φ, ∀ h, TimerPeriod σ N P T φ h) (hjit : ∀ h, TimerJitter σ N P J h)
    (hreads : ReadsLatest σ N P E) (hlat : ∀ h, PathLatency σ N P outs L h) (hout : O ∈ outs)
    (ht : σ.Has (.take N E i m) t)
    (hkeep : ∀ i' m' t', σ.Has (.take N E i' m') t' → t ≤ t' → t' ≤ t + (T + J + L) → Reflects σ New m')
    (hstart : ∃ k s, σ.Has (.tick N P k) s ∧ s ≤ t + T) :
    ∃ a m' t', σ.Has (.emit N P a O m') t' ∧ Reflects σ New m' ∧ t ≤ t' ∧ t' ≤ t + (T + J + L) := by
  obtain ⟨φ, hper⟩ := hper
  obtain ⟨hlast, hread⟩ := hreads
  obtain ⟨k, hkt, hnext⟩ := next_tick hT φ t
  have hsoon : φ + k * T ≤ t + T := by
    rcases hnext with h | rfl
    · exact Nat.le_of_lt h
    · obtain ⟨k', s, hs, hle⟩ := hstart
      have h₀ : φ + 0 * T ≤ φ + k' * T := by
        rw [Nat.zero_mul]
        exact Nat.le_add_right _ _
      exact Nat.le_trans h₀ ((hper 0).2 k' s hs ▸ hle)
  obtain ⟨r, hr, h₁, h₂⟩ := (hjit _).1 k _ ((hper _).1 k (Nat.le_refl _)) (Nat.le_refl _)
  obtain ⟨m', t', he, h₃, h₄⟩ := hlat _ k r hr (Nat.le_refl _) O hout
  have htr : t ≤ r := Nat.le_trans hkt h₁
  have hend : t' ≤ t + (T + J + L) := timer_end hsoon h₂ h₄
  obtain ⟨i₂, m₂, u, hu, h₅, h₆⟩ := hread k O m' t' r he hr ⟨i, m, t, ht, htr⟩
  obtain ⟨t₂, h₇, htk, hlatest⟩ := hlast k i₂ m₂ u hu
  have hv₂ : t ≤ t₂ := Nat.not_lt.mp fun hlt => hlatest i m t ht hlt (Nat.le_trans htr h₅)
  have hm₂ := hkeep i₂ m₂ t₂ htk hv₂ (Nat.le_trans h₇ (Nat.le_trans h₆ hend))
  exact ⟨k, m', t', he, hm₂.madeFrom ⟨_, _, _, _, _, _, _, _, hu, he, h₆⟩, Nat.le_trans htr h₃, hend⟩

/-- **One leg**: a value that reflects the change, taken at `t`, gives an
output that reflects it by `t` plus the leg's cost. -/
theorem Leg.output {σ : Trace} {New : MsgId → Prop} {l : Leg} (hl : l.Holds σ New) {i : Nat}
    {m : MsgId} {t : Nat} (ht : σ.Has (.take l.node l.ep i m) t) (hm : Reflects σ New m) :
    ∃ a m' t', σ.Has (.emit l.node l.path a l.out m') t' ∧ Reflects σ New m' ∧ t ≤ t' ∧
      t' ≤ t + l.cost := by
  obtain ⟨hout, hlat, htrig⟩ := hl
  unfold Leg.cost
  cases hk : l.trigger with
  | input ins =>
    rw [hk] at htrig
    obtain ⟨hin, hrel, _⟩ := htrig
    obtain ⟨a, hr, hu⟩ := hrel l.ep hin i m t ht
    obtain ⟨m', t', he, h₁, h₂⟩ := hlat _ a t hr (Nat.le_refl _) l.out hout
    exact ⟨a, m', t', he, hm.madeFrom ⟨_, _, _, _, _, _, _, _, hu, he, h₁⟩, h₁, h₂⟩
  | timer T J =>
    rw [hk] at htrig
    obtain ⟨hT, hper, hjit, hreads, hkeep, hstart⟩ := htrig
    exact timer_output hT hper hjit hreads hlat hout ht
      (fun i' m' t' ht' h₁ h₂ => hkeep i m t i' m' t' ht hm ht' h₁ h₂) (hstart i m t ht hm)

/-- What the leg `l` publishes that reflects the change is taken at the next
leg's input within `D`: it is not lost, and on time. -/
def Delivered (σ : Trace) (New : MsgId → Prop) (l l' : Leg) (D : Nat) : Prop :=
  ∀ a m t, σ.Has (.emit l.node l.path a l.out m) t → Reflects σ New m →
    ∃ i t', σ.Has (.take l'.node l'.ep i m) t' ∧ t ≤ t' ∧ t' ≤ t + D

/-- Every leg and every hop of the route holds. Each later leg comes with the
bound of the hop into it. -/
def RouteHolds (σ : Trace) (New : MsgId → Prop) : Leg → List (Nat × Leg) → Prop
  | l, [] => l.Holds σ New
  | l, (D, l') :: r => l.Holds σ New ∧ Delivered σ New l l' D ∧ RouteHolds σ New l' r

/-- The sum of the legs and the hops. -/
def routeCost : Leg → List (Nat × Leg) → Nat
  | l, [] => l.cost
  | l, (D, l') :: r => l.cost + D + routeCost l' r

/-- The leg the route ends with. -/
def lastLeg : Leg → List (Nat × Leg) → Leg
  | l, [] => l
  | _, (_, l') :: r => lastLeg l' r

/-- **Theorem 1**, with timers on the way: a change taken at the route's start
at `t` is reflected in an output of its last path within the route's cost. -/
theorem route_output {σ : Trace} {New : MsgId → Prop} {l : Leg} {r : List (Nat × Leg)}
    (h : RouteHolds σ New l r) {i : Nat} {m : MsgId} {t : Nat}
    (ht : σ.Has (.take l.node l.ep i m) t) (hm : Reflects σ New m) :
    ∃ a m' t', σ.Has (.emit (lastLeg l r).node (lastLeg l r).path a (lastLeg l r).out m') t' ∧
      Reflects σ New m' ∧ t ≤ t' ∧ t' ≤ t + routeCost l r := by
  induction r generalizing l i m t with
  | nil => exact Leg.output h ht hm
  | cons p r ih =>
    obtain ⟨D, l'⟩ := p
    obtain ⟨hl, hd, hr⟩ := h
    obtain ⟨a, m₁, t₁, he, hm₁, h₁, h₂⟩ := Leg.output hl ht hm
    obtain ⟨i₂, t₂, ht₂, h₃, h₄⟩ := hd a m₁ t₁ he hm₁
    obtain ⟨a', m', t', he', hm', h₅, h₆⟩ := ih hr ht₂ hm₁
    exact ⟨a', m', t', he', hm', Nat.le_trans h₁ (Nat.le_trans h₃ h₅), route_end h₂ h₄ h₆⟩

/-- On a route of input-triggered paths no message but the change's own is
needed: the output is made from `m` itself. -/
theorem route_output_carries {σ : Trace} {l : Leg} {r : List (Nat × Leg)} {m : MsgId}
    (h : RouteHolds σ (· = m) l r) {i : Nat} {t : Nat} (ht : σ.Has (.take l.node l.ep i m) t) :
    ∃ a m' t', σ.Has (.emit (lastLeg l r).node (lastLeg l r).path a (lastLeg l r).out m') t' ∧
      σ.Carries m m' ∧ t ≤ t' ∧ t' ≤ t + routeCost l r := by
  obtain ⟨a, m', t', he, ⟨m₀, rfl, hc⟩, h₁, h₂⟩ := route_output h ht ⟨m, rfl, .refl⟩
  exact ⟨a, m', t', he, hc, h₁, h₂⟩

/-! ## Why `KeepsNew` is needed -/

namespace Example

/-- A timer path that reads a cache two branches feed. The fast branch
brings message 1, made from the change, at 1. The slow one brings message 2,
made from an older input, at 2. The timer ticks at 10, 20, ... and publishes
message `k + 3` at once, from what it finds: message 2, every time. -/
def stale : Trace := fun e =>
  e = ⟨.pub "fast" "out" "c" 1 1, 1⟩ ∨ e = ⟨.take "loop" "in" 0 1, 1⟩ ∨
  e = ⟨.pub "slow" "out" "c" 2 0, 2⟩ ∨ e = ⟨.take "loop" "in" 0 2, 2⟩ ∨
  ∃ k : Nat, e = ⟨.tick "loop" "p" k, 10 + k * 10⟩ ∨ e = ⟨.release "loop" "p" k, 10 + k * 10⟩ ∨
    e = ⟨.read "loop" "p" k "in" 0 2, 10 + k * 10⟩ ∨
    e = ⟨.emit "loop" "p" k "out" (k + 3), 10 + k * 10⟩ ∨
    e = ⟨.pub "loop" "out" "d" (k + 3) (10 + k * 10), 10 + k * 10⟩

theorem stale_tick {N P k t} : stale.Has (.tick N P k) t ↔ N = "loop" ∧ P = "p" ∧ t = 10 + k * 10 := by
  simp [Trace.Has, stale, and_assoc]

theorem stale_release {N P a t} :
    stale.Has (.release N P a) t ↔ N = "loop" ∧ P = "p" ∧ t = 10 + a * 10 := by
  simp [Trace.Has, stale, and_assoc]

theorem stale_read {N P a E i m t} : stale.Has (.read N P a E i m) t ↔
    N = "loop" ∧ P = "p" ∧ E = "in" ∧ i = 0 ∧ m = 2 ∧ t = 10 + a * 10 := by
  simp only [Trace.Has, stale, TimedEvent.mk.injEq, reduceCtorEq, false_and, false_or, or_false,
    Event.read.injEq]
  exact ⟨fun ⟨k, ⟨h₁, h₂, h₃, h₄, h₅, h₆⟩, h₇⟩ => ⟨h₁, h₂, h₄, h₅, h₆, h₃ ▸ h₇⟩,
    fun ⟨h₁, h₂, h₄, h₅, h₆, h₇⟩ => ⟨a, ⟨h₁, h₂, rfl, h₄, h₅, h₆⟩, h₇⟩⟩

theorem stale_emit {N P a E m t} : stale.Has (.emit N P a E m) t ↔
    N = "loop" ∧ P = "p" ∧ E = "out" ∧ m = a + 3 ∧ t = 10 + a * 10 := by
  simp only [Trace.Has, stale, TimedEvent.mk.injEq, reduceCtorEq, false_and, false_or, or_false,
    Event.emit.injEq]
  exact ⟨fun ⟨k, ⟨h₁, h₂, h₃, h₄, h₅⟩, h₇⟩ => ⟨h₁, h₂, h₄, h₃ ▸ h₅, h₃ ▸ h₇⟩,
    fun ⟨h₁, h₂, h₄, h₅, h₇⟩ => ⟨a, ⟨h₁, h₂, rfl, h₄, h₅⟩, h₇⟩⟩

theorem stale_take {N E i m t} : stale.Has (.take N E i m) t ↔
    N = "loop" ∧ E = "in" ∧ i = 0 ∧ (m = 1 ∧ t = 1 ∨ m = 2 ∧ t = 2) := by
  simp only [Trace.Has, stale, TimedEvent.mk.injEq, reduceCtorEq, false_and, false_or, or_false,
    Event.take.injEq, exists_false]
  constructor
  · rintro (⟨⟨h₁, h₂, h₃, h₄⟩, h₅⟩ | ⟨⟨h₁, h₂, h₃, h₄⟩, h₅⟩)
    · exact ⟨h₁, h₂, h₃, Or.inl ⟨h₄, h₅⟩⟩
    · exact ⟨h₁, h₂, h₃, Or.inr ⟨h₄, h₅⟩⟩
  · rintro ⟨h₁, h₂, h₃, ⟨h₄, h₅⟩ | ⟨h₄, h₅⟩⟩
    · exact Or.inl ⟨⟨h₁, h₂, h₃, h₄⟩, h₅⟩
    · exact Or.inr ⟨⟨h₁, h₂, h₃, h₄⟩, h₅⟩

/-- **It meets every premise of a timer leg but `KeepsNew`**: a period of 10,
no jitter and no latency. -/
theorem stale_meets_the_rest :
    (∀ h, PathLatency stale "loop" "p" ["out"] 0 h) ∧
    (∃ φ, ∀ h, TimerPeriod stale "loop" "p" 10 φ h) ∧ (∀ h, TimerJitter stale "loop" "p" 0 h) ∧
    ReadsLatest stale "loop" "p" "in" ∧ Started stale (· = 1) "loop" "p" "in" 10 ∧
    stale.Has (.take "loop" "in" 0 1) 1 := by
  refine ⟨fun h a r hr _ E hE => ?_, ⟨10, fun h => ⟨fun k _ => stale_tick.mpr ⟨rfl, rfl, rfl⟩,
    fun k t ht => (stale_tick.mp ht).2.2⟩⟩, fun h => ⟨fun k t ht _ => ?_, fun k r hr => ?_⟩,
    ⟨fun a i m t hr => ?_, fun a O m t r he hr _ => ?_⟩, fun i m t ht _ => ?_,
    stale_take.mpr ⟨rfl, rfl, rfl, Or.inl ⟨rfl, rfl⟩⟩⟩
  · obtain rfl := List.mem_singleton.mp hE
    exact ⟨a + 3, r, stale_emit.mpr ⟨rfl, rfl, rfl, rfl, (stale_release.mp hr).2.2⟩, Nat.le_refl _,
      Nat.le_refl _⟩
  · exact ⟨t, stale_release.mpr (stale_tick.mp ht), Nat.le_refl _, Nat.le_refl _⟩
  · exact ⟨r, stale_tick.mpr (stale_release.mp hr), Nat.le_refl _, Nat.le_refl _⟩
  · obtain ⟨_, _, _, rfl, rfl, rfl⟩ := stale_read.mp hr
    refine ⟨2, ?_, stale_take.mpr ⟨rfl, rfl, rfl, Or.inr ⟨rfl, rfl⟩⟩, fun i' m' t' ht' hlt => ?_⟩
    · show 2 ≤ 10 + a * 10
      omega
    · obtain ⟨_, _, _, ⟨_, rfl⟩ | ⟨_, rfl⟩⟩ := stale_take.mp ht'
      · exact absurd hlt (by decide)
      · exact absurd hlt (by decide)
  · obtain ⟨_, _, _, _, rfl⟩ := stale_emit.mp he
    obtain ⟨_, _, rfl⟩ := stale_release.mp hr
    exact ⟨0, 2, _, stale_read.mpr ⟨rfl, rfl, rfl, rfl, rfl, rfl⟩, Nat.le_refl _, Nat.le_refl _⟩
  · refine ⟨0, 10, stale_tick.mpr ⟨rfl, rfl, rfl⟩, ?_⟩
    obtain ⟨_, _, _, ⟨_, rfl⟩ | ⟨_, rfl⟩⟩ := stale_take.mp ht <;> decide

/-- No output ever reflects the change. -/
theorem stale_never_reflects (a : Nat) (m : MsgId) (t : Time)
    (he : stale.Has (.emit "loop" "p" a "out" m) t) : ¬ Reflects stale (· = 1) m := by
  have made : ∀ m₁ m₂ : MsgId, stale.MadeFrom m₁ m₂ → m₁ = 2 ∧ ∃ k : Nat, m₂ = k + 3 := by
    rintro m₁ m₂ ⟨N, P, a, E, i, E', t, t', hr, he, _⟩
    exact ⟨(stale_read.mp hr).2.2.2.2.1, a, (stale_emit.mp he).2.2.2.1⟩
  have noTwo : ¬ stale.Carries 1 2 := by
    intro h
    cases h with
    | step _ hs =>
      obtain ⟨_, k, hk⟩ := made _ _ hs
      have : (2 : Nat) = k + 3 := hk
      omega
  have hmk : m = a + 3 := (stale_emit.mp he).2.2.2.1
  rintro ⟨m₀, rfl, hc⟩
  cases hc with
  | refl =>
    have : (1 : Nat) = a + 3 := hmk
    omega
  | step hc' hs =>
    obtain ⟨rfl, _⟩ := made _ _ hs
    exact noTwo hc'

/-- So the bound of theorem 2 fails on it, however long one waits. -/
theorem stale_breaks_every_bound (W : Nat) :
    ¬ ∃ a m t, stale.Has (.emit "loop" "p" a "out" m) t ∧ Reflects stale (· = 1) m ∧ t ≤ 1 + W :=
  fun ⟨a, m, t, he, hm, _⟩ => stale_never_reflects a m t he hm

theorem stale_wellFormed : stale.WellFormed := by
  have pubs : ∀ {N E T m s t}, stale.Has (.pub N E T m s) t →
      (N = "fast" ∧ m = 1 ∧ T = "c" ∧ s = 1 ∧ t = 1) ∨ (N = "slow" ∧ m = 2 ∧ T = "c" ∧ s = 0 ∧ t = 2) ∨
        ∃ k : Nat, m = k + 3 ∧ T = "d" ∧ s = 10 + k * 10 ∧ t = 10 + k * 10 := by
    intro N E T m s t h
    simp only [Trace.Has, stale, TimedEvent.mk.injEq, reduceCtorEq, false_and, false_or,
      Event.pub.injEq] at h
    rcases h with ⟨⟨h₁, _, h₃, h₄, h₅⟩, h₆⟩ | ⟨⟨h₁, _, h₃, h₄, h₅⟩, h₆⟩ | ⟨k, ⟨_, _, h₃, h₄, h₅⟩, h₆⟩
    · exact Or.inl ⟨h₁, h₄, h₃, h₅, h₆⟩
    · exact Or.inr (Or.inl ⟨h₁, h₄, h₃, h₅, h₆⟩)
    · exact Or.inr (Or.inr ⟨k, h₄, h₃, h₅, h₆⟩)
  have ne : ∀ k : Nat, (1 : Nat) ≠ k + 3 ∧ (2 : Nat) ≠ k + 3 := by omega
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩
  · rintro T₁ T₂ m s₁ s₂ t₁ t₂ ⟨N₁, E₁, h₁⟩ ⟨N₂, E₂, h₂⟩
    rcases pubs h₁ with ⟨_, rfl, rfl, rfl, rfl⟩ | ⟨_, rfl, rfl, rfl, rfl⟩ | ⟨k, rfl, rfl, rfl, rfl⟩ <;>
      rcases pubs h₂ with ⟨_, e, rfl, rfl, rfl⟩ | ⟨_, e, rfl, rfl, rfl⟩ | ⟨k', e, rfl, rfl, rfl⟩
    · exact ⟨rfl, rfl, rfl⟩
    · exact absurd e (by decide)
    · exact absurd e (ne k').1
    · exact absurd e (by decide)
    · exact ⟨rfl, rfl, rfl⟩
    · exact absurd e (ne k').2
    · exact absurd e.symm (ne k).1
    · exact absurd e.symm (ne k).2
    · obtain rfl : k = k' := Nat.add_right_cancel e
      exact ⟨rfl, rfl, rfl⟩
  · intro M M' t h
    simp [Trace.Has, stale] at h
  · intro N P a t₁ t₂ h₁ h₂
    exact (stale_release.mp h₁).2.2.trans (stale_release.mp h₂).2.2.symm
  · intro N P a E i m t h
    obtain ⟨rfl, rfl, rfl, rfl, rfl, rfl⟩ := stale_read.mp h
    refine ⟨⟨_, Nat.le_refl _, stale_release.mpr ⟨rfl, rfl, rfl⟩⟩, 2, ?_,
      stale_take.mpr ⟨rfl, rfl, rfl, Or.inr ⟨rfl, rfl⟩⟩⟩
    show 2 ≤ 10 + a * 10
    omega
  · intro N P a E m t h
    obtain ⟨rfl, rfl, rfl, rfl, rfl⟩ := stale_emit.mp h
    refine ⟨⟨_, Nat.le_refl _, stale_release.mpr ⟨rfl, rfl, rfl⟩⟩, "d", 10 + a * 10, ?_⟩
    exact Or.inr (Or.inr (Or.inr (Or.inr ⟨a, Or.inr (Or.inr (Or.inr (Or.inr rfl)))⟩)))
  · intro N₁ P₁ a₁ E₁ N₂ P₂ a₂ E₂ m t₁ t₂ h₁ h₂
    obtain ⟨rfl, rfl, _, e₁, _⟩ := stale_emit.mp h₁
    obtain ⟨rfl, rfl, _, e₂, _⟩ := stale_emit.mp h₂
    exact ⟨rfl, rfl, Nat.add_right_cancel (e₁.symm.trans e₂)⟩

end Example

end RlmProofs.Compose.Latency
