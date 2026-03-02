mod firmware
mod gnss-emulator

default:
    @just --list --unsorted

init: install-esp32-toolchain

fmt:
    treefmt --ci

clean:
    just firmware::clean
    just gnss-emulator::clean
    cargo clean

check:
    just firmware::check
    just gnss-emulator::check

build:
    just firmware::build
    just gnss-emulator::build

test:
    just firmware::test
    just gnss-emulator::test

install-esp32-toolchain:
    espup install --std --targets esp32s3
