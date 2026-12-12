# M0 Foundation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the old code with the new two-workspace layout, a bootstrap that works on Linux and macOS, and a
firmware that boots and logs on the board and in Wokwi.

**Architecture:** The root Cargo workspace (stable Rust 1.100.0) holds the host-tested crates. M0 creates only
`crates/core`. `firmware/` is a separate workspace on the Xtensa `esp` toolchain with `esp-hal` 1.3 and Embassy. It
depends on `ariadna-core` by path. `just` modules (`firmware/mod.just`, `wokwi/mod.just`) wrap every command. devbox
provides the tools on both machines.

**Tech Stack:** Rust 1.100.0 (stable and `esp` 1.100.0.0), esp-hal ~1.3.0, esp-rtos 0.5.0, esp-alloc 0.12.0,
esp-bootloader-esp-idf 0.7.0, esp-log 0.1.0, esp-backtrace 0.21.0, embassy-executor 0.10.0, embassy-time 0.5.2,
devbox 0.16 schema, just, treefmt, espup 0.19.0, espflash 4.7.0, wokwi-cli 0.29.1.

**Spec:** `docs/specs/2026-12-12-ariadna-v1-design.md` (sections 3, 4, 9, 11 and 13 apply to M0).

## Global Constraints

- Branch: `feature/v2`. Do not touch `master` or `feature/rewrite`.
- Root workspace: stable Rust `1.100.0`, edition 2024, `rust-version = "1.100"`, license MIT.
- Firmware workspace: `channel = "esp"` (Xtensa Rust `1.100.0.0` from `espup`), target `xtensa-esp32s3-none-elf`,
  `build-std = ["alloc", "core"]`.
- Firmware logging goes to USB-Serial-JTAG (`esp_log::init_usb!`). GPIO43 and GPIO44 (UART0) stay free for the GNSS
  module.
- `rustfmt.toml` stays unchanged. It uses nightly-only options, so formatting runs with the pinned toolchain
  `nightly-2026-12-01` (rustfmt component only).
- One derive attribute on each line (`merge_derives = false` already enforces it).
- No file named `justfile` below the repo root. Module files are named `mod.just`, so `just` run from any subdirectory
  finds the root `justfile`.
- `treefmt.toml` keeps `on-unmatched = "fatal"`. Every new file must match a formatter or an exclude.
- Allowed dependency licenses: MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, Unicode-3.0. No GPL.
- Commit messages use the repo style (`chore: ...`, `feature: ...`, `docs: ...`) and end with
  `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- The user's earlier `devbox.json` change (`cargo-bloat`) is committed on this branch. Task 2 replaces `devbox.json`
  and keeps `cargo-bloat`.

## Where this plan runs

The plan runs on the headless x86_64 Linux machine. The board is connected to it over USB. The Mac is only for the
user's interactive checks (Task 2 Step 8 and Task 6 Step 3). There is no display and no browser on the Linux machine.
Steps that need the user say so, and the agent stops and asks at those steps.

## Out of scope for M0

GDB debugging in VS Code, the panic-restart and watchdog behavior (spec 5.5), custom Wokwi chips (from M1), `map`,
`ui`, `mapgen`. Each comes with the milestone that needs it.

## Review Focus

- A fresh clone on a machine without Rust: `devbox shell`, `just init`, `just test` must work with no global rustup or
  cargo state, because `RUSTUP_HOME` and `CARGO_HOME` point into `.devbox/`. Covered by Task 2 Step 6 (Linux), CI
  (Task 5) and the user's Mac check (Task 2 Step 8).
- `just` run from a subdirectory (for example `firmware/` or `crates/core/`) must find the root `justfile` and work.
  Covered by Task 3 Step 6.
- `just wokwi::smoke` without `WOKWI_CLI_TOKEN` must stop at once with a message that says how to get a token, not
  hang or call the cloud. Covered by Task 4 Step 2.
- A missing or misconfigured PSRAM must make the boot report `boot failed`, and the Wokwi smoke test must fail. It
  must not print `boot ok`. Covered by Task 4 Step 5.
- Toolchain mix-ups: `cargo` at the repo root must never build for Xtensa, and the firmware must never build with
  stable. Covered by Task 1 Step 5 and Task 3 Step 5.

---

### Task 1: Remove the old code and create the root workspace with `ariadna-core`

**Files:**

- Delete: `chips/`, `firmware/`, `openspec/`, `.gemini/`, `.agents/`, `bin/openspec`, `Cargo.lock`
- Replace: `Cargo.toml`, `rust-toolchain.toml`
- Create: `crates/core/Cargo.toml`, `crates/core/src/lib.rs`, `deny.toml`
- Modify: `.gitignore`

**Interfaces:**

- Produces: crate `ariadna-core` (lib name `ariadna_core`), `#![cfg_attr(not(test), no_std)]`, with
  `pub struct Banner<'a> { pub version: &'a str }` and `impl core::fmt::Display for Banner<'_>` that writes
  `Ariadna {version}`. Task 3 logs it at boot.

- [ ] **Step 1: Delete the old code**

```bash
git rm -r -q chips firmware openspec .gemini .agents bin/openspec Cargo.lock
```

Keep `bin/justfmt`, `LICENSE`, `README.md`, `AGENTS.md` (rewritten in Task 6), `.envrc`, `rustfmt.toml`,
`treefmt.toml`, `.github/workflows/scorecard.yaml`, `docs/`.

- [ ] **Step 2: Write the root workspace files**

`Cargo.toml`:

```toml
[workspace]
members  = ["crates/core"]
exclude  = ["firmware"]
resolver = "3"

[workspace.package]
version      = "0.1.0"
edition      = "2024"
rust-version = "1.100"
license      = "MIT"
authors      = ["Igor Sidorov"]
repository   = "https://github.com/binarycode/ariadna"
```

`rust-toolchain.toml`:

```toml
[toolchain]
channel    = "1.100.0"
components = ["clippy"]
targets    = ["wasm32-unknown-unknown"]
profile    = "minimal"
```

`deny.toml`: `[licenses] allow` = the list in Global Constraints, `confidence-threshold = 0.8`;
`[bans] multiple-versions = "warn"`; `[sources] unknown-registry = "deny"`, `unknown-git = "deny"`;
`[graph] targets = ["x86_64-unknown-linux-gnu", "aarch64-apple-darwin", "xtensa-esp32s3-none-elf",
"wasm32-unknown-unknown"]`. The firmware workspace uses the same file (Task 3).

`.gitignore`: remove the `/.embuild/` entry. Add `/firmware/target/`.

- [ ] **Step 3: Write the failing test in `crates/core/src/lib.rs`**

`crates/core/Cargo.toml`: `name = "ariadna-core"`, all package fields from the workspace, no dependencies.

```rust
#[cfg(test)]
mod tests {
    use super::Banner;

    #[test]
    fn banner_shows_name_and_version() {
        let banner = Banner { version: "0.1.0" };
        assert_eq!(banner.to_string(), "Ariadna 0.1.0");
    }
}
```

- [ ] **Step 4: Run the test and make sure that it fails**

Run: `cargo test -p ariadna-core`
Expected: compile error `cannot find type Banner`.

- [ ] **Step 5: Implement `Banner` and run the tests**

Add the crate attribute `#![cfg_attr(not(test), no_std)]`, the struct and the `Display` impl from Interfaces.

Run: `cargo test --workspace && cargo metadata --format-version 1 --no-deps | grep -o '"name":"[a-z-]*"' | sort -u`
Expected: 1 test passes. The only package name is `"name":"ariadna-core"`.

- [ ] **Step 6: Commit**

```bash
git add -A Cargo.toml rust-toolchain.toml deny.toml .gitignore crates
git commit -m "chore: remove old code, add root workspace with ariadna-core"
```

---

### Task 2: Bootstrap and commands for Linux and macOS

**Files:**

- Replace: `devbox.json` (then `devbox.lock` regenerates), `justfile`, `treefmt.toml`
- Create: `bin/install-wokwi-cli`

**Interfaces:**

- Consumes: the root workspace from Task 1.
- Produces: the recipes `init`, `fmt`, `check`, `test` in the root `justfile`, and the lines `mod firmware` and
  `mod wokwi`. Task 3 and Task 4 create the module files. Until then, comment the two `mod` lines out.

- [ ] **Step 1: Write `devbox.json`**

Packages: `rustup`, `espup@0.19.0`, `espflash@4.7.0`, `probe-rs-tools@0.32.0`, `just`, `treefmt`, `prettier`, `shfmt`,
`taplo`, `cargo-deny`, `cargo-audit`, `cargo-outdated`, `cargo-bloat`, `curl`. Keep these platform entries from the
current file: `github:NixOS/nixpkgs/nixos-22.11#libxml2.out` and `github:NixOS/nixpkgs/nixos-25.11#stdenv.cc.cc.lib`
for `x86_64-linux`, and `libiconv` for `aarch64-darwin`. Remove `ldproxy` and `nodejs`.

Env:

```json
"CARGO_HOME":        "${DEVBOX_WD}/.devbox/.cargo",
"RUSTUP_HOME":       "${DEVBOX_WD}/.devbox/.rustup",
"ESPUP_EXPORT_FILE": "${DEVBOX_WD}/.devbox/export-esp.sh",
"LD_LIBRARY_PATH":   "${DEVBOX_PACKAGES_DIR}/lib:${LD_LIBRARY_PATH}",
"PATH":              "${PATH}:${DEVBOX_WD}/bin:${DEVBOX_WD}/.devbox/bin:${DEVBOX_WD}/.devbox/.cargo/bin"
```

Keep the `init_hook` that sources `$ESPUP_EXPORT_FILE` when it exists.

- [ ] **Step 2: Write `bin/install-wokwi-cli`**

A bash script (`set -Eeuo pipefail`) that downloads wokwi-cli `v0.29.1` to `${DEVBOX_WD}/.devbox/bin/wokwi-cli` and
makes it executable. The asset is `wokwi-cli-linuxstatic-x64` on Linux x86_64 and `wokwi-cli-macos-arm64` on macOS
arm64, from `https://github.com/wokwi/wokwi-cli/releases/download/v0.29.1/<asset>`. On another OS or CPU, it exits 1
with `unsupported platform: <uname -s> <uname -m>`. If the file exists and `wokwi-cli --version` prints `0.29.1`, it
does nothing.

- [ ] **Step 3: Write the root `justfile`**

```just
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
```

- [ ] **Step 4: Update `treefmt.toml`**

- `excludes`: `*.bin`, `*.png`, `.gitignore`, `Cargo.lock`, `firmware/Cargo.lock`, `devbox.lock`, `LICENSE`.
- `[formatter.rustfmt]`: `command = "rustfmt"`, `options = ["+nightly-2026-12-01", "--edition", "2024"]`.
- `[formatter.shfmt]`: `includes = [".envrc", "bin/*"]`.
- `[formatter.just]`: `includes = ["justfile", "*/mod.just"]`.
- Keep the prettier and taplo formatters.

- [ ] **Step 5: Run the commands**

Run: `devbox run -- just init && devbox run -- just fmt && devbox run -- just test`
Expected: `init` installs the three toolchains and `wokwi-cli`. `fmt` exits 0. `test` passes 1 test.

`just check` needs the firmware module, so it runs in Task 3.

- [ ] **Step 6: Make sure that a fresh state works**

Run: `rm -rf .devbox/.rustup .devbox/.cargo .devbox/bin && devbox run -- just init && devbox run -- just test`
Expected: the same result as Step 5. No file outside the repo changes (`ls ~/.rustup ~/.cargo` shows the same
contents as before).

- [ ] **Step 7: Commit**

```bash
git add devbox.json devbox.lock justfile treefmt.toml bin/install-wokwi-cli
git commit -m "chore: devbox and just bootstrap for linux and macos"
```

- [ ] **Step 8: The macOS check (the user does this on the Mac, after Task 5 pushes the branch)**

On the Mac, pull `feature/v2`, then run `devbox run -- just init && devbox run -- just test`.
Expected: the same result as Step 5. If it fails, the user reports the error, and the fix goes into `devbox.json` or
the `init` recipe.

---

### Task 3: Firmware that boots and logs

**Files:**

- Create: `firmware/Cargo.toml`, `firmware/rust-toolchain.toml`, `firmware/.cargo/config.toml`, `firmware/build.rs`,
  `firmware/.clippy.toml`, `firmware/src/main.rs`, `firmware/mod.just`
- Modify: root `justfile` (enable `mod firmware`)

**Interfaces:**

- Consumes: `ariadna_core::Banner` (Task 1).
- Produces: the ELF `firmware/target/xtensa-esp32s3-none-elf/release/ariadna-firmware`; the recipes
  `firmware::build`, `firmware::check`, `firmware::flash`, `firmware::monitor`; the boot log lines `Ariadna 0.1.0`,
  `heap free: <n> bytes`, then `boot ok` or `boot failed: <reason>`, then `alive` every 10 s. Task 4 waits for these
  lines.

- [ ] **Step 1: Write the firmware workspace files**

`firmware/Cargo.toml`: package `ariadna-firmware`, version `0.1.0`, edition 2024, `rust-version = "1.100"`,
`publish = false`, an empty `[workspace]` table, and:

```toml
[dependencies]
ariadna-core           = { path = "../crates/core" }
esp-hal                = { version = "~1.3.0", features = ["esp32s3", "log-04", "unstable"] }
esp-rtos               = { version = "0.5.0", features = ["embassy", "esp-alloc", "esp32s3", "log-04"] }
esp-bootloader-esp-idf = { version = "0.7.0", features = ["esp32s3", "log-04"] }
esp-alloc              = { version = "0.12.0", features = ["esp32s3"] }
esp-log                = { version = "0.1.0", features = ["esp32s3", "log-04"] }
esp-backtrace          = { version = "0.21.0", features = ["esp32s3", "panic-handler", "log-04"] }
embassy-executor       = { version = "0.10.0", features = ["log"] }
embassy-time           = { version = "0.5.2", features = ["log"] }
log                    = "0.4"

[profile.dev]
opt-level = "s"

[profile.release]
codegen-units = 1
debug         = 2
lto           = "fat"
opt-level     = "s"
```

`firmware/rust-toolchain.toml`: `channel = "esp"`.

`firmware/.cargo/config.toml`:

```toml
[target.xtensa-esp32s3-none-elf]
runner = "espflash flash --monitor --chip esp32s3"

[build]
rustflags = ["-C", "link-arg=-nostartfiles"]
target    = "xtensa-esp32s3-none-elf"

[unstable]
build-std = ["alloc", "core"]

[env]
ESP_LOG = "info"
```

`ESP_LOG` is required. Without it, `esp-log` logs nothing.

`firmware/build.rs`: prints `cargo:rustc-link-arg=-Tlinkall.x`.

`firmware/.clippy.toml`: `stack-size-threshold = 1024`.

- [ ] **Step 2: Write `firmware/src/main.rs`**

`#![no_std]`, `#![no_main]`, `use esp_backtrace as _;`, `extern crate alloc;`,
`esp_bootloader_esp_idf::esp_app_desc!();`. Then `#[esp_hal::main] async fn main(spawner: Spawner)` does these steps
in this order:

1. `esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()))`.
2. `esp_log::init_usb!(peripherals);`
3. `log::info!("{}", ariadna_core::Banner { version: env!("CARGO_PKG_VERSION") });`
4. `esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 73744);`
5. `esp_alloc::psram_allocator!(peripherals.PSRAM, esp_hal::psram, PsramConfig { mode: PsramMode::OctalSpi, size: PsramSize::Size(8 * 1024 * 1024), ..Default::default() });`
   with `PsramConfig`, `PsramMode` and `PsramSize` from `esp_hal::psram`.
6. Log `heap free: {} bytes` with `esp_alloc::HEAP.free()`.
7. If the free heap is at least `8_000_000` bytes, log `boot ok`. Otherwise log
   `boot failed: PSRAM not available` with `log::error!`.
8. `esp_rtos::start(TimerGroup::new(peripherals.TIMG0).timer0);`
9. Spawn the `heartbeat` task with `spawner.spawn(heartbeat().unwrap());`, as in the esp-hal 1.3.0 example
   `examples/async/embassy_hello_world`. Then loop forever on `Timer::after(Duration::from_secs(60)).await`.

`#[embassy_executor::task] async fn heartbeat()` logs `alive` every 10 s.

If an esp-hal 1.3 API differs from these names, take the name from the esp-hal `v1.3.0` tag on GitHub
(`examples/async/embassy_hello_world`, `esp-hal/src/psram/xtensa/esp32s3.rs`, `esp-log/src/lib.rs`). Keep the
behavior and the log lines.

- [ ] **Step 3: Write `firmware/mod.just` and enable it**

Each recipe runs `cd {{source_directory()}}` first, so that the `esp` toolchain from `firmware/rust-toolchain.toml`
applies.

| Recipe    | Command                                                                              |
| --------- | ------------------------------------------------------------------------------------ |
| `build`   | `cargo build --release`                                                              |
| `check`   | `cargo clippy --release -- -D warnings` and `cargo deny check --config ../deny.toml` |
| `flash`   | `cargo run --release` (the runner flashes and opens the monitor)                     |
| `monitor` | `espflash monitor --chip esp32s3`                                                    |

Uncomment `mod firmware` in the root `justfile`.

- [ ] **Step 4: Build and check**

Run: `devbox run -- just firmware::build && devbox run -- just check`
Expected: the ELF exists at `firmware/target/xtensa-esp32s3-none-elf/release/ariadna-firmware`. `just check` exits 0
with no clippy warnings.

- [ ] **Step 5: Make sure that the toolchains stay separate**

Run: `devbox run -- bash -c 'cd firmware && rustc --version' && devbox run -- rustc --version`
Expected: at the root, the line is `rustc 1.100.0 (...)`. In `firmware/`, the line is a different one from the `esp`
toolchain that `espup` installed (it contains `1.100.0` and the esp build tag).

- [ ] **Step 6: Run a recipe from a subdirectory**

Run: `devbox run -- bash -c 'cd crates/core && just firmware::build && just test'`
Expected: both recipes succeed.

- [ ] **Step 7: Commit**

```bash
git add firmware justfile
git commit -m "feature: firmware boots on esp-hal and embassy and logs over usb"
```

- [ ] **Step 8: Flash the real board**

The board is connected to this Linux machine over USB. `just firmware::flash` opens an interactive monitor that does
not stop, so this step flashes and reads the log with a time limit:

Run:
`devbox run -- bash -c 'cd firmware && espflash flash --chip esp32s3 target/xtensa-esp32s3-none-elf/release/ariadna-firmware && timeout 30 espflash monitor --chip esp32s3 --non-interactive'`

Expected log lines: `Ariadna 0.1.0`, `heap free: <n> bytes` with n greater than 8,000,000, `boot ok`, then `alive`
every 10 s. Write the real value of n into the commit message of Task 6.

If `espflash` cannot open the serial port, stop and ask the user to add their account to the serial group (`dialout`
on Debian and Ubuntu, `uucp` on Arch) and to log in again. If `espflash monitor` has no `--non-interactive` option,
ask the user to run `just firmware::flash` in their own terminal and to paste the first 20 log lines.

---

### Task 4: Wokwi project and headless smoke test

**Files:**

- Create: `wokwi/wokwi.toml`, `wokwi/diagram.json`, `wokwi/mod.just`
- Modify: root `justfile` (enable `mod wokwi`)

**Interfaces:**

- Consumes: the firmware ELF and the boot log lines from Task 3.
- Produces: the recipe `wokwi::smoke`, which CI uses (Task 5).

- [ ] **Step 1: Write the Wokwi project**

`wokwi/wokwi.toml`:

```toml
[wokwi]
version       = 1
gdbServerPort = 3333
elf           = "../firmware/target/xtensa-esp32s3-none-elf/release/ariadna-firmware"
firmware      = "../firmware/target/xtensa-esp32s3-none-elf/release/ariadna-firmware"
```

`wokwi/diagram.json`: one part, `board-esp32-s3-devkitc-1` with id `esp` and
`attrs: {"flashSize": "16", "psramSize": "8", "psramType": "octal", "serialInterface": "USB_SERIAL_JTAG"}`.
No connections: with USB-Serial-JTAG, the serial monitor needs no `$serialMonitor` wires.

- [ ] **Step 2: Write `wokwi/mod.just` with the token check first**

The `smoke` recipe is a bash script recipe (`#!/usr/bin/env bash`, `set -euo pipefail`):

1. If `WOKWI_CLI_TOKEN` is empty, print
   `WOKWI_CLI_TOKEN is not set. Create a token at https://wokwi.com/dashboard/ci and export it.` and exit 1.
2. Run `{{just_executable()}} --justfile {{justfile()}} firmware::build`.
3. Run `wokwi-cli --timeout 30000 --expect-text "boot ok" --fail-text "boot failed" {{source_directory()}}`.

Uncomment `mod wokwi` in the root `justfile`.

Run: `env -u WOKWI_CLI_TOKEN devbox run -- just wokwi::smoke`
Expected: exit 1 within a second, with the message above. No build starts.

- [ ] **Step 3: Get a Wokwi CI token (the user does this)**

Create a token at https://wokwi.com/dashboard/ci. Export it as `WOKWI_CLI_TOKEN` in the shell of both machines. Add it
to the GitHub repo as the Actions secret `WOKWI_CLI_TOKEN`.

- [ ] **Step 4: Run the smoke test**

Run: `devbox run -- just wokwi::smoke`
Expected: exit 0. The serial output contains `Ariadna 0.1.0`, `heap free: <n> bytes` with n greater than 8,000,000,
and `boot ok`.

- [ ] **Step 5: Make sure that a missing PSRAM fails the test**

Remove `"psramSize"` and `"psramType"` from `wokwi/diagram.json`.
Run: `devbox run -- just wokwi::smoke`
Expected: exit code not 0, and the output contains `boot failed: PSRAM not available` or an esp-hal PSRAM error.
Put the two attributes back, and run the smoke test again to make sure that it passes.

- [ ] **Step 6: Commit**

```bash
git add wokwi justfile
git commit -m "feature: wokwi project with headless boot smoke test"
```

---

### Task 5: CI

**Files:**

- Replace: `.github/workflows/ci.yaml`

**Interfaces:**

- Consumes: the recipes `init`, `check`, `test`, `firmware::build` and `wokwi::smoke`.

- [ ] **Step 1: Write `.github/workflows/ci.yaml`**

- Triggers: `push` to `master`, `pull_request`, `workflow_dispatch`. Keep the `concurrency` block and
  `permissions: contents: read`.
- Job `check` on `ubuntu-latest`, timeout 30 minutes:
  1. `actions/checkout@v6.0.1`.
  2. `jetify-com/devbox-install-action@v0.14.0` with `enable-cache: true`.
  3. `actions/cache@v5` for `.devbox/.rustup` and `.devbox/.cargo`, key
     `v1-toolchains-${{ hashFiles('rust-toolchain.toml', 'firmware/rust-toolchain.toml', 'justfile') }}`.
  4. `devbox run -- just init`, with `GITHUB_TOKEN: ${{ secrets.GITHUB_TOKEN }}` in `env`, because `espup` calls the
     GitHub API.
  5. `Swatinem/rust-cache` (keep the pinned SHA from the old workflow) with `workspaces: ". -> target\nfirmware -> target"`
     and `cmd-format: devbox run -- {0}`.
  6. `devbox run -- just check`, `devbox run -- just test`, `devbox run -- just firmware::build`.
- Job `wokwi`: `needs: check`, runs only if `github.ref == 'refs/heads/master' || github.event_name ==
'workflow_dispatch'`. Steps 1 to 5 of `check`, then `devbox run -- just wokwi::smoke` with
  `WOKWI_CLI_TOKEN: ${{ secrets.WOKWI_CLI_TOKEN }}` in `env`.
- Remove sccache. Keep `scorecard.yaml` unchanged.

- [ ] **Step 2: Push and watch the run**

Ask the user before the first push of `feature/v2`. Then:

```bash
git add .github/workflows/ci.yaml
git commit -m "chore: ci for the new layout"
git push -u origin feature/v2
gh workflow run ci.yaml --ref feature/v2
gh run watch
```

Expected: the `check` job passes. The `wokwi` job passes after the user adds the secret in Task 4 Step 3.

---

### Task 6: AGENTS.md, README and the Remote-SSH check

**Files:**

- Replace: `AGENTS.md`, `README.md`
- Modify: `docs/specs/2026-12-12-ariadna-v1-design.md` (section 9.2, the Remote-SSH result)

- [ ] **Step 1: Write `AGENTS.md`**

Use the `writing-for-agents` skill. Content:

- What Ariadna is, in two sentences, and a link to the spec.
- The layout from spec section 3, and the rule that dependencies point down.
- The two toolchains, and why `cargo` must run in `firmware/` for firmware code.
- The commands table from spec section 9.3 (only the recipes that exist after M0).
- The conventions from spec section 13.
- Plans live in `docs/plans/`, one for each milestone. Run the plan of the current milestone.

- [ ] **Step 2: Write `README.md`**

What it is, the hardware (T-Display S3 Pro and the GNSS module, which is still open), and a quick start: install
devbox, `devbox shell`, `just init`, `just test`, `just firmware::flash`, `just wokwi::smoke`. For interactive
simulation in VS Code: install the Wokwi extension, run "Wokwi: Select Config File" and select `wokwi/wokwi.toml`, then
"Wokwi: Start Simulator".

- [ ] **Step 3: The Remote-SSH check (the user does this on the Mac)**

1. Install the VS Code extensions Remote-SSH and Wokwi on the Mac.
2. Open the repo on the Linux machine through Remote-SSH, and build there with `just firmware::build`.
3. Run "Wokwi: Select Config File" with `wokwi/wokwi.toml`, then "Wokwi: Start Simulator".

Expected: the simulator shows `boot ok` in its serial monitor. Write the result (works or does not work, with the
error) into spec section 9.2, and replace the sentence "M0 checks whether the Wokwi extension works over VS Code
Remote-SSH."

- [ ] **Step 4: Commit**

```bash
git add AGENTS.md README.md docs/specs/2026-12-12-ariadna-v1-design.md
git commit -m "docs: agents guide, readme and wokwi remote-ssh result"
```
