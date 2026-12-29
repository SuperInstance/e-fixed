//! The tables are the exact floors (SPEC §5.2 values, and a margin check
//! against f64 that rules out an off-by-one), the thresholds are exact
//! ceilings, and the worked examples of ledger contract §5.4 hold.
use e_fixed::{Bet, EFixed, Threshold, LL, LW, Q16_ONE};

#[test]
fn tables_match_the_contract() {
    assert_eq!(
        &LW[1..],
        &[
            5731, 11136, 16248, 21097, 25710, 30109, 34312, 38336, 42195, 45904, 49472, 52910,
            56228, 59433, 62534
        ]
    );
    assert_eq!(
        &LL[1..],
        &[
            -6103, -12626, -19632, -27200, -35427, -44439, -54400, -65536, -78162, -92736, -109975,
            -131072, -158272, -196608, -262144
        ]
    );
}

#[test]
fn tables_are_floors() {
    for k in 1..16u32 {
        for (a, tab) in [(16 + k, LW[k as usize]), (16 - k, LL[k as usize])] {
            let t = 65536.0 * (a as f64 / 16.0).log2();
            if t.fract() == 0.0 {
                assert_eq!(tab as f64, t, "exact power of two, a={a}");
            } else {
                let dist = (t - t.floor()).min(t.ceil() - t);
                assert!(dist > 1e-6, "too close to call with f64, a={a}");
                assert_eq!(tab, t.floor() as i64, "a={a}");
            }
        }
    }
}

#[test]
fn thresholds_are_exact_ceilings() {
    let text = include_str!("vectors/alpha-ceil.txt");
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let v: Vec<u64> = line
            .split_whitespace()
            .map(|x| x.parse().unwrap())
            .collect();
        let t = Threshold::for_alpha(v[0], v[1]).unwrap();
        assert_eq!(t.q16(), v[2] as i64, "alpha {}/{}", v[0], v[1]);
    }
    assert_eq!(Threshold::for_alpha(0, 1), None);
    assert_eq!(Threshold::for_alpha(2, 1), None);
    assert_eq!(Threshold::for_alpha_pow2(5).unwrap().q16(), 5 * Q16_ONE);
    assert_eq!(
        Threshold::for_alpha(1, u64::MAX).unwrap().q16() / Q16_ONE,
        64
    );
}

#[test]
fn worked_examples_of_the_contract() {
    let half = Bet::new(8).unwrap();
    let t = Threshold::from_q16(3 * Q16_ONE);
    let mut e = EFixed::new(half);
    assert_eq!(e.observe_bits(0xFFFF, 16).unwrap(), 613_376);
    assert!(e.crossed(t));
    let mut e = EFixed::new(half);
    assert_eq!(e.observe_bits(0x00FF, 16).unwrap(), -217_600);
    // inclusive threshold: 12 of 16 adopts, 11 refuses
    assert_eq!(half.score(12, 16), Some(197_888));
    assert!(EFixed::new(half).observe_bits(0x0FFF, 16).unwrap() >= t.q16());
    assert_eq!(half.score(11, 16), Some(94_016));
    assert_eq!(Bet::new(0), None);
    assert_eq!(Bet::new(16), None);
    assert!(
        EFixed::new(half).observe_bits(1 << 16, 16).is_err(),
        "bit above n"
    );
}
