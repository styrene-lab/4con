# 4con

4con is a native Connect Four game built with Rust and Bevy. It supports local play and direct peer-to-peer matches over Reticulum/LXMF without a centralized game server.

The current test target is two Macs on the same LAN. Android and iOS packaging is not included yet.

## Computer Opponent

Local play includes an optional Human Red versus Computer Yellow mode. Use `VS CPU` to toggle it and `-` / `+` to select difficulty `0..10`. Level 0 deliberately varies and makes mistakes; higher levels add tactical safeguards and progressively deeper alpha-beta search. Level 10 is designed to be extremely strong, but is not represented as a formal perfect solver because a perfect Red player has a solved first-player win.

## Prerequisites

- macOS on Apple Silicon or Intel
- Xcode Command Line Tools
- Git
- Rustup

Install the Xcode tools if needed:

```bash
xcode-select --install
```

Install Rustup from [rustup.rs](https://rustup.rs/) if `rustup` is unavailable. The repository pins Rust and required components in `rust-toolchain.toml`.

## Clone And Build

```bash
git clone https://github.com/styrene-lab/4con.git
cd 4con
./scripts/setup-macos.sh
```

The build fetches a pinned `styrene-rs` Git revision automatically. A separate sibling checkout is not required.

## Mac Smoke Test

For an automated headless end-to-end round using two independent processes:

```bash
./scripts/e2e-playtest.sh
```

The harness boots isolated host and join peers, transfers the direct connection ticket, accepts the invitation, plays seven acknowledged moves over TCP/LXMF, and verifies the same Red win and state digest on both processes. It exits nonzero and retains both peer logs if either process fails, stalls, or diverges.

For two isolated windows on one Mac:

```bash
./scripts/mac-smoke.sh loopback
```

For two Macs on the same LAN:

```bash
# Host Mac
./scripts/mac-smoke.sh host

# Joining Mac, using the ticket printed by the host
./scripts/mac-smoke.sh join '4con1:...'
```

Allow incoming connections on the host when macOS prompts, click `ACCEPT PEER`, and alternate moves. See [`MAC_TEST.md`](MAC_TEST.md) for expected behavior and troubleshooting.

## Development Checks

```bash
cargo fmt --package fourcon -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --all-features
```

## Dependency Pin

All Styrene crates are pinned to `styrene-rs` commit `33df7a33056385c6b591f282afc667dd708161c4` from branch `feat/mobile-node-direct-tcp`. This keeps a fresh clone reproducible while the mobile transport work is reviewed upstream.

## License

MIT
