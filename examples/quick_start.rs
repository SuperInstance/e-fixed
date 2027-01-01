//! The README's quick start, as a program: `cargo run --example quick_start`.
//! The same lines are a doctest in README.md.

fn main() {
    use e_fixed::{combine, Bet, EFixed, Threshold};

    let alpha = Threshold::for_alpha(1, 100).unwrap(); // α = 1/100, rounded up
    let mut e = EFixed::new(Bet::new(8).unwrap()); // bet λ = 8/16 = 1/2 of wealth

    // Outcomes arrive one at a time; look after every one and stop when convinced.
    let outcomes = [
        true, true, false, true, true, true, true, true, true, true, true, true, true, true, true,
    ];
    for won in outcomes {
        e.observe(won).unwrap();
        if e.crossed(alpha) {
            break; // stopping on a peek keeps the false-alarm rate <= 1/100
        }
    }
    println!("threshold     T = {} (Q16 log2 units)", alpha.q16());
    println!(
        "after {} outcomes ({} won): L = {}  ->  log2 wealth = {:.4}",
        e.steps(),
        e.wins(),
        e.log2_q16(),
        e.log2_q16() as f64 / 65536.0
    );
    println!("verdict: {}", e.verdict(alpha).code());
    assert!(e.crossed(alpha));
    assert_eq!(e.verdict(alpha).code(), "ACCEPT");

    // A batch of 16 outcomes packed as bits (the ledger contract's evidence field).
    let mut b = EFixed::new(Bet::new(8).unwrap());
    let score = b.observe_bits(0b1111_1111_1111_1111, 16).unwrap(); // 16 of 16 won
    println!("16 of 16 won as one batch: score = {score}");

    // Several correlated monitors: average the e-values (valid under any dependence).
    // In log2 units the result is a lower bound that errs low.
    let combined = combine::mean_lower(&[b.log2_q16(), -40_000, 120_000]).unwrap();
    println!("mean of three monitors, lower bound: {combined}");
    assert!(combined <= b.log2_q16());
}
