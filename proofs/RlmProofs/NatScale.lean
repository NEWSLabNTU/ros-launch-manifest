import RlmProofs.Time

/-!
# Large-value arithmetic stays cheap

Proof plan section 7: time is whole nanoseconds, so a certificate over a
long horizon carries numbers near 2⁶⁴. POET's unary time made such values
the cost. Lean's kernel computes `Nat` with GMP: `Nat.add`, `Nat.mul`,
`Nat.div`, `Nat.mod`, `Nat.ble` and `Nat.beq` on literals are evaluated by
the arithmetic library, not by unfolding successors.

These checks are decided by the kernel (`decide`), the path a certificate
checker's verdict takes, over values a real certificate carries: a week in
nanoseconds, a 64-bit bound, and a response-time recurrence step with
ceilings over such values. The build time of this file is the measurement:
`lake build RlmProofs.NatScale` stays under a second.
-/

namespace RlmProofs.NatScale

/-- One week in nanoseconds: 604 800 000 000 000. -/
def week : Duration := 7 * 24 * 3600 * 1000000000

/-- A ceiling division, as the interference counts use. -/
def ceilDiv (a b : Nat) : Nat := (a + b - 1) / b

/-- One step of a response-time recurrence: C + Σ ⌈(R + J)/T⌉·C over a few
streams, with periods and jitters in nanoseconds. -/
def rtaStep (C R : Nat) (streams : List (Nat × Nat × Nat)) : Nat :=
  C + (streams.map fun (T, J, Cj) => ceilDiv (R + J) T * Cj).foldl (· + ·) 0

example : week = 604800000000000 := by decide

example : week * 30000 < 2 ^ 64 := by decide

example : 2 ^ 64 - 1 + 1 = 18446744073709551616 := by decide

example : ceilDiv (week + 3) 10000000 = 60480001 := by decide

-- A fixed point over week-scale values: R = rtaStep C R streams.
example :
    let streams := [(10000000, 50000, 1200000), (20000000, 0, 3400000), (100000000, 2000000, 9000000)]
    rtaStep 2000000 16800000 streams = 16800000 := by decide

end RlmProofs.NatScale
