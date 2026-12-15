# Ariadna v1 design

Status: draft for review. Date: 2026-12-12. Branch: `feature/v2`.

Ariadna is a handheld GPS navigator for hiking. It runs on a LilyGO T-Display S3 Pro with an external GNSS module.
The firmware is Rust on `esp-hal` and Embassy. This document is the design for the whole of v1. Each milestone in
[Milestones](#11-milestones) gets its own implementation plan in `docs/plans/`.

The old code (on `master` and `feature/rewrite`) is a reference only. Nothing in this design depends on it.

## 1. Goals

### 1.1 Use case

The main use is hiking and other outdoor walks: slow movement, long days, gloves, rain and sun.

### 1.2 Features of v1

- The map shows the current position from the GNSS module. The user can zoom the map.
- The device shows raster maps first and vector maps in a later milestone.
- Five screens: Map, Position, Trip, Navigate and Settings.
- Track recording to the microSD card as GPX. The track shows on the map.
- A GPX route or track from the microSD card shows on the map, so that the user can follow it.
- Waypoints, with the distance and the direction to each one.
- Trip statistics: distance, moving time, total time, speed, altitude, ascent and descent.
- A power-save mode with the screen off. The GNSS module keeps tracking and the track recording continues.
- The battery level and the charging state.

### 1.3 Success criteria

On a real hike, the device shows the user on an offline map, records a GPX track, and lasts the whole day with the
screen off most of the time.

### 1.4 Not in v1

- Touch input. The three buttons control everything. Touch (map panning, direct selection) comes later.
- A magnetic compass and a heading-up map. The map is north-up. Two GPIOs stay free for a compass later.
- Map download over Wi-Fi. Maps come from a computer tool on the microSD card.
- Labels drawn on the device for vector maps. Raster tiles contain labels.
- Contour lines. A later `mapgen` step can make them from elevation data.
- Turn-by-turn routing.
- A battery-life target. Milestone M5 measures the real current, and the target follows from the measurements.

## 2. Hardware

### 2.1 LilyGO T-Display S3 Pro

Sources: the [LilyGO repo](https://github.com/Xinyuan-LilyGO/T-Display-S3-Pro) (README, `examples/factory/utilities.h`,
schematic `T-Display-Pro.pdf`, TFT_eSPI setup 214).

| Item                                        | Value                                                                                                                                                                                                                                                                                                                                                                                                     |
| ------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| MCU                                         | ESP32-S3R8                                                                                                                                                                                                                                                                                                                                                                                                |
| Flash                                       | 16 MB                                                                                                                                                                                                                                                                                                                                                                                                     |
| PSRAM                                       | 8 MB octal (OPI)                                                                                                                                                                                                                                                                                                                                                                                          |
| Display                                     | ST7796, 222 × 480 IPS, 4-wire SPI, about 450 cd/m²                                                                                                                                                                                                                                                                                                                                                        |
| Display SPI                                 | MOSI 17, SCLK 18, MISO 8, CS 39, DC 9, RST 47                                                                                                                                                                                                                                                                                                                                                             |
| Display settings in LilyGO code             | BGR, inversion on, 40 MHz, column offset 49 in portrait                                                                                                                                                                                                                                                                                                                                                   |
| Backlight                                   | GPIO48. Board V1.0: PWM. Board V1.1: constant-current driver with 16 levels set by pulse count, off after more than about 3 ms low. Confirmed 2026-12-13: our board is V1.1 (the pulse method dims in visible steps and switches off and on)                                                                                                                                                              |
| microSD                                     | Same SPI bus as the display, CS 14                                                                                                                                                                                                                                                                                                                                                                        |
| I2C bus                                     | SDA 5, SCL 6                                                                                                                                                                                                                                                                                                                                                                                              |
| SY6970 charger                              | I2C 0x6A. No fuel gauge                                                                                                                                                                                                                                                                                                                                                                                   |
| CST226SE touch                              | I2C 0x5A, RST 13, INT 21                                                                                                                                                                                                                                                                                                                                                                                  |
| LTR-553ALS light sensor                     | I2C 0x23 (not fitted on every variant)                                                                                                                                                                                                                                                                                                                                                                    |
| Shared interrupt line                       | GPIO21 (touch, SY6970 and the sensor connectors)                                                                                                                                                                                                                                                                                                                                                          |
| Display on our board (confirmed 2026-12-13) | `MADCTL` 0x48 (MX and BGR), inversion on, column offset 49 (visible columns 49 to 270 of 320). Text upright, colours right, all four edges seen                                                                                                                                                                                                                                                           |
| Display SPI speed (confirmed 2026-12-13)    | 80 MHz, frame 22 ms (40 MHz: 43 ms). No flicker or wrong pixels in 75 s                                                                                                                                                                                                                                                                                                                                   |
| Buttons                                     | GPIO0 (BOOT), GPIO12, GPIO16, plus RESET. With the screen facing you (LilyGO README): RESET left top, GPIO0 left bottom, GPIO12 right top, GPIO16 right bottom. Roles in [7.2](#72-buttons). Confirmed 2026-12-15 on our board. On this unit the right top button's plastic actuator is mechanically poor and sometimes also presses the right bottom button (a defect of this unit, not of the firmware) |
| Left Qwiic port                             | GND, 3.3 V, GPIO43, GPIO44 (UART0 pins, usable as UART or I2C)                                                                                                                                                                                                                                                                                                                                            |
| Right Qwiic port                            | GND, 3.3 V, SDA 5, SCL 6 (the shared I2C bus)                                                                                                                                                                                                                                                                                                                                                             |
| 5 V                                         | Only on the expansion header, and only with USB connected or with the SY6970 boost (OTG) on                                                                                                                                                                                                                                                                                                               |
| Battery                                     | Stock cell 470 mAh. A physical switch disconnects it                                                                                                                                                                                                                                                                                                                                                      |

SY6970 registers that the firmware uses (from LilyGO `XPowersLib`, `PowersSY6970.tpp`):

| Register            | Use                                               |
| ------------------- | ------------------------------------------------- |
| REG02 bit 7 / bit 6 | ADC start / ADC continuous mode                   |
| REG04 bits 6:0      | Charge current, 64 mA each step, 3 is 192 mA      |
| REG07 bits 5:4      | Watchdog, 00 is off                               |
| REG0E               | VBAT = 2304 + 20 × value mV                       |
| REG0F               | VSYS                                              |
| REG11 bit 7         | VBUS good                                         |
| REG11 bits 6:0      | VBUS = 2600 + 100 × value mV                      |
| REG0B bits 4:3      | Charge state: none, pre-charge, fast charge, done |
| REG0B bits 7:5      | VBUS status, 0 no input, 7 OTG boost              |
| REG14 bits 1:0      | Must be 0 (checked at start)                      |
| REG03 bit 5         | OTG boost                                         |

LilyGO notes: the VBAT reading is not valid while USB power is present. The charge current must stay low (LilyGO
recommends less than 200 mA). Charging must be off when no battery is connected, or the board can shut down.

The firmware sets up the SY6970 once at start (M3a): the watchdog off (REG07 bits 5:4 = 00), the charge current 192 mA
(REG04 bits 6:0 = 3, bit 7 kept), and the ADC started and continuous (REG02 bits 7 and 6). It first checks that REG14
bits 1:0 are 0. Without a charger it logs a warning and goes on.

USB power is present when REG0B bits 7:5 are not 0 or REG11 bit 7 is set. Either one is enough, except that VBUS
status 7 (the OTG boost, which runs from the battery and drives VBUS itself) is never USB power. The battery task (5.2)
reads REG0B, REG0E and REG11 every 30 s and checks REG02 bit 6, REG04 and REG07 each time. If a brown-out or a reset
of the charger put the old values back, or an I2C error cut a set-up short, the task sets it up again and logs it.

Board check on 2026-12-15 (M3b), with the user. At start REG14 read 0x0c (bits 1:0 are 0), and the set-up line came
before `boot ok`. On USB with the battery switch off, a reading came every 30 s for 150 s: 4204, 4224, 4224, 4204 and
3924 mV, with the charge state going from fast charge to done, not charging and fast charge again. With no cell the
charger finishes and starts again, and the VBAT register shows the charger's output, not a cell. The board kept
running, and no `battery: charger reset` line came in the 2.5 min, so the watchdog stayed off. The status bar showed
`CHG` and About the charge state. On the battery (switch on, cable out) the status bar showed 50 % in white and About
3.82 V, which is 50 % in the table of 8.3. With the cable back in, the status bar showed `CHG` again. No multimeter
reading.

### 2.2 GNSS module

The module is a **GEPRC GEP-M10** (decided 2026-12-13). Source:
[GEPRC product page](https://geprc.com/product/gep-m10-series-gps-module/).

| Item       | Value                                                                                                              |
| ---------- | ------------------------------------------------------------------------------------------------------------------ |
| Receiver   | u-blox UBX-M10050 (M10 generation)                                                                                 |
| Supply     | 3.3 to 5 V (GEPRC), so it runs from the 3.3 V of the left Qwiic port                                               |
| Link       | UART to GPIO43 and GPIO44 (left Qwiic port). A small adapter cable or soldering is necessary                       |
| Backup     | Farad capacitor and flash on the board (GEPRC). Check the exact variant before buying                              |
| Protocol   | NMEA output, read with the `nmea` crate. UBX `CFG-VALSET` frames, built by hand, set the output and the power mode |
| Power save | u-blox cyclic tracking (`CFG-PM-OPERATEMODE` = 2, PSMCT) and on/off mode (1, PSMOO), set over UART                 |
| Compass    | A variant with a QMC5883L or IST8310 exists. v1 does not use it                                                    |
| Price      | About $19 to $26 on AliExpress                                                                                     |

Requirements that drove the choice: it runs from 3.3 V without extra power hardware (the Beitian BE-880 needs 3.6 to
5.5 V), it has a backup for hot starts, and it has documented power-save commands over the UART. Cheaper modules
(ATGM336H, Quectel L76K) can only change the update rate or need a wake-up pin that the Qwiic port does not have.

The driver builds all `CFG-VALSET` frames itself, with one small encoder in `core` (M2 decided this on 2026-12-14; the
`ublox` crate 0.10 has no `CFG-PM-*` keys, and its M10 support is unconfirmed). M5 adds the power keys (key
`CFG-PM-OPERATEMODE` = `0x20d00001`) to the same encoder. The firmware uses the module through the GNSS driver in
[5.4](#54-gnss). M2 wires the module to UART1 on GPIO43 (ESP32 TX) and GPIO44 (ESP32 RX), at 115200 baud after the
set-up.

Board checks that wait for the module (M2 design, section 4.12). The user has no USB-UART adapter, so no earlier test
feeds GPIO44:

- No lost bytes: with the module streaming at 115200 and the screen redrawn each second, the splitter counts no bad
  checksums for 10 minutes. This is also the first time the GNSS task on the interrupt executor reads real data.
- Critical sections in the main thread, such as blocking log writes, can delay the UART1 interrupt. The reads use
  64-byte chunks, which leave about 5.6 ms before the RX FIFO overflows at 115200. Check that no bytes are lost while
  the main task logs and draws.
- The wiring and the pin order on the left Qwiic port (module TX to GPIO44).
- The baud rate of the GEP-M10 as delivered, and whether its NMEA output is on.
- The talker IDs, the NMEA version, and that GST and GSV come.
- `ACK-ACK` for the set-up frame, and where the `ACK` of the baud change comes.
- The boot ROM of the ESP32-S3 writes its log on GPIO43 at each reset, so the module receives some garbage. Check that
  the module ignores it.
- A first fix outdoors: the time to the first fix, and the values on the screen against a phone.
- The burst length at 115200 with the M2 sentences, for M5 (see [8.2](#82-gnss-during-sleep)).
- That the delivered variant has the farad capacitor (hot start).
- A settings save while the module streams gives no bad checksums (the flash write blocks the main task while the UART
  interrupt runs on the other executor).
- Vendor-saved UBX output with frames over 512 bytes gives no bad-checksum errors.
- With the set-up rejected at a vendor rate above 1 Hz, the satellite counts stay right.

Board results without a module (2026-12-14, flashed at commit `49ac5d5`, log read for 120 s): `boot ok` at 0.1 s,
`display ok` at 0.8 s, one `gnss: no data` at 4.6 s and no second one, `position --:--:--` at 2.9 s and 7.9 s, `alive`
every 10 s, and no `ERROR`, panic or restart. The user looked at the screen on the board the same day: it works as
expected.

## 3. Repository layout

```
ariadna/
├── Cargo.toml                workspace for host and wasm crates (stable Rust)
├── rust-toolchain.toml       stable, with the wasm32-unknown-unknown target
├── crates/
│   ├── core/                 no_std + alloc: GNSS data model, geo math, track and statistics,
│   │                         waypoints, GPX read and write, app state machine, settings
│   ├── map/                  no_std + alloc: PMTiles reader, PNG tile decoder,
│   │                         vector tile format and rasterizer, styles
│   └── ui/                   no_std + alloc: screens and widgets on embedded-graphics
├── firmware/                 separate workspace (esp toolchain), esp-hal + Embassy
│   ├── Cargo.toml
│   ├── rust-toolchain.toml   channel = "esp"
│   ├── .cargo/config.toml    target xtensa-esp32s3-none-elf, build-std
│   └── src/board/            T-Display S3 Pro drivers: ST7796, SY6970, buttons, SD card, GNSS link
├── tools/mapgen/             host CLI: OpenStreetMap data to map files
├── wokwi/
│   ├── chips/st7796/         custom chip: display
│   ├── chips/gnss/           custom chip: GNSS module
│   ├── chips/sy6970/         custom chip: charger
│   ├── diagram.json
│   ├── wokwi.toml
│   ├── scenarios/            wokwi-cli scenario files
│   └── sdcard/               files for the simulated microSD card
├── docs/
│   ├── specs/                design documents (this file)
│   └── plans/                one implementation plan for each milestone
├── devbox.json, justfile, treefmt.toml, rustfmt.toml, AGENTS.md
└── .github/workflows/ci.yaml
```

Rules:

- The repo has two Cargo workspaces. The root workspace uses stable Rust for `crates/*`, `tools/*` and `wokwi/chips/*`.
  The `firmware/` workspace uses the Xtensa `esp` toolchain and `build-std`. Each workspace has its own `Cargo.lock`.
- Dependencies point down only: `firmware` → `ui` → `map` → `core`. `core` has no graphics and no hardware
  dependencies. Only `firmware` touches hardware.
- `firmware` uses `core`, `map` and `ui` through path dependencies.
- The same firmware binary runs on the board and in Wokwi. The Wokwi diagram connects the custom chips to the same
  GPIO numbers as the board. A `wokwi` Cargo feature exists only if a real difference appears.
- The code that needs a piece of hardware defines a small trait for it (for example a clock or a block device).
  Tests use hand-written fakes. `mockall` is for cases where a fake is hard to write.

## 4. Technology

Starting versions, as of 2026-12-12. Milestone M0 checks them and pins them.

| Purpose          | Choice                                                                                                                                         |
| ---------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| HAL              | `esp-hal` 1.3, pinned with `~1.3`, feature `unstable` (DMA, PSRAM, sleep)                                                                      |
| Async runtime    | Embassy (`embassy-executor` 0.10, `embassy-time` 0.5, `embassy-sync`), `esp-rtos` 0.5                                                          |
| Heap             | `esp-alloc` 0.12, with PSRAM added as heap                                                                                                     |
| Logging          | `log` + `esp-log`. Not `defmt`, because Wokwi shows `defmt` output raw                                                                         |
| Panic            | `esp-backtrace`, then restart                                                                                                                  |
| Display driver   | Our own async ST7796 driver in `firmware/src/board/` (decided in M1, see the M1 design), SPI at 80 MHz                                         |
| Graphics         | `embedded-graphics` 0.8, `u8g2-fonts` 0.9                                                                                                      |
| SD card          | `embedded-sdmmc` 0.10 (FAT16 and FAT32, blocking)                                                                                              |
| Settings storage | `sequential-storage` 8.0.2 on the `nvs` partition (0x9000, 24576 bytes), through `embassy-embedded-hal` 0.6.0 and `esp-bootloader-esp-idf` 0.7 |
| NMEA             | `nmea` 0.8 with default features off                                                                                                           |
| UBX              | All frames built by hand in `core` (decided in M2, see the M2 design). No `ublox` crate                                                        |
| PNG              | `minipng` (no_std, decodes into a caller buffer)                                                                                               |
| Errors           | an error enum for each crate. No `anyhow` in `no_std` crates                                                                                   |
| Toolchain        | `espup` 0.19 (Xtensa Rust 1.100), `espflash` 4.7, `probe-rs-tools` 0.32                                                                        |
| Wokwi chips      | Rust to `wasm32-unknown-unknown` on `wokwi_chip_ll` 0.2, with a thin safe wrapper in the repo                                                  |

Reasons for `esp-hal` and Embassy instead of `esp-idf` with `std`: automatic light sleep with CPU power-down,
Espressif funds `esp-hal`, no ESP-IDF C build, and async tasks fit an event-driven device. Reasons for an own UI
instead of Slint: the map is most of the screen and is custom drawing anyway, Slint for embedded is GPLv3 or paid,
and the own UI renders to PNG on the host for tests.

## 5. Firmware runtime

### 5.1 Functional core

All decisions are in one state machine in `core`:

```rust
impl App {
    pub fn handle(&mut self, event: Event, now: Instant) -> Effects;
}
```

`App` does no input or output. `Event` covers GNSS updates, button edges, battery readings, timer ticks, results of
storage requests and faults. `Effects` covers rendering, storage requests (append track points, load a route, save
waypoints and settings), GNSS commands (power profile, rate) and power-level changes. M2 adds the first two:
`Event::Gnss` and `Event::Tick` in, `Effects { render }` out. M3a adds `Event::Button(ButtonEdge)` in and
`Effects { render, screen, save_settings, press }` out: `screen` turns the display and backlight on or off,
`save_settings` asks the main loop to store the settings, and `press` reports the decoded short or long press for the
log. M3b adds `Event::Battery(BatteryReading)` and `Event::Fault(Fault::Battery)` in, and the field `Snapshot.battery`,
which the status bar and the About page read. `App::deadline()` returns when the next button, timeout or save event is due, so the main loop wakes for it. The
rest comes from later plans.

### 5.2 Tasks

```
 higher-priority executor (preempts)         main task (owns state + SPI bus)
┌───────────────────────┐                 ┌──────────────────────────────────┐
│ gnss    GNSS link     │──Fix/Sats──┐    │ App (core)     handle(event)     │
│ buttons GPIO 0/12/16  │──Press─────┼──▶ │   │ effects                      │
│ battery I2C SY6970    │──Battery───┤    │   ├─▶ render: ui → framebuffer   │
│ ticker  1 s timer     │──Tick──────┘    │   │      (PSRAM) → DMA → ST7796  │
└───────────▲───────────┘   Channel<Event>│   ├─▶ storage: SD (track, maps)  │
            │                             │   └─▶ power: backlight, sleep    │
            └────── GnssCommand ──────────┴──────────────────────────────────┘
```

- Producer tasks own one peripheral each and send `Event`s to one channel. They run on an interrupt executor with a
  higher priority than the main task. Blocking SD reads and long renders in the main task never make the firmware lose
  GNSS data.
- The button task records the time of each GPIO edge only. Debounce and short or long press detection are pure code in
  `core`.
- M3a has one channel for each producer, not one shared channel: GNSS updates (8 slots) and button edges (128 slots).
  The main loop waits with one `select` on the GNSS channel, the edge channel, the 1 s ticker and the deadline timer.
  The edge channel comes before the ticker and the deadline timer, so the edges of a bounce are applied before the
  tick. The `App` reads a button edge at the edge's own time. The button task waits on the pin levels, not on edges
  (esp-hal clears the interrupt status when it arms an edge wait, so an edge between a read and the re-arm would be
  lost). When the channel is full, it keeps the last level and time of the button and sends them when there is room, so
  no release is lost. It logs `buttons: channel full, edges merged`.
- The battery task (M3b) owns I2C0 after the set-up, which `main` does first. It is async and runs on the high
  executor. It reads the charger every 30 s, the first time at its start, and checks REG02 bit 6, REG04 and REG07 at
  each reading. Its `Signal` keeps only the latest event, a reading or the battery fault, because only the newest state
  matters. The main loop waits with one `select` over five: GNSS updates, button edges, the battery signal, the 1 s
  ticker and the deadline timer. The battery signal comes after the edges and before the ticker.
- The main task owns the `App`, the framebuffer and the SPI bus. The display and the SD card share SPI2. Only the main
  task uses the bus, so it needs no lock.
- The second CPU core is not used in v1.

### 5.3 Memory

| Item                                                      | Place | Size           |
| --------------------------------------------------------- | ----- | -------------- |
| Framebuffer, 222 × 480 × 2 bytes                          | PSRAM | 213 KB         |
| Decoded tile cache, about 12 tiles of 256 × 256 × 2 bytes | PSRAM | about 1.5 MB   |
| Track for drawing, 12 h at 1 Hz, about 43,000 points      | PSRAM | less than 1 MB |

The GPX file on the SD card is the real record of the track. The track in memory is only for drawing.

### 5.4 GNSS

- The board code has one GNSS link: UART1 on GPIO43 and GPIO44, for the GEP-M10 (see [2.2](#22-gnss-module)).
- A protocol module in `core` parses the stream (NMEA, and UBX for a u-blox module) into one `GnssUpdate` type:
  position, altitude, speed, course, accuracy, satellites, fix type and UTC time. It uses the sentences RMC, GGA, GSA,
  GSV and GST. The accuracy comes from GST (the root of the squared latitude and longitude deviations). VTG and GLL are
  switched off.
- The driver maps a general power profile to the commands of the module: `Full`, `Cyclic(period)` and
  `OnOff(period)`. A module without documented power commands supports `Full` only.
- At start, the driver sets the output to the sentences that `core` needs and, for a UART link, sets 115200 baud. It
  first looks for the baud rate of the module (115200, 38400, 9600, in this order), then switches to 115200 and sets
  NMEA 4.11 (`CFG-NMEA-PROTVER` value 42). Each configuration step is idempotent, so a restart of the firmware is
  safe.
- The GNSS task logs at error level only for a real fault, so a Wokwi run fails on it:
  `gnss: bad checksum while streaming (N)` (lost bytes), `gnss: UART receive error: …`, `gnss: UART at N baud: …`
  (the UART cannot run at the rate) and `gnss: UART send failed: …`. Its other lines are in the M2 plan.

### 5.5 Errors

- A driver fault (no SD card, no GNSS data, an I2C error) becomes `Event::Fault`. The status bar shows an icon and the
  device continues.
- A panic logs to the serial port and restarts the device. The watchdog timer restarts a device that stops.
- Track points go to the SD card every few points, so a restart loses a few seconds of track at most.

## 6. Maps

### 6.1 Files on the microSD card

```
/maps/<region>.raster.pmtiles   PNG tiles, 256 × 256, 8-bit palette, zoom 8 to 16
/maps/<region>.vector.pmtiles   Ariadna vector tiles, zoom 6 to 15, styles in the metadata
/tracks/YYYY-MM-DD-HHMM.gpx     recorded tracks
/routes/*.gpx                   routes and tracks to follow
/waypoints.gpx                  saved waypoints
```

- PMTiles v3, with directory compression "none". The device keeps the root directory in RAM and reads leaf
  directories when it needs them.
- The card is FAT32 (FAT16 in Wokwi). `embedded-sdmmc` does not read exFAT.
- At start, the device reads the header of each file in `/maps/`. It selects the file that covers the position and
  has the map type from the settings.

### 6.2 Projection

- Web Mercator, with latitude limited to ±85.0511°.
- Each fix is projected once in f64 to a u32 world coordinate (2³² units around the world, about 1 cm).
- Tile x at zoom z is `wx >> (32 - z)`. The pixel in the tile is `(wx >> (24 - z)) & 255`. The same applies to y.
- The ESP32-S3 has a single-precision FPU only. f32 is not accurate enough for world coordinates at zoom 16 and
  higher, so f32 is used only for small relative values.

### 6.3 Raster rendering on the device (M4)

- The tile cache keeps about 12 decoded tiles in RGB565 in PSRAM, with least-recently-used replacement.
- `minipng` decodes a tile. A 256-entry table converts the palette to RGB565.
- The map screen copies the visible parts of the tiles around the position into the framebuffer. North-up needs at
  most 2 × 3 tiles.
- Zoom steps one level. Zoom 17 shows the tiles of zoom 16 at double size.
- A missing tile shows a plain background. With no map for the position, the screen shows a grid with the track and
  the route.

### 6.4 Vector tiles and the shared rasterizer

- The Ariadna vector tile is stored in PMTiles with tile type "other". The tile uses a local 4096 × 4096 grid.
  Coordinates are delta-encoded, zigzag and varint. Polygons have a ring-end table for holes.
- Each feature has a geometry type (point, line, polygon), a style ID, a minimum zoom and a draw layer. The features of
  a tile are sorted by draw layer.
- The styles (color, width, casing for each style ID and zoom) are in the PMTiles JSON metadata. A style change does
  not need new geometry.
- The rasterizer in `map` fills polygons with a scanline fill and draws thick lines. Antialiasing is a flag: on for
  `mapgen`, off on the device until measurements show it is affordable.
- The exact byte layout comes from the M4 plan, with tests in `map`.

### 6.5 mapgen

`mapgen` is a host CLI in `tools/mapgen`:

1. It reads OpenStreetMap vector tiles for a bounding box from a Protomaps daily build (ODbL). It extracts the
   region with the `pmtiles` crate or the `pmtiles` CLI.
2. It converts the MVT features to Ariadna vector tiles: it maps classes to style IDs, simplifies the geometry for
   each zoom and sorts the layers.
3. It renders the raster tiles with the shared rasterizer, with labels, and reduces them to an 8-bit palette PNG.
4. It writes both PMTiles files.

Every map shows "© OpenStreetMap contributors": on the About screen, and in small text on the map screen.

## 7. Screens and input

### 7.1 Screens

A status bar is on top of every screen: battery level or charging state, GNSS fix state and satellite count (`NO GNSS`
when the module is silent), a dot while recording, and the clock. Its look is in the M1 design, section 4.5.

| Screen   | Contents                                                                                                                                                                                                                            |
| -------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Map      | The map, centered on the position. Track, route, waypoints, position arrow, accuracy circle, scale bar, zoom level. During navigation to a waypoint: the distance and an arrow to it.                                               |
| Position | Coordinates (decimal degrees, DMS or UTM), altitude, accuracy, satellites in use and in view, fix type, time, speed, course.                                                                                                        |
| Trip     | Distance, moving time, total time, average and maximum speed, ascent, descent, altitude, recording state.                                                                                                                           |
| Navigate | Waypoints sorted by distance, with distance and direction. Select one to navigate to it. Load a GPX route from `/routes/`.                                                                                                          |
| Settings | Map type, coordinate format, units, time offset, track interval, GNSS rate in power save, brightness, screen timeout, auto-record, power log, About. After M3a: coordinates, units, time offset, brightness, screen timeout, About. |

The Settings screen is a list. Long Up on a row opens a value menu (on the last row, About). The value menu opens with
the highlight on the saved value. A short Mode press picks the value and closes the menu. After M3a the settings are:

| Setting        | Values                                                 | Default   | Stored under key (value)          |
| -------------- | ------------------------------------------------------ | --------- | --------------------------------- |
| Coordinates    | Decimal, DMS, UTM                                      | Decimal   | 1 (`u8`: 0, 1, 2)                 |
| Units          | Metric, Imperial                                       | Metric    | 2 (`u8`: 0, 1)                    |
| Time offset    | UTC-12:00 to UTC+14:00 in 15-minute steps (105 values) | UTC+00:00 | 3 (`i16` minutes, multiple of 15) |
| Brightness     | 1 to 16                                                | 16        | 4 (`u8`)                          |
| Screen timeout | Never, 30 s, 1 min, 2 min, 5 min, 10 min               | 2 min     | 5 (`u16` seconds, 0 for never)    |

Each setting is stored under its own key in the `nvs` partition. A change is saved on the next GNSS update or 2 s after
the first unsaved change, whichever comes first, and only keys whose stored value differs are written. The time offset
replaces a time zone (decided 2026-12-14): the user sets it by hand, with no summer-time rule. The brightness previews
on the backlight while the user moves in its menu.

The `nvs` partition is never written by `espflash flash`, so the settings survive a re-flash. Data that
`sequential-storage` reports as unreadable is erased once (`settings: unreadable, erased`). A partition that holds none
of keys 1 to 5 is erased once with the same warning only when some sector starts with an ESP-IDF NVS page header (a used
page state, version 1 or 2, reserved bytes all 0xFF): the board came with factory ESP-IDF NVS data, which
`sequential-storage` reads as an empty map. Other data without our keys stays, since it can be the map of a later
firmware with only newer keys: the settings are the defaults, and saves add our keys to that map. Other load errors log
`settings: no storage: ...` and the settings stay in RAM. At start the firmware runs the logger, the charger set-up, the
heap and `boot ok`, the settings load, the display test and `display ok`, sets the backlight to the saved brightness,
then starts the GNSS and button tasks and the `App`.

Board check on 2026-12-15, with the user: the short and long presses, the wake press, the Mode cycle, every setting,
the brightness preview, About, screen off after the 2 min default and after 30 s, and settings surviving RESET, a power
cycle and a re-flash all passed. The board ran 2 h idle without a restart.

### 7.2 Buttons

| Button        | Short press                      | Long press (about 1 s)          |
| ------------- | -------------------------------- | ------------------------------- |
| Mode (GPIO0)  | Next screen                      | Screen off (power save)         |
| Up (GPIO12)   | Zoom in, or move up in a list    | Open the menu of the screen     |
| Down (GPIO16) | Zoom out, or move down in a list | Mark a waypoint at the position |

Mode is on the left, Up and Down on the right, one above the other (decided 2026-12-14). The long press fires at 1 s
while the button is still held. The debounce is 20 ms. The M3a rules (M3 design 4.4):

- Mode short goes through Map, Position, Trip, Navigate, Settings, and back to Map. The device starts on Map.
- On Map, Position, Trip and Navigate, Up and Down do nothing yet. Zoom comes in M4, the menus in M6 and M7, the
  waypoint in M7.
- On Settings, Up and Down move the highlight (no wrap). Long Up opens the value menu, or About on the last row. Long
  Up does nothing on the other screens.
- In a value menu, Up and Down move, short Mode picks, and long Mode closes without a change (the brightness goes back
  to the saved level). About closes on any Mode press.
- When the screen is off, any button turns it on. That press does nothing else, also when held long. Turning the screen
  off closes a menu without a change.
- The screen timeout counts from the later of the start and the last button edge. A held button keeps the screen on.
  GNSS updates do not.
- One table in the board code maps the GPIO pins to the roles. The order was checked on the real board on 2026-12-15.
- GPIO0 is a strapping pin. Pressed at power-on, it starts download mode. After the start it is a normal input.

### 7.3 Track recording

- Recording starts automatically at the first fix. The "auto-record" setting turns this off.
- The Trip menu has Start, Stop and New track.
- Points go to RAM and to the open GPX file. The file is valid GPX after each flush.

### 7.4 Rendering and tests

- `ui` has a small widget set: status bar, text with u8g2 fonts, list menu, large number fields, direction arrow.
- Each screen draws from a plain snapshot of the `App` state into any `embedded-graphics` `DrawTarget`.
- Snapshot tests draw each screen to a PNG on the host and compare it with a reference image in the repo.
  `just ui::bless` updates the reference images.
- The firmware logs `frame N ms` every 10 renders. From M2 it times the draw of the screen plus the flush. The 22 ms
  in 2.1 is the flush alone.

## 8. Power

### 8.1 Power levels

| Level         | Screen                                                   | GNSS                              | Track                                      | Entered by                                |
| ------------- | -------------------------------------------------------- | --------------------------------- | ------------------------------------------ | ----------------------------------------- |
| Active        | On                                                       | Full, 1 Hz                        | Records                                    | Any button                                |
| Screen off    | Backlight off, ST7796 SLPIN, SPI clock off, no rendering | Setting: 1 Hz or one fix each 5 s | Records, written to SD about once a minute | Long press of Mode, or the screen timeout |
| Battery empty | "Battery empty" screen                                   | Off                               | GPX file closed                            | VBAT below a limit (default 3.4 V)        |

- After "battery empty", the device goes into deep sleep. A button wakes it.
- At all levels, `esp-rtos` puts the chip into automatic light sleep with CPU power-down when no task has work.
  Rendering, DMA and SD writes hold a wake lock.
- At start, the firmware puts the touch controller into sleep mode and turns off the light sensor.

### 8.2 GNSS during sleep

- The GEP-M10 uses a UART link, so the UART rule below applies. (An I2C module would keep its output in a buffer,
  and the ESP32 would read it on a timer.)
- UART link: the ESP32-S3 loses the first bytes when UART data wakes it from light sleep. The firmware learns the time
  of the burst that the module sends each second. It wakes about 50 ms before the burst and holds a wake lock until
  the burst ends. With only RMC and GGA at 115200 baud, a burst takes about 15 ms. M2 also sets GSA, GSV and GST, so
  its burst is longer: the `gnss` chip sends 632 bytes (11 sentences), about 55 ms at 115200 baud, and 675 bytes
  (about 59 ms) before the set-up, with VTG and GLL on. The times are the bytes at 10 bits each, counted from the
  chip model. M5 revisits the wake time and measures the real burst.
- These figures come from the chip's fixed sky of 14 satellites. A real sky is larger: the MAX-M10S capture in
  `crates/core/tests/data/` (its output as captured: RMC, VTG, GGA, GSA, GSV, GLL and ZDA, about 25 satellites in
  view) has 37,635 bytes in 32 s, about 1,180 bytes (1.18 KB) each second, so about 100 ms for each burst at 115200
  baud. With the M2 sentences (no VTG, GLL or ZDA, plus GST) it is still about 1.1 KB and 96 ms. M5 starts from about
  100 ms, not 55 ms.

### 8.3 Battery

- VBAT comes from SY6970 REG0E. `core` converts the voltage to a percentage with a lithium-ion curve and smooths it.
- The curve is the open-circuit voltage of a typical lithium-ion cell at 0 %, 10 %, ... 100 %: 3306, 3687, 3741, 3775,
  3793, 3821, 3884, 3945, 4008, 4086 and 4177 mV. The source is Analog Devices Application Note 4189, Table 1, as Zephyr
  uses it for `BATTERY_OCV_CURVE_LITHIUM_ION_POLYMER_DEFAULT` (Apache-2.0, read 2026-12-15). The code draws straight
  lines between the points and rounds down. At or below 3306 mV it gives 0 %, at or above 4177 mV 100 %.
- The table is for a cell at rest. The device reads under its own load, so the level shows a little low. M5 measures.
- Smoothing: the smoothed voltage starts at the first reading, and each new reading `x` moves it by a quarter of the
  difference (`smoothed += (x - smoothed) / 4`, whole numbers). The voltage that the level comes from follows it down at
  once and follows it up only when the smoothed value is more than 40 mV higher. So noise of 20 mV never raises the
  level.
- While VBUS is present, the status bar shows `CHG` instead of a percentage. A reading with USB power, a fault and the
  start reset both values, so the first reading without USB power shows at once.
- Before the first reading the status bar shows `--%` in white. After a charger fault it shows `--%` in red. At 20 % and
  below the percentage is red. About shows the last reading as `3.90 V` without USB power, and `USB, charging`,
  `USB, charged`, `USB, not charging` or `Charger fault`.
- The battery task reads every 30 s when active (M3b). The 5 min period with the screen off comes with M5.
- At start, the firmware sets the charge current to the LilyGO limit and starts the SY6970 ADC.

### 8.4 Measurement (M5)

- A "power log" setting writes timestamps, the power level and VBAT to the SD card, because USB serial stops in light
  sleep.
- The user measures each power level with a multimeter in series with the battery, or with an INA226 board.
- Estimates before measurement: about 10 to 20 mA with the screen off, mostly the GNSS module. About 120 mA or more
  with the screen on at full brightness. The stock 470 mAh cell then lasts about 25 to 45 h with the screen off.

## 9. Simulation and tooling

### 9.1 Wokwi

- `diagram.json` uses `board-esp32-s3-devkitc-1` with `flashSize: "16"`, `psramSize: "8"`, `psramType: "octal"` and
  `serialInterface: "USB_SERIAL_JTAG"`.
- The custom chips and parts connect to the GPIO numbers of the real board (table in 2.1).
- A `wokwi-microsd-card` part is on the shared SPI bus with CS 14. The `wokwi/sdcard/` folder becomes its contents
  (FAT16, at most 256 MB).
- Three `wokwi-pushbutton` parts on GPIO0 (Mode), GPIO12 (Up) and GPIO16 (Down), with keyboard keys. Their bounce stays on, and the scenarios `position` and `screens` pass with it.
- Custom chips in Rust:

| Chip     | Behavior                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| -------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `st7796` | SPI device with DC pin and a 222 × 480 framebuffer. It implements the commands that the firmware driver sends (SWRESET, SLPIN, SLPOUT, MADCTL, COLMOD, INVON, CASET, RASET with the offset, RAMWR, DISPON, DISPOFF). It also accepts LilyGO's vendor commands and ignores their data. It models inversion (colours inverted without INVON) and the BGR bit. The image dims when the backlight pin stays low for more than 3 ms.                                             |
| `gnss`   | Replays a GPX track that is built into the chip (the Morning Ride, heart rate removed) as NMEA over UART at a fixed 115200 baud, like a u-blox M10. It answers `CFG-VALSET` frames with `ACK-ACK` for the 14 keys that the firmware sets and with `ACK-NAK` (nothing applied) for any other key. Slider controls: `speed` (1 to 20 track seconds for each burst) and `signal` (0 silent, 1 no fix, 2 fix).                                                                  |
| `sy6970` | I2C device at 0x6A with the registers in 2.1 (21 registers, REG00 to REG14). The registers from REG0B are read only. Controls: `vbat` (slider, 3000 to 4400 mV in steps of 20, default 3900) and `usb` (0 or 1, default 0). The ADC registers REG0E, REG0F and REG11 read 0 until the firmware sets REG02 bit 6 or 7, like the real chip. The chip rounds to its steps, so 3900 mV reads back as 3904 mV (REG0E 80), which is 63 %. With `usb` at 1 it reports fast charge. |

- `set-control` in a scenario reaches the controls of custom chips (confirmed 2026-12-15 in M3b: `part-id: "charger"`, `name: "usb"`; the scenario `screens` sets `usb` to 1 first and waits for `battery: 3904 mV, usb yes, fast charge`).
- Touch cannot be simulated: Wokwi does not send pointer input to custom chips.
- Wokwi runs the CPU at about 8 MHz by default. Rendering is slow in the simulator. Host tests and the real board
  measure rendering speed.
- `wokwi-cli` runs scenarios headless (`wokwi/scenarios/*.yaml`): boot, wait for serial text, press buttons, take a
  screenshot of the `st7796` chip and compare it with a reference image. It needs `WOKWI_CLI_TOKEN`.

### 9.2 Development machines

- The main machine is a headless x86_64 Linux computer. It builds, tests, flashes the board over USB and reads the
  logs. It runs Wokwi through `wokwi-cli`.
- A Mac runs the Wokwi extension of VS Code for interactive simulation and GDB. It builds with the same devbox setup.
- The Wokwi extension works over VS Code Remote-SSH (checked in M0, 2026-12-13): VS Code on the Mac opens the repo on
  the Linux computer, builds there, and the simulator boots the firmware to `boot ok`. The login shell on the Linux
  computer is fish, so the Mac needs `"remote.SSH.remotePlatform": {"<host>": "linux"}`. Without it, Remote-SSH
  sends its bash setup script to fish and times out.
- `esp-log` ends each line with `\n` only, and the Wokwi terminal in VS Code then shows the lines as a staircase.
  `serialMonitor.convertEol` in `diagram.json` does not help there, so the firmware's log writer
  (`firmware/src/logging.rs`) sends `\r\n` instead.
- devbox works on both machines. The existing x86_64 Linux fixes for the prebuilt `espup` binaries stay.

### 9.3 Commands

| Command                                        | Action                                                                                         |
| ---------------------------------------------- | ---------------------------------------------------------------------------------------------- |
| `just init`                                    | Install stable Rust with the wasm32 target, the Xtensa toolchain with `espup`, and `wokwi-cli` |
| `just fmt`                                     | `treefmt`                                                                                      |
| `just check`                                   | Format check, `clippy` and `cargo deny` for both workspaces                                    |
| `just test`                                    | All host tests                                                                                 |
| `just ui::bless`                               | Update the reference images of the snapshot tests                                              |
| `just firmware::build`, `::flash`, `::monitor` | Build, flash and read the log of the firmware                                                  |
| `just wokwi::build`                            | Build the chips and the firmware for Wokwi                                                     |
| `just wokwi::run SCENARIO`                     | Run a scenario with `wokwi-cli`                                                                |
| `just mapgen ...`                              | Run `mapgen`                                                                                   |

### 9.4 CI

- On each push and pull request: format check, `just check`, `just test`, and a firmware build.
- CI does not run Wokwi. Every `wokwi-cli` run spends minutes of the Wokwi plan, on a development machine too. The
  free plan has 50 minutes in each rolling 30 days and 5 minutes for one run. The Wokwi checks run on the development
  machines only. If the minutes run short, the alternatives are tests on the real board and the Espressif fork of
  QEMU (decided 2026-12-13).

## 10. Testing

| Level                 | Contents                                                                                                                                 |
| --------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| `core` unit tests     | Geo math against known values, GPX write and read, protocol parsing with recorded module logs, track statistics, debounce, battery curve |
| `core` scenario tests | Event sequences into `App`, with the expected effects and state                                                                          |
| `map` tests           | PMTiles reader on small test files, PNG decode, vector encode and decode, rasterizer snapshots                                           |
| `ui` snapshot tests   | Each screen in typical and edge states (no fix, no map, low battery, long names)                                                         |
| `mapgen` tests        | A full run on a tiny test region                                                                                                         |
| Chip tests            | Unit tests with a mocked Wokwi API                                                                                                       |
| Firmware              | Build in CI. Wokwi scenarios on the development machines. Manual checks on the board for each milestone                                  |

## 11. Milestones

| #   | Name                      | Result                                                                                                                                                                                |
| --- | ------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| M0  | Foundation                | Old code removed. Workspaces, devbox for Linux and macOS, `just`, CI, new `AGENTS.md`. The firmware boots and logs on the board and in Wokwi. The Remote-SSH check for Wokwi is done. |
| M1  | Display                   | ST7796 driver with a PSRAM framebuffer and DMA, backlight control, the `st7796` chip, the status bar, the snapshot test setup.                                                        |
| M2  | GNSS                      | The module driver and protocol parser, the `gnss` chip, the Position screen.                                                                                                          |
| M3  | Buttons, screens, battery | Debounce, the `App` state machine with all five screens (placeholders where the data comes later), menus, settings storage, the SY6970 driver and chip, the battery level.            |
| M4  | Raster map                | `mapgen` v1 with the vector format and the shared rasterizer, the SD card on the shared bus, the PMTiles reader, the tile cache, the Map screen with zoom and overlays.               |
| M5  | Power save                | Power levels, automatic light sleep, GNSS power profiles, the power log, measurements, the battery-life target.                                                                       |
| M6  | Track and trip            | GPX recording, trip statistics, the track on the map.                                                                                                                                 |
| M7  | Navigate                  | Waypoints, GPX routes, navigation to a waypoint.                                                                                                                                      |
| M8  | Vector maps on the device | The rasterizer on the device and the map type setting.                                                                                                                                |

After M6, the device is ready for a real hike. Later work: vector labels, contour lines, touch, compass, map download
over Wi-Fi.

## 12. Open decisions

| Decision             | Needed before | Notes                                                                                           |
| -------------------- | ------------- | ----------------------------------------------------------------------------------------------- |
| Display driver crate | M1            | Decided 2026-12-13: our own driver. See `docs/specs/2026-12-13-m1-display-design.md` section 3. |
| Battery-life target  | End of M5     | From the measurements.                                                                          |

## 13. Conventions

The new `AGENTS.md` (written in M0) describes these conventions:

- One derive attribute on each line. The existing `rustfmt.toml` stays.
- Unit tests in the same file (`#[cfg(test)] mod tests`). Integration and snapshot tests in `tests/`.
- Hardware traits live in the crate that uses them. Fakes for tests live next to the tests.
- No `unwrap` or `expect` in firmware code after the start-up phase. Start-up code uses `expect` with a message.
- Each crate has its own error enum.
