# M1 Display design

Status: accepted 2026-12-13. Date: 2026-12-13. Branch: `feature/v2`.

This document is the design for milestone M1 of the [Ariadna v1 design](2026-12-12-ariadna-v1-design.md) (called "the
main spec" below). The main spec gives M1 one line: "ST7796 driver with a PSRAM framebuffer and DMA, backlight
control, the `st7796` chip, the status bar, the snapshot test setup." This document says how. The implementation plan
comes next, in `docs/plans/`.

## 1. Intent

M1 makes the screen work end to end. Every later milestone shows its data on it: M2 the Position screen, M3 the
screens and menus, M4 the map. M1 also settles the open facts about the display from main spec 2.1 (board revision,
colour order, offsets, SPI speed) and the open decision on the display driver from main spec 12.

## 2. Goals, non-goals, anti-goals

Goals:

- Our own async ST7796 driver. It sends a full frame from a framebuffer in PSRAM with DMA.
- Backlight on, off and brightness levels.
- A new `ui` crate with the framebuffer, the status bar and a display test screen.
- Snapshot tests that draw to PNG on the host and compare with reference images, and `just ui::bless`.
- The `st7796` custom chip for Wokwi, connected in `diagram.json`, and a Wokwi scenario that compares a screenshot of
  the chip with the same reference image as the host test.
- Board checks that answer the open display facts. The answers go into the main spec.

Non-goals (each comes later):

- The `App` state machine and real status data (M2, M3). The status bar shows its start state in M1.
- Screens other than the display test screen (M2, M3).
- The SD card on the shared SPI bus (M4). M1 keeps the bus usable for a second device, but does not add one.
- Light sleep and wake locks (M5). The driver has `sleep` and `wake`, but M1 uses them only in a boot test.
- Buttons (M3), fault markers in the status bar (M2, M3), partial screen updates, double buffering, the tearing
  effect line (not connected on the board).

Anti-goals. M1 fails if any of these happen, even if the screen works:

- A `wokwi` Cargo feature, or any other code path that runs only in the simulator.
- Reference images that differ between the host test and the Wokwi screenshot.
- A driver that blocks the main task while a frame goes out, or that copies the frame before each transfer. The only
  exception is the fallback in section 7, if the board shows that DMA from PSRAM does not work.

## 3. Approaches for the driver

| Approach                    | For                                                                                                                                                           | Against                                                                                                                                                                                                                |
| --------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `lcd-async` 0.1.3           | Async fork of `mipidsi`, made for a full framebuffer sent in one call                                                                                         | One maintainer, 25 stars, no commit since 2026-02. Its ST7796 model reuses the generic ST7789 init                                                                                                                     |
| `mipidsi` 0.10              | Widely used and active                                                                                                                                        | The release blocks the caller for each frame. Non-blocking transfers were merged on 2026-12-13 but are not released, poll with `nb` instead of `async`, and need our own bridge to esp-hal. Same generic init as above |
| **Our own driver** (chosen) | About 150 lines for one controller, one orientation, one bus and no drawing. Fully async. LilyGO's init sequence. Exactly the commands the Wokwi chip handles | We own its bugs                                                                                                                                                                                                        |

The user chose our own driver on 2026-12-13. Reasons:

- Most of `mipidsi`'s 5,230 lines serve cases that Ariadna does not have: about 20 controllers, 8 orientations,
  parallel buses, and drawing directly on the panel. Ariadna draws into the framebuffer, so the driver only sends
  bytes.
- LilyGO's init for this panel sets column inversion, display timing, power control, VCOM and two gamma tables. Both
  crates send none of that, so either crate would need our own init model anyway.
- esp-hal 1.3 already does the hard part. `SpiDma::write_async` sends a slice from PSRAM in place, writes back the
  cache first, and splits the transfer into pieces of at most 32,736 bytes. So DMA support does not separate the
  approaches.

If our driver causes trouble, a move to `mipidsi` 0.11 is cheap, because the driver has four public functions.

## 4. Design

### 4.1 Parts and files

| Part                       | Place                                                                                      | Notes                                                                     |
| -------------------------- | ------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------- |
| `ariadna-ui` crate         | `crates/ui/`                                                                               | `no_std` + `alloc`. Framebuffer, status bar, display test screen, colours |
| Snapshot tests             | `crates/ui/tests/snapshots.rs`, references in `crates/ui/tests/snapshots/`                 | `just ui::bless` in `crates/ui/mod.just`                                  |
| ST7796 driver              | `firmware/src/board/st7796.rs`                                                             |                                                                           |
| Backlight                  | `firmware/src/board/backlight.rs`                                                          |                                                                           |
| Firmware start-up and loop | `firmware/src/main.rs`                                                                     |                                                                           |
| Safe wrapper for chips     | `wokwi/chips/api/` (crate `ariadna-wokwi-api`)                                             | Over `wokwi_chip_ll` 0.2. Only what `st7796` needs. Later chips extend it |
| `st7796` chip              | `wokwi/chips/st7796/` (crate `ariadna-chip-st7796`)                                        | `cdylib` + `rlib`, built for `wasm32-unknown-unknown`, tested on the host |
| Wokwi project              | `wokwi/diagram.json`, `wokwi/wokwi.toml`, `wokwi/scenarios/display.yaml`, `wokwi/mod.just` |                                                                           |

The root workspace gets the three new crates as members. `ui` depends on no other Ariadna crate in M1. The firmware
depends on `ariadna-ui` by path.

### 4.2 Framebuffer

- 222 × 480 pixels, RGB565, 2 bytes for each pixel, high byte first. That is the byte order the panel expects, so the
  driver sends the bytes without a conversion. Size: 213,120 bytes.
- `ui::Framebuffer` borrows a byte slice of exactly the right length. It implements the `embedded-graphics`
  `DrawTarget` (colour `Rgb565`) and `OriginDimensions`, gives the bytes to the driver, and has fast `clear` and
  `fill_solid`.
- The width and height are constructor arguments, so a test can draw the status bar alone into a 222 × 18 buffer. The
  firmware uses 222 × 480.
- The firmware allocates the bytes once at start-up in PSRAM, aligned to 64 bytes, and keeps them for the life of the
  program. The internal heap (64 KB) is too small for it anyway.
- The host tests use a `Vec<u8>`.

### 4.3 ST7796 driver

Pins and bus: SPI2, SCLK 18, MOSI 17, CS 39, DC 9, RST 47 (main spec 2.1). MISO 8 stays free until M4. CS is a plain
GPIO output that the driver drives, so that the SD card can share the bus in M4. SPI mode 0, 40 MHz at the start.

Public functions:

| Function                | Action                                                                                                 |
| ----------------------- | ------------------------------------------------------------------------------------------------------ |
| `new(spi, cs, dc, rst)` | Takes the `SpiDma` (async) and the pins                                                                |
| `init()`                | Hardware reset with RST, then the init sequence below                                                  |
| `flush(&Framebuffer)`   | CASET 49..270, RASET 0..479, RAMWR, then one `write_async` of the whole buffer with DC high and CS low |
| `sleep()`, `wake()`     | DISPOFF and SLPIN, or SLPOUT and DISPON, with the waits from the datasheet                             |

The driver has its own error enum. Start-up code calls `init` with `expect`, as AGENTS.md says.

The init sequence is LilyGO's (`lib/TFT_eSPI/TFT_Drivers/ST7796_Init.h` and `ST7796_Rotation.h` in the LilyGO repo,
setup 214):

| Step | Command                                 | Data                                                          |
| ---- | --------------------------------------- | ------------------------------------------------------------- |
| 1    | SWRESET `01`, wait 120 ms               |                                                               |
| 2    | SLPOUT `11`, wait 120 ms                |                                                               |
| 3    | Command set control `F0`                | `C3`, then again `F0` with `96` (unlock the vendor commands)  |
| 4    | MADCTL `36`                             | `48` (MX and BGR: portrait, rotation 0 in LilyGO's code)      |
| 5    | COLMOD `3A`                             | `55` (16 bits for each pixel)                                 |
| 6    | Column inversion `B4`                   | `01`                                                          |
| 7    | Display function control `B6`           | `80 02 3B`                                                    |
| 8    | Display output control adjust `E8`      | `40 8A 00 00 29 19 A5 33`                                     |
| 9    | Power control 2 `C1`, 3 `C2`, VCOM `C5` | `06`; `A7`; `18`, then wait 120 ms                            |
| 10   | Positive gamma `E0`                     | `F0 09 0B 06 04 15 2F 54 42 3C 17 14 18 1B`                   |
| 11   | Negative gamma `E1`                     | `E0 09 0B 06 04 03 2B 43 42 3B 16 14 17 1B`, then wait 120 ms |
| 12   | Command set control `F0`                | `3C`, then again `F0` with `69` (lock the vendor commands)    |
| 13   | INVON `21`                              | (setup 214 sets `TFT_INVERSION_ON`)                           |
| 14   | DISPON `29`, wait 120 ms                |                                                               |

Columns 49 to 270 of the controller's 320 columns are the visible 222 columns. Rows 0 to 479 are all visible. The
board checks (4.10) confirm these values.

### 4.4 Backlight

- GPIO48 as a push-pull output. Functions: `on`, `off`, `set_level(1..=16)`.
- Board V1.1 (LilyGO's default code path) has a constant-current driver with 16 levels. After the pin goes high, the
  level is 16 (brightest). Each short low pulse steps one level down, and level 1 wraps to 16. A low time of more
  than about 3 ms turns the backlight off. `set_level` uses LilyGO's arithmetic from
  `examples/AdjustBacklight/AdjustBacklight.ino`. The pulse train runs in a critical section, so that no interrupt
  stretches a pulse. `off` holds the pin low for at least 4 ms.
- Board V1.0 uses PWM on a low-side switch. If the board check (4.10) shows a V1.0 board, `set_level` uses LEDC PWM
  at 1 kHz instead, and the plan gets a step for it. `on` and `off` work the same on both boards.

### 4.5 Status bar

The user chose this look on 2026-12-13 (style A of the mockups):

```
┌──────────────────────────────┐
│3D 9        ● 12:34        87%│   18 px, black, bold white text
└──────────────────────────────┘
```

| Part      | Content                                                                                                         |
| --------- | --------------------------------------------------------------------------------------------------------------- |
| Left: fix | `3D 9` in green, `2D 5` in yellow, `NO FIX 4` in red. With a fix, the satellites in use. Without, those in view |
| Middle    | A red dot while recording (the space stays empty otherwise), then the clock `HH:MM`, or `--:--` with no time    |
| Right     | `87%`, red at 20 % and below. `CHG` while USB power is present. `--%` before the first reading                  |

The input is a plain struct in `ui`, so that M2 and M3 can fill it from real data:

```rust
pub struct StatusBar {
    pub fix: Fix,               // None, TwoD, ThreeD
    pub satellites: u8,
    pub recording: bool,
    pub clock: Option<Clock>,   // hours and minutes, already in local time
    pub battery: Battery,       // Unknown, Charging, Level(percent)
}
```

- The font is a bold `u8g2-fonts` font that fits the 18 px bar. The builder picks it, and the user reviews it in the
  reference PNGs. The `ui` crate documents the licence of each font it uses (see 5).
- The left group is aligned 4 px from the left edge, the right group 4 px from the right edge, and the middle group is
  centred on the screen.
- The exact RGB565 values of green, yellow and red are in one colour module in `ui`.

### 4.6 Display test screen

The firmware shows this screen in M1. It serves the board checks.

```
┌──────────────────────────────┐
│NO FIX 0      --:--        --%│  status bar in its start state
│                              │
│ RED      (red bar)           │  colour order: each label must
│ GREEN    (green bar)         │  match its bar
│ BLUE     (blue bar)          │
│                              │
│    Ariadna display test      │
│                              │
└──────────────────────────────┘  1 px white line on all four edges
```

- The white line is drawn last, on rows 0 and 479 and columns 0 and 221, over the status bar too. If all four lines
  show and none is doubled on the opposite edge, the offsets are right.
- The screen is constant: no version, no time, no counters. So the host snapshot and the Wokwi screenshot always
  match the same reference image. The version and the frame time go to the log.

### 4.7 Firmware flow

1. Start-up as in M0: logger, PSRAM heap, `boot ok`.
2. Allocate the framebuffer, set up SPI2 with DMA, `init` the display.
3. Draw the test screen, `flush`, backlight `on`.
4. Brightness test: `set_level` from 16 down to 1 and back to 16, one step each 300 ms. Each step logs
   `backlight level N`.
5. Sleep test: backlight `off`, `sleep`, wait 2 s, `wake`, `flush`, backlight `on`. Logs `display sleep` and
   `display wake`.
6. Log `display ok`.
7. Loop: each second, draw the test screen and `flush`. Every 10 frames, log the frame time of the last flush
   (`frame 43 ms`).

The heartbeat task from M0 stays. The test screen is redrawn each second only to measure the flush. From M3, the
`App` decides when to render.

### 4.8 The `st7796` chip

The chip has two parts:

- A model of the panel, in plain Rust with no Wokwi calls. It takes SPI bytes with the DC level, reset, and the
  backlight level. It writes visible pixels through a small trait, so that host tests use a fake screen.
- Glue that runs only on `wasm32`. It sets up the pins, the SPI device and the 222 × 480 framebuffer, and connects
  the Wokwi callbacks to the model:
  - CS falling: `spi_start`. CS rising: `spi_stop` and process the bytes.
  - DC change: stop SPI, process the bytes with the old DC level, start again.
  - RST low: reset the model.
  - BL: see below.

The model handles these commands:

| Command                                                                  | Behaviour                                                                                 |
| ------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------- |
| SWRESET `01`, RST pin low                                                | Reset: sleep in, display off, inversion off, MADCTL 0, full window                        |
| SLPOUT `11`, SLPIN `10`, DISPON `29`, DISPOFF `28`                       | The image shows only when awake and on. Otherwise the chip shows black                    |
| INVON `21`, INVOFF `20`                                                  | Without INVON the colours show inverted, as on the real IPS panel                         |
| MADCTL `36`                                                              | BGR bit clear: red and blue swap. The value `48` gives an upright image, as on the board  |
| COLMOD `3A`                                                              | Only `55` (16 bits). Another value prints a debug message                                 |
| CASET `2A`, RASET `2B`                                                   | Window in controller coordinates (320 × 480). Columns 49 to 270 are visible as x 0 to 221 |
| RAMWR `2C`                                                               | Pixels, high byte first, written into the window and wrapping like the controller         |
| `F0`, `B4`, `B6`, `E8`, `C1`, `C2`, `C5`, `E0`, `E1`, NORON `13`, others | Accepted, data ignored                                                                    |

- Backlight: the pin low for more than 3 ms dims the image to a quarter of its brightness. Shorter low pulses (the
  V1.1 level steps) do not change the image.
- Colour conversion: RGB565 to RGBA with the same conversion as the host snapshot (`Rgb888::from(Rgb565)` from
  `embedded-graphics-core`) and alpha 255. `wokwi-cli` compares screenshots byte by byte, so the conversion must be
  exactly the same.
- `chip.json`: name `ST7796`, the pins (VCC, GND, CS, DC, RST, MOSI, SCK, MISO, BL) and `display` 222 × 480.
- Build: `cargo build --release --target wasm32-unknown-unknown -p ariadna-chip-st7796`. The recipe copies the
  `.wasm` and `chip.json` to `wokwi/build/st7796.chip.wasm` and `.json` (the folder is in `.gitignore`).
  `wokwi.toml` gets `[[chip]] name = "st7796"`. The chips need the linker argument `--export-table` (the old Ariadna
  chip used it) and `--import-undefined` (without it the wasm link fails with "undefined symbol" for every Wokwi
  function, because the `wokwi_chip_ll` extern block has no import module), set for the `wasm32-unknown-unknown` target in a root `.cargo/config.toml`. They do not need
  `build-std`.
- `diagram.json`: the chip part with id `lcd`, wired to the board GPIOs of main spec 2.1.

### 4.9 Snapshot tests and the Wokwi scenario

- `crates/ui/tests/snapshots.rs` has one test for each case. A helper draws the case, converts it to an RGB PNG and
  compares it with `crates/ui/tests/snapshots/<name>.png`. On a mismatch it writes `<name>.actual.png` next to it
  (ignored by git) and fails with the first different pixel and the number of different pixels.
- With `ARIADNA_BLESS=1` the helper writes the reference images instead. `just ui::bless` runs the snapshot tests
  with it.
- Cases: the status bar in the start state, typical (`3D 9`, recording, `12:34`, `87%`), searching while charging
  (`NO FIX 4`, `--:--`, `CHG`), low (`2D 5`, `18:05`, `9%`), widest (`NO FIX 12`, recording, `23:59`, `100%`), and the
  full display test screen.
- `wokwi/scenarios/display.yaml`: wait for `display ok`, then `take-screenshot` of part `lcd` with `compare-with` the
  reference image of the display test screen (`../../crates/ui/tests/snapshots/display_test.png`). The scenario
  must take under a minute of Wokwi time.
- Recipes: `just wokwi::build` (the chips and the firmware), `just wokwi::run SCENARIO`. `just wokwi::smoke` stays.

### 4.10 Board checks

The user does these on the real board. The agent flashes and reads the log.

| Check      | What the user looks at                                                                                          | Answers                                  |
| ---------- | --------------------------------------------------------------------------------------------------------------- | ---------------------------------------- |
| Image      | Text upright and not mirrored, each colour bar matches its label, white line on all four edges and none doubled | MADCTL, colour order, inversion, offsets |
| Brightness | Whether the screen dims in steps during the brightness test                                                     | Board revision V1.0 or V1.1              |
| Sleep      | The screen goes dark for 2 s and comes back unchanged                                                           | `sleep` and `wake` work                  |
| SPI speed  | The same image at 80 MHz, and the frame times at 40 and 80 MHz from the log                                     | 40 or 80 MHz from now on                 |

The results go into main spec 2.1, which removes them from its list of unconfirmed facts.

### 4.11 Records and docs

- Main spec: section 12 marks the display driver as decided. The table in section 4 names our own driver. The chip
  table in 9.1 lists the accepted vendor commands and the modelled inversion and colour order. Section 2.1 gets the
  board check results. Section 7.1 points to the status bar in this document.
- AGENTS.md: the layout (`ui`, `firmware/src/board/` and `wokwi/chips/` exist now) and the new commands.
- Vault (`~/code/second-brain`): a decision note `Projects/Ariadna/Decisions/Write our own ST7796 driver.md`, status `accepted`, decided
  2026-12-13, in the style of the other decision notes.
- CI: `just test` runs the `ui` and chip tests. CI also builds the chip for `wasm32-unknown-unknown`. CI does not run
  Wokwi (main spec 9.4).

## 5. Constraints

- The versions of main spec 4 and the M0 pins stay. New dependencies: `embedded-graphics` 0.8.2, `u8g2-fonts` 0.9.1,
  `png` 0.18 (tests only), `wokwi_chip_ll` 0.2.0, `embedded-graphics-core` 0.4 (chip).
- Licences: the allow list in `deny.toml`. `u8g2-fonts` declares its licence with a licence file, so `cargo deny`
  sees it as non-standard. The crate is MIT or Apache-2.0. Its fonts come from U8g2 and each has its own licence.
  `deny.toml` gets a `clarify` entry for the crate, and `ui` documents the licence of each font that it uses. A font
  with a licence outside the allow list is not used.
- AGENTS.md conventions: one derive on each line, unit tests in the same file, an error enum for each crate, no
  `unwrap` or `expect` after start-up in the firmware.
- `treefmt.toml` keeps `on-unmatched = "fatal"`. PNG files are already excluded.
- Wokwi minutes: the free plan has 50 minutes in 30 days and 5 minutes for one run. The display scenario runs on the
  development machine only. M1 may spend at most 10 Wokwi minutes. Host tests prove the chip model (command and data
  split on DC, window wrap, inversion, colour order, backlight timing) before the first Wokwi run. The agent runs the
  scenario itself and stops to ask the user before it goes over the budget. One run plays the whole boot before
  `display ok` (about 13 s of simulated time with the brightness and sleep tests).

## 6. Left to the builder

- The exact `u8g2-fonts` font of the status bar (the user reviews the PNGs).
- The RGB565 values of the colours.
- The reset timing and the waits around `sleep` and `wake`, from the datasheet and LilyGO's code.
- How the firmware allocates the aligned framebuffer in PSRAM.
- The SPI receive buffer size in the chip and the details of the DC handling.
- The API of the chip wrapper crate, as long as the panel model stays free of Wokwi calls.
- The report format of the snapshot helper.

## 7. Risks

| Risk                                                                  | Plan                                                                                                                                                                                                                                                                       |
| --------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| DMA from PSRAM at 40 or 80 MHz shows wrong pixels on the board        | Check at 40 MHz first. esp-hal's copy mode does not help: it always sends a PSRAM slice in place. Fallback: the driver sends the frame through two 16 KB buffers in internal RAM, copying the next piece while DMA sends the current one. Stop and report before adding it |
| `wokwi-cli` cannot take a screenshot of a custom chip                 | The research says it can, but Ariadna has not tried it. Fallback: `save-to` and a compare on the host                                                                                                                                                                      |
| The DC pin changes in the middle of an SPI transfer in the simulator  | The chip stops and restarts SPI on each DC change. Chip unit tests cover the command and data split                                                                                                                                                                        |
| The host snapshot and the Wokwi screenshot differ by one colour value | One conversion function, from `embedded-graphics-core`, on both sides                                                                                                                                                                                                      |
