import RlmProofs.Rta.Bursts

/-!
# What a task runs in a window, from its own response bound

A task `m` whose every job is done within `R` of its NOMINAL release runs at
most `within C T R L` in any window of length `L` (Bertogna and Cirinei 2007):

  `within C T R L = ⌊(L + R − C) / T⌋ · C + min C ((L + R − C) mod T)`

with `C` its cost and `T` its period. `R` counts from the nominal release,
whose instants are exactly `T` apart, so the window needs no jitter term; a
bound from the actual release would need `+ J`. nano-ros charges a callback
that runs several messages in one pass by this (`Member::within`, nano-ros
#7464, #7528).

The premise is the one `bounded_by_due` supplies inside its induction: every
job of `m` whose due instant `nominal + R` is below the horizon `T₀` is done by
it (`burst_work`). The window ends by `T₀`, and a job due at or after it can
run in the window no longer than the window is, which the bound already allows.

The bound allows for every job of `m` that runs in the window, the one
already running at its start included, so it is also a bound on `lateBehind`,
which leaves that one out (`lateBehind_within`). A burster's started job is
the one running at the start of the busy interval, which `one_early_behind`
charges as well: that job is counted twice, which is conservative.
-/

namespace RlmProofs.Rta

/-! ## The arithmetic -/

/-- `Σ_{i ≤ K} min C (z − i·T)`, truncated at zero. -/
def wsum (C T : Nat) : Nat → Nat → Nat
  | z, 0 => min C z
  | z, K + 1 => min C z + wsum C T (z - T) K

/-- `Σ_{1 ≤ i ≤ K} min C (z − i·T)`: the same without its first term. -/
def wtail (C T z : Nat) : Nat → Nat
  | 0 => 0
  | K + 1 => wsum C T (z - T) K

/-- `⌊z / T⌋ · C + min C (z mod T)`. -/
def wcap (C T z : Nat) : Nat := z / T * C + min C (z % T)

/-- **Bertogna and Cirinei's window bound** for a task of cost `C`, period `T`
and response bound `R`, over a window of length `L`. -/
def within (C T R L : Nat) : Nat := wcap C T (L + R - C)

theorem wsum_zero (C T K : Nat) : wsum C T 0 K = 0 := by
  induction K with
  | zero => simp [wsum]
  | succ K ih => simp [wsum, ih]

theorem wsum_eq_head_tail (C T z K : Nat) : wsum C T z K = min C z + wtail C T z K := by
  cases K <;> simp [wsum, wtail]

theorem wsum_mono (C T : Nat) : ∀ K {z z' : Nat}, z ≤ z' → wsum C T z K ≤ wsum C T z' K
  | 0, z, z', h => by simp only [wsum]; omega
  | K + 1, z, z', h => by
    simp only [wsum]
    have := wsum_mono C T K (z := z - T) (z' := z' - T) (by omega)
    omega

theorem wtail_mono (C T K : Nat) {z z' : Nat} (h : z ≤ z') : wtail C T z K ≤ wtail C T z' K := by
  cases K with
  | zero => simp [wtail]
  | succ K => exact wsum_mono C T K (by omega)

/-- Each term is at most `C`, and the terms are `T ≥ C` apart, so the sum is
at most the cap. -/
theorem wsum_le_wcap {C T : Nat} (hT : 0 < T) : ∀ z K, wsum C T z K ≤ wcap C T z := by
  intro z
  induction z using Nat.strongRecOn with
  | _ z ih =>
    intro K
    by_cases hz : z < T
    · have hd : z / T = 0 := Nat.div_eq_of_lt hz
      have hm : z % T = z := Nat.mod_eq_of_lt hz
      cases K with
      | zero => simp [wsum, wcap, hd, hm]
      | succ K =>
        have : z - T = 0 := by omega
        simp [wsum, wcap, hd, hm, this, wsum_zero]
    · have hz' : z = (z - T) + T := by omega
      have hd : z / T = (z - T) / T + 1 := by
        rw [hz', Nat.add_div_right _ hT, Nat.add_sub_cancel]
      have hm : z % T = (z - T) % T := by
        rw [hz', Nat.add_mod_right, Nat.add_sub_cancel]
      cases K with
      | zero =>
        simp only [wsum, wcap, hd, Nat.add_mul, Nat.one_mul]
        omega
      | succ K =>
        have := ih (z - T) (by omega) K
        simp only [wsum, wcap, hd, hm, Nat.add_mul, Nat.one_mul] at this ⊢
        omega

/-- With `C ≤ T` and enough terms the sum reaches the cap. -/
theorem wcap_le_wsum {C T : Nat} (hT : 0 < T) (hCT : C ≤ T) :
    ∀ z K, z / T ≤ K → wcap C T z ≤ wsum C T z K := by
  intro z
  induction z using Nat.strongRecOn with
  | _ z ih =>
    intro K hK
    by_cases hz : z < T
    · have hd : z / T = 0 := Nat.div_eq_of_lt hz
      have hm : z % T = z := Nat.mod_eq_of_lt hz
      have := wsum_eq_head_tail C T z K
      simp only [wcap, hd, hm]
      omega
    · have hz' : z = (z - T) + T := by omega
      have hd : z / T = (z - T) / T + 1 := by
        rw [hz', Nat.add_div_right _ hT, Nat.add_sub_cancel]
      have hm : z % T = (z - T) % T := by
        rw [hz', Nat.add_mod_right, Nat.add_sub_cancel]
      cases K with
      | zero => rw [hd] at hK; exact absurd hK (Nat.not_succ_le_zero _)
      | succ K =>
        have := ih (z - T) (by omega) K (by omega)
        simp only [wsum, wcap, hd, hm, Nat.add_mul, Nat.one_mul] at this ⊢
        omega

theorem wcap_mono {C T : Nat} (hT : 0 < T) (hCT : C ≤ T) {z z' : Nat} (h : z ≤ z') :
    wcap C T z ≤ wcap C T z' :=
  Nat.le_trans (wcap_le_wsum hT hCT z (z' / T) (Nat.div_le_div_right h))
    (Nat.le_trans (wsum_mono C T _ h) (wsum_le_wcap hT z' _))

/-- A longer window allows no less. -/
theorem within_mono {C T R : Nat} (hT : 0 < T) (hCT : C ≤ T) {L L' : Nat} (h : L ≤ L') :
    within C T R L ≤ within C T R L' :=
  wcap_mono hT hCT (by omega)

/-- With `C ≤ T` at most one term is below `C` and above zero, so the sum
grows by at most one when `z` does. -/
theorem wsum_succ_le {C T : Nat} (hT : 0 < T) (hCT : C ≤ T) :
    ∀ w K, wsum C T (w + 1) K ≤ wsum C T w K + 1 := by
  intro w
  induction w using Nat.strongRecOn with
  | _ w ih =>
    intro K
    cases K with
    | zero => simp only [wsum]; omega
    | succ K =>
      simp only [wsum]
      by_cases hw : w + 1 ≤ T
      · have h₁ : w + 1 - T = 0 := by omega
        have h₂ : w - T = 0 := by omega
        rw [h₁, h₂]
        omega
      · have h₁ : w + 1 - T = (w - T) + 1 := by omega
        rw [h₁]
        have := ih (w - T) (by omega) K
        have hC : min C (w + 1) = min C w := by omega
        omega

theorem wtail_succ_le {C T : Nat} (hT : 0 < T) (hCT : C ≤ T) (z K : Nat) :
    wtail C T (z + 1) K ≤ wtail C T z K + 1 := by
  cases K with
  | zero => simp [wtail]
  | succ K =>
    simp only [wtail]
    by_cases hz : z + 1 ≤ T
    · have h₁ : z + 1 - T = 0 := by omega
      have h₂ : z - T = 0 := by omega
      rw [h₁, h₂]
      omega
    · have h₁ : z + 1 - T = (z - T) + 1 := by omega
      rw [h₁]
      exact wsum_succ_le hT hCT (z - T) K

theorem wtail_add_le {C T : Nat} (hT : 0 < T) (hCT : C ≤ T) (z K : Nat) :
    ∀ d, wtail C T (z + d) K ≤ wtail C T z K + d
  | 0 => by simp
  | d + 1 => by
    have := wtail_succ_le hT hCT (z + d) K
    have := wtail_add_le hT hCT z K d
    rw [← Nat.add_assoc]
    omega

/-- `Σ_{i < K} f (k + i)`. -/
def sumFrom (f : Nat → Nat) : Nat → Nat → Nat
  | _, 0 => 0
  | k, K + 1 => f k + sumFrom f (k + 1) K

theorem sumFrom_mono {f g : Nat → Nat} (h : ∀ i, f i ≤ g i) : ∀ k K, sumFrom f k K ≤ sumFrom g k K
  | _, 0 => Nat.le_refl _
  | k, K + 1 => by
    simp only [sumFrom]
    have := sumFrom_mono h (k + 1) K
    have := h k
    omega

theorem sumFrom_last (f : Nat → Nat) : ∀ k K, sumFrom f k (K + 1) = sumFrom f k K + f (k + K)
  | k, 0 => by simp [sumFrom]
  | k, K + 1 => by
    rw [sumFrom, sumFrom_last f (k + 1) K, sumFrom]
    rw [show k + 1 + K = k + (K + 1) by omega]
    omega

theorem range_sum_eq (f : Nat → Nat) : ∀ N, ((List.range N).map f).sum = sumFrom f 0 N
  | 0 => rfl
  | N + 1 => by
    rw [List.range_succ, List.map_append, List.sum_append, range_sum_eq f N, sumFrom_last]
    simp

/-- The later points, each `T` past the one before, add up to no more than
`wtail` from the first. -/
theorem later_le_wtail {C T b : Nat} {x : Nat → Nat} (hx : ∀ k, x k + T ≤ x (k + 1)) :
    ∀ K k, sumFrom (fun i => min C (b - x i)) (k + 1) K ≤ wtail C T (b - x k) K
  | 0, k => by simp [sumFrom, wtail]
  | K + 1, k => by
    simp only [sumFrom, wtail]
    have ih := later_le_wtail (C := C) (b := b) hx K (k + 1)
    have hk := hx k
    have hmono := wtail_mono C T K (z := b - x (k + 1)) (z' := b - x k - T) (by omega)
    have := wsum_eq_head_tail C T (b - x k - T) K
    have hmin : min C (b - x (k + 1)) ≤ min C (b - x k - T) := by omega
    omega

/-- **The window sum**: points `x k` at least `T` apart, each counted for the
least of `C`, its distance past `a` plus `R`, and its distance before `b`, add
up to at most `within C T R (b − a)`, once the window with `R` is two costs
long. -/
theorem window_sum {C T R a b : Nat} {x : Nat → Nat} (hT : 0 < T) (hCT : C ≤ T)
    (hab : a ≤ b) (hM : C + C ≤ b - a + R) (hx : ∀ k, x k + T ≤ x (k + 1)) :
    ∀ N k, sumFrom (fun i => min C (min (x i + R - a) (b - x i))) k N ≤ within C T R (b - a)
  | 0, k => Nat.zero_le _
  | N + 1, k => by
    simp only [sumFrom]
    by_cases hp : x k + R ≤ a
    · have h0 : min C (min (x k + R - a) (b - x k)) = 0 := by omega
      rw [h0, Nat.zero_add]
      exact window_sum hT hCT hab hM hx N (k + 1)
    · have hrest : sumFrom (fun i => min C (min (x i + R - a) (b - x i))) (k + 1) N ≤
          wtail C T (b - x k) N :=
        Nat.le_trans (sumFrom_mono (fun i => by omega) (k + 1) N) (later_le_wtail hx N k)
      have hcap := wsum_le_wcap (C := C) hT (b - a + R - C) N
      have hhead := wsum_eq_head_tail C T (b - a + R - C) N
      unfold within
      by_cases hpC : C ≤ x k + R - a
      · have hm := wtail_mono C T N (z := b - x k) (z' := b - a + R - C) (by omega)
        have : min C (min (x k + R - a) (b - x k)) ≤ min C (b - a + R - C) := by omega
        omega
      · have hz : b - x k = (b - a + R - C) + (C - (x k + R - a)) := by omega
        have hs := wtail_add_le hT hCT (b - a + R - C) N (C - (x k + R - a))
        rw [← hz] at hs
        have : min C (b - a + R - C) = C := by omega
        have : min C (min (x k + R - a) (b - x k)) ≤ x k + R - a := by omega
        omega

/-! ## The schedule -/

variable {n : Nat} {c : Core n} {r : CoreRun n} {U : Nat}

/-- Instants of `[a, a + Δ)` at which `p` holds, all inside `[lo, hi)`: no more
than that part of `[lo, hi)` the window reaches. -/
theorem cnt_le_inside {p : Nat → Bool} {a lo hi : Nat} :
    ∀ Δ, (∀ e < Δ, p (a + e) = true → lo ≤ a + e ∧ a + e < hi) → cnt p a Δ ≤ min (a + Δ) hi - lo
  | 0, _ => by simp [cnt, countTo, sumTo]
  | Δ + 1, h => by
    have ih := cnt_le_inside Δ fun e he => h e (Nat.lt_succ_of_lt he)
    simp only [cnt, countTo, sumTo] at ih ⊢
    cases hp : p (a + Δ) with
    | false => simp only [Bool.toNat_false, Nat.add_zero]; omega
    | true =>
      have := h Δ (Nat.lt_succ_self _) hp
      simp only [Bool.toNat_true]
      omega

/-- **What task `m` runs in a window `[a, b)` that ends by `T₀`**, when every
job of `m` due before `T₀` is done by its due instant `nominal + R`: at most
`within C T R (b − a)`. `R` counts from the nominal release. -/
theorem burst_work (h : ObeysCut c r U) (m : Fin n) (hm : (c.task m).level ≤ U) {R T₀ a b : Nat}
    (hCR : (c.task m).cost ≤ R) (hCT : (c.task m).cost ≤ (c.task m).period)
    (hab : a ≤ b) (hbT : b ≤ T₀)
    (hdone : ∀ k, r.nominal m k + R < T₀ → r.schedule.completed_by ⟨m, k⟩ (r.nominal m k + R))
    {p : Nat → Bool} (hp : ∀ e < b - a, p (a + e) = true → ∃ k, r.runs (a + e) = some ⟨m, k⟩) :
    cnt p a (b - a) ≤ within (c.task m).cost (c.task m).period R (b - a) := by
  have hT := c.period_pos m
  generalize hC : (c.task m).cost = C at hCR hCT
  generalize hTm : (c.task m).period = T at hCT hT
  by_cases hM : C + C ≤ b - a + R
  · have hcover := cnt_cover (List.range b) (fun k t => isRun r ⟨m, k⟩ t) (p := p) (a := a) (b - a)
      fun e he hpe => by
        obtain ⟨k, hk⟩ := hp e he hpe
        have hpend := h.only_pending _ _ hk
        have hidx := index_le_release h m hm k
        exact ⟨k, List.mem_range.mpr (by have := hpend.1; dsimp only at this; omega),
          by simp [isRun, hk]⟩
    refine Nat.le_trans hcover ?_
    have hper : ∀ k, cnt (isRun r ⟨m, k⟩) a (b - a) ≤
        min C (min (r.nominal m k + R - a) (b - r.nominal m k)) := by
      intro k
      have hc := cnt_isRun_le_cost h ⟨m, k⟩ a (b - a)
      dsimp only at hc
      rw [hC] at hc
      -- It runs only after its release, so after its nominal release.
      have hafter := cnt_le_inside (p := isRun r ⟨m, k⟩) (a := a) (lo := r.nominal m k) (hi := b)
        (b - a) fun e he hr => by
          have hr' : r.runs (a + e) = some ⟨m, k⟩ := by simpa [isRun] using hr
          have := (h.only_pending _ _ hr').1
          have := (h.releases m hm).not_early k
          dsimp only at *
          omega
      -- It runs only before its due instant, or the window ends first.
      have hbefore : cnt (isRun r ⟨m, k⟩) a (b - a) ≤ r.nominal m k + R - a := by
        by_cases hdue : r.nominal m k + R < T₀
        · have hd := hdone k hdue
          have := cnt_le_inside (p := isRun r ⟨m, k⟩) (a := a) (lo := a) (hi := r.nominal m k + R)
            (b - a) fun e he hr => by
              have hr' : r.runs (a + e) = some ⟨m, k⟩ := by simpa [isRun] using hr
              have hpd := (h.only_pending _ _ hr').2
              refine ⟨Nat.le_add_right _ _, Nat.not_le.mp fun hle => hpd (completed_mono hle hd)⟩
          omega
        · have := cnt_le_length (isRun r ⟨m, k⟩) a (b - a)
          omega
      omega
    refine Nat.le_trans (sum_le _ hper) ?_
    rw [range_sum_eq]
    exact window_sum hT hCT hab hM (fun k => hTm ▸ (h.releases m hm).apart k) b 0
  · -- A window with `R` shorter than two costs: no more than its length.
    have hlen := cnt_le_length p a (b - a)
    have hD : b - a + R - C < T := by omega
    unfold within wcap
    rw [Nat.div_eq_of_lt hD, Nat.mod_eq_of_lt hD]
    omega

/-- **The jobs behind `j` of a task `m`** that had not started at `a` run, in
`[a, b)`, at most `within`: `burst_work` for `lateBehind`. -/
theorem lateBehind_within (h : ObeysCut c r U) (j : Job n) (m : Fin n) (hm : (c.task m).level ≤ U)
    {R T₀ a b : Nat}
    (hCR : (c.task m).cost ≤ R) (hCT : (c.task m).cost ≤ (c.task m).period)
    (hab : a ≤ b) (hbT : b ≤ T₀)
    (hdone : ∀ k, r.nominal m k + R < T₀ → r.schedule.completed_by ⟨m, k⟩ (r.nominal m k + R)) :
    cnt (lateBehind c r j a m) a (b - a) ≤ within (c.task m).cost (c.task m).period R (b - a) :=
  burst_work h m hm hCR hCT hab hbT hdone fun e _ he => by
    obtain ⟨x, hx, -, -, hxm⟩ := runsSome_iff.mp he
    exact ⟨x.index, by rw [hx, ← hxm]⟩

/-! ## A level that works in passes under option C

nano-ros's option C (#7464): a dispatch of a subscription runs the messages
that waited when it began, one job at a time, giving way to what comes first
by rank. So a subscription that `bursts` can start several jobs in one pass;
`Passes` allows those starts as its exception `E`, which names only such a
task. Every other task keeps the count of passes (`order_of_passes_min_with`),
and one that bursts is charged by `within` from its own bound (`burst_work`),
which the induction on due instants supplies for every job due earlier
(`bounded_by_due`). A subscription with several publishers is several tasks
of one rank: each is competing with the others, so counted by its releases
(nano-ros #7528). -/

/-- What option C charges a job of `i` for task `m`: `within` over `L` from
`m`'s own bound where `m` bursts, the count of passes otherwise. -/
def optionCCount (c : Core n) (bursts : Fin n → Bool) (R : Fin n → Nat) (i : Fin n) (L : Nat)
    (m : Fin n) : Nat :=
  if bursts m = true then within (c.task m).cost (c.task m).period (R m) L
  else passCountMin c i L m

/-- **From the nominal release, on a level that works in passes under option
C.** Every task of level `l` solves the pass check with option C's count, and
every task that bursts costs no more than its period and no more than its own
bound. Assumes that the executor schedules by rules 1 to 4 and 6 (`Obeys`)
and, inside level `l`, by `Passes` except as `E` allows, before every instant,
where `E` names only a task that bursts. -/
theorem response_from_nominal_passes_option_c {l : Nat} (h : ObeysCut c r l) {bursts : Fin n → Bool}
    {E : Job n → Nat → Prop} {slot : Fin n → Nat} (P : ∀ T, Passes c r l T E slot)
    (hE : ∀ y v, E y v → bursts y.task = true)
    {B L R : Fin n → Nat} {s f : Fin n → Nat → Nat}
    (hs : ∀ i, (c.task i).level = l →
      SolvesShared c i (B i) (optionCCount c bursts R i (L i)) (L i) (s i) (f i))
    (hR : ∀ i, (c.task i).level = l → ∀ q < eta (c.task i).period (c.task i).jitter (L i),
      f i q + (c.task i).jitter ≤ R i + q * (c.task i).period)
    (hbl : ∀ m, bursts m = true → (c.task m).level = l)
    (hCR : ∀ m, bursts m = true → (c.task m).cost ≤ R m)
    (hCT : ∀ m, bursts m = true → (c.task m).cost ≤ (c.task m).period) :
    ∀ i k, (c.task i).level = l → r.schedule.completed_by ⟨i, k⟩ (r.nominal i k + R i) := by
  intro i k hi
  refine bounded_by_due (R := R)
    (fun T => ∀ x : Job n, (c.task x.task).level = l → due r R x < T →
      r.schedule.completed_by x (due r R x))
    (fun _ hd => hd) (fun x hx hd => ?_) ⟨i, k⟩ hi
  subst hx
  have O := order_of_passes_min_with h (Nat.le_refl _) (P (due r R x)) (L x.task) bursts hE
    (fun m => within (c.task m).cost (c.task m).period (R m) (L x.task))
    (fun j a b _ _ hbL hbT m hm => by
      by_cases hab : a ≤ b
      · refine Nat.le_trans (lateBehind_within h j m (Nat.le_of_eq (hbl m hm)) (hCR m hm) (hCT m hm) hab hbT
          fun k hk => hd ⟨m, k⟩ (hbl m hm) hk) ?_
        exact within_mono (c.period_pos m) (hCT m hm) (by omega)
      · rw [show b - a = 0 by omega]
        exact Nat.zero_le _)
  exact response_from_nominal_shared h O (hs x.task rfl) (hR x.task rfl)

end RlmProofs.Rta
