# e-fixed 0.1 specification

## 1. State and update

State: bet index `k` (1..=15, `λ = k/16`), `L: i64` (log2 wealth in Q16,
starting at 0), step and win counts.

- `LW[k] = ⌊2^16 · log2(1 + k/16)⌋`, `LL[k] = ⌊2^16 · log2(1 − k/16)⌋`,
  computed exactly: for integer `a ≥ 1`,
  `⌊2^16 · log2(a/16)⌋ = bitlen(a^65536) − 1 − 2^18`.
- `observe(won)`: `L += won ? LW[k] : LL[k]`.
- `observe_bits(evidence, n)`: `n ≤ 64`, bits at position `≥ n` zero;
  `L += w·LW[k] + (n − w)·LL[k]` with `w = popcount(evidence)`.
- Any overflow of `i64` is an error; `L` is left unchanged.

## 2. Validity

Under the null (each outcome won with probability `≤ 1/2` given the past),
`W_t = Π (1 ± λ)` is a non-negative supermartingale with `W_0 = 1`, and
`P(∃t: W_t ≥ 1/α) ≤ α` (Ville). Because every table entry is rounded down,
`L_t / 2^16 ≤ log2 W_t` for every path, so `{L_t ≥ T} ⊆ {W_t ≥ 1/α}`
whenever `T ≥ 2^16 · log2(1/α)`.

## 3. Thresholds

- `for_alpha_pow2(b)`: `T = b · 2^16`, exact, `b ≤ 46`.
- `for_alpha(num, den)` (`0 < num ≤ den`): with `e = ⌊log2(den/num)⌋`, the
  fractional part is found by 16 rounds of squaring a 62-bit fixed-point
  mantissa, rounding up at every step, which yields `V ≥ ⌊2^16·log2(den/num)⌋`;
  the result is `V + 1`, or `e · 2^16` exactly when `den/num` is a power of
  two. So `T ≥ ⌈2^16 · log2(den/num)⌉`, and equality holds on every tested
  value.
- `crossed(T)` is `L ≥ T` (inclusive).

## 4. Combining

- `mean_lower(Ls) = max(Ls) − for_alpha(1, n)`: a lower bound on
  `log2(mean of 2^{L_i/2^16})`, valid under any dependence.
- `product(Ls) = Σ L_i`: the product of e-values, valid only for streams
  declared independent (or sequential).

## 5. Wire

`cert()` = `{kind: "e-fixed/log2-wealth", unit: "q16-log2", bound: L/2^16}`;
`verdict(T)` = `ACCEPT` if crossed, else `REFUSE-EVIDENCE` with that cert.

## 6. Compatibility

Tables, evidence encoding and arithmetic are gate profile G0 of the paper
12 ledger contract v0 (§5.2).
