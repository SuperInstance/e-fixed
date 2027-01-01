# e-fixed

Anytime-valid evidence in integer fixed point, for places with no floats:
microcontrollers, consensus code, anything that must replay bit for bit.
It answers one question about a stream of win/loss outcomes, "is the win rate
above one half?", and lets you look after every outcome and stop whenever you
like without inflating the false-alarm rate.

![Sixteen wealth paths: under a fair coin they drift down, with a real edge they climb through the 1/α line](docs/figures/wealth.svg)

**What it is for.** You have a monitor that sees one yes/no outcome at a time
(did the patch help, did the probe succeed, did the guess beat the baseline)
and you want to raise an alarm as soon as the evidence is strong enough, at a
stated false-alarm rate α, on hardware with no floating point or where two
machines must compute the same bits. The update is one table lookup and one
`i64` addition.

**What it is not.** It is not a general statistics library: outcomes are
binary, the bet is a fixed fraction chosen in advance, and the null is "each
outcome is won with probability at most 1/2". For means of values in [0, 1],
adaptive bets, two-sided tests and confidence sequences in `f64`, use
[`e-process`](https://crates.io/crates/e-process); for many hypotheses arriving
over time, use [`seqe-guard`](https://crates.io/crates/seqe-guard). See also
[What this version does and does not do](#what-this-version-does-and-does-not-do).

- update: one table lookup and one `i64` add; no float, no division, no allocation
- `no_std`, MSRV 1.70, depends only on `honest-core`

## Quick start

```toml
[dependencies]
e-fixed = "0.1"
```

```rust
use e_fixed::{combine, Bet, EFixed, Threshold};

let alpha = Threshold::for_alpha(1, 100).unwrap(); // α = 1/100, rounded up
let mut e = EFixed::new(Bet::new(8).unwrap()); // bet λ = 8/16 = 1/2 of wealth

// Outcomes arrive one at a time; look after every one and stop when convinced.
let outcomes = [
    true, true, false, true, true, true, true, true, true, true, true, true, true, true, true,
];
for won in outcomes {
    e.observe(won).unwrap();
    if e.crossed(alpha) {
        break; // stopping on a peek keeps the false-alarm rate <= 1/100
    }
}
println!("threshold     T = {} (Q16 log2 units)", alpha.q16());
println!(
    "after {} outcomes ({} won): L = {}  ->  log2 wealth = {:.4}",
    e.steps(),
    e.wins(),
    e.log2_q16(),
    e.log2_q16() as f64 / 65536.0
);
println!("verdict: {}", e.verdict(alpha).code());
assert!(e.crossed(alpha));
assert_eq!(e.verdict(alpha).code(), "ACCEPT");

// A batch of 16 outcomes packed as bits (the ledger contract's evidence field).
let mut b = EFixed::new(Bet::new(8).unwrap());
let score = b.observe_bits(0b1111_1111_1111_1111, 16).unwrap(); // 16 of 16 won
println!("16 of 16 won as one batch: score = {score}");

// Several correlated monitors: average the e-values (valid under any dependence).
// In log2 units the result is a lower bound that errs low.
let combined = combine::mean_lower(&[b.log2_q16(), -40_000, 120_000]).unwrap();
println!("mean of three monitors, lower bound: {combined}");
assert!(combined <= b.log2_q16());
```

`cargo run --example quick_start` runs exactly this and prints:

```text
threshold     T = 435412 (Q16 log2 units)
after 15 outcomes (14 won): L = 471168  ->  log2 wealth = 7.1895
verdict: ACCEPT
16 of 16 won as one batch: score = 613376
mean of three monitors, lower bound: 509503
```

The 14th outcome left the process just short; the 15th carried it over. The
[worked example](#a-worked-example) follows these numbers by hand.

## The idea, from intuition to equations

### The intuition: betting against the null

*This section is shared, word for word, by the three evidence crates
(`e-fixed`, `e-process`, `seqe-guard`).*

Someone claims a coin is fair; you suspect it favours heads. Instead of
computing a p-value, bet against the claim. Start with wealth 1. Before each
toss, stake part of your current wealth on heads at the odds the claim calls
fair. If the claim is true, no betting strategy can be expected to make money:
your wealth is a fair game at best. If the claim is false, a sensible strategy
grows your wealth multiplicatively. So **wealth is evidence**: it measures how
badly the claim would lose to you, and a wealth of 1/α is evidence at level α.

The guarantee that makes this useful is **Ville's inequality** (1939): wealth
that starts at 1 and is a fair game (or worse) under the claim ever reaches
1/α with probability at most α. "Ever" is the point. You may look after every
observation and stop the first time wealth reaches 1/α, or stop for any other
reason, and the false-alarm rate is still at most α. A classical p-value has
no such property: checked after every observation, it eventually dips below α
even when the claim is true.

The words, made precise:

- An **e-value** is a number E ≥ 0 whose expected value under the null is at
  most 1. Markov's inequality gives P(E ≥ 1/α) ≤ α.
- A **test supermartingale** is wealth W₀ = 1, W_t ≥ 0, with
  E[W_t | past] ≤ W_{t−1} under the null. Its value at any stopping time is an
  e-value (**optional stopping**), and Ville's inequality says
  P(W_t ≥ 1/α for some t) ≤ α.
- A **bet cap** bounds what one observation can cost before any data is seen:
  if every factor W_t / W_{t−1} is at least ε > 0, no single bad sample can wipe
  out the evidence.

| | `e-fixed` | `e-process` | `seqe-guard` |
|---|---|---|---|
| Question | one stream of wins and losses: is the win rate above 1/2? | one stream of values in [0, 1]: is the mean m, and where is it? | many hypotheses arriving over time: how many of the ones I pick are real? |
| Wealth kept as | `i64`, log2 in Q16, tables rounded down | `f64` log-wealth | `f64` log of a product of your e-values |
| Bet | fixed fraction λ = k/16 | adaptive (aGRAPA, plug-in) or fixed | you supply e-values (or p-values and a calibrator) |
| Answer | `ACCEPT` / `REFUSE-EVIDENCE` with a certificate | e-value, anytime p-value, confidence sequence | lower bound on true discoveries in any chosen set |
| Bet cap | built in: a loss costs at most −log2(1 − k/16) bits, at most 4 | every factor ≥ 1 − c inside; `guarded(ε)` for outside e-values | `observe_*_guarded(ε)` for outside e-values |
| Runs on | `no_std`, no float, no allocation | `std` | `std`; Python and TypeScript ports |
| Pick it when | bits must replay exactly, or there is no FPU | you want general sequential statistics | you test many things and choose what to report after looking |

### Definitions

- **Outcome** X_t ∈ {win, loss}. The **null** H₀: given everything before
  step t, P(win at t) ≤ 1/2.
- **Bet** λ = k/16 for k in 1..=15 (`Bet::new(k)`).
- **True wealth** W_t = (1 + λ)^(wins) · (1 − λ)^(losses) after t outcomes, W₀ = 1.
- **Tables** `LW[k] = ⌊2¹⁶ · log2(1 + k/16)⌋` and `LL[k] = ⌊2¹⁶ · log2(1 − k/16)⌋`,
  computed exactly with integers: `⌊2¹⁶ · log2(a/16)⌋ = bitlen(a^65536) − 1 − 2¹⁸`.
- **Integer log-wealth** L_t = Σ (`LW[k]` per win, `LL[k]` per loss), an `i64` in
  Q16 units: L_t / 2¹⁶ is in bits (`EFixed::log2_q16`).
- **Threshold** T, an integer with T ≥ 2¹⁶ · log2(1/α) (`Threshold::for_alpha`,
  rounded up). The process **crosses** when L_t ≥ T (`EFixed::crossed`).

### The precise statements

**1. Wealth is a test supermartingale under the null.** *Proven.* With
p_t = P(win at t | past) ≤ 1/2,
E[W_t / W_{t−1} | past] = p_t(1 + λ) + (1 − p_t)(1 − λ) = 1 + λ(2p_t − 1) ≤ 1.
Every factor is at least 1 − 15/16 = 1/16 > 0.

**2. Ville's inequality.** *Theorem (Ville 1939; cited from memory).* For a
test supermartingale, P(W_t ≥ 1/α for some t) ≤ α.

**3. Rounded down, the integer process stays valid** (Proposition 7 of the
fleet math doc). *Proven; the table property is checked for all 30 entries.*
Every table entry is at most the true increment, so, summing along any path,
L_t ≤ 2¹⁶ · log2 W_t at every t. Hence

```text
{ L_t ≥ T }  ⊆  { W_t ≥ 2^(T/2^16) }  ⊆  { W_t ≥ 1/α }
```

and Ville's bound carries over unchanged: P(L_t ≥ T for some t) ≤ α. This is
**refusal lean**: each rounding moves the decision toward refusing, so it can
cost power and never correctness. The tables are checked to be exact floors
by big-integer tests here and against exact log2 at 60 digits by the math
doc's `t1_lean.py`; the gap of every entry is printed [below](#measured-not-claimed).

![Left: all 30 table gaps lie in [0, 1). Right: the accumulated gap along a path stays under one unit per outcome](docs/figures/rounding.svg)

**4. The price of leaning is under one unit per outcome.** *Proven (each gap
is below 1); tested on 3,000 random property cases.* L_t > 2¹⁶ · log2 W_t − t,
so after n outcomes the integer wealth is more than 2^(−n/65536) times the true
wealth: in the worst case, half of it after 65,536 outcomes. Thresholds are
rounded the other way (up) for the same reason. Rounding to nearest would put
some entries above the true value (`LW[14]`, with gap 0.98, would round up),
and then the inclusion above, and the proof with it, would fail.

**5. Because L lives on a lattice, false alarms can be computed exactly.**
*Read from code; computed.* After t outcomes with w wins,
L_t = w · `LW[k]` + (t − w) · `LL[k]`, so the probability of having crossed by
time t is a finite sum over (t, w), which the proving ground computes by
dynamic programming instead of simulation. For λ = 1/2 and α = 1/32 under a
fair coin it is 0.0262, flat after the first couple of hundred outcomes:
Ville's α = 0.0312 holds with room, and the room is overshoot (the walk jumps
past T rather than landing on it).

![Exact probability of a false alarm by time t, with two Monte Carlo estimates and Ville's bound](docs/figures/ville.svg)

**6. Which bet: the growth rate.** *Proven (calculus); measured exactly.*
Under win rate p the log-wealth grows on average by
g = p · log2(1 + λ) + (1 − p) · log2(1 − λ) bits per outcome, which is largest at
λ = 2p − 1, the Kelly bet (Kelly 1956, cited from memory). Betting too much
makes g negative even when the null is false: at p = 0.6, λ = 1/2 drifts down.
When g > 0, Wald's identity gives E[outcomes to cross] ≥ T / g, with
T = log2(100) = 6.64 bits at α = 1/100.

**7. Combining monitors.** *Proven; tested on 2,000 random cases.* The mean of
e-values is an e-value under any dependence. Since the mean of n numbers is at
least their maximum divided by n, `combine::mean_lower` returns
max L_i − ⌈2¹⁶ · log2 n⌉, a lower bound that errs low. `combine::product`
(Σ L_i) is an e-value only for streams declared independent or sequential.

### A worked example

The quick start bets λ = 1/2 at α = 1/100.

- Threshold: 2¹⁶ · log2(100) = 435411.75, rounded up to T = 435412.
- A win adds `LW[8]` = 38336 (the true value is 38336.10, since log2 1.5 = 0.58496);
  a loss adds `LL[8]` = −65536, exactly one bit down, since log2 0.5 = −1.
- After 14 outcomes (13 wins, 1 loss): L = 13 · 38336 − 65536 = 432832 < T.
  In wealth, 1.5¹³ · 0.5 = 97.3, just short of 100.
- After 15 outcomes (14 wins): L = 471168 ≥ T, so the verdict is `ACCEPT`.
  The wealth is 1.5¹⁴ · 0.5 = 146.0, and log2 146.0 = 7.19 bits; the integer
  process reports 7.1895, a hair below.
- Sixteen straight wins as one batch: 16 · 38336 = 613376.
- Averaging three monitors with L = 613376, −40000 and 120000:
  613376 − ⌈2¹⁶ · log2 3⌉ = 613376 − 103873 = 509503.

## Measured, not claimed

Every table here is printed verbatim by
`cargo run --release --example proving_ground` (about a second). "Exact"
columns come from dynamic programming over the lattice of statement 5 (f64
sums). Monte Carlo runs use SplitMix64 or, to replay the fleet math doc's
`t1_lean.py`, MT19937 seeded as Python's `random.seed(1)`.

**The 30 table entries.** The true value is 2¹⁶ · log2(1 ± k/16) in f64, shown
to four places; the exact check is in `tests/tables.rs`.

| k | λ = k/16 | LW[k] (win) | true | gap | LL[k] (loss) | true | gap |
|---|---|---|---|---|---|---|---|
| 1 | 0.0625 | 5731 | 5731.9648 | 0.9648 | -6103 | -6102.0179 | 0.9821 |
| 2 | 0.1250 | 11136 | 11136.2049 | 0.2049 | -12626 | -12625.1878 | 0.8122 |
| 3 | 0.1875 | 16248 | 16248.1775 | 0.1775 | -19632 | -19631.9826 | 0.0174 |
| 4 | 0.2500 | 21097 | 21097.8796 | 0.8796 | -27200 | -27199.8976 | 0.1024 |
| 5 | 0.3125 | 25710 | 25710.9146 | 0.9146 | -35427 | -35426.6894 | 0.3106 |
| 6 | 0.3750 | 30109 | 30109.3106 | 0.3106 | -44439 | -44438.1204 | 0.8796 |
| 7 | 0.4375 | 34312 | 34312.1564 | 0.1564 | -54400 | -54399.7951 | 0.2049 |
| 8 | 0.5000 | 38336 | 38336.1024 | 0.1024 | -65536 | -65536.0000 | 0.0000 |
| 9 | 0.5625 | 42195 | 42195.7593 | 0.7593 | -78162 | -78161.1878 | 0.8122 |
| 10 | 0.6250 | 45904 | 45904.0174 | 0.0174 | -92736 | -92735.8976 | 0.1024 |
| 11 | 0.6875 | 49472 | 49472.3073 | 0.3073 | -109975 | -109974.1204 | 0.8796 |
| 12 | 0.7500 | 52910 | 52910.8122 | 0.8122 | -131072 | -131072.0000 | 0.0000 |
| 13 | 0.8125 | 56228 | 56228.6425 | 0.6425 | -158272 | -158271.8976 | 0.1024 |
| 14 | 0.8750 | 59433 | 59433.9821 | 0.9821 | -196608 | -196608.0000 | 0.0000 |
| 15 | 0.9375 | 62534 | 62534.2094 | 0.2094 | -262144 | -262144.0000 | 0.0000 |

Every gap is in [0, 1): no entry overstates the evidence, none understates it
by a whole unit, and the four exact powers of two are exact.

**False alarms under a fair coin**, the edge of the null, peeking after every
outcome and stopping at the first crossing:

| bet λ | α | threshold T (Q16) | outcomes watched | exact P(crossed) | Monte Carlo |
|---|---|---|---|---|---|
| 8/16 | 1/32 | 327680 | 400 | 0.0262 | 0.0263 (526/20000, SplitMix64 seed 2026) |
| 8/16 | 1/32 | 327680 | 400 | 0.0262 | 0.0256 (513/20000, t1_lean.py's coin flips) |
| 8/16 | 1/32 | 327680 | 1000 | 0.0262 | |
| 8/16 | 1/32 | 327680 | 10000 | 0.0262 | |
| 4/16 | 1/20 | 283242 | 300 | 0.0440 | 0.0442 (884/20000, the shipped test's runs) |
| 8/16 | 1/20 | 283242 | 300 | 0.0412 | 0.0428 (856/20000, the shipped test's runs) |
| 12/16 | 1/20 | 283242 | 300 | 0.0383 | 0.0401 (803/20000, the shipped test's runs) |

The second row agrees with the fleet math doc's t1 result ("crossing rate
0.0256 against α = 0.0312, 20,000 runs") to the count: driven by the same
MT19937 coin flips, this crate's `EFixed` crosses in the same 513 runs as
`t1_lean.py`'s re-implementation from the spec. The exact value shows the
true rate is 0.0262; 0.0256 was one Monte Carlo draw from it. The last three
rows are the shipped test `null_false_alarm_rate_with_optional_stopping`,
which asserts each rate is at most α plus three standard errors; all three
are below α itself.

**How the exact column is computed.** Under a fair coin only the number of
wins w matters, because after n outcomes L_n = w · `LW[k]` + (n − w) · `LL[k]`.
Let a_n(w) be the probability of w wins in n outcomes with no crossing yet,
a_0(0) = 1. A loss never crosses (`LL[k]` < 0), and a win crosses exactly when
(w + 1) · `LW[k]` + (n − w) · `LL[k]` ≥ T, so

```text
a_{n+1}(w)     += (1 − p) · a_n(w)                      (a loss)
a_{n+1}(w + 1) += p · a_n(w)    if that win stays below T
hit_{n+1}      += p · a_n(w)    if that win reaches T
P(crossed by t) = hit_1 + hit_2 + … + hit_t
```

For λ = 8/16, α = 1/32 (T = 327680, five bits exactly) and p = 1/2 this gives
0.0262 by t = 400 and the same to four places at t = 1,000 and t = 10,000,
against Ville's bound α = 1/32 = 0.0312. The recursion is exact; only its
sums are done in f64, whose rounding is far below the fourth decimal. It is
`exact()` in `examples/proving_ground.rs`, and the power table below uses the
same recursion with p ≠ 1/2.

**Power: how fast the bet finds a real edge** (α = 1/100, exact, 200 outcomes).
"Mean outcomes to cross" is over the runs that cross within 200.

| win rate p | bet λ | growth per outcome (bits) | P(cross within 200) | mean outcomes to cross | threshold ÷ growth |
|---|---|---|---|---|---|
| 0.5 | 8/16 | -0.2075 | 0.0082 | 36.8 | n/a (drifts down) |
| 0.6 | 3/16 | +0.0289 | 0.5093 | 134.6 | 229.6 |
| 0.6 | 8/16 | -0.0490 | 0.2524 | 74.3 | n/a (drifts down) |
| 0.75 | 4/16 | +0.1377 | 1.0000 | 49.3 | 48.3 |
| 0.75 | 8/16 | +0.1887 | 0.9997 | 36.7 | 35.2 |
| 0.75 | 12/16 | +0.1055 | 0.9337 | 47.4 | 63.0 |
| 0.9 | 8/16 | +0.4265 | 1.0000 | 16.4 | 15.6 |
| 0.9 | 13/16 | +0.5307 | 1.0000 | 13.2 | 12.5 |

The first row is the null itself: a false alarm in 0.82% of runs at α = 1%.
Where power is near 1 the mean is just above threshold ÷ growth, as Wald's
identity says it must be. Where power is well below 1 the mean counts only
the lucky early crossings, and the two columns do not compare. The Kelly bet
(3/16 at p = 0.6, 8/16 at p = 0.75, 13/16 at p = 0.9) has the highest growth
in its group, and over-betting at p = 0.6 halves the power. The shipped power
test (p = 0.75, λ = 1/2, 1,000 runs) sees 1000 of 1000 runs cross within 200
outcomes.

**What rounding down costs on one path** (fair coin, 10,000 outcomes,
SplitMix64 seed 11):

| bet λ | outcomes | true log2 wealth | integer L / 2^16 | gap (Q16 units) | gap per outcome |
|---|---|---|---|---|---|
| 1/16 | 10000 | -14.3288 | -14.4773 | 9732.9 | 0.973 |
| 8/16 | 10000 | -1953.1454 | -1953.1533 | 520.1 | 0.052 |
| 13/16 | 10000 | -7533.2601 | -7533.3176 | 3766.3 | 0.377 |

The cost per outcome is the average gap of the entries used. At λ = 8/16 only
wins cost anything (0.1024 units each), because `LL[8]` is exact.

**Floating point and low-precision formats.** The `rounding-budget/`
directory (a separate Cargo project that depends on this crate) runs the same
λ = 1/2 process with its log-wealth or its wealth kept in f32, FP8 (E4M3) and
NVFP4 under round-down, round-to-nearest and round-up, against this crate's
`EFixed` and an f64 control. Its README and `results/` give the measured step
budgets: in that sweep no round-down configuration had a false-alarm rate
above α, and two round-up configurations broke the guarantee within tens of
steps. It is a long
multi-threaded run (`rounding-budget/run.sh`), so its numbers are not
re-printed here.

### Proven against

- The tables equal the paper 12 ledger contract v0 tables (SPEC §5.2), and
  each entry is checked to be the floor (exact powers of two exactly).
- Thresholds equal the exact ceiling of `2^16·log2(1/α)` on 18 values of
  `α` computed with big integers (`tests/vectors/alpha-ceil.txt`).
- The contract's pinned 2,000-decision run: every recorded e-value and every
  per-class running sum `Λ_c` is reproduced.
- Properties: the integer log-wealth is never above the true log-wealth and
  never more than one Q16 unit per step below it; under a fair coin with
  optional stopping the false-alarm rate stays within `α` (20,000 runs each
  at λ = 1/4, 1/2, 3/4); the mean combiner is a lower bound.

## When to reach for it

- **A monitor on a microcontroller** that sees one yes/no outcome at a time and
  must raise an alarm at a stated false-alarm rate. The update needs no FPU and
  no divider; the state is a bet, one `i64` and two `u64` counters.
- **Evidence that two machines must agree on to the bit:** a ledger, a
  consensus step, a replayed log. Integers make the result platform-free; the
  ledger contract's gate profile G0 is this arithmetic.
- **An audit you can do exactly.** Because the process lives on a lattice, its
  false-alarm and power curves are finite sums (statement 5), not simulations.

**Look elsewhere** for means of bounded values, adaptive or two-sided bets,
confidence sequences, or e-values from outside (`e-process`); for many
hypotheses with post-hoc selection (`seqe-guard`); and for a fixed sample size
looked at once, where a classical test is more powerful.

**Cost.** `observe` is one table lookup, one checked `i64` addition and two
counter increments; `observe_bits` adds a popcount and two checked
multiplications. No allocation, no float, `no_std`. `Threshold::for_alpha`
runs 16 rounds of 128-bit squaring, once, at setup. The Python wheel
(`python/`) wraps the same integers.

## How it fits the fleet

Evidence leaves as an `honest_core::Cert` (`e-fixed/log2-wealth`,
`q16-log2`) and decisions as an `honest_core::Verdict` whose refusal is
`REFUSE-EVIDENCE`. Use it as the evidence step of a ledger gate, or feed it
the outcomes of an `honest-silence` watch or a `seqe-guard` family. For
float statistics and confidence sequences, see `e-process`.

In the terms of the fleet math doc ("The mathematics under the fleet"), the
certificate is an **honest quantity**: a certified lower bound on log-wealth,
never a point estimate that could be high. The tables are the doc's example
of **refusal lean**, and statement 3 is its Proposition 7. The crate
implements row 7 of the doc's table, "E-processes and anytime validity, with
a bet cap"; here the cap is built in, since a loss costs at most
−log2(1 − k/16) bits, fixed before any data arrives. Until the threshold is
crossed the verdict is `REFUSE-EVIDENCE` carrying the certificate, so a
reader can tell "not enough evidence yet" from every other refusal.

## What this version does and does not do

Checked against e-fixed 0.1.1 (commit 270c16d) on 2027-01-01:

1. **Binary outcomes and a null of one half only.** The update multiplies by
   1 ± λ, which is a fair bet only against "win probability at most 1/2". A
   null such as "the success rate is at most 0.9" needs other odds and is not
   provided.
2. **One-sided, fixed bet.** It detects a win rate above 1/2, not below, and
   λ never adapts. Choose k from the edge you expect to detect (statement 6);
   a bet that is too large can drift down even when the null is false.
3. **No confidence sequence and no estimate.** It answers "yes" or "not yet";
   it does not say how large the win rate is.
4. **`mean_lower` is loose by up to log2 n bits**, because it bounds the mean
   by the maximum divided by n. It is valid, not tight.
5. **"Rounding to nearest would void the guarantee"** (the earlier README)
   means the proof would no longer apply, not that a measured false-alarm
   rate would exceed α; no run of these Q16 tables rounded to nearest was
   made. The `rounding-budget/` experiment (below) does show upward rounding
   breaking the guarantee in coarser number formats.
6. **Overflow is an error, not saturation**: an update that would leave `i64`
   returns `Overflow` and leaves the state unchanged.

## Reproduce the numbers and figures

```text
cargo test                                      # 12 tests, the README's code among them
cargo run --example quick_start                 # the quick start above
cargo run --release --example proving_ground    # every table in this README
python3 docs/figures/make_figures.py            # redraw the figures from the same run
```

The figure script needs only the Python standard library; `docs/figures/svgkit.py`
draws the SVGs.

## References

Cited from memory, not re-checked against the sources.

- J. Ville. *Étude critique de la notion de collectif.* Gauthier-Villars, 1939.
- J. L. Kelly Jr. A new interpretation of information rate. *Bell System Technical Journal* 35(4), 917–926, 1956.
- A. Wald. *Sequential Analysis.* Wiley, 1947.
- G. Shafer, V. Vovk. *Game-Theoretic Foundations for Probability and Finance.* Wiley, 2019.
- V. Vovk, R. Wang. E-values: calibration, combination and applications. *Annals of Statistics* 49(3), 1736–1754, 2021.
- I. Waudby-Smith, A. Ramdas. Estimating means of bounded random variables by betting. *JRSS B* 86(1), 1–27, 2024.
- The fleet's own: "The mathematics under the fleet" (2026-12-29), Proposition 7 and test t1; paper 12 ledger contract v0, §5.2.

## Licence

MIT.
