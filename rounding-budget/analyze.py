#!/usr/bin/env python3
"""Derive the N_critical(precision) table and certificate spec from raw runs."""
import csv, json, sys, os, math, struct
from collections import defaultdict

def binom_tail_ge(k, n, p=0.05):
    return sum(math.comb(n, i) * p**i * (1-p)**(n-i) for i in range(k, n+1))

def main(outdir):
    summary = json.load(open(os.path.join(outdir, "summary.json")))
    wide = defaultdict(list)
    for row in csv.DictReader(open(os.path.join(outdir, "null_wide_runs.csv"))):
        fc = row["first_cross"]
        wide[(row["config"], row["policy"])].append(None if fc == "never" else int(fc))
    main_fc = defaultdict(list)
    for row in csv.DictReader(open(os.path.join(outdir, "null_runs.csv"))):
        fc = row["first_cross"]
        main_fc[(row["config"], row["policy"])].append(None if fc == "never" else int(fc))
    rows = []
    cert_entries = []
    for c in summary["configs"]:
        name, pol, kind = c["config"], c["policy"], c["kind"]
        n_max = c["n_max"]
        seeds = c["seeds"]
        w = wide[(name, pol)]
        w_ever = sum(1 for x in w if x is not None)
        w_rate = w_ever / max(len(w), 1)
        w_pval = binom_tail_ge(w_ever, len(w), 0.05)
        w_sorted = sorted(x for x in w if x is not None)
        n_crit_wide = None
        for i, step in enumerate(w_sorted):
            cnt = i + 1
            if cnt / len(w) > 0.05 and binom_tail_ge(cnt, len(w), 0.05) < 0.01:
                n_crit_wide = step
                break
        mf = sorted(x for x in main_fc[(name, pol)] if x is not None)
        n_crit_main = None
        for i, step in enumerate(mf):
            cnt = i + 1
            if cnt / seeds > 0.05 and binom_tail_ge(cnt, seeds, 0.05) < 0.05:
                n_crit_main = step
                break
        drift = c["drift_vs_control"][str(n_max)]["mean_drift_log2"]
        win_f32 = struct.unpack("f", struct.pack("f", 0.5849625007211562))[0]
        incs = {
            "exact-int-q16": (38336/65536, -1.0),
            "log-f64": (0.5849625007211562, -1.0),
            "log-f32": (win_f32, -1.0),
            "log-e4m3-down": (0.5625, -1.0),
            "log-e4m3-nearest": (0.5625, -1.0),
            "log-e4m3-up": (0.625, -1.0),
            "log-nvfp4-down": (0.46875, -0.9375),
            "log-nvfp4-nearest": (0.515625, -1.03125),
            "log-nvfp4-up": (0.6875, -0.6875),
        }
        abs_drift_step = None
        if name in incs:
            wi, li = incs[name]
            abs_drift_step = 0.5 * (wi + li)
        rows.append({
            "config": name, "policy": pol, "kind": kind,
            "n_max": n_max, "seeds_main": seeds,
            "main_ever_crossed": c["ever_crossed"],
            "main_type_I_rate": round(c["empirical_type_I_rate"], 6),
            "N_critical_main": n_crit_main if n_crit_main else "none<=Nmax",
            "wide_n": c["wide_n"], "wide_seeds": c["wide_seeds"],
            "wide_ever_crossed": w_ever,
            "wide_type_I_rate": round(w_rate, 6),
            "wide_binom_p_vs_0.05": round(w_pval, 6),
            "N_critical_wide": n_crit_wide if n_crit_wide else "none<=Nwide",
            "max_excursion_log2": c["max_excursion_log2"],
            "drift_vs_fp64_at_Nmax": drift,
            "drift_vs_fp64_per_step": (None if drift is None else round(drift / n_max, 12)),
            "theoretical_abs_log2_drift_per_step": (None if abs_drift_step is None else round(abs_drift_step, 9)),
            "alt_median_steps_p75": c["alt_median_steps"],
            "alt_never_p75": c["alt_never"],
        })
        safe = (n_crit_main is None and n_crit_wide is None)
        cert_entries.append({
            "precision": name,
            "rounding_policy": pol,
            "accumulator": kind,
            "N_safe_measured": n_max if safe else None,
            "N_critical": (n_crit_wide if n_crit_wide else n_crit_main),
            "alpha": 0.05,
            "seeds_main": seeds,
            "seeds_wide": c["wide_seeds"],
            "type_I_rate_main": round(c["empirical_type_I_rate"], 6),
            "type_I_rate_wide": round(w_rate, 6),
            "max_excursion_log2": c["max_excursion_log2"],
            "drift_vs_fp64_log2_at_Nmax": drift,
            "theoretical_abs_log2_drift_per_step": abs_drift_step,
            "power_alt_p075_median_steps": c["alt_median_steps"],
            "power_alt_p075_never_crossed": c["alt_never"],
        })
    with open(os.path.join(outdir, "n_critical.csv"), "w", newline="") as f:
        wr = csv.DictWriter(f, fieldnames=list(rows[0].keys()))
        wr.writeheader()
        wr.writerows(rows)
    cert = {
        "certificate": "rounding-safe step budget (measured, not proved)",
        "process": "e-fixed betting e-process lambda=8/16, binary outcomes, H0 fair coin E[ratio]=1",
        "alpha": 0.05,
        "threshold": "wealth >= 20 (log2 wealth >= log2(20))",
        "range_tested": {
            "log_models_n_max": summary["configs"][0]["n_max"],
            "seeds_main": summary["seeds_main"],
            "wide_n": summary["n_wide"],
            "seeds_wide": summary["seeds_wide"],
            "power_alt_p": 0.75,
            "power_alt_seeds": 200,
            "power_alt_n_max": 5000,
        },
        "entries": cert_entries,
    }
    json.dump(cert, open(os.path.join(outdir, "certificate_spec.json"), "w"), indent=2)
    print(f"wrote {outdir}/n_critical.csv and {outdir}/certificate_spec.json")
    print(f"{'config':22s} {'main_rate':>9s} {'Ncrit_main':>12s} {'wide_rate':>9s} {'p':>7s} {'Ncrit_wide':>12s} {'absdrift/step':>13s} {'altmed':>6s} {'altnever':>8s}")
    for r in rows:
        print(f"{r['config']:22s} {r['main_type_I_rate']:9.3f} {str(r['N_critical_main']):>12s} {r['wide_type_I_rate']:9.3f} {r['wide_binom_p_vs_0.05']:7.4f} {str(r['N_critical_wide']):>12s} {str(r['theoretical_abs_log2_drift_per_step']):>13s} {r['alt_median_steps_p75']:6d} {r['alt_never_p75']:8d}")

if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else "results")
