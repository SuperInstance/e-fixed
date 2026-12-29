import math
import pathlib
import random
import struct

import e_fixed as ef
import pytest

VEC = pathlib.Path(__file__).resolve().parents[2] / "tests" / "vectors"


def test_tables_are_exact_floors():
    def fl(a):
        return (a ** 65536).bit_length() - 1 - 2 ** 18

    assert ef.LW[1:] == [fl(16 + k) for k in range(1, 16)]
    assert ef.LL[1:] == [fl(16 - k) for k in range(1, 16)]


def test_thresholds_match_vectors():
    for line in (VEC / "alpha-ceil.txt").read_text().splitlines():
        if line.startswith("#") or not line.strip():
            continue
        num, den, want = map(int, line.split())
        assert ef.threshold_for_alpha(num, den) == want
    with pytest.raises(ValueError):
        ef.threshold_for_alpha(0, 1)


def test_dominated_by_float_truth():
    rng = random.Random(5)
    for _ in range(200):
        k = rng.randint(1, 15)
        e = ef.EFixed(k)
        truth = 0.0
        for _ in range(rng.randint(0, 300)):
            won = rng.random() < 0.5
            e.observe(won)
            truth += math.log2(1 + k / 16) if won else math.log2(1 - k / 16)
            assert e.log2_q16 / 65536 <= truth + 1e-9


def test_ledger_pinned_run_e_values():
    genesis = (VEC / "genesis.bin").read_bytes()
    recs = (VEC / "records.bin").read_bytes()
    m = genesis[6]
    ks = [genesis[44 + 24 * c + 12] for c in range(m)]
    procs = [ef.EFixed(k) for k in ks]
    for i in range(0, len(recs), 160):
        r = recs[i : i + 128]
        cls, flags, n_ev, wins = r[9], r[12], r[13], r[14]
        e_log2, lam = struct.unpack_from("<qq", r, 48)
        if flags & 8:
            assert procs[cls].observe_bits((1 << wins) - 1, n_ev) == e_log2
            assert procs[cls].log2_q16 == lam


def test_wire_shapes_and_combiners():
    e = ef.EFixed(8)
    c = e.verdict(ef.threshold_for_alpha_pow2(1))["cert"]
    assert c == {"kind": "e-fixed/log2-wealth", "unit": "q16-log2", "num": 0, "den": 1, "rule": None}
    assert ef.mean_lower([65536, 0]) == 0
    assert ef.product([1, 2]) == 3
    with pytest.raises(OverflowError):
        ef.product([2 ** 62, 2 ** 62])


def test_readme_example():
    text = (pathlib.Path(__file__).resolve().parents[1] / "README.md").read_text()
    exec(compile(text.split("```python")[1].split("```")[0], "README.md", "exec"), {})
