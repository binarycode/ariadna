# Firmware for the board (Xtensa toolchain, in firmware/)
mod firmware
# Screens and widgets (host tests)
mod ui 'crates/ui/mod.just'
# Simulation in Wokwi (spends minutes of the Wokwi plan)
mod wokwi

[private]
default:
    @just --list --unsorted --list-submodules

# Install the toolchains (stable Rust, nightly rustfmt, Xtensa Rust) and wokwi-cli
init:
    rustup toolchain install 1.100.0 --profile minimal --component clippy --target wasm32-unknown-unknown
    rustup toolchain install nightly-2026-12-01 --profile minimal --component rustfmt
    espup install --targets esp32s3 --toolchain-version 1.100.0.0
    install-wokwi-cli

# Format all files with treefmt
fmt:
    treefmt

# Check formatting, run clippy and cargo-deny on both workspaces (what CI runs)
check:
    treefmt --ci
    cargo clippy --workspace --all-targets -- -D warnings
    cargo clippy --release --target wasm32-unknown-unknown -p ariadna-wokwi-api -p ariadna-chip-st7796 -p ariadna-chip-gnss -p ariadna-chip-sy6970 -- -D warnings
    cargo deny check
    just firmware::check

# Run the host tests
test:
    cargo test --workspace
