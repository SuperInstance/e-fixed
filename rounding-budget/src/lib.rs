//! rounding-budget: where floating-point rounding alone turns a true-null
//! e-process into a false discovery, and how long downward rounding keeps it safe.
//!
//! Reference process (e-fixed, lambda = k/16 = 8/16 = 1/2):
//!   wealth starts at 1; each binary outcome multiplies wealth by
//!   (1 + lambda) on a win, (1 - lambda) on a loss.
//!   Under a fair coin (p = 1/2) E[ratio] = 1, so wealth is a martingale.
//!   Rejection at alpha = 1/20 is wealth >= 20 (log2 wealth >= log2(20)).
//!
//! Every model below consumes the SAME deterministic outcome stream for a
//! given seed, so drift is a paired comparison against the FP64 control.

use e_fixed::{Bet, EFixed, Threshold};

/// lambda = 8/16 = 1/2.
pub const BET_K: u8 = 8;
pub const WIN_FACTOR: f64 = 1.5;
pub const LOSS_FACTOR: f64 = 0.5;
/// log2(1.5)
pub const WIN_LOG2: f64 = 0.584_962_500_721_156_2;
/// log2(0.5) = -1 exactly
pub const LOSS_LOG2: f64 = -1.0;
/// alpha = 1/20 = 0.05
pub const ALPHA_NUM: u64 = 1;
pub const ALPHA_DEN: u64 = 20;
/// rejection threshold in log2 units: log2(20)
pub const T_LOG2: f64 = 4.321_928_094_887_362;
/// rejection threshold on wealth: 20.0
pub const T_WEALTH: f64 = 20.0;

/// Rounding policy applied wherever a real value is stored in a low-precision
/// format. Down = toward -infinity (conservative for the wealth / log-wealth:
/// positive quantities round toward zero, negative log-increments round toward
/// -inf). Up = away from -infinity. Nearest = round to nearest, ties to even.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    Down,
    Nearest,
    Up,
}

impl Policy {
    pub fn name(self) -> &'static str {
        match self {
            Policy::Down => "down",
            Policy::Nearest => "nearest",
            Policy::Up => "up",
        }
    }
}

/// Deterministic xorshift64* stream (SplitMix64 seeding). Identical stream for
/// every model at the same seed.
#[derive(Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        Self(if z == 0 { 0x9E37_79B9_7F4A_7C15 } else { z })
    }
    #[inline(always)]
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    /// true = win, P(win) = p_win_num / p_win_den.
    #[inline(always)]
    pub fn win(&mut self, p_win_num: u64, p_win_den: u64) -> bool {
        let den = p_win_den as u128;
        let r = ((self.next() as u128) * den) >> 64;
        (r as u64) < p_win_num
    }
}

// ---------------------------------------------------------------------------
// E4M3 (OCP FP8 E4M3FN): 1 sign, 4 exp bias 7, 3 mantissa. 254 finite codes.
// Positive finite table from byte 0x00..=0x7E (0x7F is NaN, 0xFF is NaN).
// ---------------------------------------------------------------------------

fn e4m3_byte_value(b: u8) -> f64 {
    let e = (b >> 3) & 0xF;
    let m = b & 0x7;
    if e == 0 {
        m as f64 / 512.0
    } else {
        (8 + m) as f64 * 2f64.powi(e as i32 - 7) / 8.0
    }
}

pub struct E4M3 {
    vals: Vec<f64>,
}

impl E4M3 {
    pub fn new() -> Self {
        let vals = (0u8..=0x7Eu8).map(e4m3_byte_value).collect();
        Self { vals }
    }
    pub fn max(&self) -> f64 {
        *self.vals.last().unwrap()
    }
    /// Quantize a signed real value to E4M3 under the given policy.
    /// Overflow saturates at +/-448 (documented).
    pub fn quantize(&self, x: f64, policy: Policy) -> f64 {
        if x == 0.0 || !x.is_finite() {
            return if x.is_finite() { 0.0 } else if x > 0.0 { self.max() } else { -self.max() };
        }
        let neg = x < 0.0;
        let ax = x.abs();
        let v = &self.vals;
        let n = v.len();
        if ax >= *v.last().unwrap() {
            let q = *v.last().unwrap();
            return if neg { -q } else { q };
        }
        let lo = match v.binary_search_by(|p| p.partial_cmp(&ax).unwrap()) {
            Ok(i) => {
                let q = v[i];
                return if neg { -q } else { q };
            }
            Err(i) => i - 1,
        };
        let hi = lo + 1;
        let idx = match policy {
            Policy::Down => if neg { hi } else { lo },
            Policy::Up => if neg { lo } else { hi },
            Policy::Nearest => {
                let dl = ax - v[lo];
                let dh = v[hi] - ax;
                if dl < dh {
                    lo
                } else if dh < dl {
                    hi
                } else if (lo & 1) == 0 {
                    lo
                } else {
                    hi
                }
            }
        };
        let q = v[idx.min(n - 1)];
        if neg { -q } else { q }
    }
}

// ---------------------------------------------------------------------------
// NVFP4 E2M1 grid {0, 0.5, 1, 1.5, 2, 3, 4, 6} with an E4M3 per-block scale
// and a power-of-two global scale (mirrors nvfp4-transport's quantizer).
// ---------------------------------------------------------------------------

pub const E2M1_G: [f64; 8] = [0.0, 0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 6.0];
pub const NVFP4_BLOCK: usize = 16;

/// Quantize magnitude ay >= 0 onto scale * E2M1 grid with a policy.
pub fn quantize_e2m1_mag(ay: f64, scale: f64, policy: Policy) -> (u8, f64) {
    let r = if scale > 0.0 { ay / scale } else { f64::INFINITY };
    if r >= 6.0 {
        return (7, 6.0 * scale);
    }
    if r <= 0.0 {
        return (0, 0.0);
    }
    let mut lo = 0usize;
    while lo + 1 < 8 && E2M1_G[lo + 1] <= r {
        lo += 1;
    }
    if E2M1_G[lo] == r {
        return (lo as u8, ay);
    }
    let hi = (lo + 1).min(7);
    let idx = match policy {
        Policy::Down => lo,
        Policy::Up => hi,
        Policy::Nearest => {
            if lo == hi || lo == 7 {
                lo
            } else {
                let dl = r - E2M1_G[lo];
                let dh = E2M1_G[hi] - r;
                if dl < dh {
                    lo
                } else if dh < dl {
                    hi
                } else if (lo & 1) == 0 {
                    lo
                } else {
                    hi
                }
            }
        }
    };
    (idx as u8, E2M1_G[idx] * scale)
}

/// Smallest integer e with amax <= 448 * 6 * 2^e (reference global exponent).
fn global_exponent(amax: f64) -> i32 {
    if amax <= 0.0 || !amax.is_finite() {
        return 0;
    }
    let mut e = ((amax / (448.0 * 6.0)).log2().floor()) as i32;
    while 448.0 * 6.0 * 2f64.powi(e) < amax {
        e += 1;
    }
    while e > -1000 && 448.0 * 6.0 * 2f64.powi(e - 1) >= amax {
        e -= 1;
    }
    e
}

/// Quantize a fixed set of real values as one NVFP4 block (shared E4M3 scale
/// + power-of-two global scale; the policy rounds both scale and grid points).
pub fn nvfp4_quantize_block(vals: &[f64], e4: &E4M3, policy: Policy) -> Vec<f64> {
    let amax = vals.iter().fold(0.0f64, |a, &x| a.max(x.abs()));
    if amax == 0.0 {
        return vals.iter().map(|_| 0.0).collect();
    }
    let e = global_exponent(amax);
    let two_e = 2f64.powi(e);
    let target = amax / (6.0 * two_e);
    let mut s_block = e4.quantize(target, policy);
    if s_block <= 0.0 {
        s_block = 1.0 / 512.0;
    }
    let scale = s_block * two_e;
    vals.iter()
        .map(|&x| {
            let neg = x < 0.0;
            let (_, mag) = quantize_e2m1_mag(x.abs(), scale, match (policy, neg) {
                (Policy::Down, true) => Policy::Up,
                (Policy::Up, true) => Policy::Down,
                (p, _) => p,
            });
            if neg { -mag } else { mag }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Models
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelKind {
    ExactInt,   // e-fixed Q16 integer log-wealth (downward rounded table)
    LogF64,     // f64 log-wealth accumulator (control)
    LogF32,     // f32 log-wealth accumulator
    LogE4M3,    // fixed log-increments rounded to E4M3 (policy), summed in f64
    LogNvfp4,   // fixed log-increments rounded to NVFP4 (policy), summed in f64
    ProdF64,    // f64 running product (control)
    ProdF32,    // f32 running product
    ProdE4M3,   // running product re-quantized to E4M3 every step (policy)
    ProdNvfp4,  // running product re-quantized to NVFP4 per 16-step block (policy)
}

#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub model: ModelKind,
    pub policy: Policy,
    pub name: &'static str,
}

pub fn configs() -> Vec<Config> {
    let mut v = Vec::new();
    let mut push = |model, policy, name| v.push(Config { model, policy, name });
    push(ModelKind::ExactInt, Policy::Down, "exact-int-q16");
    push(ModelKind::LogF64, Policy::Nearest, "log-f64");
    push(ModelKind::LogF32, Policy::Nearest, "log-f32");
    push(ModelKind::ProdF64, Policy::Nearest, "prod-f64");
    push(ModelKind::ProdF32, Policy::Nearest, "prod-f32");
    for (p, name) in [
        (Policy::Down, "log-e4m3-down"),
        (Policy::Nearest, "log-e4m3-nearest"),
        (Policy::Up, "log-e4m3-up"),
        (Policy::Down, "log-nvfp4-down"),
        (Policy::Nearest, "log-nvfp4-nearest"),
        (Policy::Up, "log-nvfp4-up"),
        (Policy::Down, "prod-e4m3-down"),
        (Policy::Nearest, "prod-e4m3-nearest"),
        (Policy::Up, "prod-e4m3-up"),
        (Policy::Down, "prod-nvfp4-down"),
        (Policy::Nearest, "prod-nvfp4-nearest"),
        (Policy::Up, "prod-nvfp4-up"),
    ] {
        let model = if name.starts_with("log-e4m3") {
            ModelKind::LogE4M3
        } else if name.starts_with("log-nvfp4") {
            ModelKind::LogNvfp4
        } else if name.starts_with("prod-e4m3") {
            ModelKind::ProdE4M3
        } else {
            ModelKind::ProdNvfp4
        };
        push(model, p, name);
    }
    v
}

/// Per-seed result of one run.
#[derive(Clone, Debug)]
pub struct RunResult {
    pub config: String,
    pub policy: String,
    pub seed: u64,
    pub p_win_num: u64,
    pub p_win_den: u64,
    pub n_max: u64,
    /// first step at which the threshold was reached (0 = never within n_max)
    pub first_cross: u64,
    /// max log2 wealth seen over [1, n_max]
    pub max_log2: f64,
    /// log2 wealth at the final step (-inf if wealth underflowed to 0)
    pub final_log2: f64,
    /// (N, log2_wealth, crossed_by_N) at checkpoints
    pub checkpoints: Vec<(u64, f64, bool)>,
    /// steps actually executed (product models may absorb at 0)
    pub steps_run: u64,
}

fn log2_wealth_of(wealth: f64) -> f64 {
    if wealth > 0.0 { wealth.log2() } else { f64::NEG_INFINITY }
}

fn checkpoints_for(n_max: u64) -> Vec<u64> {
    let mut ns = Vec::new();
    let mut n = 1_000u64;
    while n < n_max {
        ns.push(n);
        match n.checked_mul(10) {
            Some(m) => n = m,
            None => break,
        }
    }
    ns.push(n_max);
    ns
}

/// Run one configuration for one seed over n_max steps.
pub fn run(cfg: Config, seed: u64, n_max: u64, p_win_num: u64, p_win_den: u64) -> RunResult {
    let cps = checkpoints_for(n_max);
    let mut res = RunResult {
        config: cfg.name.to_string(),
        policy: cfg.policy.name().to_string(),
        seed,
        p_win_num,
        p_win_den,
        n_max,
        first_cross: 0,
        max_log2: f64::NEG_INFINITY,
        final_log2: f64::NEG_INFINITY,
        checkpoints: Vec::with_capacity(cps.len()),
        steps_run: 0,
    };
    let mut cp_rec: Vec<(u64, f64, bool)> = Vec::with_capacity(cps.len());
    let mut crossed_flag = false;

    match cfg.model {
        ModelKind::ExactInt => {
            let bet = Bet::new(BET_K).unwrap();
            let mut e = EFixed::new(bet);
            let th = Threshold::for_alpha(ALPHA_NUM, ALPHA_DEN).unwrap();
            let mut rng = Rng::new(seed);
            let mut cp_i = 0usize;
            for step in 1..=n_max {
                let won = rng.win(p_win_num, p_win_den);
                let _ = e.observe(won).unwrap();
                let lg = e.log2_q16() as f64 / 65536.0;
                if lg > res.max_log2 {
                    res.max_log2 = lg;
                }
                if !crossed_flag && e.crossed(th) {
                    crossed_flag = true;
                    res.first_cross = step;
                }
                if cp_i < cps.len() && step == cps[cp_i] {
                    cp_rec.push((step, lg, crossed_flag));
                    cp_i += 1;
                }
            }
            res.final_log2 = e.log2_q16() as f64 / 65536.0;
            res.steps_run = n_max;
        }
        ModelKind::LogF64 | ModelKind::LogF32 | ModelKind::LogE4M3 | ModelKind::LogNvfp4 => {
            let (w_inc, l_inc): (f64, f64) = match cfg.model {
                ModelKind::LogF64 => (WIN_LOG2, LOSS_LOG2),
                ModelKind::LogF32 => ((WIN_LOG2 as f32) as f64, (LOSS_LOG2 as f32) as f64),
                ModelKind::LogE4M3 => {
                    let e4 = E4M3::new();
                    (e4.quantize(WIN_LOG2, cfg.policy), e4.quantize(LOSS_LOG2, cfg.policy))
                }
                ModelKind::LogNvfp4 => {
                    let e4 = E4M3::new();
                    let q = nvfp4_quantize_block(&[WIN_LOG2, LOSS_LOG2], &e4, cfg.policy);
                    (q[0], q[1])
                }
                _ => unreachable!(),
            };
            let mut rng = Rng::new(seed);
            let mut cp_i = 0usize;
            if cfg.model == ModelKind::LogF32 {
                let mut l: f32 = 0.0;
                let wi = w_inc as f32;
                let li = l_inc as f32;
                for step in 1..=n_max {
                    let won = rng.win(p_win_num, p_win_den);
                    l = if won { l + wi } else { l + li };
                    let lg = l as f64;
                    if lg > res.max_log2 {
                        res.max_log2 = lg;
                    }
                    if !crossed_flag && lg >= T_LOG2 {
                        crossed_flag = true;
                        res.first_cross = step;
                    }
                    if cp_i < cps.len() && step == cps[cp_i] {
                        cp_rec.push((step, lg, crossed_flag));
                        cp_i += 1;
                    }
                }
                res.final_log2 = l as f64;
            } else {
                let mut l: f64 = 0.0;
                for step in 1..=n_max {
                    let won = rng.win(p_win_num, p_win_den);
                    l += if won { w_inc } else { l_inc };
                    if l > res.max_log2 {
                        res.max_log2 = l;
                    }
                    if !crossed_flag && l >= T_LOG2 {
                        crossed_flag = true;
                        res.first_cross = step;
                    }
                    if cp_i < cps.len() && step == cps[cp_i] {
                        cp_rec.push((step, l, crossed_flag));
                        cp_i += 1;
                    }
                }
                res.final_log2 = l;
            }
            res.steps_run = n_max;
        }
        ModelKind::ProdF64 | ModelKind::ProdF32 | ModelKind::ProdE4M3 | ModelKind::ProdNvfp4 => {
            let e4 = if matches!(cfg.model, ModelKind::ProdE4M3 | ModelKind::ProdNvfp4) {
                Some(E4M3::new())
            } else {
                None
            };
            let mut rng = Rng::new(seed);
            let mut cp_i = 0usize;
            let cp_fill_to = |step: u64, lg: f64, crossed: bool, cp_i: &mut usize, rec: &mut Vec<(u64, f64, bool)>, cps: &Vec<u64>| {
                while *cp_i < cps.len() && cps[*cp_i] <= step {
                    rec.push((cps[*cp_i], lg, crossed));
                    *cp_i += 1;
                }
            };
            match cfg.model {
                ModelKind::ProdF64 => {
                    let mut w = 1.0f64;
                    'l: for step in 1..=n_max {
                        let won = rng.win(p_win_num, p_win_den);
                        w *= if won { WIN_FACTOR } else { LOSS_FACTOR };
                        let lg = log2_wealth_of(w);
                        if lg > res.max_log2 {
                            res.max_log2 = lg;
                        }
                        if !crossed_flag && w >= T_WEALTH {
                            crossed_flag = true;
                            res.first_cross = step;
                        }
                        if cp_i < cps.len() && step == cps[cp_i] {
                            cp_rec.push((step, lg, crossed_flag));
                            cp_i += 1;
                        }
                        res.final_log2 = lg;
                        res.steps_run = step;
                        if w == 0.0 {
                            cp_fill_to(n_max, f64::NEG_INFINITY, crossed_flag, &mut cp_i, &mut cp_rec, &cps);
                            break 'l;
                        }
                    }
                }
                ModelKind::ProdF32 => {
                    let mut w = 1.0f32;
                    let wf = WIN_FACTOR as f32;
                    let lf = LOSS_FACTOR as f32;
                    'l: for step in 1..=n_max {
                        let won = rng.win(p_win_num, p_win_den);
                        w *= if won { wf } else { lf };
                        let lg = log2_wealth_of(w as f64);
                        if lg > res.max_log2 {
                            res.max_log2 = lg;
                        }
                        if !crossed_flag && (w as f64) >= T_WEALTH {
                            crossed_flag = true;
                            res.first_cross = step;
                        }
                        if cp_i < cps.len() && step == cps[cp_i] {
                            cp_rec.push((step, lg, crossed_flag));
                            cp_i += 1;
                        }
                        res.final_log2 = lg;
                        res.steps_run = step;
                        if w == 0.0 {
                            cp_fill_to(n_max, f64::NEG_INFINITY, crossed_flag, &mut cp_i, &mut cp_rec, &cps);
                            break 'l;
                        }
                    }
                }
                ModelKind::ProdE4M3 => {
                    let e4 = e4.as_ref().unwrap();
                    let mut w = 1.0f64;
                    'l: for step in 1..=n_max {
                        let won = rng.win(p_win_num, p_win_den);
                        let exact = w * if won { WIN_FACTOR } else { LOSS_FACTOR };
                        w = e4.quantize(exact, cfg.policy);
                        let lg = log2_wealth_of(w);
                        if lg > res.max_log2 {
                            res.max_log2 = lg;
                        }
                        if !crossed_flag && w >= T_WEALTH {
                            crossed_flag = true;
                            res.first_cross = step;
                        }
                        if cp_i < cps.len() && step == cps[cp_i] {
                            cp_rec.push((step, lg, crossed_flag));
                            cp_i += 1;
                        }
                        res.final_log2 = lg;
                        res.steps_run = step;
                        if w == 0.0 {
                            cp_fill_to(n_max, f64::NEG_INFINITY, crossed_flag, &mut cp_i, &mut cp_rec, &cps);
                            break 'l;
                        }
                    }
                }
                ModelKind::ProdNvfp4 => {
                    // Block-of-16 running-product quantization: each block starts
                    // from the previous block's decoded 16th value, forms up to 16
                    // exact f64 products, quantizes the block with one shared E4M3
                    // scale + power-of-two global scale, and exposes the decoded
                    // block as the observable wealth path. State for the next
                    // block is the decoded last value.
                    let e4 = e4.as_ref().unwrap();
                    let mut w = 1.0f64;
                    let mut block_vals: Vec<f64> = Vec::with_capacity(NVFP4_BLOCK);
                    let mut step: u64 = 0;
                    'outer: while step < n_max {
                        block_vals.clear();
                        let mut v = w;
                        let take = (n_max - step).min(NVFP4_BLOCK as u64) as usize;
                        for _ in 0..take {
                            let won = rng.win(p_win_num, p_win_den);
                            v *= if won { WIN_FACTOR } else { LOSS_FACTOR };
                            block_vals.push(v);
                        }
                        let q = nvfp4_quantize_block(&block_vals, e4, cfg.policy);
                        for i in 0..take {
                            step += 1;
                            let wq = q[i];
                            let lg = log2_wealth_of(wq);
                            if lg > res.max_log2 {
                                res.max_log2 = lg;
                            }
                            if !crossed_flag && wq >= T_WEALTH {
                                crossed_flag = true;
                                res.first_cross = step;
                            }
                            if cp_i < cps.len() && step == cps[cp_i] {
                                cp_rec.push((step, lg, crossed_flag));
                                cp_i += 1;
                            }
                            res.final_log2 = lg;
                            res.steps_run = step;
                        }
                        w = q[take - 1];
                        if w == 0.0 {
                            cp_fill_to(n_max, f64::NEG_INFINITY, crossed_flag, &mut cp_i, &mut cp_rec, &cps);
                            break 'outer;
                        }
                    }
                }
                _ => unreachable!(),
            }
        }
    }
    res.checkpoints = cp_rec;
    res
}
