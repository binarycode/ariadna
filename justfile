# mod firmware   (enabled in Task 3)
# mod wokwi      (enabled in Task 4)

default:
    @just --list --unsorted

init:
    rustup toolchain install 1.100.0 --profile minimal --component clippy --target wasm32-unknown-unknown
    rustup toolchain install nightly-2026-12-01 --profile minimal --component rustfmt
    espup install --targets esp32s3 --toolchain-version 1.100.0.0
    install-wokwi-cli

fmt:
    treefmt

check:
    treefmt --ci
    cargo clippy --workspace --all-targets -- -D warnings
    cargo deny check
    just firmware::check

test:
    cargo test --workspace
