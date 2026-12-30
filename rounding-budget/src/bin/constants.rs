use rounding_budget::*;
fn main() {
    let e4 = E4M3::new();
    for (p, n) in [(Policy::Down, "down"), (Policy::Nearest, "nearest"), (Policy::Up, "up")] {
        println!("log-e4m3-{}: win={} loss={}", n, e4.quantize(WIN_LOG2, p), e4.quantize(LOSS_LOG2, p));
        let q = nvfp4_quantize_block(&[WIN_LOG2, LOSS_LOG2], &e4, p);
        println!("log-nvfp4-{}: win={} loss={}", n, q[0], q[1]);
        println!("  prod-e4m3 f(1.5)={} f(0.5)={}", e4.quantize(1.5, p), e4.quantize(0.5, p));
    }
    println!("exact 1.0 e4m3 down={} up={}", e4.quantize(1.0, Policy::Down), e4.quantize(1.0, Policy::Up));
}
