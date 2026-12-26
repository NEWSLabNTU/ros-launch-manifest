import RlmProofs.Check.FixedPoint

/-!
# Arrival propagation: the map, its monotonicity and its check

Each event stream has a period, a jitter and a minimum distance between two
events. A path that a stream triggers emits a stream of the same period: its
response time varies between a best and a worst case, and that spread adds to
the jitter and is taken from the minimum distance. The worst case depends on
every stream that competes for the CPU, which is what makes the system
cyclic.

* A path has one stream per way back to a stated source, so a sum of inputs
  is covered as its parts, and a trigger that carries three streams adds three.
  `worst` is the time from trigger to trigger: the response and the transit. The least distance *between* two of those streams
  is not described.
* The worst-case response is a premise: a function of the arrivals that does
  not fall when the arrivals get looser. Response-time analysis (M4) supplies
  it.
* The period is not part of the iteration: propagation never changes it.
  Here it only bounds the minimum distance.

That the arrivals of a run meet arrivals that pass the check is proved in
`RouteArrivals.lean` for streams that feed forward (rlm #140); for a cycle it
is not proved.
-/

namespace RlmProofs.Check

/-- What propagation computes for one stream. How far apart two events are is
stored as `closer`: the amount by which they may come closer than the period
allows. Both numbers grow as the stream gets looser. -/
structure Arrival where
  jitter : Nat
  closer : Nat
  deriving DecidableEq, Repr

/-- The minimum distance of a stream with this period. `closer` itself has no
limit; from the period on, the distance stays 0. -/
def Arrival.minDistance (period : Nat) (a : Arrival) : Nat := period - a.closer

/-- `b` is at least as loose as `a`. -/
def Arrival.LE (a b : Arrival) : Prop := a.jitter ≤ b.jitter ∧ a.closer ≤ b.closer

instance (a b : Arrival) : Decidable (a.LE b) := by unfold Arrival.LE; exact inferInstance

/-- A looser arrival has no greater minimum distance. -/
theorem Arrival.minDistance_anti {a b : Arrival} (h : a.LE b) (period : Nat) :
    b.minDistance period ≤ a.minDistance period := Nat.sub_le_sub_left h.2 period

/-- The most events of the stream in a closed window of length `w`: at most
one per period, after the jitter has moved them together, and at most one per
minimum distance. When `closer` reaches the period the minimum distance is 0:
events may coincide, and only the first bound is left. That case is written
out, because in `Nat` `w / 0` is 0 and the second bound would then read "one
event". The period must be positive. -/
def Arrival.maxEvents (period : Nat) (a : Arrival) (w : Nat) : Nat :=
  let byPeriod := (w + a.jitter) / period + 1
  if a.minDistance period = 0 then byPeriod else min byPeriod (w / a.minDistance period + 1)

/-- A looser arrival allows no fewer events, also where the minimum distance
reaches 0. So a response time computed from the counts is monotone. -/
theorem Arrival.maxEvents_mono {a b : Arrival} (h : a.LE b) (period w : Nat) :
    a.maxEvents period w ≤ b.maxEvents period w := by
  have hp : (w + a.jitter) / period + 1 ≤ (w + b.jitter) / period + 1 :=
    Nat.succ_le_succ (Nat.div_le_div_right (Nat.add_le_add_left h.1 w))
  have hd := Arrival.minDistance_anti h period
  unfold maxEvents
  by_cases hb : b.minDistance period = 0
  · simp only [hb, ite_true]
    split
    · exact hp
    · exact Nat.le_trans (Nat.min_le_left _ _) hp
  · have ha : a.minDistance period ≠ 0 := by omega
    simp only [ha, hb, ite_false]
    exact Nat.le_min.mpr ⟨Nat.le_trans (Nat.min_le_left _ _) hp,
      Nat.le_trans (Nat.min_le_right _ _) (Nat.succ_le_succ (Nat.div_le_div_left hd (by omega)))⟩

/-- Period 10. Jitter 30 with the distance used up: four events may coincide.
With 6 of the distance left, one at a time. -/
example : (⟨30, 10⟩ : Arrival).maxEvents 10 0 = 4 ∧ (⟨30, 4⟩ : Arrival).maxEvents 10 0 = 1 := by decide

/-- The arrivals of `n` streams. -/
abbrev Arrivals (n : Nat) := Fin n → Arrival

def Arrivals.LE {n : Nat} (a b : Arrivals n) : Prop := ∀ i, (a i).LE (b i)

instance {n : Nat} (a b : Arrivals n) : Decidable (a.LE b) := by
  unfold Arrivals.LE; exact inferInstance

/-- Where a stream comes from. -/
inductive Source (n : Nat) where
  /-- Outside: a timer or an external publisher, with stated arrivals. -/
  | stated (a : Arrival)
  /-- The output of a path that stream `i` triggers, whose response takes at
  least `best`. -/
  | after (i : Fin n) (best : Nat)

/-- A system of streams, and the worst-case response of the path behind each,
given all the arrivals. -/
structure Streams (n : Nat) where
  source : Fin n → Source n
  worst : Arrivals n → Fin n → Nat

/-- The propagation map. -/
def Streams.propagate {n : Nat} (s : Streams n) (a : Arrivals n) : Arrivals n := fun i =>
  match s.source i with
  | .stated b => b
  | .after j best =>
    ⟨(a j).jitter + (s.worst a i - best), (a j).closer + (s.worst a i - best)⟩

/-- The premise on the response times: looser arrivals never shorten one. -/
def Streams.WorstMonotone {n : Nat} (s : Streams n) : Prop :=
  ∀ a b, a.LE b → ∀ i, s.worst a i ≤ s.worst b i

/-- **The propagation map is monotone.** -/
theorem Streams.propagate_monotone {n : Nat} (s : Streams n) (h : s.WorstMonotone) :
    Monotone Arrivals.LE s.propagate := by
  intro a b hab i
  unfold propagate
  cases s.source i with
  | stated c => exact ⟨Nat.le_refl _, Nat.le_refl _⟩
  | after j best =>
    have hw := Nat.sub_le_sub_right (h a b hab i) best
    exact ⟨Nat.add_le_add (hab j).1 hw, Nat.add_le_add (hab j).2 hw⟩

/-- At the arrivals `a`, no worst-case response is below the best case. -/
def Streams.Consistent {n : Nat} (s : Streams n) (a : Arrivals n) : Prop :=
  ∀ i, match s.source i with
    | .stated _ => True
    | .after _ best => best ≤ s.worst a i

instance {n : Nat} (s : Streams n) (a : Arrivals n) : Decidable (s.Consistent a) := by
  unfold Streams.Consistent
  have : ∀ i, Decidable (match s.source i with
      | .stated _ => True
      | .after _ best => best ≤ s.worst a i) := fun i => by split <;> exact inferInstance
  exact inferInstance

/-- The checker: the claimed arrivals satisfy `f x ≤ x`, and no worst-case
response at them is below its best case. Without the second test such a claim
would be easier to pass, not harder: `worst - best` is 0 in `Nat`. -/
def Streams.check {n : Nat} (s : Streams n) (x : Arrivals n) : Bool :=
  decide (s.Consistent x) && decide ((s.propagate x).LE x)

/-! ## What a passing check gives -/

/-- Strictly periodic, the start of the iteration. -/
def Arrivals.bottom (n : Nat) : Arrivals n := fun _ => ⟨0, 0⟩

/-- The sum of every jitter and closeness. -/
def Arrivals.size {n : Nat} (a : Arrivals n) : Nat :=
  ((List.finRange n).map fun i => (a i).jitter + (a i).closer).sum

theorem Arrivals.size_strict {n : Nat} (a b : Arrivals n) (h : a.LE b) :
    a = b ∨ a.size < b.size := by
  by_cases heq : ∀ i, a i = b i
  · exact Or.inl (funext heq)
  · obtain ⟨i, hi⟩ := Classical.not_forall.mp heq
    refine Or.inr ((sum_strict (List.finRange n) _ _ fun j => Nat.add_le_add (h j).1 (h j).2).2
      ⟨i, List.mem_finRange i, ?_⟩)
    obtain ⟨h₁, h₂⟩ := h i
    have : ¬ ((a i).jitter = (b i).jitter ∧ (a i).closer = (b i).closer) := fun ⟨e₁, e₂⟩ =>
      hi (by cases ha : a i; cases hb : b i; simp_all)
    omega

/-- **The check is sound for the equations.** Arrivals that pass it bound a
least solution of the propagation equations, reached from strictly periodic
arrivals. -/
theorem Streams.check_sound {n : Nat} (s : Streams n) (hw : s.WorstMonotone) {x : Arrivals n}
    (h : s.check x = true) :
    ∃ y : Arrivals n, s.propagate y = y ∧ y.LE x ∧ (∀ z, (s.propagate z).LE z → y.LE z) ∧
      ∃ k, y = iterate s.propagate (Arrivals.bottom n) k := by
  have hx : (s.propagate x).LE x := of_decide_eq_true (Bool.and_eq_true_iff.mp h).2
  obtain ⟨k, _, hfix, hleast⟩ := least_fixed_point (le := Arrivals.LE) (bot := Arrivals.bottom n)
    (fun a b c h₁ h₂ i => ⟨Nat.le_trans (h₁ i).1 (h₂ i).1, Nat.le_trans (h₁ i).2 (h₂ i).2⟩)
    (s.propagate_monotone hw) (fun _ _ => ⟨Nat.zero_le _, Nat.zero_le _⟩) Arrivals.size
    Arrivals.size_strict hx
  exact ⟨_, hfix, hleast x hx, hleast, k, rfl⟩

/-! ## Two cyclic systems -/

namespace Example

/-- Two chains that each cross two CPUs: streams 0 and 1 are timers, and 2
and 3 are their paths' outputs. Each path waits for the other chain's output
on its CPU, so each response depends on the other: a cycle. -/
def crossed : Streams 4 where
  source := fun i => if i.val < 2 then .stated ⟨0, 0⟩ else .after ⟨i.val - 2, by omega⟩ 2
  worst a i := 5 + (if i.val = 2 then (a 3).jitter else if i.val = 3 then (a 2).jitter else 0) / 2

theorem crossed_monotone : crossed.WorstMonotone := by
  intro a b hab i
  have h₂ := (hab 2).1
  have h₃ := (hab 3).1
  simp only [crossed]
  split
  · omega
  · split <;> omega

/-- The cycle has a solution, and the check accepts it: jitter 5 at both
outputs. -/
example : crossed.check (fun i => if i.val < 2 then ⟨0, 0⟩ else ⟨5, 5⟩) = true := by decide

/-- One less at one output is refused. -/
example : crossed.check (fun i => if i.val < 2 then ⟨0, 0⟩ else if i.val = 2 then ⟨4, 5⟩ else ⟨5, 5⟩) =
    false := by decide

/-- Two paths that trigger each other, each with a response that varies by
one. -/
def growing : Streams 2 where
  source := fun i => .after ⟨1 - i.val, by omega⟩ 2
  worst _ _ := 3

/-- **No value passes the check on `growing`**: every turn adds jitter, so
the arrivals have no bound, and the check cannot be talked into one. -/
theorem growing_never_passes (x : Arrivals 2) : growing.check x = false := by
  refine Bool.eq_false_iff.mpr fun hc => ?_
  have h : (growing.propagate x).LE x := of_decide_eq_true (Bool.and_eq_true_iff.mp hc).2
  have h₀ := (h 0).1
  have h₁ := (h 1).1
  simp only [Streams.propagate, growing] at h₀ h₁
  have h₀' : (x 1).jitter + 1 ≤ (x 0).jitter := h₀
  have h₁' : (x 0).jitter + 1 ≤ (x 1).jitter := h₁
  omega

/-- A worst case below the best case is refused, although the equations
alone would accept no jitter at all. -/
example : (⟨fun i => if i.val = 0 then .stated ⟨0, 0⟩ else .after 0 5, fun _ _ => 3⟩ : Streams 2).check
    (fun _ => ⟨0, 0⟩) = false := by decide

/-- It is a cycle a contract can describe, not a broken premise: its
responses are monotone. -/
theorem growing_monotone : growing.WorstMonotone := fun _ _ _ _ => Nat.le_refl _

end Example

end RlmProofs.Check
