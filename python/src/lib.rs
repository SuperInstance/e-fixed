//! Python bindings for e-fixed.
use ::e_fixed as ef;
use pyo3::exceptions::{PyOverflowError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::PyDict;

mod wire;

fn overflow(_: ef::Overflow) -> PyErr {
    PyErr::new::<PyOverflowError, _>("log-wealth would overflow, or evidence bits above n")
}

/// A fixed-fraction betting e-process (λ = k/16) in Q16 log2 units.
#[pyclass(module = "e_fixed")]
struct EFixed(ef::EFixed);

#[pymethods]
impl EFixed {
    #[new]
    fn new(k: u8) -> PyResult<Self> {
        let bet = ef::Bet::new(k).ok_or_else(|| PyValueError::new_err("k must be in 1..=15"))?;
        Ok(Self(ef::EFixed::new(bet)))
    }

    /// Record one outcome; returns the Q16 increment.
    fn observe(&mut self, won: bool) -> PyResult<i64> {
        self.0.observe(won).map_err(overflow)
    }

    /// Record up to 64 outcomes packed as bits; returns the batch's Q16 score.
    fn observe_bits(&mut self, evidence: u64, n: u8) -> PyResult<i64> {
        self.0.observe_bits(evidence, n).map_err(overflow)
    }

    /// Integer log2-wealth in Q16 units (never above the true value).
    #[getter]
    fn log2_q16(&self) -> i64 {
        self.0.log2_q16()
    }

    #[getter]
    fn steps(&self) -> u64 {
        self.0.steps()
    }

    #[getter]
    fn wins(&self) -> u64 {
        self.0.wins()
    }

    #[getter]
    fn k(&self) -> u8 {
        self.0.bet().k()
    }

    /// Whether the log-wealth has reached `threshold_q16` (inclusive).
    fn crossed(&self, threshold_q16: i64) -> bool {
        self.0.crossed(ef::Threshold::from_q16(threshold_q16))
    }

    /// The evidence as a certificate dict.
    fn cert<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        wire::cert(py, &self.0.cert())
    }

    /// ACCEPT once crossed, else REFUSE-EVIDENCE with the evidence cert.
    fn verdict<'py>(&self, py: Python<'py>, threshold_q16: i64) -> PyResult<Bound<'py, PyDict>> {
        wire::verdict(py, &self.0.verdict(ef::Threshold::from_q16(threshold_q16)))
    }

    fn __repr__(&self) -> String {
        format!(
            "EFixed(k={}, log2_q16={}, steps={})",
            self.0.bet().k(),
            self.0.log2_q16(),
            self.0.steps()
        )
    }
}

/// Threshold (Q16 log2) for α = num/den, rounded up: never below the exact value.
#[pyfunction]
fn threshold_for_alpha(num: u64, den: u64) -> PyResult<i64> {
    ef::Threshold::for_alpha(num, den)
        .map(|t| t.q16())
        .ok_or_else(|| PyValueError::new_err("need 0 < num <= den"))
}

/// Threshold (Q16 log2) for α = 2^-bits, exact.
#[pyfunction]
fn threshold_for_alpha_pow2(bits: u32) -> PyResult<i64> {
    ef::Threshold::for_alpha_pow2(bits)
        .map(|t| t.q16())
        .ok_or_else(|| PyValueError::new_err("bits must be at most 46"))
}

/// Lower bound on log2 of the mean of e-values (valid under any dependence).
#[pyfunction]
fn mean_lower(log2s: Vec<i64>) -> PyResult<i64> {
    ef::combine::mean_lower(&log2s).ok_or_else(|| PyValueError::new_err("need at least one value"))
}

/// Sum of log2 e-values: the product, valid only for independent streams.
#[pyfunction]
fn product(log2s: Vec<i64>) -> PyResult<i64> {
    ef::combine::product(&log2s).map_err(overflow)
}

#[pymodule]
fn e_fixed(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<EFixed>()?;
    m.add_function(wrap_pyfunction!(threshold_for_alpha, m)?)?;
    m.add_function(wrap_pyfunction!(threshold_for_alpha_pow2, m)?)?;
    m.add_function(wrap_pyfunction!(mean_lower, m)?)?;
    m.add_function(wrap_pyfunction!(product, m)?)?;
    m.add("LW", ef::LW.to_vec())?;
    m.add("LL", ef::LL.to_vec())?;
    m.add("Q16_ONE", ef::Q16_ONE)?;
    m.add("CERT_KIND", ef::CERT_KIND)?;
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    Ok(())
}
