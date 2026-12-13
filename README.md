# Ariadna

Ariadna is a handheld GPS navigator for hiking. It shows your position on an offline map, records tracks and runs for
a long time on one charge. The firmware is written in Rust with esp-hal and Embassy.

The design is in [`docs/specs/2026-12-12-ariadna-v1-design.md`](docs/specs/2026-12-12-ariadna-v1-design.md). Work is
split into milestones, and each one has a plan in [`docs/plans/`](docs/plans/). This repo is at milestone M1, the
display: an own ST7796 driver, a status bar and a Wokwi chip that checks the screen. M0 was the foundation: the
workspaces, the tooling, CI and a firmware that boots.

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
6. Run the headless boot test in Wokwi: `just wokwi::smoke`.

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

| Command                    | Action                                       |
| -------------------------- | -------------------------------------------- |
| `just fmt`                 | Format the code                              |
| `just check`               | Format check, clippy and `cargo deny`        |
| `just test`                | Run the host tests                           |
| `just ui::bless`           | Update the ui snapshot reference images      |
| `just firmware::build`     | Build the firmware                           |
| `just firmware::flash`     | Flash the board                              |
| `just firmware::monitor`   | Read the serial log                          |
| `just wokwi::chips`        | Build the custom chips to `wokwi/build`      |
| `just wokwi::build`        | Build the custom chips and the firmware      |
| `just wokwi::smoke`        | Boot the firmware headless in Wokwi          |
| `just wokwi::run SCENARIO` | Run `wokwi/scenarios/SCENARIO.yaml` in Wokwi |

See [AGENTS.md](AGENTS.md) for the layout and conventions.

## License

See [LICENSE](LICENSE).
