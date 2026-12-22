#!/bin/sh
set -eu
: "${NOEMA:?Point NOEMA at the Noema 0.2.1 Rust workspace}"
test -f "$NOEMA/crates/noema-render/Cargo.toml"
ln -s "$NOEMA" source/engine
trap 'unlink source/engine' EXIT
cargo build --release --manifest-path source/Cargo.toml
cp "${CARGO_TARGET_DIR:-source/target}"/release/ocean ./ocean.new
chmod +x ./ocean.new
mv ./ocean.new ./ocean
