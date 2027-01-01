//! Proving ground: prints every number in the README, and (with `json`)
//! the data the figures are drawn from.
//!
//! ```text
//! cargo run --release --example proving_ground          # the README tables
//! cargo run --release --example proving_ground -- json  # figure data
//! ```
//!
//! Everything is deterministic. Monte Carlo runs use SplitMix64 (as the
//! tests do) or MT19937 seeded like Python's `random.seed(1)`, to replay the
//! coin flips of the fleet math doc's `t1_lean.py`. Exact probabilities come
//! from dynamic programming over the integer lattice the process lives on:
//! after `t` outcomes with `w` wins the log-wealth is exactly
//! `w·LW[k] + (t − w)·LL[k]`, so the chance of having crossed by time `t` is
//! a finite sum (computed here in f64).

use e_fixed::{Bet, EFixed, Threshold, LL, LW, Q16_ONE};

const Q: f64 = 65536.0;

/// SplitMix64, the same generator as `tests/common`.
struct SplitMix(u64);
impl SplitMix {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn coin(&mut self) -> bool {
        self.next_u64() & 1 == 1
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next_u64() % n
    }
}

/// MT19937 with Python's seeding (`random.seed(n)` for small `n` is
/// `init_by_array([n])`) and `random.random()` (53-bit `genrand_res53`).
struct PyRandom {
    mt: [u32; 624],
    i: usize,
}
impl PyRandom {
    fn seed(n: u32) -> Self {
        let mut mt = [0u32; 624];
        mt[0] = 19_650_218;
        for i in 1..624 {
            mt[i] = 1_812_433_253u32
                .wrapping_mul(mt[i - 1] ^ (mt[i - 1] >> 30))
                .wrapping_add(i as u32);
        }
        let key = [n];
        let (mut i, mut j) = (1usize, 0usize);
        for _ in 0..624 {
            mt[i] = (mt[i] ^ (mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_mul(1_664_525))
                .wrapping_add(key[j])
                .wrapping_add(j as u32);
            i += 1;
            j += 1;
            if i >= 624 {
                mt[0] = mt[623];
                i = 1;
            }
            if j >= key.len() {
                j = 0;
            }
        }
        for _ in 0..623 {
            mt[i] = (mt[i] ^ (mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_mul(1_566_083_941))
                .wrapping_sub(i as u32);
            i += 1;
            if i >= 624 {
                mt[0] = mt[623];
                i = 1;
            }
        }
        mt[0] = 0x8000_0000;
        PyRandom { mt, i: 624 }
    }
    fn next_u32(&mut self) -> u32 {
        if self.i >= 624 {
            for k in 0..624 {
                let y = (self.mt[k] & 0x8000_0000) | (self.mt[(k + 1) % 624] & 0x7fff_ffff);
                let mut v = self.mt[(k + 397) % 624] ^ (y >> 1);
                if y & 1 != 0 {
                    v ^= 0x9908_b0df;
                }
                self.mt[k] = v;
            }
            self.i = 0;
        }
        let mut y = self.mt[self.i];
        self.i += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^ (y >> 18)
    }
    fn random(&mut self) -> f64 {
        let a = (self.next_u32() >> 5) as f64;
        let b = (self.next_u32() >> 6) as f64;
        (a * 67_108_864.0 + b) * (1.0 / 9_007_199_254_740_992.0)
    }
}

/// Exact first-passage law of the integer process for bet `k`, win
/// probability `p`, threshold `t`: `crossed[n]` = P(L reached t within n
/// outcomes), `mean_stop` = E[stopping time | crossed within horizon].
struct Exact {
    crossed: Vec<f64>,
    mean_stop: f64,
}

fn exact(k: u8, p: f64, t: i64, horizon: usize) -> Exact {
    let (lw, ll) = (LW[k as usize], LL[k as usize]);
    // alive[w] = P(not yet crossed and w wins so far), after n outcomes
    let mut alive = vec![0.0f64; horizon + 2];
    alive[0] = 1.0;
    let mut crossed = vec![0.0f64; horizon + 1];
    let (mut total, mut stop_sum) = (0.0f64, 0.0f64);
    for n in 0..horizon {
        let mut next = vec![0.0f64; horizon + 2];
        let mut hit = 0.0;
        for w in 0..=n {
            let m = alive[w];
            if m == 0.0 {
                continue;
            }
            // a loss never crosses (LL < 0)
            next[w] += m * (1.0 - p);
            let l = (w as i64 + 1) * lw + (n - w) as i64 * ll;
            if l >= t {
                hit += m * p;
            } else {
                next[w + 1] += m * p;
            }
        }
        total += hit;
        stop_sum += hit * (n + 1) as f64;
        crossed[n + 1] = total;
        alive = next;
    }
    Exact {
        crossed,
        mean_stop: if total > 0.0 { stop_sum / total } else { 0.0 },
    }
}

fn log2_true(k: u8, won: bool) -> f64 {
    let lam = k as f64 / 16.0;
    if won {
        (1.0 + lam).log2()
    } else {
        (1.0 - lam).log2()
    }
}

/// Monte Carlo: fraction of `runs` fair-coin streams of length `horizon`
/// whose `EFixed` crosses `t`, peeking after every outcome.
fn mc_crossings(
    k: u8,
    t: Threshold,
    runs: usize,
    horizon: usize,
    coin: &mut impl FnMut() -> bool,
) -> usize {
    let mut hits = 0;
    for _ in 0..runs {
        let mut e = EFixed::new(Bet::new(k).unwrap());
        for _ in 0..horizon {
            e.observe(coin()).unwrap();
            if e.crossed(t) {
                hits += 1;
                break;
            }
        }
    }
    hits
}

fn main() {
    let json = std::env::args().any(|a| a == "json");
    if json {
        print_json();
    } else {
        print_tables();
    }
}

fn print_tables() {
    // ------------------------------------------------------------ 1. tables
    println!("== 1. The 30 table entries against the true value (2^16 · log2), gap = true − table");
    println!();
    println!("| k | λ = k/16 | LW[k] (win) | true | gap | LL[k] (loss) | true | gap |");
    println!("|---|---|---|---|---|---|---|---|");
    let (mut gmin, mut gmax, mut exact_n) = (f64::MAX, 0.0f64, 0);
    for k in 1..16u8 {
        let tw = Q * log2_true(k, true);
        let tl = Q * log2_true(k, false);
        let (gw, gl) = (tw - LW[k as usize] as f64, tl - LL[k as usize] as f64);
        for g in [gw, gl] {
            gmin = gmin.min(g);
            gmax = gmax.max(g);
            if g == 0.0 {
                exact_n += 1;
            }
        }
        println!(
            "| {k} | {:.4} | {} | {tw:.4} | {gw:.4} | {} | {tl:.4} | {gl:.4} |",
            k as f64 / 16.0,
            LW[k as usize],
            LL[k as usize]
        );
    }
    println!();
    println!(
        "gaps: smallest {gmin:.4}, largest {gmax:.4} Q16 units; {exact_n} entries exact (powers of two)"
    );

    // --------------------------------------------- 2. Ville, exactly and by MC
    println!();
    println!(
        "== 2. False alarms under a fair coin (the edge of the null), peeking after every outcome"
    );
    println!();
    println!(
        "| bet λ | α | threshold T (Q16) | outcomes watched | exact P(crossed) | Monte Carlo |"
    );
    println!("|---|---|---|---|---|---|");
    // t1_lean setting: k = 8, alpha = 1/32 (T = 5 · 2^16), 400 outcomes, 20,000 runs
    let t32 = Threshold::for_alpha_pow2(5).unwrap();
    let ex = exact(8, 0.5, t32.q16(), 10_000);
    let mut sm = SplitMix(2026);
    let mc = mc_crossings(8, t32, 20_000, 400, &mut || sm.coin());
    println!(
        "| 8/16 | 1/32 | {} | 400 | {:.4} | {:.4} ({mc}/20000, SplitMix64 seed 2026) |",
        t32.q16(),
        ex.crossed[400],
        mc as f64 / 20_000.0
    );
    let mut py = PyRandom::seed(1);
    let mc_py = mc_crossings(8, t32, 20_000, 400, &mut || py.random() < 0.5);
    println!(
        "| 8/16 | 1/32 | {} | 400 | {:.4} | {:.4} ({mc_py}/20000, t1_lean.py's coin flips) |",
        t32.q16(),
        ex.crossed[400],
        mc_py as f64 / 20_000.0
    );
    for h in [1000usize, 10_000] {
        println!(
            "| 8/16 | 1/32 | {} | {h} | {:.4} | |",
            t32.q16(),
            ex.crossed[h]
        );
    }
    // the shipped test's setting: alpha = 1/20, k = 4, 8, 12, 300 outcomes, one RNG in that order
    let t20 = Threshold::for_alpha(1, 20).unwrap();
    let mut rng = SplitMix(2026);
    for k in [4u8, 8, 12] {
        let ex = exact(k, 0.5, t20.q16(), 300);
        let mc = mc_crossings(k, t20, 20_000, 300, &mut || rng.coin());
        println!(
            "| {k}/16 | 1/20 | {} | 300 | {:.4} | {:.4} ({mc}/20000, the shipped test's runs) |",
            t20.q16(),
            ex.crossed[300],
            mc as f64 / 20_000.0
        );
    }

    // ------------------------------------------------ 3. choosing the bet
    println!();
    println!("== 3. Power: how fast the bet finds a real edge (α = 1/100, exact, 200 outcomes)");
    println!();
    println!("| win rate p | bet λ | growth per outcome (bits) | P(cross within 200) | mean outcomes to cross | threshold ÷ growth |");
    println!("|---|---|---|---|---|---|");
    let t100 = Threshold::for_alpha(1, 100).unwrap();
    for (p, k) in [
        (0.5, 8u8),
        (0.6, 3),
        (0.6, 8),
        (0.75, 4),
        (0.75, 8),
        (0.75, 12),
        (0.9, 8),
        (0.9, 13),
    ] {
        let g = (p * LW[k as usize] as f64 + (1.0 - p) * LL[k as usize] as f64) / Q;
        let ex = exact(k, p, t100.q16(), 200);
        let ratio = if g > 0.0 {
            format!("{:.1}", t100.q16() as f64 / Q / g)
        } else {
            "n/a (drifts down)".to_string()
        };
        println!(
            "| {p} | {k}/16 | {g:+.4} | {:.4} | {:.1} | {ratio} |",
            ex.crossed[200], ex.mean_stop
        );
    }
    // Monte Carlo cross-check of one row, with the shipped power test's runs
    let mut rng = SplitMix(7);
    let mut crossed = 0;
    for _ in 0..1000 {
        let mut e = EFixed::new(Bet::new(8).unwrap());
        for _ in 0..200 {
            e.observe(rng.below(4) != 0).unwrap();
            if e.crossed(t100) {
                crossed += 1;
                break;
            }
        }
    }
    println!();
    println!("Monte Carlo check (p = 0.75, λ = 8/16, the shipped power test's 1,000 runs): {crossed} of 1000 crossed");

    // ------------------------------------------ 4. what rounding down costs
    println!();
    println!("== 4. What rounding down costs on one path (fair coin, SplitMix64 seed 11)");
    println!();
    println!("| bet λ | outcomes | true log2 wealth | integer L / 2^16 | gap (Q16 units) | gap per outcome |");
    println!("|---|---|---|---|---|---|");
    for k in [1u8, 8, 13] {
        let mut rng = SplitMix(11);
        let mut e = EFixed::new(Bet::new(k).unwrap());
        let mut truth = 0.0f64;
        for _ in 0..10_000 {
            let won = rng.coin();
            e.observe(won).unwrap();
            truth += log2_true(k, won);
        }
        let gap = truth * Q - e.log2_q16() as f64;
        println!(
            "| {k}/16 | 10000 | {truth:.4} | {:.4} | {gap:.1} | {:.3} |",
            e.log2_q16() as f64 / Q,
            gap / 10_000.0
        );
    }
    let q1 = Q16_ONE as f64;
    println!();
    println!(
        "bound: under 1 unit per outcome, so after n outcomes the integer wealth is at least 2^(-n/{q1:.0}) of the true wealth"
    );
}

fn print_json() {
    let mut out = String::from("{");
    // tables and their gaps
    let mut gw = Vec::new();
    let mut gl = Vec::new();
    for k in 1..16u8 {
        gw.push(format!(
            "{:.6}",
            Q * log2_true(k, true) - LW[k as usize] as f64
        ));
        gl.push(format!(
            "{:.6}",
            Q * log2_true(k, false) - LL[k as usize] as f64
        ));
    }
    out += &format!(
        "\"gap_win\":[{}],\"gap_loss\":[{}],",
        gw.join(","),
        gl.join(",")
    );

    // wealth paths: 8 under a fair coin, 8 with p = 3/4; bet 1/2, alpha 1/100
    let t100 = Threshold::for_alpha(1, 100).unwrap();
    out += &format!("\"t100\":{},", t100.q16());
    for (name, seed, p4) in [("null", 41u64, 2u64), ("alt", 43, 3)] {
        let mut rng = SplitMix(seed);
        let mut paths = Vec::new();
        for _ in 0..8 {
            let mut e = EFixed::new(Bet::new(8).unwrap());
            let mut pts = vec!["0".to_string()];
            for _ in 0..80 {
                e.observe(rng.below(4) < p4).unwrap();
                pts.push(e.log2_q16().to_string());
            }
            paths.push(format!("[{}]", pts.join(",")));
        }
        out += &format!("\"paths_{name}\":[{}],", paths.join(","));
    }

    // gap along one path, bet 8/16 and 1/16, 2,000 outcomes
    for k in [1u8, 8] {
        let mut rng = SplitMix(11);
        let mut e = EFixed::new(Bet::new(k).unwrap());
        let mut truth = 0.0f64;
        let mut pts = Vec::new();
        for i in 1..=2000 {
            let won = rng.coin();
            e.observe(won).unwrap();
            truth += log2_true(k, won);
            if i % 10 == 0 {
                pts.push(format!("{:.3}", truth * Q - e.log2_q16() as f64));
            }
        }
        out += &format!("\"gap_path_{k}\":[{}],", pts.join(","));
    }

    // exact crossing curve, t1 setting, and the two Monte Carlo points
    let t32 = Threshold::for_alpha_pow2(5).unwrap();
    let ex = exact(8, 0.5, t32.q16(), 1000);
    let curve: Vec<String> = ex.crossed.iter().map(|c| format!("{c:.6}")).collect();
    let mut sm = SplitMix(2026);
    let mc = mc_crossings(8, t32, 20_000, 400, &mut || sm.coin());
    let mut py = PyRandom::seed(1);
    let mc_py = mc_crossings(8, t32, 20_000, 400, &mut || py.random() < 0.5);
    out += &format!(
        "\"crossing_curve\":[{}],\"mc_splitmix\":{},\"mc_t1\":{}}}",
        curve.join(","),
        mc as f64 / 20_000.0,
        mc_py as f64 / 20_000.0
    );
    println!("{out}");
}
