#!/usr/bin/env bash
# Builds pet-core for every client and smoke-tests the result.
#   scripts/bindings.sh [out-dir]   (default: target/bindings)
# Outputs: swift/ and kotlin/ (UniFFI), web/ (wasm + TypeScript types).
# Python bindings are generated only to smoke-test the native library, since
# Swift and Kotlin toolchains are not on Linux CI runners.
# Needs: wasm-bindgen-cli at the version in Cargo.lock, node, python3.
set -euo pipefail
cd "$(dirname "$0")/.."
out="${1:-target/bindings}"
rm -rf "$out" && mkdir -p "$out"

cargo build -p pet-ffi --release
lib="target/release/libpet_ffi.so"
if [[ "$(uname)" == "Darwin" ]]; then lib="target/release/libpet_ffi.dylib"; fi
for lang in swift kotlin; do
  cargo run -q -p uniffi-bindgen --release -- generate --library "$lib" \
    --language "$lang" --out-dir "$out/$lang" --no-format
done
# pet_api's Python module imports pet_core's from its own package.
cargo run -q -p uniffi-bindgen --release -- generate --library "$lib" \
  --language python --out-dir "$out/python/vox_pet" --no-format
touch "$out/python/vox_pet/__init__.py"
cp "$lib" "$out/python/vox_pet/"
python3 -I crates/pet-ffi/tests/smoke.py "$out/python"

wasm="target/wasm32-unknown-unknown/release/pet_wasm.wasm"
cargo build -p pet-wasm --release --target wasm32-unknown-unknown
wasm-bindgen --target web --out-dir "$out/web" "$wasm"
wasm-bindgen --target nodejs --out-dir "$out/node" "$wasm"
node crates/pet-wasm/tests/smoke.cjs "$(cd "$out/node" && pwd)"
