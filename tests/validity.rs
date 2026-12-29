//! Properties: the integer process never exceeds the true log-wealth, the
//! false-alarm rate under the null stays under α with optional stopping,
//! and the combiners err low.
mod common;
use e_fixed::{combine, Bet, EFixed, Threshold};

#[test]
fn prop_integer_log_wealth_is_dominated() {
    common::check(11, 3000, |r| {
        let bet = Bet::new(1 + r.below(15) as u8).unwrap();
        let lam = bet.k() as f64 / 16.0;
        let mut e = EFixed::new(bet);
        let mut truth = 0.0f64; // ln-free: track log2 in f64
        for _ in 0..r.below(400) {
            let won = r.coin();
            e.observe(won).unwrap();
            truth += if won {
                (1.0 + lam).log2()
            } else {
                (1.0 - lam).log2()
            };
            assert!(e.log2_q16() as f64 / 65536.0 <= truth + 1e-9);
        }
        // and the gap is at most one Q16 unit per step
        assert!(truth - e.log2_q16() as f64 / 65536.0 <= e.steps() as f64 / 65536.0 + 1e-9);
    });
}

#[test]
fn null_false_alarm_rate_with_optional_stopping() {
    // Fair coin (the boundary of the null), stop at the first crossing,
    // peek after every outcome. Ville: P(ever cross 1/α) <= α.
    let t = Threshold::for_alpha(1, 20).unwrap();
    let mut rng = common::Rng::new(2026);
    let runs = 20_000;
    for k in [4u8, 8, 12] {
        let mut alarms = 0;
        for _ in 0..runs {
            let mut e = EFixed::new(Bet::new(k).unwrap());
            for _ in 0..300 {
                e.observe(rng.coin()).unwrap();
                if e.crossed(t) {
                    alarms += 1;
                    break;
                }
            }
        }
        let rate = alarms as f64 / runs as f64;
        let sigma = (0.05f64 * 0.95 / runs as f64).sqrt();
        assert!(rate <= 0.05 + 3.0 * sigma, "k={k} rate={rate}");
    }
}

#[test]
fn power_under_an_alternative() {
    // Wins with probability 3/4: the process should cross α = 1/100 quickly.
    let t = Threshold::for_alpha(1, 100).unwrap();
    let mut rng = common::Rng::new(7);
    let mut crossed = 0;
    for _ in 0..1000 {
        let mut e = EFixed::new(Bet::new(8).unwrap());
        for _ in 0..200 {
            e.observe(rng.below(4) != 0).unwrap();
            if e.crossed(t) {
                crossed += 1;
                break;
            }
        }
    }
    assert!(crossed > 990, "crossed {crossed}/1000");
}

#[test]
fn prop_mean_lower_is_a_lower_bound() {
    common::check(12, 2000, |r| {
        let n = 1 + r.below(12) as usize;
        let ls: Vec<i64> = (0..n).map(|_| r.range(-600_000, 600_000)).collect();
        let lb = combine::mean_lower(&ls).unwrap() as f64 / 65536.0;
        let mean: f64 = ls.iter().map(|&l| (l as f64 / 65536.0).exp2()).sum::<f64>() / n as f64;
        assert!(lb <= mean.log2() + 1e-9);
    });
    assert_eq!(combine::mean_lower(&[]), None);
    assert_eq!(combine::product(&[1, 2, 3]), Ok(6));
    assert!(combine::product(&[i64::MAX, 1]).is_err());
}

#[test]
fn verdict_and_cert_mesh_with_honest_core() {
    let t = Threshold::for_alpha_pow2(1).unwrap();
    let mut e = EFixed::new(Bet::new(8).unwrap());
    let v = e.verdict(t);
    assert_eq!(v.code(), "REFUSE-EVIDENCE");
    e.observe_bits(0b11, 2).unwrap();
    assert!(e.verdict(t).accepted());
    let c = e.cert();
    assert_eq!((c.kind, c.unit), (e_fixed::CERT_KIND, e_fixed::CERT_UNIT));
    assert_eq!(c.bound, honest_core::Value::q16(2 * 38336));
}
