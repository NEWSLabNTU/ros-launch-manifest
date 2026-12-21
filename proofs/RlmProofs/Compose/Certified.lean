import RlmProofs.Compose.Order
import RlmProofs.Check.Chain

/-!
# What a passing chain check says about a run

`route_output` bounds a route by the sum of its legs and hops; the checks of
`Check/Chain.lean` test a claimed total. Joined here: when the check passes,
a change taken at the route's start shows in an output of its last path
within the claim, in every run that meets the premises.

The premises are kept apart, so that a result can name each one it rests on:

| Premise | Says | Stated by a key? |
| --- | --- | --- |
| `RouteKeys` | each path and timer behaves as its keys say | yes |
| `HopsDeliver` | what reflects the change is not lost, and arrives in time | the time only |
| `TimersStarted` | each timer ticks within a period of the change | no |
| `NoOtherWriter` | nothing off the route has a part in what reaches a cache | the publishers only |
| `OrderKept` | no path or hop on the way to a cache swaps two messages | no |

The last two are apart because a user repairs them differently. Both ask nothing of a route without timers, nor of the part of a
route after its last timer.

Not here: chains whose routes meet (theorem 3), which need the `sync:` keys.
-/

namespace RlmProofs.Compose.Latency

open RlmProofs RlmProofs.Keys RlmProofs.Check

/-- What the contract's keys say of one leg. -/
def Leg.Keys (σ : Trace) (l : Leg) : Prop :=
  l.out ∈ l.outs ∧ (∀ h, PathLatency σ l.node l.path l.outs l.latency h) ∧
    match l.trigger with
    | .input ins => l.ep ∈ ins ∧ InputTriggered σ l.node l.path ins
    | .timer T J => 0 < T ∧ (∃ φ, ∀ h, TimerPeriod σ l.node l.path T φ h) ∧
        (∀ h, TimerJitter σ l.node l.path J h) ∧ ReadsLatest σ l.node l.path l.ep

def Leg.isTimer (l : Leg) : Bool :=
  match l.trigger with
  | .input _ => false
  | .timer _ _ => true

/-- The timer of the leg, if it has one, has started. -/
def Leg.Started (σ : Trace) (New : MsgId → Prop) (l : Leg) : Prop :=
  match l.trigger with
  | .input _ => True
  | .timer T _ => Latency.Started σ New l.node l.path l.ep T

/-- A property of every leg of the route. -/
def EachLeg (p : Leg → Prop) : Leg → List (Nat × Leg) → Prop
  | l, [] => p l
  | l, (_, l') :: r => p l ∧ EachLeg p l' r

def RouteKeys (σ : Trace) : Leg → List (Nat × Leg) → Prop := EachLeg (Leg.Keys σ)

def TimersStarted (σ : Trace) (New : MsgId → Prop) : Leg → List (Nat × Leg) → Prop :=
  EachLeg (Leg.Started σ New)

def HopsDeliver (σ : Trace) (New : MsgId → Prop) : Leg → List (Nat × Leg) → Prop
  | _, [] => True
  | l, (D, l') :: r => Delivered σ New l l' D ∧ HopsDeliver σ New l' r

/-- Whether the route has a timer. -/
def hasTimer : Leg → List (Nat × Leg) → Bool
  | l, [] => l.isTimer
  | l, (_, l') :: r => l.isTimer || hasTimer l' r

/-- A property of each leg and the hop after it, up to the last timer. -/
def BeforeTimers (p : Leg → Leg → Prop) : Leg → List (Nat × Leg) → Prop
  | _, [] => True
  | l, (_, l') :: r => (hasTimer l' r = true → p l l') ∧ BeforeTimers p l' r

/-- Before the route's last timer, nothing off the route has a part in what
is taken. -/
def NoOtherWriter (σ : Trace) (New : MsgId → Prop) : Leg → List (Nat × Leg) → Prop :=
  BeforeTimers (Alone σ New)

/-- Before the route's last timer the order is kept: where the change comes
in, and on every path and hop. -/
def OrderKept (σ : Trace) (New : MsgId → Prop) (l : Leg) (r : List (Nat × Leg)) : Prop :=
  (hasTimer l r = true → Keeps σ New l.node l.ep) ∧ BeforeTimers (Ordered σ) l r

theorem Leg.holds_of {σ : Trace} {New : MsgId → Prop} {l : Leg} (hk : l.Keys σ)
    (hs : l.Started σ New) (hord : l.isTimer = true → Keeps σ New l.node l.ep) : l.Holds σ New := by
  obtain ⟨h₁, h₂, h₃⟩ := hk
  refine ⟨h₁, h₂, ?_⟩
  unfold Leg.Started at hs
  unfold Leg.isTimer at hord
  cases hl : l.trigger with
  | input ins => simpa [hl] using h₃
  | timer T J =>
    simp only [hl] at h₃ hs hord
    exact ⟨h₃.1, h₃.2.1, h₃.2.2.1, h₃.2.2.2, hord trivial _, hs⟩

/-- The named premises give what `route_output` asks for. -/
theorem routeHolds_of {σ : Trace} {New : MsgId → Prop} (hc : σ.Causal) {l : Leg}
    {r : List (Nat × Leg)} (hk : RouteKeys σ l r) (hd : HopsDeliver σ New l r)
    (hs : TimersStarted σ New l r) (ha : NoOtherWriter σ New l r) (ho : OrderKept σ New l r) :
    RouteHolds σ New l r := by
  induction r generalizing l with
  | nil => exact Leg.holds_of hk hs ho.1
  | cons p r ih =>
    obtain ⟨D, l'⟩ := p
    obtain ⟨hentry, hhop, hrest⟩ := ho
    have hl : l.isTimer = true → Keeps σ New l.node l.ep := fun h =>
      hentry (by simp [hasTimer, h])
    have hl' : hasTimer l' r = true → Keeps σ New l'.node l'.ep := fun h =>
      (hentry (by simp [hasTimer, h])).next hc (ha.1 h) (hhop h)
    exact ⟨Leg.holds_of hk.1 hs.1 hl, hd.1, ih hk.2 hd.2 hs.2 ha.2 ⟨hl', hrest⟩⟩

/-! ## The checks -/

variable {ι : Type}

/-- The checker's steps `is` are this route's legs and hops, in order, and
the bounds it was given for them are theirs. -/
def Labels (stated : ι → Option Nat) : List ι → Leg → List (Nat × Leg) → Prop
  | [i], l, [] => stated i = some l.cost
  | i :: j :: is, l, (D, l') :: r =>
      stated i = some l.cost ∧ stated j = some D ∧ Labels stated is l' r
  | _, _, _ => False

theorem total_of_labels {stated : ι → Option Nat} {is : List ι} {l : Leg} {r : List (Nat × Leg)}
    (h : Labels stated is l r) : total stated is = some (routeCost l r) := by
  induction r generalizing is l with
  | nil =>
    match is, h with
    | [i], h =>
      have h' : stated i = some l.cost := h
      simp [total, h', routeCost]
  | cons p r ih =>
    obtain ⟨D, l'⟩ := p
    match is, h with
    | i :: j :: is, h =>
      obtain ⟨h₁, h₂, h₃⟩ := h
      simp [total, h₁, h₂, ih h₃, routeCost, Nat.add_assoc]

/-- **A passing check bounds the run.** If `seriesCheck` accepts the claim
`B`, a change taken at the start at `t` shows in an output of the route's
last path by `t + B`. -/
theorem certified_route {σ : Trace} {New : MsgId → Prop} {l : Leg} {r : List (Nat × Leg)}
    {stated : ι → Option Nat} {is : List ι} {B : Nat} (hwf : σ.WellFormed)
    (keys : RouteKeys σ l r) (deliver : HopsDeliver σ New l r) (started : TimersStarted σ New l r)
    (alone : NoOtherWriter σ New l r) (order : OrderKept σ New l r) (labels : Labels stated is l r)
    (check : seriesCheck stated B is = true) {i : Nat} {m : MsgId} {t : Nat}
    (take : σ.Has (.take l.node l.ep i m) t) (new : Reflects σ New m) :
    ∃ a m' t', σ.Has (.emit (lastLeg l r).node (lastLeg l r).path a (lastLeg l r).out m') t' ∧
      Reflects σ New m' ∧ t ≤ t' ∧ t' ≤ t + B := by
  obtain ⟨s, hs, hle⟩ := seriesCheck_iff.mp check
  rw [total_of_labels labels] at hs
  obtain rfl := Option.some.inj hs
  obtain ⟨a, m', t', he, hm', h₁, h₂⟩ :=
    route_output (routeHolds_of hwf.2.2 keys deliver started alone order) take new
  exact ⟨a, m', t', he, hm', h₁, Nat.le_trans h₂ (Nat.add_le_add_left hle t)⟩

/-- The same from the graph form, for any route of the graph: the claims at
its two ends differ by at least what the run takes. -/
theorem certified_graph_route {σ : Trace} {New : MsgId → Prop} {l : Leg} {r : List (Nat × Leg)}
    {stated : ι → Option Nat} {is : List ι} {edges : List (Edge ι)} {value : Nat → Nat} {u v : Nat}
    (hwf : σ.WellFormed) (keys : RouteKeys σ l r) (deliver : HopsDeliver σ New l r)
    (started : TimersStarted σ New l r) (alone : NoOtherWriter σ New l r) (order : OrderKept σ New l r)
    (labels : Labels stated is l r) (check : graphCheck stated edges value = true) (route : IsRoute edges u is v) {i : Nat}
    {m : MsgId} {t : Nat} (take : σ.Has (.take l.node l.ep i m) t) (new : Reflects σ New m) :
    ∃ a m' t', σ.Has (.emit (lastLeg l r).node (lastLeg l r).path a (lastLeg l r).out m') t' ∧
      Reflects σ New m' ∧ t ≤ t' ∧ t' + value u ≤ t + value v := by
  obtain ⟨s, hs, hle⟩ := graphCheck_total check route
  obtain ⟨a, m', t', he, hm', h₁, h₂⟩ := certified_route hwf keys deliver started alone order labels
    (seriesCheck_iff.mpr ⟨s, hs, Nat.le_refl s⟩) take new
  exact ⟨a, m', t', he, hm', h₁, Nat.le_trans (Nat.add_le_add_right h₂ _) (by omega)⟩

/-! ## The premises can all hold -/

namespace Example

/-- The change is message 0, taken by `front` at 0. It makes message 1 at
once, which `loop` takes into its cache. `loop` ticks at 0, 10, 20, ... and
publishes message `k + 2` from it. -/
def fresh : Trace := fun e =>
  e = ⟨.pub "sensor" "out" "s" 0 0, 0⟩ ∨ e = ⟨.take "front" "in" 0 0, 0⟩ ∨
  e = ⟨.release "front" "main" 0, 0⟩ ∨ e = ⟨.read "front" "main" 0 "in" 0 0, 0⟩ ∨
  e = ⟨.emit "front" "main" 0 "out" 1, 0⟩ ∨ e = ⟨.pub "front" "out" "c" 1 0, 0⟩ ∨
  e = ⟨.take "loop" "in" 0 1, 0⟩ ∨
  ∃ k : Nat, e = ⟨.tick "loop" "p" k, k * 10⟩ ∨ e = ⟨.release "loop" "p" k, k * 10⟩ ∨
    e = ⟨.read "loop" "p" k "in" 0 1, k * 10⟩ ∨ e = ⟨.emit "loop" "p" k "out" (k + 2), k * 10⟩ ∨
    e = ⟨.pub "loop" "out" "d" (k + 2) (k * 10), k * 10⟩

def front : Leg := ⟨"front", "main", .input ["in"], "in", ["out"], "out", 0⟩
def loop : Leg := ⟨"loop", "p", .timer 10 0, "in", ["out"], "out", 0⟩

theorem fresh_take {N E i m t} : fresh.Has (.take N E i m) t ↔
    (N = "front" ∧ E = "in" ∧ i = 0 ∧ m = 0 ∧ t = 0) ∨ (N = "loop" ∧ E = "in" ∧ i = 0 ∧ m = 1 ∧ t = 0) := by
  simp [Trace.Has, fresh, and_assoc]

theorem fresh_tick {N P k t} : fresh.Has (.tick N P k) t ↔ N = "loop" ∧ P = "p" ∧ t = k * 10 := by
  simp [Trace.Has, fresh, and_assoc]

theorem fresh_release {N P a t} : fresh.Has (.release N P a) t ↔
    (N = "front" ∧ P = "main" ∧ a = 0 ∧ t = 0) ∨ (N = "loop" ∧ P = "p" ∧ t = a * 10) := by
  simp [Trace.Has, fresh, and_assoc]

theorem fresh_read {N P a E i m t} : fresh.Has (.read N P a E i m) t ↔
    (N = "front" ∧ P = "main" ∧ a = 0 ∧ E = "in" ∧ i = 0 ∧ m = 0 ∧ t = 0) ∨
      (N = "loop" ∧ P = "p" ∧ E = "in" ∧ i = 0 ∧ m = 1 ∧ t = a * 10) := by
  simp only [Trace.Has, fresh, TimedEvent.mk.injEq, reduceCtorEq, false_and, false_or, or_false,
    Event.read.injEq, and_assoc]
  refine or_congr Iff.rfl ⟨?_, ?_⟩
  · rintro ⟨k, h₁, h₂, rfl, h₄, h₅, h₆, h₇⟩
    exact ⟨h₁, h₂, h₄, h₅, h₆, h₇⟩
  · rintro ⟨h₁, h₂, h₄, h₅, h₆, h₇⟩
    exact ⟨a, h₁, h₂, rfl, h₄, h₅, h₆, h₇⟩

theorem fresh_emit {N P a E m t} : fresh.Has (.emit N P a E m) t ↔
    (N = "front" ∧ P = "main" ∧ a = 0 ∧ E = "out" ∧ m = 1 ∧ t = 0) ∨
      (N = "loop" ∧ P = "p" ∧ E = "out" ∧ m = a + 2 ∧ t = a * 10) := by
  simp only [Trace.Has, fresh, TimedEvent.mk.injEq, reduceCtorEq, false_and, false_or, or_false,
    Event.emit.injEq, and_assoc]
  refine or_congr Iff.rfl ⟨?_, ?_⟩
  · rintro ⟨k, h₁, h₂, rfl, h₄, h₅, h₇⟩
    exact ⟨h₁, h₂, h₄, h₅, h₇⟩
  · rintro ⟨h₁, h₂, h₄, h₅, h₇⟩
    exact ⟨a, h₁, h₂, rfl, h₄, h₅, h₇⟩

theorem fresh_keys : RouteKeys fresh front [(0, loop)] := by
  refine ⟨⟨by simp [front], fun h a r hr _ E hE => ?_, by simp [front], ?_, ?_, ?_⟩,
    ⟨by simp [loop], fun h a r hr _ E hE => ?_, by decide, ⟨0, fun h => ⟨fun k _ => ?_, fun k t ht => ?_⟩⟩,
      fun h => ⟨fun k t ht _ => ?_, fun k r hr => ?_⟩, fun a i m t hr => ?_, fun a O m t r he hr _ => ?_⟩⟩
  · obtain rfl := List.mem_singleton.mp hE
    rcases fresh_release.mp hr with ⟨_, _, rfl, rfl⟩ | ⟨h, _⟩
    · exact ⟨1, 0, fresh_emit.mpr (Or.inl ⟨rfl, rfl, rfl, rfl, rfl, rfl⟩), Nat.le_refl _, Nat.le_refl _⟩
    · exact absurd h (by decide)
  · intro E _ i m t ht
    rcases fresh_take.mp ht with ⟨_, rfl, rfl, rfl, rfl⟩ | ⟨h, _⟩
    · exact ⟨0, fresh_release.mpr (Or.inl ⟨rfl, rfl, rfl, rfl⟩),
        fresh_read.mpr (Or.inl ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩)⟩
    · exact absurd h (by decide)
  · intro a t hr
    rcases fresh_release.mp hr with ⟨_, _, rfl, rfl⟩ | ⟨h, _⟩
    · exact ⟨"in", by simp, 0, 0, fresh_take.mpr (Or.inl ⟨rfl, rfl, rfl, rfl, rfl⟩),
        fresh_read.mpr (Or.inl ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩)⟩
    · exact absurd h (by decide)
  · intro a E₁ _ E₂ _ i₁ i₂ m₁ m₂ t₁ t₂ h₁ h₂
    rcases fresh_read.mp h₁ with ⟨_, _, _, rfl, rfl, rfl, _⟩ | ⟨h, _⟩
    · rcases fresh_read.mp h₂ with ⟨_, _, _, rfl, rfl, rfl, _⟩ | ⟨h, _⟩
      · exact ⟨rfl, rfl, rfl⟩
      · exact absurd h (by decide)
    · exact absurd h (by decide)
  · obtain rfl := List.mem_singleton.mp hE
    rcases fresh_release.mp hr with ⟨h, _⟩ | ⟨_, _, rfl⟩
    · exact absurd h (by decide)
    · exact ⟨a + 2, _, fresh_emit.mpr (Or.inr ⟨rfl, rfl, rfl, rfl, rfl⟩), Nat.le_refl _, Nat.le_refl _⟩
  · exact fresh_tick.mpr ⟨rfl, rfl, Nat.zero_add _⟩
  · exact (fresh_tick.mp ht).2.2.trans (Nat.zero_add _).symm
  · exact ⟨t, fresh_release.mpr (Or.inr (fresh_tick.mp ht)), Nat.le_refl _, Nat.le_refl _⟩
  · rcases fresh_release.mp hr with ⟨h, _⟩ | h
    · exact absurd h (by decide)
    · exact ⟨r, fresh_tick.mpr h, Nat.le_refl _, Nat.le_refl _⟩
  · rcases fresh_read.mp hr with ⟨h, _⟩ | ⟨_, _, _, rfl, rfl, rfl⟩
    · exact absurd h (by decide)
    · refine ⟨0, Nat.zero_le _, fresh_take.mpr (Or.inr ⟨rfl, rfl, rfl, rfl, rfl⟩), fun i' m' t' ht' hlt => ?_⟩
      rcases fresh_take.mp ht' with ⟨_, _, _, _, rfl⟩ | ⟨_, _, _, _, rfl⟩ <;> exact absurd hlt (by decide)
  · rcases fresh_emit.mp he with ⟨h, _⟩ | ⟨_, _, _, _, rfl⟩
    · exact absurd h (by decide)
    · rcases fresh_release.mp hr with ⟨h, _⟩ | ⟨_, _, rfl⟩
      · exact absurd h (by decide)
      · exact ⟨0, 1, _, fresh_read.mpr (Or.inr ⟨rfl, rfl, rfl, rfl, rfl, rfl⟩), Nat.le_refl _, Nat.le_refl _⟩

theorem fresh_deliver : HopsDeliver fresh (· = 0) front [(0, loop)] := by
  refine ⟨fun a m t he _ => ?_, trivial⟩
  rcases fresh_emit.mp he with ⟨_, _, _, _, rfl, rfl⟩ | ⟨h, _⟩
  · exact ⟨0, 0, fresh_take.mpr (Or.inr ⟨rfl, rfl, rfl, rfl, rfl⟩), Nat.le_refl _, Nat.le_refl _⟩
  · exact absurd h (by decide)

theorem fresh_started : TimersStarted fresh (· = 0) front [(0, loop)] :=
  ⟨trivial, fun _ _ _ _ _ => ⟨0, 0, fresh_tick.mpr ⟨rfl, rfl, rfl⟩, Nat.zero_le _⟩⟩

theorem fresh_alone_order :
    NoOtherWriter fresh (· = 0) front [(0, loop)] ∧ OrderKept fresh (· = 0) front [(0, loop)] := by
  have emits : ∀ {a m t}, fresh.Has (.emit front.node front.path a front.out m) t → a = 0 ∧ m = 1 ∧ t = 0 := by
    intro a m t he
    rcases fresh_emit.mp he with ⟨_, _, h₁, _, h₂, h₃⟩ | ⟨h, _⟩
    · exact ⟨h₁, h₂, h₃⟩
    · exact absurd h (by decide)
  refine ⟨⟨fun _ => ⟨fun a E i m t hr => ?_, fun a m t he h => ?_, fun i m t ht => ?_⟩, trivial⟩,
    fun _ W i m t i' m' t' _ _ ht' _ _ => ?_, fun _ => ⟨fun a m u a' m' u' he he' _ i m₁ v t hr ht _ => ?_,
    fun a m u a' m' u' he he' _ _ _ _ _ _ _ => ?_⟩, trivial⟩
  · rcases fresh_read.mp hr with ⟨_, _, _, h, _⟩ | ⟨h, _⟩
    · exact h
    · exact absurd h (by decide)
  · obtain ⟨_, rfl, _⟩ := emits he
    exact absurd h (by decide)
  · rcases fresh_take.mp ht with ⟨h, _⟩ | ⟨_, _, _, rfl, rfl⟩
    · exact absurd h (by decide)
    · exact ⟨0, 0, fresh_emit.mpr (Or.inl ⟨rfl, rfl, rfl, rfl, rfl, rfl⟩)⟩
  · rcases fresh_take.mp ht' with ⟨_, _, _, rfl, _⟩ | ⟨h, _⟩
    · exact ⟨0, rfl, .refl⟩
    · exact absurd h (by decide)
  · obtain ⟨rfl, _, rfl⟩ := emits he
    obtain ⟨rfl, _, rfl⟩ := emits he'
    rcases fresh_read.mp hr with ⟨_, _, _, _, _, _, rfl⟩ | ⟨h, _⟩
    · exact ⟨i, m₁, _, t, hr, Nat.le_refl _, ht, Nat.le_refl _⟩
    · exact absurd h (by decide)
  · obtain ⟨_, _, rfl⟩ := emits he
    exact Nat.zero_le _

theorem fresh_wellFormed : fresh.WellFormed := by
  have pubs : ∀ {N E T m s t}, fresh.Has (.pub N E T m s) t →
      (N = "sensor" ∧ E = "out" ∧ T = "s" ∧ m = 0 ∧ s = 0 ∧ t = 0) ∨
      (N = "front" ∧ E = "out" ∧ T = "c" ∧ m = 1 ∧ s = 0 ∧ t = 0) ∨
        ∃ k : Nat, N = "loop" ∧ E = "out" ∧ T = "d" ∧ m = k + 2 ∧ s = k * 10 ∧ t = k * 10 := by
    intro N E T m s t h
    simpa [Trace.Has, fresh, and_assoc] using h
  have ne : ∀ k : Nat, (0 : Nat) ≠ k + 2 ∧ (1 : Nat) ≠ k + 2 := by omega
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩
  · rintro T₁ T₂ m s₁ s₂ t₁ t₂ ⟨N₁, E₁, h₁⟩ ⟨N₂, E₂, h₂⟩
    rcases pubs h₁ with ⟨_, _, rfl, rfl, rfl, rfl⟩ | ⟨_, _, rfl, rfl, rfl, rfl⟩ | ⟨k, _, _, rfl, rfl, rfl, rfl⟩ <;>
      rcases pubs h₂ with ⟨_, _, rfl, e, rfl, rfl⟩ | ⟨_, _, rfl, e, rfl, rfl⟩ | ⟨k', _, _, rfl, e, rfl, rfl⟩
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
    simp [Trace.Has, fresh] at h
  · intro N P a t₁ t₂ h₁ h₂
    rcases fresh_release.mp h₁ with ⟨rfl, _, _, rfl⟩ | ⟨rfl, _, rfl⟩ <;>
      rcases fresh_release.mp h₂ with ⟨h, _, _, rfl⟩ | ⟨h, _, rfl⟩ <;>
      first | rfl | exact absurd h (by decide)
  · intro N P a E i m t h
    rcases fresh_read.mp h with ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩ | ⟨rfl, rfl, rfl, rfl, rfl, rfl⟩
    · exact ⟨⟨0, Nat.le_refl _, fresh_release.mpr (Or.inl ⟨rfl, rfl, rfl, rfl⟩)⟩, 0, Nat.le_refl _,
        fresh_take.mpr (Or.inl ⟨rfl, rfl, rfl, rfl, rfl⟩)⟩
    · exact ⟨⟨_, Nat.le_refl _, fresh_release.mpr (Or.inr ⟨rfl, rfl, rfl⟩)⟩, 0, Nat.zero_le _,
        fresh_take.mpr (Or.inr ⟨rfl, rfl, rfl, rfl, rfl⟩)⟩
  · intro N P a E m t h
    rcases fresh_emit.mp h with ⟨rfl, rfl, rfl, rfl, rfl, rfl⟩ | ⟨rfl, rfl, rfl, rfl, rfl⟩
    · exact ⟨⟨0, Nat.le_refl _, fresh_release.mpr (Or.inl ⟨rfl, rfl, rfl, rfl⟩)⟩, "c", 0,
        by simp [Trace.Has, fresh]⟩
    · exact ⟨⟨_, Nat.le_refl _, fresh_release.mpr (Or.inr ⟨rfl, rfl, rfl⟩)⟩, "d", a * 10,
        by simp [Trace.Has, fresh]⟩
  · intro N₁ P₁ a₁ E₁ N₂ P₂ a₂ E₂ m t₁ t₂ h₁ h₂
    rcases fresh_emit.mp h₁ with ⟨rfl, rfl, rfl, _, rfl, _⟩ | ⟨rfl, rfl, _, rfl, _⟩ <;>
      rcases fresh_emit.mp h₂ with ⟨rfl, rfl, rfl, _, e, _⟩ | ⟨rfl, rfl, _, e, _⟩
    · exact ⟨rfl, rfl, rfl⟩
    · exact absurd e (ne a₂).2
    · exact absurd e.symm (ne a₁).2
    · exact ⟨rfl, rfl, Nat.add_right_cancel e⟩

/-- One run meets every premise of `certified_route`, with a timer on the
route, so the theorem is not empty. Its claim of 10 passes the check. -/
theorem premises_can_hold :
    fresh.WellFormed ∧ RouteKeys fresh front [(0, loop)] ∧ HopsDeliver fresh (· = 0) front [(0, loop)] ∧
      TimersStarted fresh (· = 0) front [(0, loop)] ∧ NoOtherWriter fresh (· = 0) front [(0, loop)] ∧
      OrderKept fresh (· = 0) front [(0, loop)] ∧ Labels some [0, 0, 10] front [(0, loop)] ∧ seriesCheck some 10 [0, 0, 10] = true ∧
      fresh.Has (.take front.node front.ep 0 0) 0 :=
  ⟨fresh_wellFormed, fresh_keys, fresh_deliver, fresh_started, fresh_alone_order.1, fresh_alone_order.2, ⟨rfl, rfl, rfl⟩, by decide,
    fresh_take.mpr (Or.inl ⟨rfl, rfl, rfl, rfl, rfl⟩)⟩

end Example

end RlmProofs.Compose.Latency
