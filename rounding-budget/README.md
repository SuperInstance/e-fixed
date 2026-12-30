# rounding-budget

Experiment #2 from `reports/groundbreaking-experiments.md`: **the
rounding-induced false-discovery boundary** — how many sequential steps of a
true-null e-process before floating-point rounding alone breaks the exact
e-process guarantee, toward a *rounding-safe step budget certificate*.

CPU-only, Rust, no external crates besides `e-fixed` (path dependency; the
canonical crate lives at `~/e-fixed`, this directory is inside
`fleet-handoff/data/rounding-budget` and the published copy sits in
`e-fixed/rounding-budget/`).

## The process

`e-fixed` betting e-process with `lambda = k/16 = 8/16 = 1/2`:

- wealth starts at 1; each binary outcome multiplies wealth by `1+lambda = 1.5`
  on a win and `1-lambda = 0.5` on a loss;
- true null: fair coin, `E[ratio] = 0.5*1.5 + 0.5*0.5 = 1` (a martingale);
- `alpha = 0.05` (1/20); reject when wealth >= 20, i.e. log2-wealth >= log2(20)
  = 4.321928094887362;
- exact reference: `e_fixed::EFixed` (Q16 log2 table, increments rounded down,
  threshold rounded up via `Threshold::for_alpha(1, 20)`);
- FP64 control: `log2` increments `log2(1.5)` and `-1` accumulated in f64.

Every model at a given seed consumes the same deterministic xorshift64* outcome
stream, so drift is a paired comparison against the FP64 control at the same N.

## Models and exactly where rounding is applied

`src/lib.rs` defines 16 configurations = 9 model kinds x policies:

| model kind | state | where rounding is applied |
|---|---|---|
| `exact-int-q16` | e-fixed `i64` Q16 log2-wealth | e-fixed's precomputed table increments, rounded **down** to 2^-16 (one table lookup + add per step) |
| `log-f64` | f64 log2-wealth | none (control; native RNE) |
| `log-f32` | f32 log2-wealth | increments and accumulator in binary32 (RNE) |
| `log-e4m3-{down,nearest,up}` | f64 sum | the two fixed log2 increments rounded to FP8 E4M3FN under the policy; sum in f64 |
| `log-nvfp4-{down,nearest,up}` | f64 sum | the two fixed log2 increments quantized as one NVFP4 block (E4M3 scale + power-of-two global scale + E2M1 grid), scale and grid rounded under the policy; sum in f64 |
| `prod-f64` | f64 running product | none (control; native RNE) |
| `prod-f32` | f32 running product | product stored/updated in binary32 (RNE) |
| `prod-e4m3-{down,nearest,up}` | running product | **per step**: exact f64 product then round to E4M3 under the policy |
| `prod-nvfp4-{down,nearest,up}` | running product | **per 16-step block**: up to 16 exact f64 products from the previous block's decoded state; one E4M3 block scale (rounded under the policy) + power-of-two global scale; each item rounded to scale*E2M1 under the policy; the decoded 16th value seeds the next block |

Policies: `down` = toward -infinity (conservative: positive wealth rounds
toward 0, negative log-increments round more negative); `up` = away from
-infinity; `nearest` = ties-to-even. Exact grid points are never moved.
E4M3 overflow saturates at +/-448; E4M3 underflow flushes to 0; NVFP4 uses
the reference quantizer's anti-degeneracy minimum scale 1/512. Base grid:
E2M1 `{0, 0.5, 1, 1.5, 2, 3, 4, 6}`; E4M3FN 4-bit exponent bias 7, 3-bit
mantissa, max 448.

For the fixed-increment log models the rounded constants at lambda = 1/2 are
(printed by `cargo run --release --bin constants`):

```
log-e4m3-down: win=0.5625 loss=-1
log-e4m3-nearest: win=0.5625 loss=-1
log-e4m3-up: win=0.625 loss=-1
log-nvfp4-down: win=0.46875 loss=-0.9375
log-nvfp4-nearest: win=0.515625 loss=-1.03125
log-nvfp4-up: win=0.6875 loss=-0.6875
```

## The sweep

- null (fair coin): main phase `N = 10^3..10^9` (checkpoints at every decade),
  32 seeds per configuration; wide phase 256 seeds at `N = 10^7` to sharpen the
  type-I rate estimate; 14 CPU threads on the Jetson Thor (measured ~9 cores
  average; wall 7:05, CPU 3680 s).
- alternative (power): `p_win = 3/4`, 200 seeds, up to 5000 steps, same configs.

Run: `./run.sh` (builds release, runs the binary, runs `analyze.py`).

## Outputs

- `results/null_runs.csv` — per (config, seed): first_cross, max_log2, final_log2
- `results/null_checkpoints.csv` — log2-wealth at each decade checkpoint
- `results/null_wide_runs.csv` — 256-seed N=10^7 runs
- `results/power_runs.csv` — p=0.75 power runs
- `results/summary.json` — per-config aggregates, crossing-by-N, drift-by-N,
  wide and power stats
- `results/n_critical.csv` — N_critical table with binomial p-values
- `results/certificate_spec.json` — rounding-safe step budget certificate
  {precision, rounding_policy, accumulator, N_safe_measured, N_critical, alpha,
  seeds, max_excursion_log2, drift_vs_fp64_log2_at_Nmax,
  theoretical_abs_log2_drift_per_step, power stats}

## Headline (measured, 32 seeds to 10^9 / 256 seeds to 10^7)

- **No rounding-induced false rejection was observed for any downward-rounded
  policy** up to N = 10^9 (32 seeds) and N = 10^7 (256 seeds), across FP64
  control, FP32, Q16 table, FP8-E4M3 and NVFP4 accumulators. Measured type-I
  rates were <= 0.047 at 256 seeds (alpha = 0.05) and <= 0.031 at 32 seeds.
- **Two failures appear, both from upward rounding** (N_critical = first step
  where the cumulative crossing rate exceeds alpha = 0.05 with one-sided
  binomial p < 0.01 over 256 seeds):
  - `log-nvfp4-up`: rounding the two log-increments up turns them into
    `(+0.6875, -0.6875)` — exactly zero absolute drift under the fair coin, i.e.
    a symmetric random walk. Type-I reaches 1.0 (256/256 by N=10^7); at N=13
    the rate is already 24/256 = 0.094 (p = 0.0025) → **N_critical = 13 steps**;
    max excursion log2 = 55,847.
  - `prod-e4m3-up`: rounding the running product up every step inflates it;
    type-I reaches 1.0 (256/256 by N=10^7); at N=37 the rate is 23/256 = 0.090
    (p = 0.0052) → **N_critical = 37 steps**; wealth saturates at E4M3 max 448
    (log2 8.807).
- **Borderline:** `log-e4m3-up` rounds win increment 0.585 -> 0.625, giving
  E[ratio] = 1.021 > 1 (not a valid e-process); measured type-I = 20/256 =
  0.078 (one-sided binomial p = 0.034, borderline) though its absolute drift
  stays negative (-0.1875/step) so it does not cross at large N in 32 seeds.
- **Power loss of downward rounding** (alternative p=0.75): median steps to
  reject rise from 16 (FP64/Q16 exact) to 19 (E4M3 down), 24-28 (NVFP4
  down/nearest), and product-NVFP4 down never rejects within 5000 steps for
  16/200 seeds (product-E4M3 down: 3/200).
- **FP32 log accumulator stalls, it does not inflate:** by 10^9 its mean
  final log2-wealth is -8,416,092 versus -207,522,810 for FP64 (it freezes near
  -2^23 where the f32 ulp reaches 1). Its +1.99e8 "drift vs FP64" at 10^9 is
  stagnation of a deeply negative path, not movement toward rejection;
  early-excursion behavior matches the FP64 control exactly.
