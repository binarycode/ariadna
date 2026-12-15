# Ariadna

Ariadna is a handheld GPS navigator for hiking. The firmware is Rust on esp-hal and Embassy, and it runs on a LilyGO
T-Display S3 Pro. The design is in [`docs/specs/2026-12-12-ariadna-v1-design.md`](docs/specs/2026-12-12-ariadna-v1-design.md).

## Layout

Parts marked "later" do not exist yet. Do not create them unless the plan of the current milestone says so.

```
ariadna/
├── bin/                              board-log (serial log with times), install-wokwi-cli (exists)
├── Cargo.toml, rust-toolchain.toml   root workspace, stable Rust 1.100.0
├── crates/
│   ├── core/                         ariadna-core, no_std (exists)
│   │   ├── src/app/                  App state machine: events, effects, screens, presses (exists)
│   │   ├── src/buttons.rs            button decoder: debounce, short and long presses (exists)
│   │   ├── src/settings.rs           settings, keys and stored values (exists)
│   │   ├── src/geo/                  coordinate formats: DMS, UTM (exists)
│   │   ├── src/battery.rs            battery readings, voltage table, smoothing (exists)
│   │   ├── src/time.rs, units.rs     instants and unit formats (exists)
│   │   └── tests/data/               recorded NMEA logs, with their sources and licences
│   ├── map/                          later
│   └── ui/                           ariadna-ui, no_std, depends on core (exists)
│       └── src/                      screens (position, settings, about, placeholders), menu, status bar (exists)
├── firmware/                         separate workspace, esp toolchain (exists)
│   ├── src/gnss.rs                   GNSS task: runs the `core` link on the UART (exists)
│   ├── src/buttons.rs                buttons task: waits on the pin levels, sends edges (exists)
│   ├── src/settings.rs               settings in the `nvs` partition with sequential-storage (exists)
│   ├── src/battery.rs                battery task: reads the SY6970 every 30 s (exists)
│   ├── src/clock.rs                  task time as `core` instants (exists)
│   └── src/board/                    ST7796 driver, backlight, buttons, SY6970 driver, GNSS UART (exists)
├── tools/mapgen/                     later
├── wokwi/                            wokwi.toml, diagram.json, mod.just (exists)
│   ├── chips/api/                    ariadna-wokwi-api, safe Wokwi chip API, wasm32 only (exists)
│   ├── chips/st7796/                 ariadna-chip-st7796, the display chip (exists)
│   ├── chips/gnss/                   ariadna-chip-gnss, the GNSS module chip (exists)
│   ├── scenarios/                    wokwi-cli scenario files: display, position, screens (exists)
│   ├── chips/sy6970/                 ariadna-chip-sy6970, the charger chip (exists)
│   └── sdcard/                       later
├── docs/specs/, docs/plans/          design and one plan per milestone
├── devbox.json, justfile, treefmt.toml, rustfmt.toml
└── .github/workflows/ci.yaml
```

Dependencies point down only: `firmware` → `ui` → `map` → `core`. `core` has no graphics and no hardware dependencies.
Only `firmware` touches hardware.

## Toolchains

- The root workspace uses stable Rust 1.100.0 (`rust-toolchain.toml`). It holds `crates/*` and `wokwi/chips/*`. The
  chips also build for `wasm32-unknown-unknown`, with the linker flags in `.cargo/config.toml`.
- `firmware/` is a separate workspace with its own `Cargo.lock`. It uses the Xtensa `esp` toolchain, target
  `xtensa-esp32s3-none-elf` and `build-std`.
- Run `cargo` for firmware code in `firmware/`. The `esp` pin is in `firmware/rust-toolchain.toml`. From the root,
  cargo picks stable 1.100.0 and fails. The `firmware::*` recipes `cd` there themselves.
- `devbox run` always runs at the repo root, whatever the current directory. `cd firmware && devbox run -- cargo build`
  builds the root workspace and never the firmware. Use `devbox run -- just firmware::...` or
  `devbox run -- bash -c 'cd firmware && cargo ...'`. Inside `devbox shell` the current directory is kept.
- `rustfmt.toml` uses nightly options. Format with `just fmt` (treefmt with `rustfmt +nightly-2026-12-01`). Do not
  run `cargo fmt`.
- devbox provides every tool. `RUSTUP_HOME` and `CARGO_HOME` point into `.devbox/`, so the toolchains live in `.devbox/`. The only file outside the repo is the `~/.espup/esp-clang` symlink that espup
  creates (it points into the checkout that last ran `just init`). The no_std firmware does not need it. Run
  recipes with `devbox run -- just ...` or inside `devbox shell`.

## Commands

Run all commands from the repo root.

| Command                        | Action                                                                                 |
| ------------------------------ | -------------------------------------------------------------------------------------- |
| `just init`                    | Install the toolchains (`espup`, from devbox, installs the Xtensa one) and `wokwi-cli` |
| `just fmt`                     | Format everything with `treefmt`                                                       |
| `just check`                   | Format check, clippy (chips also for `wasm32`), `cargo deny`, `just firmware::check`   |
| `just test`                    | Host tests of the root workspace                                                       |
| `just ui::bless`               | Update the reference images of the ui snapshot tests                                   |
| `just firmware::build`         | Build the firmware                                                                     |
| `just firmware::check`         | Clippy and `cargo deny` for the firmware                                               |
| `just firmware::flash`         | Build, flash and run the firmware                                                      |
| `just firmware::monitor`       | Read the serial log                                                                    |
| `just firmware::flash-only`    | Build and write the firmware to the board, without the monitor                         |
| `just firmware::log [SECONDS]` | Reset the board and print its log with times (`bin/board-log`)                         |
| `just wokwi::chips`            | Build the custom chips to `wokwi/build`                                                |
| `just wokwi::build`            | Build the custom chips and the firmware                                                |
| `just wokwi::smoke`            | Boot the firmware in Wokwi. Token: `WOKWI_CLI_TOKEN`, else the bws `wokwi-cli-token`   |
| `just wokwi::run SCENARIO`     | Run `wokwi/scenarios/SCENARIO.yaml` in Wokwi, e.g. `position`. Token as for `smoke`    |
| `just wokwi::expect TEXT`      | Boot in Wokwi and wait for TEXT in the log. Token as for `smoke`                       |

`just wokwi::smoke`, `run` and `expect` fail when the log has the text `ERROR`. Panics log at error level, so they
fail too. Only real faults may use `log::error!`. Every Wokwi run spends minutes of the plan.

CI is `.github/workflows/ci.yaml`. Run `just fmt`, `just check` and `just test` before you commit.

## Board

The board is on `/dev/ttyACM0` (USB-Serial-JTAG), group `dialout`. In a login that predates joining the group, wrap
board commands in `sg dialout -c '...'`. The firmware recipes and `board-log` use `ESPFLASH_PORT` (default
`/dev/ttyACM0`), so flashing and logging always reach the same board. `board-log` runs on the devbox Python.

- `just firmware::flash` runs `espflash flash --monitor`, which needs a terminal. Scripts and agents use
  `just firmware::flash-only`, then `just firmware::log`.
- `just firmware::monitor` attaches without a reset and misses the boot lines. `just firmware::log SECONDS` opens the
  port first, then resets the chip over RTS, so it shows the whole boot. Each line gets the wall-clock time,
  colour codes are dropped when the output goes to a file, and other control characters are shown escaped.
- The RESET button, the power switch or a cable pull drop the board off USB. `board-log` prints `-- port lost --` and
  `-- port back --` and goes on, so one run in the background covers a whole board check by hand. Lines from the
  first second after a reconnect can be missing. `board-log --no-reset` attaches without a reset.

## Conventions

- One derive attribute on each line.
- Unit tests go in the same file (`#[cfg(test)] mod tests`). Integration and snapshot tests go in `tests/`.
- Hardware traits live in the crate that uses them. Fakes for tests live next to the tests.
- No `unwrap` or `expect` in firmware code after start-up. Start-up code uses `expect` with a message.
- Each crate has its own error enum.
- Commit messages use a prefix (`feature:`, `fix:`, `chore:`, `docs:`) and a single summary line.

## Plans

Plans are in `docs/plans/`, one for each milestone. Run the plan of the current milestone.
