#!/usr/bin/env bash
# Reproduce the rounding-induced false-discovery boundary experiment.
# CPU-only; uses available cores (capped at 14).
set -euo pipefail
cd "$(dirname "$0")"
cargo build --release
./target/release/rounding-budget \
  --n-log 1000000000 \
  --n-prod 1000000000 \
  --seeds 32 \
  --n-wide 10000000 \
  --seeds-wide 256 \
  --alt-seeds 200 \
  --alt-nmax 5000 \
  --outdir results
python3 analyze.py results
