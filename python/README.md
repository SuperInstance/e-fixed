# e-fixed (Python)

Python wheel of the Rust crate [`e-fixed`](https://crates.io/crates/e-fixed):
anytime-valid evidence kept as an integer. A betting e-process with bet
fraction `k/16` stores `log2(wealth)` in Q16 units; its tables are rounded
down, so the integer process never exceeds the true martingale and Ville's
inequality still bounds the false-alarm rate by α however often you peek.
The same integers come out of an MCU running the Rust crate, so a Python
monitor and a device agree to the bit.

```python
import e_fixed

t = e_fixed.threshold_for_alpha(1, 100)       # α = 1/100, rounded up
e = e_fixed.EFixed(8)                         # λ = 1/2
e.observe_bits(0xFFFF, 16)                    # 16 of 16 outcomes won
assert e.crossed(t)
assert e.verdict(t)["code"] == "ACCEPT"
assert e_fixed.EFixed(8).verdict(t)["code"] == "REFUSE-EVIDENCE"
```

Verdicts and certificates use the `honest-core` shapes, so they mix with the
other blocks' results.

MIT licence.
