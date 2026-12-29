//! # e-fixed
//!
//! Anytime-valid evidence in integer fixed point.
//!
//! A betting e-process bets a fraction `λ = k/16` of its wealth on each
//! binary outcome: wealth is multiplied by `1 + λ` on a win and `1 − λ` on a
//! loss. If the null hypothesis holds (each outcome is won with probability
//! at most 1/2, given the past), wealth is a non-negative supermartingale
//! that starts at 1, and by Ville's inequality the chance that it *ever*
//! reaches `1/α` is at most `α`. You may look after every outcome and stop
//! whenever you like.
//!
//! This crate keeps the wealth as an integer: `log2(wealth)` in Q16 units
//! (`L / 2^16`). The two per-bet increments are tabulated and **rounded
//! down**, computed exactly with integers (no float is involved anywhere),
//! so after any sequence of outcomes the integer log-wealth is at most the
//! true log-wealth. The integer process is dominated by the true
//! supermartingale, and every validity statement above holds for it. The
//! price is at most one part in 2^16 per outcome. Rounding to nearest would
//! not give this guarantee. Thresholds are rounded **up** for the same
//! reason ([`Threshold::for_alpha`]).
//!
//! No floats, no division in the update, no allocation, `no_std`: the update
//! is one table lookup and one `i64` addition, which an MCU without an FPU
//! or divider does in a few cycles.
//!
//! The arithmetic is gate profile G0 of the paper 12 ledger contract v0
//! (SPEC §5.2); the tests replay that contract's pinned 2,000-decision run
//! and reproduce every recorded e-value and per-class evidence sum.
//!
//! ```
//! use e_fixed::{Bet, EFixed, Threshold};
//!
//! let mut e = EFixed::new(Bet::new(8).unwrap()); // λ = 1/2
//! let t = Threshold::for_alpha(1, 20).unwrap(); // α = 1/20
//! for won in [true, true, false, true, true, true, true, true, true, true, true] {
//!     e.observe(won).unwrap();
//!     if e.crossed(t) {
//!         break; // peek-safe: stopping here keeps the false-alarm rate <= 1/20
//!     }
//! }
//! assert!(e.crossed(t));
//! ```
//!
//! It meshes with the rest of the family through `honest-core`: evidence is
//! reported as a typed [`Cert`] and a decision as a [`Verdict`] whose
//! refusal is `REFUSE-EVIDENCE`.
#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[cfg(feature = "std")]
extern crate std;

use honest_core::{Cert, Refusal, Value, Verdict};

pub mod combine;

/// `LW[k] = ⌊2^16 · log2(1 + k/16)⌋` for `k` in 1..=15 (index 0 unused).
pub const LW: [i64; 16] = [
    0, 5731, 11136, 16248, 21097, 25710, 30109, 34312, 38336, 42195, 45904, 49472, 52910, 56228,
    59433, 62534,
];

/// `LL[k] = ⌊2^16 · log2(1 − k/16)⌋` for `k` in 1..=15 (index 0 unused).
/// Exact where the true value is an integer (`k` = 8, 12, 14, 15).
pub const LL: [i64; 16] = [
    0, -6103, -12626, -19632, -27200, -35427, -44439, -54400, -65536, -78162, -92736, -109975,
    -131072, -158272, -196608, -262144,
];

/// One in Q16: `2^16`.
pub const Q16_ONE: i64 = 1 << 16;

/// Certificate kind for accumulated log-wealth, unit `q16-log2`.
pub const CERT_KIND: &str = "e-fixed/log2-wealth";
/// Certificate unit: `log2` in Q16.
pub const CERT_UNIT: &str = "q16-log2";

/// The bet fraction `λ = k/16`, `k` in 1..=15.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Bet(u8);

impl Bet {
    /// `λ = k/16`; `None` unless `1 <= k <= 15`.
    pub const fn new(k: u8) -> Option<Self> {
        if k >= 1 && k <= 15 {
            Some(Self(k))
        } else {
            None
        }
    }

    /// `k`.
    pub const fn k(self) -> u8 {
        self.0
    }

    /// Q16 log2 increment on a win (rounded down).
    pub const fn win(self) -> i64 {
        LW[self.0 as usize]
    }

    /// Q16 log2 increment on a loss (rounded down).
    pub const fn loss(self) -> i64 {
        LL[self.0 as usize]
    }

    /// The Q16 log-wealth change for `wins` wins out of `n` outcomes, or
    /// `None` if `wins > n` or the sum overflows.
    pub const fn score(self, wins: u64, n: u64) -> Option<i64> {
        if wins > n || wins > i64::MAX as u64 || n > i64::MAX as u64 {
            return None;
        }
        let w = match (wins as i64).checked_mul(self.win()) {
            Some(v) => v,
            None => return None,
        };
        let l = match ((n - wins) as i64).checked_mul(self.loss()) {
            Some(v) => v,
            None => return None,
        };
        w.checked_add(l)
    }
}

/// A log-wealth that would leave `i64`. The process stops with an error
/// instead of wrapping.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Overflow;

impl core::fmt::Display for Overflow {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("log-wealth would overflow i64")
    }
}

#[cfg(feature = "std")]
impl std::error::Error for Overflow {}

/// An evidence threshold in Q16 log2 units: reject the null once the
/// log-wealth reaches it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Threshold(i64);

impl Threshold {
    /// A threshold given directly in Q16 log2 units.
    pub const fn from_q16(q: i64) -> Self {
        Self(q)
    }

    /// `log2(1/α)` for `α = 2^-bits`, exact.
    pub const fn for_alpha_pow2(bits: u32) -> Option<Self> {
        if bits > 46 {
            return None;
        }
        Some(Self((bits as i64) << 16))
    }

    /// The threshold for `α = num / den` (`0 < num <= den`): an integer
    /// `T >= 2^16 · log2(den / num)`, equal to the exact ceiling except in
    /// rare cases where it is one unit above it. It is never below the exact
    /// value, so crossing `T` keeps the false-alarm probability at most `α`.
    ///
    /// Computed with integer squaring, rounding up at every step; no floats.
    pub fn for_alpha(num: u64, den: u64) -> Option<Self> {
        if num == 0 || num > den {
            return None;
        }
        log2_q16_upper(den, num).map(Self)
    }

    /// The threshold in Q16 log2 units.
    pub const fn q16(self) -> i64 {
        self.0
    }
}

/// An integer `U >= 2^16 · log2(a / b)` for `a >= b >= 1`, exact when `a/b`
/// is a power of two, otherwise `floor + 1` of an upper bound computed by
/// repeated squaring with upward rounding.
fn log2_q16_upper(a: u64, b: u64) -> Option<i64> {
    // integer part e: largest e with b·2^e <= a
    let (a128, b128) = (a as u128, b as u128);
    let mut e: u32 = 0;
    while e < 64 && (b128 << (e + 1)) <= a128 {
        e += 1;
    }
    let base = b128 << e;
    if base == a128 {
        return Some((e as i64) << 16);
    }
    // x = a / base in [1, 2), fixed point with F fractional bits, rounded up.
    const F: u32 = 62;
    let mut x: u128 = ((a128 << F) + base - 1) / base; // in [2^62, 2^63]
    let mut frac: i64 = 0;
    for _ in 0..16 {
        // x <- ceil(x^2 / 2^F)
        let sq = x * x; // < 2^126
        x = (sq + (1u128 << F) - 1) >> F;
        frac <<= 1;
        if x >= 2u128 << F {
            frac |= 1;
            x = (x + 1) >> 1; // ceil(x / 2)
        }
    }
    // frac/2^16 + e >= the true value's first 16 fractional bits; add one unit.
    Some(((e as i64) << 16) + frac + 1)
}

/// A fixed-fraction betting e-process on binary outcomes, in Q16 log2 units.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EFixed {
    bet: Bet,
    log2: i64,
    steps: u64,
    wins: u64,
}

impl EFixed {
    /// Wealth 1 (`log2 = 0`), no outcomes yet.
    pub const fn new(bet: Bet) -> Self {
        Self {
            bet,
            log2: 0,
            steps: 0,
            wins: 0,
        }
    }

    /// The bet.
    pub const fn bet(&self) -> Bet {
        self.bet
    }

    /// Integer log2-wealth in Q16 units. Never above the true log2-wealth.
    pub const fn log2_q16(&self) -> i64 {
        self.log2
    }

    /// Outcomes seen.
    pub const fn steps(&self) -> u64 {
        self.steps
    }

    /// Wins seen.
    pub const fn wins(&self) -> u64 {
        self.wins
    }

    /// Record one outcome. Returns the Q16 increment.
    pub fn observe(&mut self, won: bool) -> Result<i64, Overflow> {
        let d = if won { self.bet.win() } else { self.bet.loss() };
        self.log2 = self.log2.checked_add(d).ok_or(Overflow)?;
        self.steps += 1;
        self.wins += won as u64;
        Ok(d)
    }

    /// Record up to 64 outcomes packed as bits (bit `i` set = outcome `i`
    /// won), the ledger contract's evidence field. Returns the batch's Q16
    /// score. Bits at position `n` and above must be zero.
    pub fn observe_bits(&mut self, evidence: u64, n: u8) -> Result<i64, Overflow> {
        if n > 64 || (n < 64 && evidence >> n != 0) {
            return Err(Overflow);
        }
        let wins = evidence.count_ones() as u64;
        let d = self.bet.score(wins, n as u64).ok_or(Overflow)?;
        self.log2 = self.log2.checked_add(d).ok_or(Overflow)?;
        self.steps += n as u64;
        self.wins += wins;
        Ok(d)
    }

    /// Whether the log-wealth has reached the threshold (inclusive).
    pub const fn crossed(&self, t: Threshold) -> bool {
        self.log2 >= t.0
    }

    /// The evidence as a typed certificate (`e-fixed/log2-wealth`, `q16-log2`).
    pub const fn cert(&self) -> Cert {
        Cert::new(CERT_KIND, CERT_UNIT, Value::q16(self.log2))
    }

    /// `ACCEPT` once the threshold is reached, otherwise `REFUSE-EVIDENCE`
    /// carrying the evidence certificate.
    pub const fn verdict(&self, t: Threshold) -> Verdict {
        if self.crossed(t) {
            Verdict::Accept
        } else {
            Verdict::refuse_with(Refusal::Evidence, self.cert())
        }
    }
}

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;
