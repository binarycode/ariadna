# M3 Buttons, screens and battery design

Status: approved 2026-12-14. Date: 2026-12-14. Branch: `feature/v2`.

This document is the design for milestone M3 of the [Ariadna v1 design](2026-12-12-ariadna-v1-design.md) (called "the
main spec" below). The main spec gives M3 one line: "Debounce, the `App` state machine with all five screens
(placeholders where the data comes later), menus, settings storage, the SY6970 driver and chip, the battery level."
This document says how. M3 is larger than M1 and M2, so it gets two implementation plans in `docs/plans/` (section 8).

## 1. Intent

M3 makes the device usable with its own buttons. After M3 the user moves between the five screens, changes the
settings that already do something, turns the screen off and on, and sees the real battery level. The settings stay
after a restart. Later milestones fill the placeholder screens (Map in M4, Trip in M6, Navigate in M7) and add their
own settings and menus to the same `App`.

M2 moved three items to M3: the local time, coordinate formats other than decimal degrees, and imperial units. They
come with the Settings screen.

## 2. Goals, non-goals, anti-goals

Goals:

- Button decoding in `core`: debounce, short press and long press, from the edge times that the firmware records.
- The `App` grows from one screen to five, with a menu on the Settings screen, a screen-off state and the settings.
- Settings in `core` (values, defaults, the key of each setting) and settings storage in flash in the firmware.
- The formats of the settings: DMS and UTM coordinates, imperial units, and a UTC offset for the clock.
- The Settings screen, its value menu, the About page and the placeholder screens in `ui`, with snapshot tests.
- A plain screen off: backlight off and display asleep. Any button turns it on.
- The SY6970 driver, a battery task, the battery percentage in `core`, and the battery in the status bar and on the
  About page.
- The `sy6970` custom chip and three pushbuttons in the Wokwi project, and Wokwi scenarios for the new screens.
- The two items held over from M1 (section 4.16).

Non-goals (each comes later):

- Light sleep, the GNSS power profiles, the "battery empty" level and deep sleep, reading the battery every 5 minutes
  with the screen off, switching off the SPI clock, putting the touch controller to sleep and turning off the light
  sensor (all M5).
- The settings that have no effect before their milestone: map type (M8), track interval and auto-record (M6), GNSS
  rate in power save and the power log (M5). Each milestone adds its own setting.
- The menus of the Map, Trip and Navigate screens, zoom, and the waypoint on a long Down press (M4, M6, M7).
- Time zones with summer-time rules (the user chose a plain UTC offset, section 3.2).
- A date on any screen.

Anti-goals. M3 fails if any of these happen, even if the screens work:

- A `wokwi` Cargo feature, or code that runs only in the simulator.
- A setting on the device that does nothing.
- Lost GNSS bytes because of a settings save, or a button press that the device misses or reports twice.
- A long press that fires late. It must fire after 1 s while the button is still down, not at the next tick.
- Charge current above the LilyGO limit (less than 200 mA) once the firmware runs, including after the charger's
  watchdog expires. The set-up of the charger is the first step of the start-up, from M3a on (4.9). Only the moment
  between a cold start of the charger and that step runs at the charger's default; the M0 to M2 firmware and LilyGO's
  factory firmware ran at the default all the time.
- Reference images that differ between the host test and the Wokwi screenshot.

## 3. Approaches

### 3.1 Settings storage

Both options use `sequential-storage` on a flash partition, as main spec 4 says.

| Approach                                    | For                                                                                                                       | Against                                                                                                       |
| ------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| **One entry for each setting** (chosen)     | Each setting has a small numeric key. Later milestones add keys and need no upgrade code. A bad value affects one setting | A little more work at start-up (one read for each key), which does not matter                                 |
| One record for all settings, with a version | One read and one write                                                                                                    | Each milestone that adds a setting needs a version bump and upgrade code. A bug there resets all the settings |

The user chose one entry for each setting on 2026-12-14.

### 3.2 Local time

| Approach                                      | For                                            | Against                                                                                         |
| --------------------------------------------- | ---------------------------------------------- | ----------------------------------------------------------------------------------------------- |
| **A UTC offset in 15-minute steps** (chosen)  | Least code. Works everywhere                   | The user changes it at each summer-time switch and when travelling                              |
| An offset plus a summer-time rule (EU, US, …) | Switches by itself for the regions on the list | Rules to keep, and a list that never covers every region                                        |
| Named zones from the tz database              | Correct everywhere                             | A very long list to scroll with three buttons, a larger firmware, updates when the rules change |

The user chose the plain offset on 2026-12-14. This changes "time zone" in main spec 7.1 to "time offset".

### 3.3 Button roles

LilyGO's README gives the positions "with the screen facing you": RESET left top, BOOT (GPIO0) left bottom, GPIO12
right top, GPIO16 right bottom.

| Approach                          | Mode                  | Up                 | Down                  | Note                                                |
| --------------------------------- | --------------------- | ------------------ | --------------------- | --------------------------------------------------- |
| As in the main spec               | GPIO16 (right bottom) | GPIO12 (right top) | GPIO0 (left bottom)   | Down alone on the left, next to RESET               |
| **Up and Down together** (chosen) | GPIO0 (left bottom)   | GPIO12 (right top) | GPIO16 (right bottom) | Up above Down on one side, easy to find with gloves |

The user chose Up and Down together on 2026-12-14. The cost: GPIO0 is the boot strapping pin, so Mode held at the
moment of a reset starts download mode. A second RESET press fixes it. The main spec chose GPIO16 for Mode because the
LilyGO deep-sleep example wakes on GPIO16. All three pins are RTC GPIOs on the ESP32-S3 (GPIO0 to GPIO21), so M5 can
wake from deep sleep on any button, and nothing is lost. This changes main spec 2.1 and 7.2 and the vault note "Five
screens and three buttons".

### 3.4 The look

The user looked at browser mockups on 2026-12-14 and chose:

- The Settings list with rows like the Position screen (label small and grey on the left, value large on the right).
- The value menu on the full screen, with a hint line that names the buttons.
- The placeholder screens and the About page as proposed (section 4.10).

### 3.5 One sensible way

- **Long-press timing.** Debounce and press detection are pure code in `core` (main spec 5.2). The `App` says when it
  next needs to run (a deadline), and the main loop wakes then. With the 1 s tick alone, a long press would fire up to
  a second late.
- **One `App`.** It holds the current screen, the open menu, the settings, the battery and the screen-on state. One
  object per screen behind a trait would add structure that five screens do not need.
- **A battery task.** It owns the I2C bus on the high-priority executor and sends readings, like the GNSS task
  (main spec 5.2).

## 4. Design

### 4.1 Parts and files

| Part                             | Place                                                                                    | Notes                                               |
| -------------------------------- | ---------------------------------------------------------------------------------------- | --------------------------------------------------- |
| Button decoding                  | `crates/core/src/buttons.rs`                                                             | Debounce, short and long press. Unit tests          |
| `App`, events, effects, snapshot | `crates/core/src/app.rs` (split into modules where it helps)                             | Scenario tests in `crates/core/tests/`              |
| Settings                         | `crates/core/src/settings.rs`                                                            | Values, defaults, keys, value encoding. Unit tests  |
| Formats                          | `crates/core/src/format/` or similar: DMS, UTM, units, time offset                       | Pure math, unit tests against reference values      |
| Battery level                    | `crates/core/src/battery.rs`                                                             | Voltage to percent, smoothing. Unit tests           |
| Screens                          | `crates/ui/src/` (`settings.rs`, `menu.rs`, `about.rs`, `placeholder.rs`), `position.rs` | Snapshot tests in `crates/ui/tests/snapshots.rs`    |
| Buttons                          | `firmware/src/board/buttons.rs`, a buttons task                                          | Records the edges only                              |
| SY6970 driver                    | `firmware/src/board/sy6970.rs`, a battery task                                           | Registers only. No percent logic                    |
| Settings storage                 | `firmware/src/settings.rs` or `firmware/src/board/flash.rs`                              | `sequential-storage` on the `nvs` partition         |
| Main loop                        | `firmware/src/main.rs`                                                                   | Applies the effects                                 |
| Chip API additions               | `wokwi/chips/api/`                                                                       | I2C device                                          |
| `sy6970` chip                    | `wokwi/chips/sy6970/` (crate `ariadna-chip-sy6970`)                                      | Model tested on the host, like the other chips      |
| Wokwi project                    | `wokwi/diagram.json`, `wokwi/wokwi.toml`, `wokwi/mod.just`, `wokwi/scenarios/`           | Three pushbuttons, the `sy6970` chip, new scenarios |

Dependencies keep pointing down: `firmware` → `ui` → `core`. `core` stays `no_std` with no hardware dependency.

### 4.2 Buttons

| Role | GPIO | Position on the board (screen facing you) |
| ---- | ---- | ----------------------------------------- |
| Up   | 12   | Right top                                 |
| Down | 16   | Right bottom                              |
| Mode | 0    | Left bottom                               |

RESET is left top and is not a GPIO. One table in the firmware maps the GPIOs to the roles (main spec 7.2).

The buttons pull the pin low when pressed. The firmware sets the internal pull-ups (the board may also have external
ones).

The buttons task runs on the high-priority executor. It waits for an edge on any of the three pins, reads the level
right after the edge and sends an edge with its time to the main task:

```rust
pub struct ButtonEdge {
    pub button: Button, // Up, Down, Mode
    pub pressed: bool,  // the level read after the edge
    pub at: Instant,    // when the task saw the edge
}
```

The edge carries its level, not only "something changed", so a lost edge cannot swap pressed and released. The edges
go through a channel that holds 32. A full channel drops the new edge and logs a warning once. Normal use never fills
it: a press with bounce gives a handful of edges, and the main task takes them between frames.

> Superseded during M3a: the channel holds 128 edges, and on a full channel the edge stays pending and is sent when
> there is room, so bounce merges. The warning is `buttons: channel full, edges merged`. See main spec 5.2.

The decoder in `core` turns the edges of each button into presses. Requirements:

- Bounce of up to 20 ms around an edge gives one press and one release. Wokwi pushbuttons bounce by default
  (`bounce` attribute), so the simulator tests this too.
- A long press fires 1000 ms after the debounced press, while the button is still down. Its release then does nothing.
- A short press fires at the debounced release, if that comes before 1000 ms.
- The timing uses the edge times from the task, not the time when the main task reads the edge. A long render does not
  change what kind of press it was.
- A release with no press before it (a button held during the start) does nothing.
- Each button is decoded on its own. Two buttons at once give two presses. No chords.

The decoder has a deadline (the end of a debounce window or the long-press time). The `App` includes it in its own
deadline (section 4.3).

The firmware logs each decoded press at info level, for example `button up short` or `button mode long`. The board
check uses these lines to confirm the positions.

### 4.3 The `App`

M3 adds to the events and effects of M2 (main spec 5.1):

```rust
pub enum Event {
    Gnss(GnssUpdate),
    Tick,
    Button(ButtonEdge),
    Battery(BatteryReading),
    Fault(Fault), // M3: Fault::Battery, when the SY6970 does not answer
}

pub struct Effects {
    pub render: bool,
    pub screen: Option<ScreenPower>, // On { level } or Off; also a brightness change
    pub save_settings: bool,
}

impl App {
    pub fn new(settings: Settings, now: Instant) -> App;
    pub fn handle(&mut self, event: Event, now: Instant) -> Effects;
    /// When `handle` must run again with `Event::Tick`, if earlier than the next 1 s tick.
    pub fn deadline(&self) -> Option<Instant>;
    pub fn settings(&self) -> &Settings;
    pub fn snapshot(&self) -> Snapshot;
}
```

The exact shapes are the builder's (section 6). What they must carry:

- The deadline covers the button decoder, the screen timeout and the save of the settings. The main loop waits for
  the first of: an event, the 1 s tick, the deadline. At the deadline it calls `handle` with `Event::Tick`.
- The snapshot carries what the screens draw: the GNSS state and the last update (as in M2), the current screen, the
  open menu and its highlight, the settings, the battery state, and whether the screen is on.
- The GNSS silence rule of M2 stays as it is.
- While the screen is off, no event asks for a render.

### 4.4 Screens and buttons

A short Mode press goes through Map → Position → Trip → Navigate → Settings → Map. The device starts on Map. The
firmware logs `screen map`, `screen position`, and so on, after the first flush of a new screen.

What each button does:

| Where                         | Mode short        | Mode long              | Up short     | Up long                        | Down short     | Down long   |
| ----------------------------- | ----------------- | ---------------------- | ------------ | ------------------------------ | -------------- | ----------- |
| Map, Position, Trip, Navigate | Next screen       | Screen off             | Nothing yet  | Nothing yet                    | Nothing yet    | Nothing yet |
| Settings                      | Next screen       | Screen off             | Highlight up | Open the value menu (or About) | Highlight down | Nothing     |
| Value menu                    | Pick, save, close | Close without a change | Move up      | Nothing                        | Move down      | Nothing     |
| About                         | Close             | Close                  | Nothing      | Nothing                        | Nothing        | Nothing     |
| Screen off                    | Screen on         | Screen on              | Screen on    | Screen on                      | Screen on      | Screen on   |

- "Nothing yet": M4 adds zoom on Up and Down for Map, M6 and M7 add the menus on a long Up press, M7 adds the waypoint
  on a long Down press.
- The lists do not wrap: Up at the top and Down at the bottom do nothing.
- The value menu opens with the highlight on the saved value.
- The Settings screen keeps its highlight when the user leaves it and comes back.
- The press that turns the screen on does nothing else, also when it is held long.
- Turning the screen off closes an open menu or About without a change. The screen comes back on the same screen.
- The screen timeout counts from the last button edge. A held button keeps the screen on. GNSS updates do not.

### 4.5 Settings

| Key | Setting        | Values                                                 | Default   | Stored value                    |
| --- | -------------- | ------------------------------------------------------ | --------- | ------------------------------- |
| 1   | Coordinates    | Decimal, DMS, UTM                                      | Decimal   | `u8`: 0, 1, 2                   |
| 2   | Units          | Metric, Imperial                                       | Metric    | `u8`: 0, 1                      |
| 3   | Time offset    | UTC-12:00 to UTC+14:00 in 15-minute steps (105 values) | UTC+00:00 | `i16` minutes, a multiple of 15 |
| 4   | Brightness     | 1 to 16 (the backlight levels), shown as `12 / 16`     | 16        | `u8`                            |
| 5   | Screen timeout | Never, 30 s, 1 min, 2 min, 5 min, 10 min               | 2 min     | `u16` seconds, 0 for never      |

About is the last row of the Settings list. It is not a setting and has no key.

- Key numbers are never reused. Later milestones add new keys (M5 the GNSS rate in power save and the power log, M6 the
  track interval and auto-record, M8 the map type). The Settings list then grows and scrolls so that the highlight
  stays on the screen.
- `core` owns the keys, the defaults and the conversion of each value to and from its stored form. A stored value that
  is out of range or unknown gives the default for that setting, and the firmware logs a warning.
- Brightness previews: moving the highlight in the brightness menu sets the backlight at once. Closing the menu
  without a change restores the saved level.
- The default screen timeout of 2 min is the designer's call: a hiking device should not leave the screen on by itself.

### 4.6 Settings in flash

- The partition is the `nvs` data partition. espflash writes a default partition table with `nvs` at 0x9000, 24 KB
  (six 4 KB sectors). Nothing else uses it (no Wi-Fi). The firmware finds it through the partition table with
  `esp-bootloader-esp-idf` (`read_partition_table`, `find_partition`, `as_flash_region`), not at a fixed address.
- `sequential-storage` 8 (8.0.2 on 2026-12-14) keeps a map with `u8` keys. Its API is async only, and `FlashRegion`
  is blocking, so the firmware wraps the region in `BlockingAsync` from `embassy-embedded-hal` (the adapter that the
  `sequential-storage` changelog names). The builder checks that this builds for Xtensa early.
- Start-up reads each key before the GNSS task starts (4.11). A missing key gives the default.
- The partition on the board is not blank: nothing in M0 to M2 erased it, `espflash flash` leaves it alone, and
  LilyGO's factory firmware probably left ESP-IDF NVS pages in it. `sequential-storage` sees such data as corrupted.
  So when the region cannot be read as our map (and the repair of `sequential-storage` does not help), the firmware
  erases the region once, starts from the defaults and logs a warning (`settings: unreadable, erased`). The same path
  covers data that a power loss in the middle of a write leaves broken. The erase runs at start-up, before the GNSS
  task starts, so it cannot cost GNSS bytes (designer's call, after the builder check).
- A flash that fails even after the erase gives the defaults for everything and one warning (`settings: …`). The
  device works on, and saves try again.
- When the `App` asks for a save, the firmware stores the keys whose values differ from what it stored last. It logs
  `settings saved`. A failed save logs a warning, and the next save tries again.
- When to save. Writing flash stops the code that runs from flash and PSRAM, including the GNSS UART interrupt. An
  erase takes about 45 ms, but the UART receive FIFO holds only about 11 ms of data at 115200 baud, so a save in the
  middle of a GNSS burst loses bytes. The `App` therefore asks for the save right after a GNSS update (the burst has
  just ended and the next one is about a second away). When GNSS is not receiving, it asks after 2 s. The change is in
  effect at once; only the write waits.
- Wokwi loads the ELF file, and it may not have a partition table in its simulated flash. Then the firmware keeps the
  settings in RAM and logs the warning above. The first firmware task checks what Wokwi does (section 7).

### 4.7 Formats

Coordinates (two lines in the coordinate block of the Position screen, as in M2):

| Format  | Line 1          | Line 2          | Notes                                                                               |
| ------- | --------------- | --------------- | ----------------------------------------------------------------------------------- |
| Decimal | `31.95885° N`   | `34.80021° E`   | As in M2                                                                            |
| DMS     | `31°57'31.9" N` | `34°48'00.8" E` | Seconds with one decimal (about 3 m). Rounding carries into the minutes and degrees |
| UTM     | `36R 670093 E`  | `3537290 N`     | Zone, latitude band, easting; then northing. Whole metres, WGS84                    |

- The widest DMS line, `179°59'59.9" W`, is 14 characters and does not fit the 16 px wide coordinate font in 222 px.
  The builder picks a font size that fits the widest line of each format. The user reviews the PNGs.
- UTM uses the standard 6° zones and the Norway (32V) and Svalbard (31X, 33X, 35X, 37X) exceptions. Outside 80° S to
  84° N UTM is not defined, and the screen shows decimal degrees for that fix.
- UTM uses the Krüger series (Karney 2011) in `f64`. The tests compare with reference points from GeographicLib
  (`GeoConvert`) or PROJ, with the command in a comment, to within 1 m.

Units:

| Value    | Metric               | Imperial                |
| -------- | -------------------- | ----------------------- |
| Altitude | `69 m`               | `226 ft`                |
| Speed    | `18.4 km/h`          | `11.4 mph`              |
| Accuracy | `±3 m`, cap `±999 m` | `±10 ft`, cap `±999 ft` |

1 ft is 0.3048 m and 1 mile is 1609.344 m. The course stays in degrees and compass points.

Time offset:

- It applies to the clock in the status bar and to the time row of the Position screen. The time wraps at midnight.
- The time row label shows the offset: `TIME UTC` at UTC+00:00, `TIME UTC+02:00`, `TIME UTC-05:30`.
- The log lines (`position HH:MM:SS`) stay in UTC, so the Wokwi scenarios do not depend on the setting.

### 4.8 Screen off, screen on and brightness

- Off: the backlight off (`Backlight::off`), then the display asleep (`St7796::sleep`: DISPOFF and SLPIN). No renders.
  The firmware logs `screen off`.
- On: `St7796::wake` (SLPOUT and DISPON), a render of the current screen, then the backlight at the saved level. The
  render comes before the light, so the old frame does not flash. The firmware logs `screen on`.
- Brightness: `Backlight::set_level` with the setting.
- The GNSS task keeps running while the screen is off. Light sleep and the rest of the screen-off level are M5.

### 4.9 Battery

SY6970 driver (`firmware/src/board/sy6970.rs`), on I2C0 with SDA GPIO5 and SCL GPIO6, address 0x6A. Register facts
from LilyGO's XPowersLib (`PowersSY6970.tpp`, `SY6970Constants.h`), read on 2026-12-14:

| Register | Bits        | Use                                                                        |
| -------- | ----------- | -------------------------------------------------------------------------- |
| REG02    | 7, 6        | ADC start, ADC continuous                                                  |
| REG04    | 6:0         | Fast charge current, 64 mA steps                                           |
| REG07    | 5:4         | I2C watchdog: 00 off, 01 40 s, 10 80 s, 11 160 s                           |
| REG0B    | 7:5, 4:3, 2 | VBUS status (0 no input), charge state (none, pre, fast, done), power good |
| REG0E    | 6:0         | VBAT = 2304 + 20 × value mV (0 means no reading)                           |
| REG11    | 7, 6:0      | VBUS good, VBUS = 2600 + 100 × value mV                                    |
| REG14    | 1:0         | Device revision. XPowersLib accepts only 0                                 |

Set-up of the charger. It is the first step of the firmware's start-up, right after the logger and before the heap
check and the display, with blocking I2C. It comes in M3a already, so that no M3a firmware runs at the charger's
default current (designer's call, after the builder check). The charger keeps its registers through a reset of the
ESP32, so only a cold start of the charger (power switch, or no battery and USB plugged in) runs at the default until
this step.

1. Read REG14. A failure, or a value that is not the SY6970, logs a warning, and the start-up goes on. In M3b the
   battery task then sends `Event::Fault(Fault::Battery)` and tries the set-up again at each reading.
2. Turn off the I2C watchdog (REG07 bits 5:4 to 00), as XPowersLib does in its `init`. On the TI BQ25895, which has
   the same register map, an expired watchdog resets the registers to their defaults, and the default charge current
   is far above 200 mA. The SY6970 datasheet was not checked, so the firmware assumes the same.
3. Set the charge current to 192 mA (REG04 bits 6:0 to 3, bit 7 kept). LilyGO recommends less than 200 mA.
4. Start the ADC in continuous mode (REG02 bits 7 and 6).

The firmware leaves the other registers at their defaults: charging on (as in LilyGO's factory firmware), the charge
voltage and the input current limit. LilyGO's PMU example sets 4.352 V, which is for a high-voltage cell, so M3 does
not copy it.

The firmware logs `battery: charger set up` with the values it wrote, or the warning. Wokwi has no `sy6970` chip
until M3b, so M3a's Wokwi runs show the warning.

The battery task (M3b) takes the I2C bus after the set-up. Each reading, at start and then every 30 s (main spec 8.3):

- Read REG0B, REG0E and REG11, and send `Event::Battery(BatteryReading { vbat_mv, usb, charge })`.
- Read REG04 and REG07 back. If they differ from the start-up values (a chip reset or an expired watchdog), write them
  again and log a warning.
- An I2C error sends `Event::Fault(Fault::Battery)` and logs a warning, once for each change from working to failing.

Battery level in `core` (`battery.rs`):

- With USB power (VBUS present) the VBAT reading is not valid (LilyGO). The status bar shows `CHG`.
- Without USB power, a table maps the voltage to a percentage, with straight lines between the points. The builder
  takes the table of a lithium-ion or lithium-polymer cell at light load from a published source and cites it.
- Smoothing. Requirements: the first reading shows at once; a steady voltage with ±20 mV of noise does not make the
  percentage go up and down between readings; after USB power is removed, the smoothing starts fresh.
- The status bar shows the percentage in red at 20 % and below (as in M1). The "battery empty" level is M5.
- A battery fault shows `--%` in red. No reading yet shows `--%` in white (as in M1 and M2).

About shows `3.92 V` without USB power, and `USB, charging` or `USB, charged` with it.

### 4.10 Screens in `ui`

The status bar of M1 and M2 is on top of every screen. All screens draw from the snapshot only.

Settings (rows like the Position screen, 54 px):

```
┌──────────────────────────────┐
│3D 9          08:42        87%│  status bar
│ Settings                     │  title, large
│──────────────────────────────│
│ COORDINATES              DMS │  label small and grey on the left,
│ UNITS                 Metric │  value large on the right
│▓TIME OFFSET▓▓▓▓▓▓▓▓▓UTC+02:00│  the highlight: the row in white, text in black
│ BRIGHTNESS             12/16 │
│ SCREEN TIMEOUT         2 min │
│ ABOUT                      › │
└──────────────────────────────┘
```

Value menu (full screen):

```
┌──────────────────────────────┐
│3D 9          08:42        87%│
│ SETTINGS                     │  small and grey
│ Time offset                  │  the setting, large
│──────────────────────────────│
│   UTC+01:45                  │
│ ● UTC+02:00                  │  the green dot marks the saved value
│▓  UTC+02:15▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓│  the highlight
│   UTC+02:30                  │
│──────────────────────────────│
│ MODE pick      hold MODE back│  the hint line
└──────────────────────────────┘
```

The menu shows as many values as fit and scrolls so that the highlight stays visible.

About (opened with a long Up press on its row, closed with Mode):

```
│ SETTINGS                     │
│ About                        │
│──────────────────────────────│
│ VERSION                      │
│ Ariadna 0.1.0                │
│ BATTERY                      │
│ 3.92 V                       │
│ MAP DATA                     │
│ © OpenStreetMap contributors │
│ FONTS                        │
│ Spleen © Frederic Cambus,    │
│ BSD-2-Clause. X11 misc-fixed,│
│ public domain                │
│──────────────────────────────│
│                hold MODE back│
```

The Spleen licence asks that a binary reproduce its notice in its documentation. The About page shows the short
notice, and `THIRD_PARTY_NOTICES.md` has the full text (as in M2).

Placeholders (Map, Trip, Navigate): the screen name large in the middle, and one grey line under it: "The offline map
comes in M4", "Track and statistics come in M6", "Waypoints and routes come in M7".

Position: as in M2, with the coordinate format, the units and the time offset of the settings (section 4.7).

Fonts are the fonts of M1 and M2 where they fit. A new font needs its licence in `ui/src/fonts.rs` and, if the licence
asks, in `THIRD_PARTY_NOTICES.md` and on the About page. The exact spacing is the builder's. The user reviews the PNGs.

Snapshot tests (each a PNG in `crates/ui/tests/snapshots/`):

- Settings with the highlight on the first row and on About.
- The value menu of Time offset (scrolled, the saved value not highlighted) and of Brightness.
- About without USB power, with USB power (charging), and before the first battery reading.
- The three placeholders.
- Position in DMS, in UTM, in imperial units, and with a time offset.
- The status bar with a battery level, at 20 %, charging, and with a battery fault.

The existing `position_ride.png` stays the same at the default settings, except for the battery group (section 4.13).

### 4.11 Firmware

Tasks on the high-priority `InterruptExecutor` (the one that M2 starts for GNSS):

- GNSS, as in M2.
- Buttons: three inputs with pull-ups, an async wait for an edge on any of them, then `ButtonEdge` into its channel.
- Battery (M3b): owns I2C0 after the charger set-up (the bus is made blocking at start-up and turned async on the
  executor, as the UART is), then sends one reading every 30 s into its channel.

Each producer has its own channel, and the main task waits on all of them with `select`: the GNSS channel drops the
oldest update when full (as in M2), the button channel drops the newest edge (4.2; superseded, see main spec 5.2), and the battery channel keeps
the latest reading. This replaces the single `Channel<Event>` of main spec 5.2; the builder updates the spec.

Main task:

1. The logger, then the charger set-up (4.9), then the PSRAM heap and `boot ok`, as in M2.
2. Read the settings from flash, with the erase of 4.6 if needed. This comes before the GNSS task starts; today
   `main.rs` starts GNSS before the display, so the order changes.
3. The framebuffer, the display, the test screen for 2 s and `display ok`, as in M2. The backlight at the saved
   brightness.
4. Start the tasks, make the `App` with the settings, and render the first screen (Map).
5. Loop: wait for the first of an event, the 1 s tick and `App::deadline()`. Call `handle`. Apply the effects in this
   order: screen power (4.8), render, save.

Renders and flushes run to completion. They never run inside a `select` with a timeout, so they are never cancelled.
The drop guards of 4.16 are a second line of defence.

`frame N ms` (every 10 renders) and `position HH:MM:SS` (after each flush of the Position screen) stay.

### 4.12 Wokwi

Diagram additions:

- Three `wokwi-pushbutton` parts on GPIO0, GPIO12 and GPIO16, the other contact to GND, with bounce on (the default)
  and the keys: Up `ArrowUp`, Down `ArrowDown`, Mode `m`. Part ids `btn_up`, `btn_down`, `btn_mode`.
- The `sy6970` chip on GPIO5 (SDA) and GPIO6 (SCL).

The `sy6970` chip, a model in plain Rust plus wasm glue, like `st7796` and `gnss`:

- An I2C device at 0x6A. The first byte of a write sets the register pointer, and the next bytes write registers from
  there, with auto-increment. A read returns the registers from the pointer, with auto-increment. This is the usual
  pattern of register-mapped I2C chips; the Wokwi docs do not describe one.
- It stores all registers from 0x00 to 0x14. It computes REG0B, REG0E, REG0F, REG11 and REG14 from its controls.
- Controls (`range` sliders in `chip.json`, read with the attributes API): `vbat` in mV, 3000 to 4400, step 20,
  default 3900; `usb`, 0 or 1, default 0.
- With `usb` 1: VBUS status 1 (USB host), VBUS good, VBUS 5000 mV, charge state "fast" below 4180 mV and "done" from
  4180 mV.
- `ariadna-wokwi-api` gets a safe wrapper for the I2C device API (`wokwi_chip_ll` 0.2 has `i2cInit`).

### 4.13 Tests and the Wokwi scenarios

Host tests:

- `core` unit tests: the button decoder (with recorded bounce patterns), the settings values and their stored form,
  DMS with the rounding carry, UTM against reference points and the zone exceptions, the units, the time offset with
  the midnight wrap, the battery table and the smoothing.
- `core` scenario tests (`crates/core/tests/`): event sequences into the `App` for the screen cycle, the Settings list
  and menus (pick, close without a change, the brightness preview), the save timing (after a GNSS update, after 2 s
  without GNSS), screen off and on (the waking press does nothing else), the screen timeout, a long press that fires
  at 1 s with no other event, and the battery states.
- `ui` snapshot tests (4.10).
- Chip tests: the `sy6970` model (pointer writes, auto-increment, the computed registers).

Wokwi scenarios (each compares with the host reference PNGs):

- `position` (updated): it presses Mode once after `display ok` to leave Map, then waits for `position 06:34:25` as
  before. With the `sy6970` chip in the diagram the status bar shows the battery level of the default 3900 mV, so the
  host test of `position_ride.png` uses the same reading. The user reviews the new PNG.
- `screens` (new): it waits for `position 06:34:25` (so that the clock shows the same minute as the reference images),
  then presses Mode to reach Settings, takes a screenshot, opens the Time offset menu with a long Up press, moves once,
  and takes a screenshot. Screenshots follow log lines that come after the flush (`screen settings`, and a line after
  each menu render, for example `menu time offset`).
- If `set-control` works on custom chip controls (the docs do not say), a step sets `usb` to 1 and checks `CHG` with
  a screenshot. Otherwise the host tests and the board check cover it.

Wokwi minutes: M3 may spend at most 10. On 2026-12-14 about 8.5 of the 50 minutes in the rolling 30 days were used.
The agent runs the scenarios itself and stops to ask the user before it goes over the budget.

### 4.14 Board checks

After the first plan (M3a). The agent flashes and reads the log; the user presses the buttons and looks at the screen:

| Check       | What the user does and sees                                                                                                                                             |
| ----------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Positions   | Presses each button. The log shows `button up …` for right top, `button down …` for right bottom, `button mode …` for left bottom                                       |
| Presses     | Short and long presses on each button give one line each. A long press fires while the button is still down                                                             |
| Screens     | Starts on Map. Mode goes through the five screens and back to Map                                                                                                       |
| Settings    | Changes each setting. Position shows DMS, UTM, imperial units and the offset. Brightness previews and saves                                                             |
| Screen off  | A long Mode press and the 30 s timeout turn the screen off. Any button turns it on and does nothing else                                                                |
| Persistence | The first start erases the old partition once (`settings: unreadable, erased`). The settings stay after RESET, after the power switch, and after `just firmware::flash` |
| Charger     | The log shows `battery: charger set up` with 192 mA and the watchdog off, before `boot ok`                                                                              |
| Stays alive | Two minutes of use with no `ERROR`, panic or restart                                                                                                                    |

After the second plan (M3b):

| Check        | What the user does and sees                                                                                                                                                                   |
| ------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Readings     | The log shows a reading every 30 s                                                                                                                                                            |
| Watchdog off | After 2 minutes the log shows no rewrite of REG04 or REG07, so the charge current stayed at 192 mA                                                                                            |
| USB power    | The status bar shows `CHG`. About shows `USB, charging` or `USB, charged`                                                                                                                     |
| Battery      | Without USB (battery switch on, cable out) the status bar shows a percentage and About the voltage. No serial log then, so the user reads the screen. A multimeter on the battery is optional |

Pending until the GNSS module arrives (added to main spec 2.2): a settings save while the module streams gives no bad
checksums.

### 4.15 Records and docs

- Main spec: 2.1 (the button positions from the LilyGO README; the button-order fact is confirmed by the M3 check),
  4 (`sequential-storage` 8.0.2 and `embassy-embedded-hal`), 5.1 (the events and effects of M3), 5.2 (one channel for
  each producer), 7.1 (time offset instead of time zone; the settings that exist after M3), 7.2 (Mode GPIO0, Up
  GPIO12, Down GPIO16; long press while held; the rules of 4.4), 8.3 (the SY6970 start-up: watchdog off, 192 mA,
  continuous ADC), 9.1 (the pushbuttons and the `sy6970` chip as built), 2.2 (the pending check of 4.14).
- `AGENTS.md`: the layout (`chips/sy6970` exists, the new `core`, `ui` and `board` files) and any new commands.
- `README.md`: the state after M3.
- `THIRD_PARTY_NOTICES.md`: any new font.
- Vault (`~/code/second-brain/Projects/Ariadna/Decisions/`): update "Five screens and three buttons" (the new GPIO
  roles and why, dated 2026-12-14). New notes, status `accepted`, decided 2026-12-14: "Store each setting under its
  own key" and "Set the clock with a UTC offset". Vault commits stay local (as in M1 and M2).
- CI: `just test` runs the new tests, and the chip build step builds `sy6970` too. CI does not run Wokwi.

### 4.16 Held over from M1

- A cancelled `St7796::flush` (or any command) leaves CS low. Add a drop guard that sets CS high.
- A cancelled `Backlight::off` leaves the stored level at its old value. Set the level before the wait, or use a guard.

M3 does not cancel these (4.11), but screen off and brightness now use them in normal operation, so the guards come
now.

## 5. Constraints

- The versions of main spec 4 and the pins of M0 to M2 stay. New dependencies: `sequential-storage` 8.0 and
  `embassy-embedded-hal` (the version that matches `embassy-sync` 0.8) in the firmware. `cargo deny` must pass.
- `core` stays `no_std` and gets no hardware or graphics dependency. `libm` is there for the UTM math.
- AGENTS.md conventions: one derive on each line, unit tests in the same file, an error enum for each crate, no
  `unwrap` or `expect` after start-up in the firmware. Only real faults log at error level, because the Wokwi runs fail
  on `ERROR`. A missing partition table in Wokwi and a missing SY6970 are warnings.
- One firmware binary for the board and Wokwi.
- Wokwi minutes: at most 10 for M3 (4.13).
- `treefmt.toml` keeps `on-unmatched = "fatal"`. A new file type (for example a `partitions.csv`) needs a rule or an
  exclusion.

## 6. Left to the builder

- The debounce algorithm and its exact times, within the requirements of 4.2.
- The exact shapes of `Event`, `Effects`, `Snapshot` and the menu state.
- Whether to pin the partition table with a `partitions.csv` in the repo (same `nvs` as the espflash default).
- The battery table and its source, and the smoothing method, within the requirements of 4.9.
- The UTM code and the source of its reference points.
- The I2C frequency (100 kHz unless there is a reason for more).
- The fonts and spacing of the new screens (the user reviews the PNGs).
- Which registers the `sy6970` chip models beyond those in 4.12.

## 7. Risks

| Risk                                                                                         | Plan                                                                                                                                                                    |
| -------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Wokwi loads the ELF without a partition table, so the `nvs` partition is missing             | The settings stay in RAM with a warning (4.6). The first firmware task checks it. If the Wokwi checks need flash, a merged flash image is the fallback. Stop and report |
| `sequential-storage` with `BlockingAsync` over `FlashRegion` does not build or run on Xtensa | Check in the first storage task. Fallback: our own small record format on two sectors. Stop and report before the switch                                                |
| A flash write stalls the GNSS UART interrupt                                                 | Saves come right after a GNSS update (4.6). Wokwi does not model the flash timing, so the real check waits for the module (4.14)                                        |
| The SY6970 differs from the BQ25895 (watchdog, defaults)                                     | Watchdog off as XPowersLib does, REG04 and REG07 read back at each reading, and the board check after 2 minutes                                                         |
| `set-control` does not work on custom chip controls                                          | The host tests cover the battery states. Wokwi uses the default slider values only                                                                                      |
| Async GPIO edges do not wake a task on the `InterruptExecutor`                               | Try it in Wokwi early. Fallback: the buttons task on the main executor (edge times are still recorded in the task). Stop and report                                     |
| `utilities.h` defines a vibration motor on GPIO16, the Down button                           | The schematic shows no motor (hardware research). The board check confirms that Down works                                                                              |
| The LilyGO README positions mean the board turned sideways, not upright                      | The board check of 4.14 shows it at once. Swapping roles is one table in the firmware                                                                                   |

## 8. Plans

M3 gets two plans in `docs/plans/`, run one after the other. Each ends with its board check and a push.

- **M3a, buttons, screens and settings:** the button decoder, the `App` with the five screens, the menus, screen off,
  the settings and their storage (with the erase of 4.6), the formats, the new screens in `ui`, the charger set-up of
  4.9 (blocking I2C, first in the start-up, no readings yet), the buttons in Wokwi, the updated `position` scenario
  and the `screens` scenario, the M1 held-over items, and the board check of M3a. About shows `--` for the battery. Its part of 4.15: the main spec sections on buttons, screens, settings and storage, the vault notes, and
  `AGENTS.md` and `README.md` for its files.
- **M3b, battery:** the I2C chip API, the `sy6970` chip, the readings of the SY6970 driver and the battery task (it
  takes the bus after the set-up and checks REG04 and REG07 at each reading), the battery level in
  `core`, the battery in the status bar and on About, the new `position_ride.png`, the board check of M3b, and the
  rest of 4.15 (main spec 8.3, 9.1 and 2.2, `AGENTS.md`, `README.md`, CI).
