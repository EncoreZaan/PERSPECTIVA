#!/bin/sh
# Builds the module BIMCraft loads and puts it beside plugin.json. No path of this computer stays in it.
set -e
cd "$(dirname "$0")"
here=$(pwd -W 2>/dev/null || pwd)
cargo_home=${CARGO_HOME:-$HOME/.cargo}
case $cargo_home in /[a-z]/*) cargo_home=$(cd "$cargo_home" && pwd -W) ;; esac
sysroot=$(rustc --print sysroot)
back() { printf '%s' "$1" | tr / '\\'; }
RUSTFLAGS="--remap-path-prefix=$here=. --remap-path-prefix=$(back "$here")=. \
--remap-path-prefix=$cargo_home=cargo --remap-path-prefix=$(back "$cargo_home")=cargo \
--remap-path-prefix=$sysroot=rust" cargo build --release --locked --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/perspectiva_bimcraft.wasm perspectiva.wasm
