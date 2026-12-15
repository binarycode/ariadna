# Ariadna

Ariadna is a handheld GPS navigator for hiking. It shows your position on an offline map, records tracks and runs for
a long time on one charge. The firmware is written in Rust with esp-hal and Embassy.

The design is in [`docs/specs/2026-12-12-ariadna-v1-design.md`](docs/specs/2026-12-12-ariadna-v1-design.md). Work is
split into milestones, and each one has a plan in [`docs/plans/`](docs/plans/). This repo is at milestone M3b, buttons, screens, settings and battery. It has:

- Three buttons: Mode (GPIO0), Up (GPIO12) and Down (GPIO16), with short and long presses.
- Five screens: Map, Position, Trip, Navigate and Settings. Map, Trip and Navigate are placeholders. Mode goes to the
  next screen.
- The Settings screen with a value menu for coordinates, units, time offset, brightness and screen timeout, and an
  About page. The settings are stored in the `nvs` partition and survive a restart and a re-flash.
- Screen off after the timeout, and any button turns it on.
- The Position screen (coordinates, altitude, accuracy, satellites, time, speed, course) and a status bar with the
  fix, the satellites, the clock and `NO GNSS`. The display is an own ST7796 driver (M1).
- GNSS on UART1 (GPIO43 and GPIO44): a protocol module in `core` and a task on a higher-priority executor. No GNSS
  module has been tested on the board yet, so the checks that need one are on the pending list in
  [section 2.2 of the design](docs/specs/2026-12-12-ariadna-v1-design.md#22-gnss-module). Without a module, the
  screen shows dashes and `NO GNSS`.
- The Wokwi `gnss` chip: a u-blox M10 that replays a recorded ride. Its controls are `speed` (1 to 20 track seconds for
  each burst) and `signal` (0 silent, 1 no fix, 2 fix).
- The battery: the SY6970 charger on I2C0, read every 30 s. The status bar shows the level (`87%`, red at 20 % and
  below), `CHG` with USB power, or `--%` before the first reading and after a charger fault. About shows the voltage
  or the charging state.
- The Wokwi `sy6970` chip: the charger at 0x6A. Its controls are `vbat` (3000 to 4400 mV) and `usb` (0 or 1).
- The Wokwi scenarios `display`, `position` and `screens`.

M0 was the foundation: the workspaces, the tooling, CI and a firmware that boots. Font notices are in
[`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).

## Hardware

- [LilyGO T-Display S3 Pro](https://lilygo.cc/): ESP32-S3 board with a display, buttons, a microSD slot and a
  battery charger.
- GNSS module: GEPRC GEP-M10 (u-blox M10). It connects to the left Qwiic port.

## Quick start

1. Install [devbox](https://www.jetify.com/devbox). It provides every other tool.
2. Open the shell: `devbox shell`.
3. Install the toolchains: `just init`.
4. Run the host tests: `just test`.
5. Flash the board over USB: `just firmware::flash`.
6. Run the headless boot test in Wokwi: `just wokwi::smoke`. Wokwi runs fail on the text `ERROR` in the log.

Without a shell, run a recipe as `devbox run -- just test`.

Flashing needs access to the serial port. On Linux, add your user to the serial group: `dialout` on most
distributions, `uucp` on Arch, `dialout` added to `users.users.<name>.extraGroups` on NixOS.

`just wokwi::smoke` needs a token. Create one at <https://wokwi.com/dashboard/ci> and export it as `WOKWI_CLI_TOKEN`.
If the variable is not set and `bws` (Bitwarden Secrets Manager) is installed, the recipe reads the secret
`wokwi-cli-token` instead. Every run spends minutes of the Wokwi plan (50 minutes in 30 days on the free plan), so CI
does not run Wokwi.

## Simulation in VS Code

1. Install the Wokwi extension.
2. Build the chips and the firmware: `just wokwi::build`.
3. Run "Wokwi: Select Config File" and select `wokwi/wokwi.toml`.
4. Run "Wokwi: Start Simulator".

## Commands

| Command                        | Action                                       |
| ------------------------------ | -------------------------------------------- |
| `just fmt`                     | Format the code                              |
| `just check`                   | Format check, clippy and `cargo deny`        |
| `just test`                    | Run the host tests                           |
| `just ui::bless`               | Update the ui snapshot reference images      |
| `just firmware::build`         | Build the firmware                           |
| `just firmware::flash`         | Flash the board                              |
| `just firmware::monitor`       | Read the serial log                          |
| `just firmware::flash-only`    | Flash the board without the monitor          |
| `just firmware::log [SECONDS]` | Reset the board and show its log with times  |
| `just wokwi::chips`            | Build the custom chips to `wokwi/build`      |
| `just wokwi::build`            | Build the custom chips and the firmware      |
| `just wokwi::smoke`            | Boot the firmware headless in Wokwi          |
| `just wokwi::run SCENARIO`     | Run `wokwi/scenarios/SCENARIO.yaml` in Wokwi |
| `just wokwi::expect TEXT`      | Boot in Wokwi and wait for TEXT in the log   |

See [AGENTS.md](AGENTS.md) for the layout and conventions.

## License

See [LICENSE](LICENSE).
