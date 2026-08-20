#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"

if [[ "$(uname -s)" != "Darwin" ]]; then
    printf 'This setup script currently supports macOS only.\n' >&2
    exit 1
fi

if ! xcode-select -p >/dev/null 2>&1; then
    printf 'Xcode Command Line Tools are required. Run: xcode-select --install\n' >&2
    exit 1
fi

if ! command -v rustup >/dev/null 2>&1; then
    printf 'Rustup is required. Install it from https://rustup.rs/ and rerun this script.\n' >&2
    exit 1
fi

printf 'Fetching pinned dependencies and building 4con...\n'
cargo fetch --manifest-path "$ROOT/Cargo.toml"
cargo build --manifest-path "$ROOT/Cargo.toml" --bin fourcon

printf '\n4con is ready. Run one of:\n'
printf '  %s/scripts/mac-smoke.sh loopback\n' "$ROOT"
printf '  %s/scripts/mac-smoke.sh host\n' "$ROOT"
