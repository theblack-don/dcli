#!/usr/bin/env bash
set -euo pipefail

nix-shell -p cargo rustc pkg-config gcc binutils --run 'command -v cargo && cargo build --release'
install -m755 target/release/dcli ~/.local/bin/dcli
