#!/usr/bin/env python3
"""Simulate random cores and compare every response with the proved bound.

`simulate` follows the scheduling rules of RlmProofs/Rta/Levels.lean, and
`bounds` solves the inequalities of `Solves` in RlmProofs/Rta/Response.lean.
Both come from the same rules as the proof. So a run can find an error in the
theorem or in the formula, but not a wrong rule.

Tasks of equal rank run in the order they are registered, in the order they
are released, or in any order, chosen for each run. In some runs one level
ignores ranks when it picks the next job, as one that a timer shares does; the
bounds of the other levels have to hold all the same.

Not part of CI. The same --cores and --seed repeat the same run:

    python3 proofs/simulate_rta.py --cores 20000 --seed 7
"""

import argparse
import random


def eta(T, J, D):
    return (D + J + T - 1) // T


def bounds(ts, i):
    me = ts[i]
    lv, rk, th, C, T, J = me
    bef = [t for m, t in enumerate(ts) if m != i and (t[0] < lv or t[0] == lv and t[1] <= rk)]
    pre = [t for m, t in enumerate(ts) if m != i and t[0] < th]
    B = max([t[3] for t in ts if t[2] <= lv and (lv < t[0] or lv == t[0] and rk < t[1])], default=0)
    d = lambda t, D: eta(t[4], t[5], D) * t[3]
    L = 1
    while (x := max(1, B + sum(d(t, L) for t in bef + [me]))) > L:
        L = x
        if L > 400:
            return None
    act = nom = 0
    for q in range(eta(T, J, L)):
        s = 0
        while (x := B + q * C + sum(d(t, s + 1) for t in bef)) > s:
            s = x
        f = s + C
        while (x := s + C + sum(d(t, f) - d(t, s + 1) for t in pre)) > f:
            f = x
        act = max(act, f - max(0, q * T - J))
        nom = max(nom, f + J - q * T)
    return act, nom


def simulate(ts, H, rng, unordered=None):
    jobs = []
    for i, (lv, rk, th, C, T, J) in enumerate(ts):
        nomt = rng.randrange(0, T)
        last = 0
        k = 0
        while nomt < H:
            rel = max(last, nomt + rng.choice([0, J, rng.randint(0, J)]))
            last = rel
            jobs.append([i, k, nomt, rel, rng.choice([C, C, max(1, C - 1)]), 0, None])
            k += 1
            nomt += T + rng.choice([0, 0, 0, rng.randint(0, T)])
    # equal ranks: as registered (nano-ros), as released, or in any order
    ties = rng.choice(["registered", "release", "any"])
    order = list(range(len(ts)))
    t = 0
    while any(j[6] is None for j in jobs):
        pend = [j for j in jobs if j[3] <= t and j[6] is None]
        if pend:
            st = [j for j in pend if j[5] > 0]
            if ties == "any" or unordered is not None:
                rng.shuffle(order)
            top = min(
                pend,
                key=lambda j: (
                    ts[j[0]][0],
                    0 if ts[j[0]][0] == unordered else ts[j[0]][1],
                    j[3] if ties == "release" else 0,
                    order[j[0]],
                    j[1],
                ),
            )
            if st:
                # started jobs: the innermost holds the most urgent threshold
                hold = min(st, key=lambda j: ts[j[0]][2])
                assert sum(ts[j[0]][2] == ts[hold[0]][2] for j in st) == 1
                run = top if ts[top[0]][0] < ts[hold[0]][2] else hold
            else:
                run = top
            run[5] += 1
            if run[5] == run[4]:
                run[6] = t + 1
        t += 1
    return jobs


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--cores", type=int, default=20000)
    ap.add_argument("--seed", type=int, default=7)
    args = ap.parse_args()
    rng = random.Random(args.seed)
    cores = jobs = reached = over = broken = 0
    while cores < args.cores:
        tasks = []
        for _ in range(rng.randint(1, 4)):
            level, period = rng.randint(0, 2), rng.randint(4, 24)
            # level, rank, threshold, cost, period, jitter
            tasks.append(
                (
                    level,
                    rng.randint(0, 2),
                    rng.randint(0, level),
                    rng.randint(1, 4),
                    period,
                    rng.randint(0, period + 3),
                )
            )
        bound = [bounds(tasks, i) for i in range(len(tasks))]
        if None in bound:
            continue  # overloaded
        cores += 1
        worst = [0] * len(tasks)
        for run in range(4):
            unordered = rng.randint(0, 2) if run == 3 else None
            for i, _, nominal, release, _, _, end in simulate(tasks, 150, rng, unordered):
                if tasks[i][0] == unordered:
                    broken += (
                        end - release > bound[i][0] or end - nominal > bound[i][1]
                    )
                    continue
                jobs += 1
                worst[i] = max(worst[i], end - release)
                if end - release > bound[i][0] or end - nominal > bound[i][1]:
                    over += 1
                    print(
                        "over the bound:", tasks, "task", i, bound[i], end - release, end - nominal
                    )
        reached += sum(w == b[0] for w, b in zip(worst, bound))
    print(
        f"{cores} cores, {jobs} jobs, {over} over a bound, "
        f"{reached} tasks reached the bound from the actual release; "
        f"{broken} jobs of a level without rank order went over"
    )
    return 1 if over else 0


if __name__ == "__main__":
    raise SystemExit(main())
