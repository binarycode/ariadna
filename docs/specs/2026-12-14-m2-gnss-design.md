# M2 GNSS design

Status: approved 2026-12-14. Date: 2026-12-14. Branch: `feature/v2`.

This document is the design for milestone M2 of the [Ariadna v1 design](2026-12-12-ariadna-v1-design.md) (called "the
main spec" below). The main spec gives M2 one line: "The module driver and protocol parser, the `gnss` chip, the
Position screen." This document says how. The implementation plan comes next, in `docs/plans/`.

## 1. Intent

M2 brings the position from the GNSS module to the screen. Every later milestone needs it: M4 centres the map on it, M5
changes the power profile of the module, M6 records it, M7 navigates from it.

The GEP-M10 module is not here yet (2026-12-14). So M2 is proved on the host and in Wokwi. The firmware also runs on
the real board without a module and must cope with that. The checks that need the module go on a pending list in the
main spec and run when it arrives.

M2 also starts the functional core of main spec 5.1: a first `App` with the events and effects that GNSS needs. M3
adds buttons, the battery, the other screens and the menus to the same `App`.

## 2. Goals, non-goals, anti-goals

Goals:

- A protocol module in `core`: a splitter for the mixed NMEA and UBX byte stream, an NMEA parser that merges the
  sentences of one second into one `GnssUpdate`, a `CFG-VALSET` encoder and an `ACK-ACK`/`ACK-NAK` decoder.
- The link set-up in `core`: find the baud rate of the module, switch it to 115200, set the sentences, watch for
  silence. Pure code, tested on the host with a fake module.
- A first `App` in `core`: GNSS updates and a 1 s tick in, a render request out. It notices when the module goes
  silent.
- The firmware: UART1 on GPIO43 and GPIO44, a GNSS task on a higher-priority executor, a channel of events, and a main
  task that owns the `App`, the framebuffer and the display.
- The Position screen in `ui` (layout A, section 4.9), with snapshot tests. The status bar shows the real fix,
  satellites and UTC clock.
- The `gnss` custom chip for Wokwi. It replays the Morning Ride track as NMEA and answers `CFG-VALSET`.
- A Wokwi scenario that compares a screenshot of the Position screen with the same reference image as the host test.
- The two items held over from M1 (section 4.14).

Non-goals (each comes later):

- Power profiles of the module (`Cyclic`, `OnOff`), light sleep, the burst timing of main spec 8.2 (M5).
- Buttons, screen changes, menus, settings, the battery reading (M3). The battery shows `--%` in M2.
- Time zones (M3, with the Settings screen). The clock shows UTC in M2.
- Coordinate formats other than decimal degrees, and units other than metric (M3, with their settings).
- A sky plot of the satellites (the user chose layout A, 2026-12-14).
- Board checks that need the module (section 4.12 lists them).

Anti-goals. M2 fails if any of these happen, even if the screen shows a position:

- A `wokwi` Cargo feature, or any code path that runs only in the simulator. The chip runs at a fixed baud rate, but
  the firmware does not know that.
- Reference images that differ between the host test and the Wokwi screenshot.
- Lost GNSS bytes while the main task draws or sends a frame. Before the module arrives only Wokwi can show this,
  and only weakly (4.11). The real proof is a pending board check (4.12).
- A firmware that panics, stops or blocks the screen when the module is missing, silent or sends garbage.

## 3. Approaches

### 3.1 How fixes reach the screen

| Approach                                      | For                                                                                                       | Against                                                         |
| --------------------------------------------- | --------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------- |
| **A small version of main spec 5.1** (chosen) | `App::handle(event, now) -> Effects` from the start. M3 adds events and screens to it, nothing is rebuilt | More code in M2: event and effect types, a channel, a main loop |
| A shared latest fix                           | The GNSS task stores the last fix, the main loop redraws it each second. Less code now                    | M3 replaces the loop with the `App` anyway                      |

The user chose the first approach on 2026-12-14. Both approaches need the GNSS task on a higher-priority executor: the
UART receive FIFO holds 128 bytes, which fill in about 11 ms at 115200 baud, and drawing a screen takes longer.

### 3.2 UBX frames

| Approach                                      | For                                                                                                                                                          | Against                                                                                      |
| --------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------- |
| **All frames built by hand** (chosen)         | One small `CFG-VALSET` encoder and an `ACK` decoder in `core`. Tests compare with bytes from the u-blox manual. M5 adds the power keys with the same encoder | We own the key IDs and the frame layout                                                      |
| `ublox` 0.10, plus hand-built `CFG-PM` frames | The crate has typed keys for the message output and the UART                                                                                                 | Two ways to build frames, a large dependency, and M10 support is unconfirmed (GNSS research) |

The user chose to build all frames by hand on 2026-12-14. This changes the UBX row of main spec section 4.

### 3.3 NMEA

The main spec already chose the `nmea` crate. M2 keeps it, with the default features off and the `GNSS` feature on.
It parses one sentence at a time (`parse_str` or `parse_bytes`). `core` merges the sentences itself, because the
merging `Nmea` struct of the crate ignores GST, and GST is the only sentence with the accuracy in metres.

## 4. Design

### 4.1 Parts and files

| Part                         | Place                                                                                       | Notes                                                 |
| ---------------------------- | ------------------------------------------------------------------------------------------- | ----------------------------------------------------- |
| GNSS data model and protocol | `crates/core/src/gnss/` (`update.rs`, `stream.rs`, `nmea.rs`, `ubx.rs`, `link.rs`)          | `no_std`. Unit tests in each file                     |
| `App`, events, effects       | `crates/core/src/app.rs`                                                                    | Scenario tests in `crates/core/tests/`                |
| Recorded module output       | `crates/core/tests/data/`                                                                   | NMEA and UBX samples for the parser tests             |
| Position screen              | `crates/ui/src/position.rs`                                                                 | `ui` now depends on `ariadna-core`                    |
| Snapshot cases               | `crates/ui/tests/snapshots.rs`, references in `crates/ui/tests/snapshots/`                  |                                                       |
| UART link                    | `firmware/src/board/gnss.rs`                                                                | Moves bytes and sets the baud rate. No protocol logic |
| Tasks, executors, main loop  | `firmware/src/main.rs` (split into modules where it helps)                                  |                                                       |
| Chip API additions           | `wokwi/chips/api/`                                                                          | UART and attributes                                   |
| `gnss` chip                  | `wokwi/chips/gnss/` (crate `ariadna-chip-gnss`)                                             | `cdylib` + `rlib`, model tested on the host           |
| Track of the chip            | `wokwi/chips/gnss/morning-ride.gpx`                                                         | The user's ride, heart rate removed (section 4.10)    |
| Wokwi project                | `wokwi/diagram.json`, `wokwi/wokwi.toml`, `wokwi/mod.just`, `wokwi/scenarios/position.yaml` |                                                       |

Dependencies keep pointing down: `firmware` → `ui` → `core`. The chip crate may use `ariadna-core` as a
dev-dependency for round-trip tests (section 4.11), never as a normal dependency.

### 4.2 The GNSS data model

`core::gnss::GnssUpdate` is the result of one second of module output:

| Field                | Type and unit                                      | Source                                             |
| -------------------- | -------------------------------------------------- | -------------------------------------------------- |
| `time`               | UTC date (if known) and time of day, to the second | RMC (date and time), GGA (time)                    |
| `fix`                | `NoFix`, `TwoD`, `ThreeD`                          | GSA navigation mode. Without GSA: GGA quality      |
| `position`           | latitude and longitude in degrees, `f64`           | RMC or GGA, only with a fix                        |
| `altitude_m`         | metres above mean sea level, `f32`                 | GGA                                                |
| `speed_mps`          | metres per second, `f32`                           | RMC (knots × 0.514444)                             |
| `course_deg`         | degrees from true north, `f32`                     | RMC                                                |
| `accuracy_m`         | horizontal error in metres, 1 sigma, `f32`         | GST: √(σlat² + σlon²)                              |
| `satellites_used`    | count                                              | GGA, or the sum of the GSA lists if that is larger |
| `satellites_in_view` | count                                              | GSV: the sum over the talkers (GP, GL, GA, GB, GQ) |

NMEA 4.11 sends one GSV group for each talker and signal ID, so a talker can send several groups. Its count is the
largest of its groups, and `satellites_in_view` sums these counts over the talkers.

Each field except `fix` is an `Option`: a module without a fix still sends the time and the satellites in view.
`core` has its own small date and time types. It does not expose the `chrono` types of the `nmea` crate.

### 4.3 The byte stream

The module sends NMEA and UBX on the same UART, and the firmware reads it in pieces of any size. `core::gnss::stream`
splits the bytes into items:

- An NMEA sentence: from `$` to `\r\n`, at most 120 bytes, with a valid checksum.
- A UBX frame: `B5 62`, class, ID, a little-endian length of at most 512 bytes, the payload and a valid Fletcher
  checksum.
- Anything else is skipped. The splitter counts bad checksums and skipped bytes, and the firmware logs the counts
  when they change, at most every 10 s.
- Added 2026-12-14 (final review): a UBX frame with a length of 513 to 4096 bytes is skipped whole (header, payload
  and checksum count as skipped bytes), so the binary payload of a vendor message such as NAV-SAT makes no false
  sentences. A larger length skips only its header.

The splitter holds its own small buffer, so an item may span several reads.

### 4.4 NMEA to `GnssUpdate`

- The merger takes the sentences of one second. A second is the set of sentences with the same UTC time. Sentences
  without a time (GSA, GSV) belong to the second that is open.
- The update of a second goes out when a sentence with a new time arrives, or when the firmware reports the end of a
  burst (no byte for 50 ms), whichever comes first. So the update leaves about 50 ms after the burst, not one second
  later.
- Talker IDs are not checked (`GN`, `GP`, `GL`, `GA`, `GB`, `GQ` all count). NMEA 4.11 sends one GSA for each system;
  the merger takes the mode of the first and sums the satellite lists.
- A sentence that the `nmea` crate rejects, or that M2 does not use, is counted and skipped.

### 4.5 UBX frames

- `CFG-VALSET` (class `06`, ID `8A`): version 0, layer RAM (`0x01`), two reserved bytes, then the key and value pairs.
  The encoder takes a list of `(key, value)` and knows the value size from the size bits of the key ID.
- `ACK-ACK` (`05 01`) and `ACK-NAK` (`05 00`) carry the class and ID of the frame that they answer.
- The configuration goes to RAM only, never to the flash of the module. The firmware sets it again at each start, so
  the flash does not wear.
- The set-up frame sets every module setting that the firmware depends on: the rate (1 Hz), the NMEA version, the
  protocols and the sentences. A drone module may come with other values in its flash (5 or 10 Hz is common), and the
  merger, the 50 ms end of burst and the channel size all assume 1 Hz (builder check, my call). Other outputs that a
  vendor saved (extra NMEA sentences, UBX messages) stay on; the splitter and the merger skip them.
- A real M10 rejects the whole `CFG-VALSET` if one key is unknown. So the key list below is final for M2: `core`, the
  chip's own copy and the encoder test frames all use it from the first task.

Keys that M2 sets. The IDs, types and values were checked against the u-blox M10 SPG 5.10 interface description
(UBX-21035062, R03) on 2026-12-14. In it, `41` means NMEA 4.10 and `42` means NMEA 4.11. The document has no example
`CFG-VALSET` bytes, so the tests use frames computed by hand from its layout.

| Key                            | ID           | Value          |
| ------------------------------ | ------------ | -------------- |
| `CFG-UART1-BAUDRATE`           | `0x40520001` | 115200         |
| `CFG-RATE-MEAS`                | `0x30210001` | 1000 (ms)      |
| `CFG-RATE-NAV`                 | `0x30210002` | 1              |
| `CFG-NMEA-PROTVER`             | `0x20930001` | 42 (NMEA 4.11) |
| `CFG-UART1INPROT-UBX`          | `0x10730001` | 1              |
| `CFG-UART1OUTPROT-UBX`         | `0x10740001` | 1              |
| `CFG-UART1OUTPROT-NMEA`        | `0x10740002` | 1              |
| `CFG-MSGOUT-NMEA_ID_RMC_UART1` | `0x209100ac` | 1              |
| `CFG-MSGOUT-NMEA_ID_GGA_UART1` | `0x209100bb` | 1              |
| `CFG-MSGOUT-NMEA_ID_GSA_UART1` | `0x209100c0` | 1              |
| `CFG-MSGOUT-NMEA_ID_GSV_UART1` | `0x209100c5` | 1              |
| `CFG-MSGOUT-NMEA_ID_GST_UART1` | `0x209100d4` | 1              |
| `CFG-MSGOUT-NMEA_ID_VTG_UART1` | `0x209100b1` | 0              |
| `CFG-MSGOUT-NMEA_ID_GLL_UART1` | `0x209100ca` | 0              |

The u-blox defaults are 38400 baud, NMEA 4.11, 1 Hz, and the output RMC, VTG, GGA, GSA, GSV and GLL. M2 turns VTG
and GLL off and GST on. GSV is the
longest part of the burst; M5 can send it less often when power matters.

### 4.6 The link set-up

The set-up is pure code in `core::gnss::link`. The firmware only moves bytes, sets the baud rate of the UART and keeps
time. The tests use a fake module that answers like a u-blox receiver at a given baud rate.

1. **Find the baud rate.** Try 115200, 38400 and 9600, in this order. At each rate, listen for up to 1.5 s. One valid
   NMEA sentence or UBX frame decides it. 115200 comes first because a module that this firmware has already set up
   (a firmware restart without a power loss) answers there. 38400 is the u-blox factory default. GEPRC may ship
   another rate; the pending board check finds out.
2. **Switch to 115200** if the rate is another one: send `CFG-VALSET` with `CFG-UART1-BAUDRATE`, wait until the frame
   has left the UART, wait 100 ms more, set the UART to 115200 and listen again as in step 1. The `ACK` of this frame
   may come at either rate, so the set-up does not wait for it. No valid data at 115200 means back to step 1.
3. **Set the output.** Send one `CFG-VALSET` with the other keys of 4.5 and wait up to 1 s for the `ACK`. `ACK-ACK`:
   log `gnss: configured`. `ACK-NAK`: log a warning and go on, because the data still flows. No answer: try again, up
   to 3 times, then go on with a warning.
4. **Stream.** Feed the bytes to the splitter and the merger, and send each `GnssUpdate` to the main task.
5. **Silence.** No valid item for 10 s while streaming means the module may have restarted at its default rate: log
   `gnss: silent` and go back to step 1.

No valid data at any rate in step 1: log `gnss: no data` once, wait 5 s, and try again, without end. The log repeats
only when the state changes.

Each step is idempotent, so a firmware restart at any point is safe (main spec 5.4).

### 4.7 The `App`

```rust
pub enum Event {
    Gnss(GnssUpdate),
    Tick,
}

pub struct Effects {
    pub render: bool,
}

impl App {
    pub fn handle(&mut self, event: Event, now: Instant) -> Effects;
}
```

- `Instant` is a `core` type: milliseconds since start, `u64`. `core` does not depend on `embassy-time`.
- The `App` keeps the last `GnssUpdate` and the time it came. Its GNSS state is one of `Waiting` (since start, no
  update yet, less than 5 s), `Receiving`, or `Silent` (no update for 5 s).
- `Event::Gnss` always asks for a render. `Event::Tick` asks for one only when the GNSS state changes.
- Silence comes from the ticks, inside the `App`, so M2 needs no `Event::Fault` yet. M3 adds it with the SD card and
  I2C faults (main spec 5.5).
- The `App` gives the `ui` a plain snapshot of what to draw (main spec 7.4).
- Scenario tests in `crates/core/tests/` send event sequences and check the effects and the snapshot: the first
  update, a fix that is lost and found again, silence after 5 s, data after silence.

### 4.8 Firmware

Pins and UART: UART1, TX on GPIO43, RX on GPIO44 (the left Qwiic port), 8N1. The module's TX goes to GPIO44. The order
on the Qwiic connector is a pending board check. The firmware logs over USB-Serial-JTAG, so UART0 is not used.

Tasks:

- **GNSS task**, on an `esp-rtos` `InterruptExecutor` with a higher priority than the main task. It owns the UART,
  runs the link of 4.6 and sends `Event::Gnss` to a `Channel<Event>` from `embassy-sync`. It reports the end of a
  burst to the merger when a read waits for more than 50 ms.
- **Ticker**: one `Event::Tick` each second, into the same channel.
- **Main task**: owns the `App`, the framebuffer, the display and the backlight. It takes events from the channel,
  calls `App::handle`, and when the effects ask for a render, it draws the Position screen and flushes it. After each
  flush it logs `position HH:MM:SS` with the UTC time on the screen, or `position --:--:--`.
- The heartbeat task of M0 stays.

The channel holds 8 events. A full channel drops the oldest GNSS update, never a tick, and counts the drops in the
log. (At one update per second and a frame time under 100 ms, the channel never fills in practice.)

Start-up:

1. As in M1: logger, PSRAM heap, `boot ok`, framebuffer, SPI2 with DMA, display `init`.
2. The display test screen, backlight on, `display ok`. The test screen stays for 2 s, so that the M1 Wokwi scenario
   still finds it.
3. The brightness test and the sleep test of M1 leave the start-up. They were M1 board checks, they cost 12 s of
   Wokwi time on each run, and the driver functions stay.
4. Start the executors and the tasks. The first render shows the Position screen in the `Waiting` state.

### 4.9 Position screen

The user chose layout A (a list) on 2026-12-14:

```
┌──────────────────────────────┐
│3D 9          06:42        --%│  status bar
│ 31.95885° N                  │  coordinates, large
│ 34.80021° E                  │
│──────────────────────────────│
│ ALTITUDE                69 m │  label small and grey on the left,
│ SPEED              18.4 km/h │  value large on the right,
│ COURSE                42° NE │  unit small
│ ACCURACY                ±3 m │
│ SATELLITES            9 / 14 │
│ FIX                       3D │
│ TIME UTC            06:42:15 │
└──────────────────────────────┘
```

| Field       | Format                                                                                                  |
| ----------- | ------------------------------------------------------------------------------------------------------- |
| Coordinates | Decimal degrees with 5 decimals (about 1 m), the hemisphere letter after: `31.95885° N`, `122.41942° W` |
| Altitude    | Whole metres: `69 m`, `-418 m`, `8848 m`                                                                |
| Speed       | km/h with one decimal: `18.4 km/h`                                                                      |
| Course      | Whole degrees and one of 8 compass points: `42° NE`. Dashes below 1 km/h, where the course is noise     |
| Accuracy    | Whole metres, at least 1: `±3 m`. Above 999: `±999 m`                                                   |
| Satellites  | Used / in view: `9 / 14`                                                                                |
| Fix         | `NO FIX`, `2D`, `3D`                                                                                    |
| Time UTC    | `HH:MM:SS`                                                                                              |

States:

- **No fix:** the coordinates, altitude, speed, course and accuracy show dashes. Satellites, fix and time show what
  the module sends.
- **Silent** (and `Waiting` after 5 s): the coordinate block shows `NO GNSS DATA` in red, and every row shows dashes.
- `Waiting` in its first 5 s looks like "no fix" with dashes everywhere.

Status bar (M1 design 4.5) from the snapshot:

- Left group: the fix and the satellites as in M1 (used with a fix, in view without). When the GNSS state is `Silent`,
  the left group shows `NO GNSS` in red. This is the GNSS fault marker that M1 left for M2.
- Middle: the UTC clock `HH:MM` from the last update. No recording dot in M2.
- Right: `--%` (the battery comes in M3).

Fonts: the values need `°` and `±`, so their font has the Latin-1 glyphs (a `_tf` or `_mf` u8g2 font, not `_tr`).
The labels use a small font. The builder picks both, the user reviews them in the reference PNGs, and `ui` documents
the licence of each font as in M1. A font with a licence outside the `deny.toml` allow list is not used.

### 4.10 The `gnss` chip

The chip has two parts, like `st7796`:

- **A model** in plain Rust with no Wokwi calls. It holds the track, the output settings and the UBX input parser,
  and it makes the burst of each second. Host tests cover it.
- **Glue** that runs only on `wasm32`: a UART device on the pins `RX` and `TX` at a fixed 115200 baud, a 1 s timer,
  the two controls, and a write queue (`uart_write` refuses data while a write is running, so the glue sends the next
  piece from the `write_done` callback).

The track:

- The source is the user's `Morning_Ride.gpx` (Strava, 2025-11-12, 2 h 05 min, 29.5 km, one point each second, south of
  Tel Aviv). The user agreed on 2026-12-14 to publish it with its start and end points. The heart rate is removed. The
  cleaned copy is `wokwi/chips/gnss/morning-ride.gpx`. The original file is not committed.
- The chip sends one fix for each second of track time. A repeated timestamp takes the last point. A gap holds the
  last position until the next point. The one 270 km/h jump in the track stays: real receivers jump too.
- Speed and course come from the distance and bearing to the next point. Altitude is the `ele` of the point.
- The NMEA time and date come from the track, so a screenshot at a given second is the same on each run.
- At the end of the track the replay starts again.

The output:

- NMEA 4.11 as a u-blox M10 sends it: `GNRMC`, `GNGGA`, one `GNGSA` for each system, `GPGSV`, `GAGSV`, `GBGSV`, `GNGST`,
  plus `GNVTG` and `GNGLL` until a `CFG-VALSET` turns them off.
- A fixed sky: GPS 6 in view (4 used), Galileo 5 (3 used), BeiDou 3 (2 used), so 9 used and 14 in view. GST gives
  σlat 2.1 m and σlon 1.8 m (about ±3 m).
- `CFG-VALSET` with known keys: the chip applies the message output keys and answers `ACK-ACK`. The baud rate key is
  accepted and answered, but the chip stays at 115200. The rate and NMEA version keys are accepted too; the chip
  always sends NMEA 4.11 at 1 Hz. A frame with an unknown key gets `ACK-NAK`, as on a real module. Other UBX frames
  are ignored.

Controls (sliders in `chip.json`, read through the attributes API):

| Control  | Range   | Effect                                                                                                                                                                                                                                                                                                                        |
| -------- | ------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `speed`  | 1 to 20 | The track clock moves this many seconds at each burst. The chip still sends one burst each simulated second: a burst is about 750 bytes (65 ms at 115200), so 20 bursts a second would not fit on the line, and the firmware only ever sees 1 Hz (builder check, my call). Default 1, so the scenario is the same on each run |
| `signal` | 0 to 2  | 2: fix (default). 1: no fix (RMC status `V`, GGA quality 0, no position, satellites still in view). 0: silent, no output                                                                                                                                                                                                      |

`chip.json`: name `GNSS`, pins `VCC`, `GND`, `RX`, `TX`. `diagram.json` gets the chip with id `gps`: its `TX` to
`esp:44`, its `RX` to `esp:43`. `wokwi.toml` gets `[[chip]] name = "gnss"`, and `just wokwi::chips` builds it.

The chip has its own NMEA writer and its own copy of the key IDs. Like the panel model of `st7796`, it models the
module on its own, so a wrong key or a wrong parser in the firmware fails a test instead of passing on both sides.

### 4.11 Tests and the Wokwi scenario

Host tests:

- `core` unit tests: the splitter (pieces of any size, bad checksums, garbage, items split across reads), each
  sentence, the merger (second boundaries, end of burst, missing sentences, several GSA and GSV), the encoder against
  the example bytes of the u-blox manual, the `ACK` decoder, the link with a fake module (each start rate, a module
  that NAKs, a module that never answers, silence and recovery).
- Recorded data: the parser tests also run on real u-blox M10 NMEA logs from public sources, marked in
  `crates/core/tests/data/` as not from our module. When the module arrives, a log from it joins them.
- `core` scenario tests for the `App` (4.7).
- `ui` snapshot cases: `position_ride` (the ride moment that the Wokwi scenario shows), `position_no_fix` (time known,
  0 used, 7 in view), `position_no_data` (silent), `position_widest` (`122.41942° W`, `-418 m`, `123.4 km/h`,
  `±999 m`, `32 / 64`), and `status_bar_no_gnss`. Unit tests cover each field format.
- Chip tests: the NMEA checksums, the burst at a given second, the `signal` levels, `CFG-VALSET` answers, VTG and GLL
  off after the set-up. A round-trip test parses the chip's burst with `ariadna-core` and checks the `GnssUpdate` of
  the second that `position_ride` shows, so the host reference image and the Wokwi screen show the same values.

Wokwi scenario `wokwi/scenarios/position.yaml`: wait for `position HH:MM:SS` of a chosen second about 30 s into the
track (the ride moves from its first second), then `take-screenshot` of `lcd` with `compare-with`
`../../crates/ui/tests/snapshots/position_ride.png`. The M1 scenario `display.yaml` stays and must still pass.

The Wokwi run also fails if the splitter counts a bad checksum after the first full burst (the builder picks how,
for example a log line that matches the fail text). This is the only check of "no lost GNSS bytes" before the
module arrives. It is weak: Wokwi does not time the CPU, the SPI DMA and the UART like the board does.

### 4.12 Board checks

Now, without the module (the agent flashes and reads the log, the user looks at the screen):

| Check       | What the user looks at                                                                                      |
| ----------- | ----------------------------------------------------------------------------------------------------------- |
| Start-up    | The display test screen for 2 s, then the Position screen with dashes                                       |
| No module   | After 5 s: `NO GNSS DATA` on the screen and `NO GNSS` in the status bar. The log shows `gnss: no data` once |
| Stays alive | The heartbeat goes on for 2 minutes, no panic, no restart                                                   |

Pending until the module arrives. The main spec (section 2.2) gets this list:

- No lost bytes: with the module streaming at 115200 and the screen redrawn each second, the splitter counts no bad
  checksums for 10 minutes. This is also the first time the GNSS task on the `InterruptExecutor` reads real data.
  The user has no USB-UART adapter (2026-12-14), so no earlier board test feeds GPIO44.
- The wiring and the pin order on the left Qwiic port (module TX to GPIO44).
- The baud rate of the GEP-M10 as delivered, and whether its NMEA output is on.
- The talker IDs, the NMEA version, and that GST and GSV come.
- `ACK-ACK` for the set-up frame, and where the `ACK` of the baud change comes.
- The boot ROM of the ESP32-S3 writes its log on GPIO43 at each reset, so the module receives some garbage. Check that
  the module ignores it.
- A first fix outdoors: the time to the first fix, and the values on the screen against a phone.
- The burst length at 115200 with the M2 sentences, for M5.
- That the delivered variant has the farad capacitor (hot start).

### 4.13 Records and docs

- Main spec: section 4 (UBX row: all frames by hand in `core`, no `ublox` crate), 2.2 (the same, the pins, the
  pending checks), 5.1 (the first `Event` and `Effects` come from M2), 5.4 (the sentence set, accuracy from GST, the
  rate search), 7.1 (`NO GNSS` in the status bar), 8.2 (the burst with GSA, GSV and GST is longer than 15 ms; M5
  revisits it), 9.1 (the `gnss` chip as built: fixed baud, `ACK-NAK` for unknown keys, the three `signal` levels).
- `AGENTS.md`: the layout (`chips/gnss` exists, `ui` depends on `core`) and any new commands.
- `README.md`: the state after M2.
- Vault (`~/code/second-brain`): a decision note `Projects/Ariadna/Decisions/Build the UBX frames by hand.md`, status
  `accepted`, decided 2026-12-14, in the style of the other decision notes.
- CI: `just test` runs the new tests, and the chip build step builds `gnss` too. CI does not run Wokwi (main spec 9.4).

### 4.14 Held over from M1

- `Clock` accepts any hours and minutes, so the status bar can show `25:61`. M2 makes invalid values impossible: a
  constructor that returns `None`, or one that checks the ranges. The clock now comes from GNSS data, so this matters.
- `DrawError` moves out of `status_bar.rs` to the root of `ui`, because the Position screen uses it too.

## 5. Constraints

- The versions of main spec 4 and the pins of M0 and M1 stay. New dependencies: `nmea` 0.8 (`default-features =
false`, feature `GNSS`) in `core`, `embassy-sync` in the firmware (the version that `embassy-executor` 0.10 and
  `esp-rtos` 0.5 use), `ariadna-core` in `ui`. The `nmea` crate brings `nom`, `chrono`, `heapless`, `arrayvec` and
  `num-traits`; `cargo deny` must pass for all of them.
- `core` stays `no_std` and gets no hardware or graphics dependency.
- Latitude and longitude are `f64` (main spec 6.2). The ESP32-S3 computes `f64` in software, which is fine at one fix
  each second.
- AGENTS.md conventions: one derive on each line, unit tests in the same file, an error enum for each crate, no
  `unwrap` or `expect` after start-up in the firmware.
- Wokwi minutes: M2 may spend at most 10. Host tests prove the chip model and the parser before the first run. The
  agent runs the scenarios itself and stops to ask the user before it goes over the budget.
- `treefmt.toml` keeps `on-unmatched = "fatal"`, so the GPX file and the test data need a formatter rule or an
  exclusion.

## 6. Left to the builder

- The shape of the link code in `core`: a state machine that takes bytes and times and returns actions, or an async
  function over a small trait. Either way the tests use a fake module and no executor tricks.
- The exact timeouts, as long as the sequence of 4.6 stays.
- How the chip stores the track: the GPX parsed at `chip_init`, or converted to a table at build time.
- The fonts of the Position screen and its exact spacing (the user reviews the PNGs).
- Whether `ui` keeps its own `Fix` type or uses the one from `core`.
- The software interrupt and priority of the `InterruptExecutor`.
- The public sample logs for the parser tests.

## 7. Risks

| Risk                                                                              | Plan                                                                                                                                                                                              |
| --------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `nmea` 0.8 does not build `no_std` on Xtensa, or a sentence parses wrong          | Check it first, in the first task. Fallback: our own parser for the five sentences in `core`. Stop and report before the switch                                                                   |
| A key ID or the frame layout is wrong                                             | Tests against the example frames of the u-blox manual. The pending board check confirms it on the module                                                                                          |
| The module ships with NMEA output off (some drone modules use UBX only)           | The rate search also accepts UBX frames. If the module sends nothing at all, an active search (a UBX poll at each rate) comes with the board check                                                |
| The `InterruptExecutor` and the async UART do not work together in `esp-rtos` 0.5 | Try it in Wokwi early, and on the board without data (the task starts and waits). Data on the board only comes with the module. Fallback: UART receive with DMA (`esp-hal` UHCI). Stop and report |
| The Wokwi screenshot catches the screen between two renders                       | The firmware logs `position HH:MM:SS` after the flush, and the next render comes one second later                                                                                                 |
| The chip's `uart_write` drops data while a write runs                             | The write queue of 4.10, with a host test for the queue                                                                                                                                           |
