"""Rebuild every README figure from the crate's own output.

    python3 docs/figures/make_figures.py

Runs `cargo run --release --example proving_ground -- json` (about a second)
and draws the SVGs next to this file. Standard library only; svgkit.py is the
drawing helper.
"""

import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from svgkit import INK, INK2, SERIES, Svg  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(HERE))
out = subprocess.run(
    ["cargo", "run", "--quiet", "--release", "--example", "proving_ground", "--", "json"],
    cwd=ROOT, check=True, capture_output=True, text=True).stdout
D = json.loads(out)
Q = 65536.0
BLUE, ORANGE, AQUA = SERIES[0], SERIES[1], SERIES[2]


def save(svg, name):
    svg.save(os.path.join(HERE, name))
    print("wrote", name)


# ------------------------------------------------------- 1. wealth paths
T = D["t100"] / Q
s = Svg(780, 400, "Wealth paths of the integer e-process",
        "Sixteen runs of EFixed with bet 1/2 and alpha 1/100. Eight under a fair coin drift "
        "down; eight with win rate 3/4 climb and cross the threshold log2(100) = 6.64 bits.")
s.text(24, 28, "Betting against the null: log2 wealth of EFixed (bet λ = 1/2), 16 runs", size=14, weight=600)
s.text(24, 47, "One bit up = wealth doubled. Reject the null the first time wealth reaches 1/α = 100.",
       size=12, fill=INK2)
x0, y0, x1, y1 = 74, 70, 600, 330
m = s.frame(x0, y0, x1, y1, (0, 80), (-24, 24), [0, 10, 20, 30, 40, 50, 60, 70, 80],
            [-24, -16, -8, 0, 8, 16, 24], xlabel="outcomes observed", ylabel="log2 wealth (bits)",
            yfmt=lambda v: f"{v:+d}" if v else "0")
# threshold
_, ty = m(0, T)
s.line(x0, ty, x1, ty, stroke=INK2, dash="5 4", sw=1.5)
s.text(x1 + 8, ty + 4, "1/α = 100", size=12, fill=INK)
s.text(x1 + 8, ty + 19, f"T = {D['t100']} (Q16)", size=11, fill=INK2, mono=True)
_, zy = m(0, 0)
s.text(x1 + 8, zy + 4, "start: wealth 1", size=11, fill=INK2)


def draw(paths, color):
    firsts = []
    for p in paths:
        pts = [m(i, max(-24, v / Q)) for i, v in enumerate(p)]
        s.poly(pts, stroke=color, sw=1.6, extra='stroke-opacity="0.85"')
        for i, v in enumerate(p):
            if v >= D["t100"]:
                firsts.append(m(i, v / Q))
                break
    return firsts


draw(D["paths_null"], BLUE)
hits = draw(D["paths_alt"], ORANGE)
for (hx, hy) in hits:
    s.circle(hx, hy, r=4.5, fill=ORANGE)
s.rect(x1 + 8, m(0, -15)[1] - 6, 22, 4, fill=BLUE, rx=2)
s.text(x1 + 36, m(0, -15)[1], "fair coin (the null):", size=12, fill=INK)
s.text(x1 + 36, m(0, -15)[1] + 16, "drifts down", size=12, fill=INK2)
s.rect(x1 + 8, m(0, 16)[1] - 6, 22, 4, fill=ORANGE, rx=2)
s.text(x1 + 36, m(0, 16)[1], "wins 3 of 4:", size=12, fill=INK)
s.text(x1 + 36, m(0, 16)[1] + 16, "climbs, crosses", size=12, fill=INK2)
s.text(24, 390, "Dots mark each run's first crossing; a run may stop there. Paths below −24 bits are clipped.",
       size=11, fill=INK2)
save(s, "wealth.svg")

# ------------------------------------------------------- 2. rounding down
s = Svg(860, 380, "Rounding down: every table entry sits at or below the true value",
        "Left: the gap between 2^16 log2(1 +- k/16) and the table entry, for all 30 entries; every gap "
        "is in [0, 1). Right: the accumulated gap along one 2,000-outcome fair-coin path stays under "
        "one Q16 unit per outcome.")
s.text(24, 28, "Refusal lean: the integer log-wealth never overstates the evidence", size=14, weight=600)
# left panel
lx0, ly0, lx1, ly1 = 70, 70, 390, 290
m = s.frame(lx0, ly0, lx1, ly1, (0.5, 15.5), (-0.25, 1.25), [1, 4, 8, 12, 15], [0, 0.5, 1],
            xlabel="bet index k (λ = k/16)", ylabel="true − table (Q16 units)",
            yfmt=lambda v: f"{v:g}")
_, a = m(0, 0)
_, b = m(0, 1)
s.rect(lx0, b, lx1 - lx0, a - b, fill="#eef5fd", rx=0)
s.line(lx0, a, lx1, a, stroke=INK2, sw=1)
s.line(lx0, b, lx1, b, stroke=INK2, sw=1, dash="4 4")
s.text(lx0 + 6, a + 14, "0: never above the true value", size=11, fill=INK2)
s.text(lx0 + 6, b - 6, "1: at most one unit below", size=11, fill=INK2)
for k in range(1, 16):
    gx, gy = m(k - 0.15, D["gap_win"][k - 1])
    s.circle(gx, gy, r=4.5, fill=BLUE)
    gx, gy = m(k + 0.15, D["gap_loss"][k - 1])
    s.circle(gx, gy, r=4.5, fill=ORANGE)
s.circle(lx0 + 10, 56, r=4.5, fill=BLUE)
s.text(lx0 + 20, 60, "win entry LW[k]", size=12, fill=INK)
s.circle(lx0 + 140, 56, r=4.5, fill=ORANGE)
s.text(lx0 + 150, 60, "loss entry LL[k]", size=12, fill=INK)
s.text(lx0, ly1 + 52, "All 30 gaps lie in [0, 1); the 4 at 0 are exact powers of two.", size=11, fill=INK2)
# right panel
rx0, ry0, rx1, ry1 = 500, 70, 820, 290
m = s.frame(rx0, ry0, rx1, ry1, (0, 2000), (0, 2000), [0, 500, 1000, 1500, 2000],
            [0, 500, 1000, 1500, 2000], xlabel="outcomes (fair coin)", ylabel="accumulated gap (Q16 units)")
s.poly([m(0, 0), m(2000, 2000)], stroke=INK2, sw=1.5, extra='stroke-dasharray="5 4"')
s.text(m(1180, 1350)[0], m(1180, 1350)[1], "bound: 1 unit per outcome", size=11, fill=INK2, anchor="end")
for key, col, lab in [("gap_path_1", BLUE, "λ = 1/16"), ("gap_path_8", AQUA, "λ = 8/16")]:
    pts = [m(0, 0)] + [m(10 * (i + 1), v) for i, v in enumerate(D[key])]
    s.poly(pts, stroke=col, sw=2)
    lx, ly = pts[-1]
    s.text(lx - 4, ly - 8, lab, size=12, fill=INK, anchor="end")
s.text(rx0, ry1 + 52, "After n outcomes the integer wealth is at least", size=11, fill=INK2)
s.text(rx0, ry1 + 66, "2^(−n/65536) times the true wealth.", size=11, fill=INK2)
save(s, "rounding.svg")

# ------------------------------------------------ 3. Ville, exactly
c = D["crossing_curve"]
alpha = 1 / 32
s = Svg(760, 400, "False alarms under a fair coin: exact, Monte Carlo, and Ville's bound",
        "Exact probability that EFixed with bet 1/2 has crossed log2(32) = 5 bits within t outcomes "
        "under a fair coin, from dynamic programming over the integer lattice, with two 20,000-run "
        "Monte Carlo estimates at t = 400 and Ville's bound alpha = 1/32.")
s.text(24, 28, "Ville's inequality holds with room: exact false-alarm curve (λ = 1/2, α = 1/32)", size=14, weight=600)
s.text(24, 47, "Fair coin, peek after every outcome, stop at the first crossing of T = 5 bits.", size=12, fill=INK2)
x0, y0, x1, y1 = 80, 72, 560, 300
m = s.frame(x0, y0, x1, y1, (0, 1000), (0, 0.035), [0, 200, 400, 600, 800, 1000],
            [0, 0.01, 0.02, 0.03], xlabel="outcomes watched (t)", ylabel="P(crossed by t)",
            yfmt=lambda v: f"{v:.2f}")
_, ay = m(0, alpha)
s.line(x0, ay, x1, ay, stroke=INK2, dash="5 4", sw=1.5)
s.text(x1 + 8, ay + 4, "Ville's bound α = 0.0312", size=12, fill=INK)
s.poly([m(t, v) for t, v in enumerate(c)], stroke=BLUE, sw=2)
_, ey = m(0, c[-1])
s.text(x1 + 8, ey + 4, f"exact: {c[-1]:.4f}", size=12, fill=INK)
s.text(x1 + 8, ey + 19, "(dynamic programming)", size=11, fill=INK2)
for val, dx, col, lab in [(D["mc_splitmix"], -6, AQUA, "SplitMix64"), (D["mc_t1"], 6, ORANGE, "t1_lean.py flips")]:
    se = (val * (1 - val) / 20000) ** 0.5
    px, py = m(400, val)
    _, plo = m(0, val - 1.96 * se)
    _, phi = m(0, val + 1.96 * se)
    s.line(px + dx, plo, px + dx, phi, stroke=col, sw=2)
    s.circle(px + dx, py, r=4.5, fill=col)
s.circle(x0 + 330, y1 + 52, r=4.5, fill=AQUA)
s.text(x0 + 340, y1 + 56, "Monte Carlo, SplitMix64", size=11, fill=INK2)
s.circle(x0 + 330, y1 + 70, r=4.5, fill=ORANGE)
s.text(x0 + 340, y1 + 74, "Monte Carlo, t1_lean.py's flips", size=11, fill=INK2)
s.text(24, y1 + 56, "Bars: 95% intervals of 20,000 runs at t = 400.", size=11, fill=INK2)
s.text(24, y1 + 74, "The gap to α is overshoot: the walk jumps past T.", size=11, fill=INK2)
save(s, "ville.svg")
