# e-fixed

Anytime-valid evidence in integer fixed point, for places with no floats:
microcontrollers, consensus code, anything that must replay bit for bit.

A betting e-process bets a fraction `λ = k/16` of its wealth on each binary
outcome. Under the null (each outcome won with probability at most 1/2,
given the past) the wealth is a non-negative supermartingale, so by Ville's
inequality the chance it *ever* reaches `1/α` is at most `α`: look after
every outcome, stop whenever you like.

`e-fixed` keeps `log2(wealth)` as an `i64` in Q16. The win and loss
increments are tabulated **rounded down** (computed exactly with big
integers, `⌊2^16·log2(a/16)⌋ = bitlen(a^65536) − 1 − 2^18`), so the integer
log-wealth never exceeds the true one: the integer process is dominated by
the true supermartingale and the guarantee carries over. Thresholds are
rounded **up**. Rounding to nearest would void the guarantee; rounding down
costs at most one part in 2^16 per outcome.

- update: one table lookup and one `i64` add; no float, no division, no allocation
- `no_std`, MSRV 1.70, depends only on `honest-core`

## Example

```rust
use e_fixed::{combine, Bet, EFixed, Threshold};

let alpha = Threshold::for_alpha(1, 100).unwrap(); // α = 1/100, rounded up
let mut e = EFixed::new(Bet::new(8).unwrap()); // λ = 1/2

// a probe reports whether each update helped (bit i = outcome i)
e.observe_bits(0b1111_1111_1111_1111, 16).unwrap(); // 16 of 16 won
assert!(e.crossed(alpha));
assert_eq!(e.verdict(alpha).code(), "ACCEPT");

// several correlated monitors: average the e-values (valid under any
// dependence); in log2 units this is a lower bound that errs low
let combined = combine::mean_lower(&[e.log2_q16(), -40_000, 120_000]).unwrap();
assert!(combined <= e.log2_q16());
```

## Proven against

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

## How it meshes

Evidence leaves as an `honest_core::Cert` (`e-fixed/log2-wealth`,
`q16-log2`) and decisions as an `honest_core::Verdict` whose refusal is
`REFUSE-EVIDENCE`. Use it as the evidence step of a ledger gate, or feed it
the outcomes of an `honest-silence` watch or a `seqe-guard` family. For
float statistics and confidence sequences, see `e-process`.

## Licence

MIT.
