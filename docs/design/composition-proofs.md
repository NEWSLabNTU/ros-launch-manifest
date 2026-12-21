# Composition rules, proved against the definitions

Status: stage F5 of [contract-semantics.md](contract-semantics.md). Each rule
`contract-theory.md` uses to compose a quantity along a route is stated here as
a theorem over the definitions of contract-semantics.md section 4.3, with its
assumptions and a written proof (open question 1 there: written proofs first,
mechanised only where these prove fragile). A rule is **proved** when the
derivation's number is an upper bound the definition guarantees under the
stated assumptions, **conservative** when it is an upper bound but not the
least one, and **not composable** when no sound rule over the declared bounds
exists.

Notation follows section 4.3: σ is a timed trace; `pub(N, E, T, m, t)`,
`recv(N, E, m, t)`; a node path P has trigger inputs, outputs, and its bound
`max_latency` L(P), the take-to-publish response time of one activation
(queueing in the executor included). A hop's transport bound is T(e), the
`max_transport` of the link the subscriber names (0 for none). A timer path has
nominal period P and release jitter J, a target fact (2.3 rule 6).

## Summary

| Rule (contract-theory.md) | Status | Theorem |
|---|---|---|
| Series latency: sum of hop and path bounds | Proved | 1 |
| Timer boundary: period plus jitter | Proved, where the cache keeps the change and the timer has started | 2 |
| Fork-join with `sync:`: max over branches | Proved | 3 |
| Fan-in without `sync:`: max over branches | Conservative | 3 |
| Fan-in that leads into a cache, earliest route: min over branches | Not sound; take the max (#71) | 2, 3 |
| Rate propagation: sum without `sync:`, min with it | Proved (long-run rates) | 4 |
| Drop along a series route: sum of `max` over a common window | Proved, 1:1 forwarding | 5 |
| Drop at a resampling node (timer, `sync:`) | Not composable | 5 |
| `max_consecutive` along a route | Not composable | 5 |
| Data age along a route | Proved | 6 |
| FTTI: fdti + frti ≤ ftti | Definition | 7 |
| Appendix A (Bernoulli, Poisson) | Estimator, non-normative | none |

## Assumptions

- **A1 (bounds hold).** Every hop and path on the route satisfies its own
  bound in σ: each take of a message on hop e is within T(e) of its publish,
  each activation of P publishes within L(P) of its take.
- **A2 (no loss of the message composed).** Latency and age compose for a
  message that is delivered. Loss is `drop`'s subject, composed separately
  (theorem 5); a lost message has no latency, and the next one that is
  delivered starts its own.
- **A3 (causality).** A node's output "reflects" an input change iff the
  activation that publishes it took a message carrying the change, directly
  or through a sampled cache read. A newer value counts only if it carries the
  change's input message or a later one that shows the change too. Being newer
  in the cache is not enough (theorem 2, premise K).

## Theorem 1: series latency

*Statement.* For an event-triggered route N₀ →e₁→ N₁ → … →e_k→ N_k, an input
change at t₀ that N₀'s path P₀ takes is reflected in N_k's output by
t₀ + L(P₀) + Σᵢ (T(eᵢ) + L(Pᵢ)).

*Proof.* By induction on k. For k = 0, A1 gives the publish within L(P₀) of
the take. Suppose N_{k−1} publishes the reflecting message m at
t ≤ t₀ + L(P₀) + Σ_{i<k} (T(eᵢ) + L(Pᵢ)). By A1 and A2, N_k takes m by
t + T(e_k); its path P_k is triggered by that take (event-triggered route), so
it publishes within L(P_k). By A3 that output reflects the change. ∎

The derivation's per-path attribution (phase 67) charges L of the path that
produced the traversed output, which is what the theorem uses; the node-wide
maximum it charged before is an upper bound and was conservative.

## Theorem 2: a timer boundary

*Statement.* If N's path P is timer-triggered with period P and release jitter
J, and reads its input from a sampled cache, then a value written into the
cache at t is reflected in an output of P by t + P + J + L(P), given two
premises (#69):

- **K (the cache keeps the change).** Every value taken into the cache from t
  to t + P + J + L(P), the latest read, reflects the change as well. A cache
  fed by a fast and a slow branch can break this: the slow branch overwrites
  the new value with one made from an older input.
- **S (the timer has started).** Some tick is at or before t + P. A change
  that arrives before the timer has started belongs to the startup transient,
  not to this bound.

*Proof.* Nominal releases are at kP + φ; the actual release of tick k lies in
[kP + φ, kP + φ + J] (definition of J). Let k be the least index with
kP + φ ≥ t. If k > 0 then kP + φ < t + P; if k = 0 it is the first tick, by
t + P under S. So tick k is released by t + P + J. Tick k reads the cache
after t, so it reads the value or a newer one, which also reflects the change
under K, and publishes within L(P) (A1). If some
earlier tick k−1 is released late, after t, it reads the value sooner, which
only shortens the bound. ∎

Without a stated J the bound is unverified (2.3 rule 3), never taken as J = 0.

## Theorem 3: fork-join and fan-in

*Statement.* Let a change at t₀ reach node N over branches b₁ … b_n, each
bounded by B_j (theorems 1 and 2). (a) If N's path has `sync:`, its output
reflects the change by t₀ + max_j B_j + L(P). (b) Without `sync:`, the first
output reflecting the change is by t₀ + min_j B_j + L(P); the derivation's
max_j B_j + L(P) is an upper bound of it.

*Proof.* (a) A synchronised path emits once per matched set, so the first
output containing every branch's reflecting message is no earlier than the
last arrival, and by A1 no later than max_j B_j + L(P) after t₀. (b) Without
`sync:` each arrival triggers the path, so the earliest arrival, by
min_j B_j, triggers an output that reflects the change; min ≤ max. ∎

The fan-in case is therefore *conservative*: correct, not tight. It is kept
because the requirement is per route (contract-semantics 4.3), and a route
names one branch.

Since v0.3.54 (register K37) the chain says which bound it states. Under
`route: latest` (the default) t₁ is the time every branch has delivered,
and (b)'s max_j B_j + L(P) is that bound, tight. Under `route: earliest`
t₁ is the first reflecting output, and the derivation takes (b)'s
min_j B_j + L(P), tight too; at a `sync:` path (a) holds under both. (b) is
about a path that its inputs trigger. Where the branches lead into a cache that
P samples, directly or after meeting in a path that forwards both, the first
arrival can be overwritten by an older value (theorem 2, premise K), so the
earliest route also takes max_j B_j there (#71). For both routes that rests on
two premises no contract key states, so a report has to name them (#72):

- **Order.** Each hop and each path keeps the order. By max_j B_j every branch
  has delivered the change, but the cache holds the last value to *arrive*: if
  two messages were swapped, that can be the older one, and it stays until the
  next arrives. Without the order, the bound also needs one more value within
  some O after max_j B_j, and is O longer; the cache's own `max_outage` gives
  O, where values keep coming. It then also needs every output of an
  activation within L(P), not only one.
- **No other writer.** Nothing off the route writes the cache, directly or by
  triggering a path upstream of it.

The same choice applies where the branches end at two publishers of the
chain's output: max over the ends for latest, min for earliest.

## Theorem 4: rate propagation

*Statement.* Over any interval [0, τ), the number of activations of an
input-triggered path without `sync:` is the sum of the messages it takes on
its inputs; with `sync:` it is at most the minimum over its inputs. Hence the
long-run rates are the sum and the minimum of the input rates (where they
exist), and several publishers on one topic add.

*Proof.* Without `sync:`, a subscription callback runs once per message taken
on each topic it is registered for, so activations = Σ takes. With `sync:` an
output requires one message from each input in a matched set and consumes
them, so activations ≤ min takes. Several independent publishers each
contribute their own publishes to the topic's count. Dividing by τ and taking
the limit gives the rates. ∎

A `once`, `aperiodic` or cyclic contributor has no rate the contract
determines; any such contributor makes the derivation `Unknown`, never 0
(`types::consequence`).

## Theorem 5: drop along a route

**Superseded (v0.3.48, register K35).** `drop` is refused; loss is stated in
time and composes by theorem 8. Kept for the record.

Definition (4.3): a stream satisfies `drop { max: N, in: W }` iff in every W
consecutive messages at most N are lost.

*Statement (series, 1:1 forwarding).* Let hops e₁ … e_k carry one message
stream end to end, each node forwarding every message it takes exactly once
(an input-triggered path with one input and no `sync:`). If each hop satisfies
`{ max: Nᵢ, in: W }` with a common W, the route satisfies
`{ max: Σᵢ Nᵢ, in: W }` measured in source messages.

*Proof.* Take any W consecutive source messages. Hop e₁ sees all of them and
loses at most N₁. Hop eᵢ sees a subsequence of them, which is a set of at most
W consecutive messages of the stream eᵢ carries (forwarding keeps order and
drops only what an earlier hop lost), so by its bound it loses at most Nᵢ of
them. A source message is lost end to end iff some hop lost it; by the union
bound at most Σᵢ Nᵢ are. ∎

*Not composable.* (i) At a resampling node (a timer reading a cache, or a
`sync:` path) output messages do not correspond to input messages, so a loss
upstream is not a loss downstream and the window does not transfer; the
chain's `drop` is then the downstream topic's own. (ii) `max_consecutive`:
runs at different hops can interleave, so no bound on the route's longest run
follows from the hops' K alone beyond the window bound above (a run of length
r in one window implies r ≤ Σ Nᵢ). The rule built on it therefore compared
only `max`/`in`, and a route's `max_consecutive` was judged at run time only.

## Theorem 6: data age

Definition: the age of a take recv(N, E, m, t) is t − stamp(m). Since
v0.3.48 no key bounds it directly (`max_age` is refused); at one subscriber
it is at most `max_latency + max_outage` (4.3), and along a route it is
bounded as follows.

*Statement.* Along a route whose stamps are carried (a node republishes the
stamp it took), age at the last subscriber is at most the source's age at
publish plus Σ over hops of T(eᵢ) and over intermediate paths of their
traversal bound (L for an event-triggered path; P + J + L for a timer path,
theorem 2), plus, for each sampled hop, the producer's longest gap between two
publishes, 1/f + tol (`min_rate`, 4.3).

*Proof.* The stamp is fixed at the source, so age grows exactly by the time
between the source publish and the take. Theorems 1 and 2 bound that time for
the message that carries the stamp. At a sampled hop the cache may hold a
value published up to one inter-publish gap before the read, which the
`min_rate` definition bounds by 1/f + tol. Summing gives the bound. ∎

## Theorem 8: outage along an event chain (v0.3.48)

Definitions (4.3): a take is on time when it lands within its subscriber's
`max_latency`; `max_outage` at subscriber S bounds every interval with no
on-time take at S.

*Statement.* Let H be a subscriber on an event chain's route and E the
chain's last subscriber, reached from H through event-triggered paths, and
let L(H → E) be the latency from a take at H to the take at E it causes:
the paths' `max_latency` and the hops' transport (theorem 1; P + J + L for a
timer path, theorem 2). If H takes nothing on time for O(H), E may take
nothing on time for up to O(H) + L(H → E). So E's bound holds over that
hop only if O(H) + L(H → E) ≤ O(E).

*Proof.* Every on-time take at E after a point t is caused by a take at H no
earlier than t − L(H → E) (the route is the only one through H, and each
hop forwards). A silence at H over [a, a + O(H)) therefore admits a silence
at E over [a + ℓ_min, a + O(H) + L(H → E)), whose length reaches
O(H) + L(H → E) − ℓ_min; with ℓ_min = 0, the worst case, it is
O(H) + L(H → E). ∎

`outage-tightness` is this inequality per hop (`check::rules::outage_tightness`,
`judge_hop`). It is a necessary condition for E's bound, not a sufficient
one: losses on the last hop alone also open outages at E, and what each hop
does alone does not bound the chain. Take two hops that each go silent for at
most O behind a healthy publisher. Joined, they can take turns, the second
losing exactly what the first lets through, and E never takes anything. (E's
own `max_outage` is then breached: it bounds E's silence by definition. It is
the evidence about each hop alone that does not carry over.)

The sufficient condition is rlm #36. It needs how often a hop's outages begin
(register K39), as a premise that holds whatever traffic the hop is given.
`sub.outages` (since v0.3.55) is not that premise as it stands: it is defined
on the takes at the subscriber, so at E it assumes the conclusion, and
measured hop by hop behind healthy publishers it fails as above.

## Theorem 7: fault tolerance time

`hazards.ftti` is defined (4.3) as fdti + frti ≤ ftti, with fdti the fastest
reacting detector's bound and frti the reaction walk (theorems 1 and 2 over
reaction edges) plus the safe state's settle. There is nothing to prove beyond
theorems 1 and 2: the checker's `fault-reaction-time` is that inequality.

## What this changes

- `contract-theory.md` cites these theorems; Appendix A is marked
  non-normative (register K1, K3).
- A rule marked *conservative* stays; a future tighter rule must prove itself
  here first.
- The loss-count scope check was sound only under theorem 5's 1:1
  forwarding (register K5); since v0.3.48 its successor is theorem 8's
  `outage-tightness`.
