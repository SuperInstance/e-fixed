use rounding_budget::*;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

fn parse_arg(args: &[String], name: &str, default: u64) -> u64 {
    for i in 0..args.len() {
        if args[i] == name && i + 1 < args.len() {
            return args[i + 1].parse().unwrap();
        }
    }
    default
}

fn fmt_num(x: f64) -> String {
    if x.is_finite() {
        format!("{:.6}", x)
    } else if x.is_infinite() && x > 0.0 {
        "inf".to_string()
    } else {
        "-inf".to_string()
    }
}

fn json_num(x: f64) -> String {
    if x.is_finite() {
        format!("{:.9}", x)
    } else {
        "null".to_string()
    }
}

fn run_jobs(jobs: &[(Config, u64, u64, u64, u64)], threads: usize) -> Vec<RunResult> {
    let mut buckets: Vec<Vec<usize>> = vec![Vec::new(); threads];
    for (i, _) in jobs.iter().enumerate() {
        buckets[i % threads].push(i);
    }
    let mut out: Vec<Option<RunResult>> = (0..jobs.len()).map(|_| None).collect();
    let results: Vec<Vec<(usize, RunResult)>> = std::thread::scope(|s| {
        let mut handles = Vec::new();
        for b in buckets.into_iter() {
            let jobs_ref = jobs;
            handles.push(s.spawn(move || {
                let mut local = Vec::with_capacity(b.len());
                for i in b {
                    let (cfg, seed, n_max, pn, pd) = jobs_ref[i];
                    local.push((i, run(cfg, seed, n_max, pn, pd)));
                }
                local
            }));
        }
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for local in results {
        for (i, r) in local {
            out[i] = Some(r);
        }
    }
    out.into_iter().map(|o| o.unwrap()).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let n_log = parse_arg(&args, "--n-log", 1_000_000_000);
    let n_prod = parse_arg(&args, "--n-prod", 10_000_000);
    let seeds = parse_arg(&args, "--seeds", 32);
    let n_wide = parse_arg(&args, "--n-wide", 10_000_000);
    let seeds_wide = parse_arg(&args, "--seeds-wide", 256);
    let alt_seeds = parse_arg(&args, "--alt-seeds", 200);
    let alt_nmax = parse_arg(&args, "--alt-nmax", 5000);
    let outdir = PathBuf::from(args.iter().skip_while(|a| *a != "--outdir").nth(1).cloned().unwrap_or_else(|| "results".to_string()));
    fs::create_dir_all(&outdir).unwrap();
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(14);
    eprintln!("rounding-budget: threads={} n_log={} n_prod={} seeds={} n_wide={} seeds_wide={} alt_seeds={}", threads, n_log, n_prod, seeds, n_wide, seeds_wide, alt_seeds);

    let cfgs = configs();

    let mut jobs = Vec::new();
    for cfg in &cfgs {
        let is_prod = cfg.name.starts_with("prod-");
        let n_max = if is_prod { n_prod } else { n_log };
        for seed in 0..seeds {
            jobs.push((*cfg, seed, n_max, 1u64, 2u64));
        }
    }
    let mut wide_jobs = Vec::new();
    for cfg in &cfgs {
        for seed in 0..seeds_wide {
            wide_jobs.push((*cfg, seed, n_wide, 1u64, 2u64));
        }
    }
    let mut alt_jobs = Vec::new();
    for cfg in &cfgs {
        for seed in 0..alt_seeds {
            alt_jobs.push((*cfg, seed, alt_nmax, 3u64, 4u64));
        }
    }
    eprintln!("jobs: null={} wide={} alt={}", jobs.len(), wide_jobs.len(), alt_jobs.len());

    let null_runs = run_jobs(&jobs, threads);
    let wide_runs = run_jobs(&wide_jobs, threads);
    let alt_runs = run_jobs(&alt_jobs, threads);

    let mut runs_csv = String::from("config,policy,proportion_win_num,proportion_win_den,seed,n_max,first_cross,max_log2,final_log2,steps_run\n");
    for r in &null_runs {
        runs_csv.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{}\n",
            r.config, r.policy, r.p_win_num, r.p_win_den, r.seed, r.n_max,
            if r.first_cross == 0 { "never".to_string() } else { r.first_cross.to_string() },
            fmt_num(r.max_log2), fmt_num(r.final_log2), r.steps_run
        ));
    }
    fs::write(outdir.join("null_runs.csv"), runs_csv).unwrap();

    let mut cp_csv = String::from("config,policy,seed,N,log2_wealth,crossed_by_N\n");
    for r in &null_runs {
        for (n, lg, c) in &r.checkpoints {
            cp_csv.push_str(&format!("{},{},{},{},{},{}\n", r.config, r.policy, r.seed, n, fmt_num(*lg), *c));
        }
    }
    fs::write(outdir.join("null_checkpoints.csv"), cp_csv).unwrap();

    let mut wide_csv = String::from("config,policy,proportion_win_num,proportion_win_den,seed,n_max,first_cross,max_log2,final_log2,steps_run\n");
    for r in &wide_runs {
        wide_csv.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{}\n",
            r.config, r.policy, r.p_win_num, r.p_win_den, r.seed, r.n_max,
            if r.first_cross == 0 { "never".to_string() } else { r.first_cross.to_string() },
            fmt_num(r.max_log2), fmt_num(r.final_log2), r.steps_run
        ));
    }
    fs::write(outdir.join("null_wide_runs.csv"), wide_csv).unwrap();

    let mut alt_csv = String::from("config,policy,proportion_win_num,proportion_win_den,seed,n_max,first_cross,max_log2,final_log2\n");
    for r in &alt_runs {
        alt_csv.push_str(&format!(
            "{},{},{},{},{},{},{},{},{}\n",
            r.config, r.policy, r.p_win_num, r.p_win_den, r.seed, r.n_max,
            if r.first_cross == 0 { "never".to_string() } else { r.first_cross.to_string() },
            fmt_num(r.max_log2), fmt_num(r.final_log2)
        ));
    }
    fs::write(outdir.join("power_runs.csv"), alt_csv).unwrap();

    let mut log_ctrl: BTreeMap<(u64, u64), f64> = BTreeMap::new();
    let mut prod_ctrl: BTreeMap<(u64, u64), f64> = BTreeMap::new();
    for r in &null_runs {
        if r.config == "log-f64" {
            for (n, lg, _) in &r.checkpoints {
                log_ctrl.insert((r.seed, *n), *lg);
            }
        } else if r.config == "prod-f64" {
            for (n, lg, _) in &r.checkpoints {
                prod_ctrl.insert((r.seed, *n), *lg);
            }
        }
    }

    let mut summary = String::from("{\n  \"experiment\": \"rounding-induced false-discovery boundary\",\n  \"alpha\": 0.05,\n  \"threshold_wealth\": 20.0,\n  \"threshold_log2\": ");
    summary.push_str(&format!("{:.9}", T_LOG2));
    summary.push_str(",\n  \"lambda_k\": 8,\n  \"seeds_main\": ");
    summary.push_str(&seeds.to_string());
    summary.push_str(",\n  \"seeds_wide\": ");
    summary.push_str(&seeds_wide.to_string());
    summary.push_str(",\n  \"n_wide\": ");
    summary.push_str(&n_wide.to_string());
    summary.push_str(",\n  \"configs\": [\n");
    let mut cert_entries: Vec<String> = Vec::new();
    let mut first_cfg = true;
    for cfg in &cfgs {
        let runs: Vec<&RunResult> = null_runs.iter().filter(|r| r.config == cfg.name).collect();
        if runs.is_empty() { continue; }
        let n_max = runs[0].n_max;
        let mut ns: Vec<u64> = runs[0].checkpoints.iter().map(|c| c.0).collect();
        ns.sort();
        ns.dedup();
        let is_prod = cfg.name.starts_with("prod-");
        let ctrl_map = if is_prod { &prod_ctrl } else { &log_ctrl };
        let ctrl_name = if is_prod { "prod-f64" } else { "log-f64" };

        let mut crossing_by_n: Vec<(u64, usize)> = Vec::new();
        for &n in &ns {
            let cnt = runs.iter().filter(|r| r.first_cross != 0 && r.first_cross <= n).count();
            crossing_by_n.push((n, cnt));
        }
        let ever = runs.iter().filter(|r| r.first_cross != 0).count();
        let max_exc = runs.iter().map(|r| r.max_log2).fold(f64::NEG_INFINITY, f64::max);
        let finite_final: Vec<f64> = runs.iter().map(|r| r.final_log2).filter(|x| x.is_finite()).collect();
        let mean_final = if finite_final.is_empty() { f64::NEG_INFINITY } else { finite_final.iter().sum::<f64>() / finite_final.len() as f64 };
        let underflowed = runs.iter().filter(|r| !r.final_log2.is_finite()).count();

        let mut drift_at: Vec<(u64, Option<f64>, usize)> = Vec::new();
        for &n in &ns {
            let mut sum = 0.0f64;
            let mut cnt = 0usize;
            let mut und = 0usize;
            for r in &runs {
                let mine = r.checkpoints.iter().find(|c| c.0 == n).map(|c| c.1).unwrap_or(f64::NEG_INFINITY);
                if !mine.is_finite() {
                    und += 1;
                    continue;
                }
                let ctrl = if r.config == ctrl_name {
                    mine
                } else {
                    *ctrl_map.get(&(r.seed, n)).unwrap_or(&mine)
                };
                if ctrl.is_finite() {
                    sum += mine - ctrl;
                    cnt += 1;
                } else {
                    und += 1;
                }
            }
            drift_at.push((n, if cnt > 0 { Some(sum / cnt as f64) } else { None }, und));
        }

        let wruns: Vec<&RunResult> = wide_runs.iter().filter(|r| r.config == cfg.name).collect();
        let wide_ever = wruns.iter().filter(|r| r.first_cross != 0).count();
        let wide_max_exc = wruns.iter().map(|r| r.max_log2).fold(f64::NEG_INFINITY, f64::max);
        let wide_first_cross_min = wruns.iter().filter(|r| r.first_cross != 0).map(|r| r.first_cross).min().unwrap_or(0);
        let wide_first_cross_max = wruns.iter().filter(|r| r.first_cross != 0).map(|r| r.first_cross).max().unwrap_or(0);

        let aruns: Vec<&RunResult> = alt_runs.iter().filter(|r| r.config == cfg.name).collect();
        let alt_crossed = aruns.iter().filter(|r| r.first_cross != 0).count();
        let mut alt_steps: Vec<u64> = aruns.iter().filter(|r| r.first_cross != 0).map(|r| r.first_cross).collect();
        alt_steps.sort();
        let alt_median = if alt_steps.is_empty() { 0 } else { alt_steps[alt_steps.len() / 2] };
        let alt_mean = if alt_steps.is_empty() { 0.0 } else { alt_steps.iter().sum::<u64>() as f64 / alt_steps.len() as f64 };
        let alt_never = aruns.len() - alt_crossed;

        if !first_cfg { summary.push_str(",\n"); }
        first_cfg = false;
        summary.push_str("    {\n");
        summary.push_str(&format!("      \"config\": \"{}\",\n", cfg.name));
        summary.push_str(&format!("      \"policy\": \"{}\",\n", cfg.policy.name()));
        summary.push_str(&format!("      \"kind\": \"{}\",\n", if is_prod { "running-product" } else if cfg.name == "exact-int-q16" { "integer-q16-table" } else { "log-accumulator" }));
        summary.push_str(&format!("      \"n_max\": {},\n", n_max));
        summary.push_str(&format!("      \"seeds\": {},\n", runs.len()));
        summary.push_str(&format!("      \"ever_crossed\": {},\n", ever));
        summary.push_str(&format!("      \"empirical_type_I_rate\": {},\n", json_num(ever as f64 / runs.len() as f64)));
        summary.push_str("      \"crossing_by_N\": {");
        for (i, (n, c)) in crossing_by_n.iter().enumerate() {
            if i > 0 { summary.push_str(", "); }
            summary.push_str(&format!("\"{}\": {}", n, c));
        }
        summary.push_str("},\n");
        summary.push_str(&format!("      \"max_excursion_log2\": {},\n", json_num(max_exc)));
        summary.push_str(&format!("      \"mean_final_log2\": {},\n", json_num(mean_final)));
        summary.push_str(&format!("      \"underflowed_seeds\": {},\n", underflowed));
        summary.push_str("      \"drift_vs_control\": {");
        for (i, (n, d, und)) in drift_at.iter().enumerate() {
            if i > 0 { summary.push_str(", "); }
            summary.push_str(&format!("\"{}\": {{\"mean_drift_log2\": {}, \"unpaired_or_underflow\": {}}}", n, match d { Some(x) => json_num(*x), None => "null".to_string() }, und));
        }
        summary.push_str("},\n");
        summary.push_str(&format!("      \"wide_n\": {}, \"wide_seeds\": {}, \"wide_ever_crossed\": {}, \"wide_empirical_type_I_rate\": {}, \"wide_max_excursion_log2\": {}, \"wide_first_cross_min\": {}, \"wide_first_cross_max\": {},\n",
            n_wide, wruns.len(), wide_ever, json_num(wide_ever as f64 / wruns.len().max(1) as f64), json_num(wide_max_exc), wide_first_cross_min, wide_first_cross_max));
        summary.push_str(&format!("      \"alt_crossed\": {}, \"alt_seeds\": {}, \"alt_median_steps\": {}, \"alt_mean_steps\": {}, \"alt_never\": {}\n", alt_crossed, aruns.len(), alt_median, json_num(alt_mean), alt_never));
        summary.push_str("    }");

        let entry = format!(
            "    {{\"config\": \"{}\", \"policy\": \"{}\", \"kind\": \"{}\", \"n_tested\": {}, \"seeds\": {}, \"ever_crossed\": {}, \"empirical_type_I_rate\": {}, \"max_excursion_log2\": {}, \"wide_n\": {}, \"wide_seeds\": {}, \"wide_ever_crossed\": {}, \"drift_at_nmax\": {}, \"alt_median_steps\": {}, \"alt_never\": {}}}",
            cfg.name, cfg.policy.name(),
            if is_prod { "running-product" } else if cfg.name == "exact-int-q16" { "integer-q16-table" } else { "log-accumulator" },
            n_max, runs.len(), ever, json_num(ever as f64 / runs.len() as f64), json_num(max_exc),
            n_wide, wruns.len(), wide_ever,
            drift_at.last().and_then(|x| x.1).map(json_num).unwrap_or_else(|| "null".to_string()),
            alt_median, alt_never
        );
        cert_entries.push(entry);
    }
    summary.push_str("\n  ]\n}\n");
    fs::write(outdir.join("summary.json"), summary).unwrap();

    let mut cert = String::from("{\n  \"certificate\": \"rounding-safe step budget (measured)\",\n  \"process\": \"e-fixed betting e-process, lambda=8/16, binary outcomes, H0: fair coin (E[ratio]=1)\",\n  \"alpha\": 0.05,\n  \"threshold\": \"wealth >= 20 (log2 wealth >= log2(20))\",\n  \"range_tested\": {\"n_max_log_models\": ");
    cert.push_str(&n_log.to_string());
    cert.push_str(", \"n_max_product_models\": ");
    cert.push_str(&n_prod.to_string());
    cert.push_str(", \"n_wide\": ");
    cert.push_str(&n_wide.to_string());
    cert.push_str(", \"seeds_main\": ");
    cert.push_str(&seeds.to_string());
    cert.push_str(", \"seeds_wide\": ");
    cert.push_str(&seeds_wide.to_string());
    cert.push_str("},\n  \"entries\": [\n");
    cert.push_str(&cert_entries.join(",\n"));
    cert.push_str("\n  ]\n}\n");
    fs::write(outdir.join("certificate.json"), cert).unwrap();

    eprintln!("wrote results to {}", outdir.display());
}
