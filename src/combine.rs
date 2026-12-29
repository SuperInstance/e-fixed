//! Combining e-processes in Q16 log2 units.
//!
//! Two rules, and the choice between them is a declaration, not a default:
//!
//! - [`mean_lower`]: the average of e-values is an e-value under **any**
//!   dependence. Streams that watch one scene are correlated by
//!   construction, so this is the rule to use unless independence has been
//!   declared. In log2 units the average is not cheap to compute exactly, so
//!   this returns a lower bound, `max_i L_i − ⌈2^16 · log2 n⌉`, which is valid
//!   because the mean of `n` non-negative numbers is at least their maximum
//!   divided by `n`. Like everything here it errs low, so the combined
//!   process is still dominated.
//! - [`product`]: the product of e-values is an e-value only when the
//!   streams are independent (or sequentially valid one after another). In
//!   log2 units it is a sum.

use crate::{Overflow, Threshold};

/// A lower bound on `log2(mean of 2^{L_i})` in Q16 units: `max L_i` minus the
/// Q16 log2 of `n` rounded up. `None` for an empty slice.
pub fn mean_lower(log2s: &[i64]) -> Option<i64> {
    let max = *log2s.iter().max()?;
    let n = log2s.len() as u64;
    let penalty = Threshold::for_alpha(1, n)?.q16();
    max.checked_sub(penalty)
}

/// `Σ L_i`: the product of e-values, valid only for streams declared
/// independent.
pub fn product(log2s: &[i64]) -> Result<i64, Overflow> {
    log2s
        .iter()
        .try_fold(0i64, |acc, &l| acc.checked_add(l).ok_or(Overflow))
}
