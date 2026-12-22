#!/bin/bash
set -eu
source "$(dirname "$0")/env.sh"
mkdir -p benchmarks/{results,raw-data,logs} noema/{scenes,output,tests} comparison/{highlights,screenshots} reports shared/reference-data
cargo build --locked --release --manifest-path noema/source/Cargo.toml
cp "$CARGO_TARGET_DIR/release/fourier" ./fourier
