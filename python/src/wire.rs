//! honest-core wire shapes (SPEC §6), shared by every block's wheel.
use honest_core::{Cert, Verdict};
use pyo3::prelude::*;
use pyo3::types::PyDict;

pub fn cert<'py>(py: Python<'py>, c: &Cert) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("kind", c.kind)?;
    d.set_item("unit", c.unit)?;
    d.set_item("num", c.bound.num())?;
    d.set_item("den", c.bound.den())?;
    d.set_item("rule", c.rule)?;
    Ok(d)
}

pub fn verdict<'py>(py: Python<'py>, v: &Verdict) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("code", v.code())?;
    match v {
        Verdict::Refuse { cert: Some(c), .. } => d.set_item("cert", cert(py, c)?)?,
        _ => d.set_item("cert", py.None())?,
    }
    Ok(d)
}
