//! Replays the e-values of the ledger contract's pinned run: every
//! EVALUATED record's e_log2 equals this crate's score for its class's bet,
//! and the per-class running sum equals the recorded Λ_c.
use e_fixed::{Bet, EFixed};

const GENESIS: &[u8] = include_bytes!("vectors/genesis.bin");
const RECORDS: &[u8] = include_bytes!("vectors/records.bin");

fn i64_at(b: &[u8], o: usize) -> i64 {
    i64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

#[test]
fn pinned_run_e_values_and_class_sums() {
    let m = GENESIS[6] as usize;
    let bets: Vec<Bet> = (0..m)
        .map(|c| Bet::new(GENESIS[44 + 24 * c + 12]).unwrap())
        .collect();
    let mut procs: Vec<EFixed> = bets.iter().map(|&b| EFixed::new(b)).collect();
    let mut evaluated = 0;
    for line in RECORDS.chunks_exact(160) {
        let rec = &line[..128];
        let class = rec[9] as usize;
        let flags = rec[12];
        let (n_ev, wins) = (rec[13] as u64, rec[14] as u64);
        let e_log2 = i64_at(rec, 48);
        let lambda = i64_at(rec, 56);
        if flags & 0b1000 != 0 {
            evaluated += 1;
            let want = bets[class].score(wins, n_ev).unwrap();
            assert_eq!(e_log2, want);
            // feed the same outcomes, order irrelevant for the sum
            let bits = if wins == 64 {
                u64::MAX
            } else {
                (1u64 << wins) - 1
            };
            procs[class].observe_bits(bits, n_ev as u8).unwrap();
            assert_eq!(procs[class].log2_q16(), lambda, "Λ_c after record");
        } else if class < m {
            assert_eq!(e_log2, 0);
            assert_eq!(procs[class].log2_q16(), lambda);
        }
    }
    assert!(
        evaluated > 1000,
        "the run evaluates most proposals ({evaluated})"
    );
}
