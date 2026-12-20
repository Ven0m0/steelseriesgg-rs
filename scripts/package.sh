#!/usr/bin/env bash
# Build the installers: ssgg-gui with the ssgg CLI next to it. Tauri bundles every enabled bin target, so the
# developer helpers sit behind the `dev-tools` feature.
# Usage: scripts/package.sh [bundles]   bundles: deb,appimage (default) or one of them.
# Needs tauri-cli 2 (`cargo install tauri-cli --version 2.13.1 --locked`, the version bundle.yml uses) and the `desktop` feature's system libraries.
# Set RUSTFLAGS=-Ctarget-cpu=x86-64 for generic x86-64 (.cargo/config.toml defaults to x86-64-v3).
set -euo pipefail
cd "$(dirname "$0")/.."
bundles="${1:-deb,appimage}"
cargo tauri build --features desktop --bundles "$bundles" -- --locked
ls -l target/release/bundle/*/
