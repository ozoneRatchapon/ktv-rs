#!/usr/bin/env bash
# Release web build staged in ./dist for Cloudflare (used by CI and deploy.sh).
# Fails on a degraded bundle: dx exits 0 even when wasm-opt or esbuild fail, shipping an unoptimised wasm
# or JS whose `./snippets/` imports 404 (blank page).
set -euo pipefail
cd "$(dirname "$0")/.."

target_dir=$(cargo metadata --format-version 1 --no-deps | python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')
out="$target_dir/dx/app/release/web/public"
# Dioxus CLI from cargo (binstall in CI); a bare `dx` may resolve to Deno's `dx` on Homebrew setups
dx_bin="${DX:-$HOME/.cargo/bin/dx}"

# macOS: the toolchain's rust-objcopy (dx strips the release binary with it) looks for libLLVM.dylib beside itself and
# misses the one in the sysroot's lib/. DYLD_* set by the caller is dropped on the way in (SIP strips it from
# /usr/bin/env), so point the loader there from inside the script, where dx inherits it.
if [[ "$(uname)" == "Darwin" ]]; then
  export DYLD_FALLBACK_LIBRARY_PATH="$(rustc --print sysroot)/lib${DYLD_FALLBACK_LIBRARY_PATH:+:$DYLD_FALLBACK_LIBRARY_PATH}"
fi

# dx never prunes old hashed files from its output; start clean so dist holds only this build
rm -rf "$out"
"$dx_bin" build --release --platform web 2>&1 | tee dx-build.log
if grep -q "ERROR" dx-build.log; then echo "::error::dx logged an ERROR (see above)"; exit 1; fi
if grep -l "snippets/" "$out"/assets/*.js; then echo "::error::unbundled wasm-bindgen snippet import"; exit 1; fi
rm dx-build.log

rm -rf dist
cp -R "$out" dist
cp deploy/_headers dist/_headers
# The stem mixer's time stretch (public/stretch.js loads /stretch.wasm): Rust, its own crate, built for the browser
cargo build --quiet --locked --release --target wasm32-unknown-unknown --manifest-path stretch/Cargo.toml
stretch_target=$(cargo metadata --format-version 1 --no-deps --manifest-path stretch/Cargo.toml | python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')
cp "$stretch_target/wasm32-unknown-unknown/release/ktv_stretch.wasm" dist/stretch.wasm
# The band tip backdrop's PromptPay QR (public/tip.js loads /tipqr.wasm): Rust, its own crate
cargo build --quiet --locked --release --target wasm32-unknown-unknown --manifest-path tipqr/Cargo.toml
tipqr_target=$(cargo metadata --format-version 1 --no-deps --manifest-path tipqr/Cargo.toml | python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')
cp "$tipqr_target/wasm32-unknown-unknown/release/ktv_tipqr.wasm" dist/tipqr.wasm
# The chord sheet page's reader (public/chords.js loads /chordsheet.wasm): Rust, its own crate
cargo build --quiet --locked --release --target wasm32-unknown-unknown --manifest-path chordsheet/Cargo.toml
chords_target=$(cargo metadata --format-version 1 --no-deps --manifest-path chordsheet/Cargo.toml | python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')
cp "$chords_target/wasm32-unknown-unknown/release/ktv_chordsheet.wasm" dist/chordsheet.wasm
# Song index for the phone request page (/request): the booth's own codes, built from the same library
cargo run --quiet --locked --example songs_index > dist/songs.txt
echo "staged $(du -sh dist | cut -f1) in dist/"
