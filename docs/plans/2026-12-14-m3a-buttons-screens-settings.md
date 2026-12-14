# M3a Buttons, Screens and Settings Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The three buttons drive the device: Mode goes through the five screens, the Settings screen changes the
coordinate format, the units, the time offset, the brightness and the screen timeout, the settings stay in flash, a
long Mode press turns the screen off, and the charger runs at 192 mA from the first moment of the start-up.

**Architecture:** `crates/core` gets `settings`, `geo` (DMS, UTM), `units` and `buttons` (a debounce and press
decoder), and the `App` grows screens, menus, a screen-off state and a deadline; all pure and host-tested. `crates/ui`
draws every screen from the snapshot through one `draw_screen`. The firmware records button edges on the
high-priority executor, stores the settings with `sequential-storage` on the `nvs` partition, sets up the SY6970 over
blocking I2C first in the start-up, and applies the effects of the `App` in the main loop.

**Tech Stack:** Rust 1.100.0 (stable and `esp`), esp-hal ~1.3.0 (`gpio::Input` async, `i2c::master::I2c`,
`flash::Flash`), esp-bootloader-esp-idf 0.7.0 (feature `embedded-storage`), sequential-storage 8.0.2,
embassy-embedded-hal 0.6.0 (`BlockingAsync`), embassy-executor 0.10.0, embassy-time 0.5.2, embassy-sync 0.8.0,
embassy-futures 0.1.2, embedded-graphics 0.8.2, u8g2-fonts 0.9.1, libm 0.2, wokwi-cli.

**Spec:** `docs/specs/2026-12-14-m3-buttons-screens-battery-design.md` ("design" below) and
`docs/specs/2026-12-12-ariadna-v1-design.md` (the main spec). Read both before a task. Section numbers below are
those of the design. This plan is M3a of design section 8; M3b (battery readings, `sy6970` chip) has its own plan.

## Global Constraints

- Branch: the current branch of this worktree, `feature/v2`. Push only when the user asks.
- No git identity is configured on this machine. Commit as the author of the previous commit:
  `git -c user.name="$(git log -1 --format=%an)" -c user.email="$(git log -1 --format=%ae)" commit -m "..."`.
- Commit messages: a prefix (`feature:`, `fix:`, `chore:`, `docs:`) and one summary line. No body unless needed. No
  `Co-Authored-By` or other AI attribution lines.
- Before each commit: `devbox run -- just fmt`, `devbox run -- just check`, `devbox run -- just test` pass. `just check`
  includes the firmware clippy, so a task that changes a `core` or `ui` signature also fixes its call sites in
  `firmware/src/main.rs`, minimally, in the same commit.
- Root workspace: stable Rust 1.100.0, edition 2024, package fields from `[workspace.package]`. Firmware workspace:
  `esp` toolchain; run its cargo through `just firmware::*` or `devbox run -- bash -c 'cd firmware && ...'`.
- Allowed licences: MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, Unicode-3.0. No GPL.
- AGENTS.md conventions: one derive on each line; unit tests in the same file; integration and snapshot tests in
  `tests/`; an error enum for each crate; no `unwrap` or `expect` in firmware code after start-up.
- `core` stays `no_std` (`#![cfg_attr(not(test), no_std)]`), without `alloc`, with no hardware or graphics
  dependency. Latitude and longitude are `f64`.
- `treefmt.toml` keeps `on-unmatched = "fatal"`. Every new file must match a formatter or an exclude.
- No `wokwi` Cargo feature and no code path that runs only in the simulator.
- Button roles (design 3.3): Up GPIO12 (right top), Down GPIO16 (right bottom), Mode GPIO0 (left bottom). Pressed is
  low; internal pull-ups on.
- Times (design 4.2, 4.5, 4.6): debounce 20 ms, long press 1000 ms, save fallback 2000 ms.
- Settings keys and stored values, verbatim from design 4.5:

  | Key | Setting        | Values                                                 | Default   | Stored value                    |
  | --- | -------------- | ------------------------------------------------------ | --------- | ------------------------------- |
  | 1   | Coordinates    | Decimal, DMS, UTM                                      | Decimal   | `u8`: 0, 1, 2                   |
  | 2   | Units          | Metric, Imperial                                       | Metric    | `u8`: 0, 1                      |
  | 3   | Time offset    | UTC-12:00 to UTC+14:00 in 15-minute steps (105 values) | UTC+00:00 | `i16` minutes, a multiple of 15 |
  | 4   | Brightness     | 1 to 16                                                | 16        | `u8`                            |
  | 5   | Screen timeout | Never, 30 s, 1 min, 2 min, 5 min, 10 min               | 2 min     | `u16` seconds, 0 for never      |

- SY6970 (design 4.9): address 0x6A on I2C0, SDA GPIO5, SCL GPIO6, 100 kHz. REG14 bits 1:0 must be 0. REG07 bits 5:4
  to 00 (watchdog off). REG04 bits 6:0 to 3 (192 mA), bit 7 kept. REG02 bits 7 and 6 set (ADC start, continuous).
  Other registers untouched.
- Exact firmware log lines of M3a (the scenarios and the board check rely on them; the M2 lines stay):
  - info: `battery: charger set up (REG14 0xNN, 192 mA, watchdog off)`, `settings: nvs at 0xOFFSET, N bytes`,
    `settings saved`, `button up short`, `button down long`, `button mode short` (`button <up|down|mode>
<short|long>`), `screen off`, `screen on`, `screen map`, `screen position`, `screen trip`, `screen navigate`,
    `screen settings row N`, `menu <name> N`, `menu about`.
  - warn: `battery: no charger: ...`, `settings: no storage: ...`, `settings: unreadable, erased`,
    `settings: bad value for <name>, default used`, `settings: save failed: ...`, `buttons: dropped an edge`.
  - `<name>` is `SettingKey::name()`: `coordinates`, `units`, `time offset`, `brightness`, `screen timeout`. `N` in a
    menu line is the highlight index.
- Every Wokwi run fails on the text `ERROR`. Panics log through `log::error!`, so they match too. Only real faults may
  log at error level; a missing charger, a missing partition and unreadable settings are warnings.
- Wokwi budget: all of M3 may spend 10 Wokwi minutes; M3a spends at most 6, so M3b keeps 4. On 2026-12-14 about 8.5 of
  the 50 minutes in the rolling 30 days were used. Each `wokwi-cli` run counts as at least one minute. Keep a count in
  each task report. Stop and ask the user before a run that would go over.

## Where this plan runs

The headless x86_64 NixOS machine (`blk`), with the board on `/dev/ttyACM0` (group `dialout`; wrap board commands in
`sg dialout -c '...'` if the session predates the group). `espflash monitor` attaches without a reset and misses the
first boot lines. To read them, flash with `espflash flash --chip esp32s3` (no monitor), then run this reader, which
opens the port first and then resets the chip over RTS (USB-Serial-JTAG; the port does not re-enumerate):

```python
# /tmp/claude-1000/s/095340711354/scratchpad/bootlog.py, run as: sg dialout -c 'python3 bootlog.py 20'
import fcntl, os, select, struct, sys, termios, time, tty
fd = os.open("/dev/ttyACM0", os.O_RDWR | os.O_NOCTTY)
tty.setraw(fd)
def lines(op, flag): fcntl.ioctl(fd, op, struct.pack("I", flag))
lines(termios.TIOCMBIC, termios.TIOCM_DTR)
lines(termios.TIOCMBIS, termios.TIOCM_RTS); time.sleep(0.1)
lines(termios.TIOCMBIC, termios.TIOCM_RTS)
end = time.time() + float(sys.argv[1])
while time.time() < end:
    if select.select([fd], [], [], 0.5)[0]:
        sys.stdout.write(os.read(fd, 4096).decode(errors="replace")); sys.stdout.flush()
```

Steps marked **(user)** need the user to look at the board or at PNGs: stop and ask, then continue with their answer.
The GNSS module is not here. The board has its stock battery; the user decides whether the battery switch is on.

## Review Focus

- Edges that reach the main task late (a press and its release both queued behind a long render): the press must be
  short or long by the edge times, not by when the main task reads them. Pinned by `late_processing_keeps_edge_times`
  in Task 3 and `edges_handled_late_give_a_short_press` in Task 4.
- A button held while the device starts, or the press that wakes the screen held past 1 s: no phantom press, and the
  waking long Mode press must not turn the screen off again. Pinned by `release_without_a_press_is_ignored` in Task 3
  and `long_mode_that_wakes_does_not_turn_off_again` in Task 4.
- Stored settings that this firmware cannot use (a key from a later milestone, a wrong type, an out-of-range value):
  that one setting takes its default, every other setting keeps its stored value. Pinned by
  `invalid_stored_values_are_rejected_and_change_nothing` in Task 1 and the load rule of Task 9.
- Clock arithmetic at the edges: UTC+14:00 just before midnight, UTC-12:00 just after, and a leap second: the shown
  time wraps and never panics. Pinned by `time_offset_wraps_at_midnight` in Task 1.
- Coordinates where UTM is not defined or a zone rule changes (above 84° N, below 80° S, the Norway and Svalbard
  exceptions, longitude ±180): the screen falls back to decimal degrees and never shows a wrong zone. Pinned by
  `utm_matches_geographiclib` and `utm_is_none_outside_its_range` in Task 2 and `outside_utm_shows_decimal_degrees`
  in Task 6.

---

### Task 1: Settings in `core`

**Files:**

- Create: `crates/core/src/settings.rs`
- Modify: `crates/core/src/lib.rs` (`pub mod settings;`, new `Error` variant)

**Interfaces:**

- Consumes: `gnss::TimeOfDay` (existing).
- Produces (in `ariadna_core`):
  - `Error::InvalidSetting { key: u8 }` (new variant of the crate error).
  - `settings::CoordinateFormat { Decimal, Dms, Utm }`, `settings::Units { Metric, Imperial }`.
  - `settings::TimeOffset` (private `i16` minutes): `const UTC: TimeOffset`, `fn from_minutes(minutes: i16) ->
Option<TimeOffset>` (-720..=840, a multiple of 15), `fn minutes(self) -> i16`,
    `fn apply(self, time: TimeOfDay) -> TimeOfDay` (adds the offset to hours and minutes, wraps at midnight, keeps the
    seconds, a leap second 60 included).
  - `settings::Brightness` (private `u8`): `const MAX: Brightness` (16), `fn from_level(level: u8) ->
Option<Brightness>` (1..=16), `fn level(self) -> u8`.
  - `settings::ScreenTimeout { Never, Seconds30, Minutes1, Minutes2, Minutes5, Minutes10 }`:
    `fn millis(self) -> Option<u64>` (`None` for `Never`), `fn seconds(self) -> u16` (0 for `Never`),
    `fn from_seconds(seconds: u16) -> Option<ScreenTimeout>`.
  - `settings::Settings { pub coordinates: CoordinateFormat, pub units: Units, pub time_offset: TimeOffset,
pub brightness: Brightness, pub screen_timeout: ScreenTimeout }` and `const DEFAULT: Settings` (Decimal, Metric,
    UTC, 16, 2 min).
  - `settings::SettingKey { Coordinates, Units, TimeOffset, Brightness, ScreenTimeout }`:
    `const ALL: [SettingKey; 5]` (in this order), `fn id(self) -> u8` (1 to 5), `fn from_id(id: u8) ->
Option<SettingKey>`, `fn kind(self) -> ValueKind`, `fn name(self) -> &'static str` (`coordinates`, `units`,
    `time offset`, `brightness`, `screen timeout`).
  - `settings::ValueKind { U8, I16, U16 }`, `settings::StoredValue { U8(u8), I16(i16), U16(u16) }`.
  - On `Settings`: `fn stored(&self, key: SettingKey) -> StoredValue`, `fn set_stored(&mut self, key: SettingKey,
value: StoredValue) -> Result<(), Error>` (a wrong kind or value is `Error::InvalidSetting { key: key.id() }` and
    leaves `self` unchanged), `fn choice_count(key: SettingKey) -> usize` (3, 2, 105, 16, 6),
    `fn choice(&self, key: SettingKey) -> usize`, `fn with_choice(&self, key: SettingKey, index: usize) ->
Option<Settings>` (`None` past the last choice).
  - Choice order: coordinates Decimal, Dms, Utm; units Metric, Imperial; time offset from -720 minutes (index 0) to
    840 (index 104), so index = (minutes + 720) / 15; brightness level 1 (index 0) to 16; screen timeout Never,
    30 s, 1 min, 2 min, 5 min, 10 min.
  - Every type derives `Debug`, `Clone`, `Copy`, `PartialEq` (and `Eq` where it can).

- [ ] **Step 1: Write the failing tests** (in `settings.rs`)

```rust
#[test]
fn defaults_follow_the_design() {
    let d = Settings::DEFAULT;
    assert_eq!(d.coordinates, CoordinateFormat::Decimal);
    assert_eq!(d.units, Units::Metric);
    assert_eq!(d.time_offset.minutes(), 0);
    assert_eq!(d.brightness.level(), 16);
    assert_eq!(d.screen_timeout, ScreenTimeout::Minutes2);
}

#[test]
fn keys_have_fixed_ids_and_kinds() {
    let ids: Vec<u8> = SettingKey::ALL.iter().map(|key| key.id()).collect();
    assert_eq!(ids, [1, 2, 3, 4, 5]);
    assert_eq!(SettingKey::from_id(3), Some(SettingKey::TimeOffset));
    assert_eq!(SettingKey::from_id(6), None);
    let kinds = SettingKey::ALL.map(SettingKey::kind);
    assert_eq!(kinds, [ValueKind::U8, ValueKind::U8, ValueKind::I16, ValueKind::U8, ValueKind::U16]);
}

#[test]
fn stored_forms_match_the_design() {
    let s = Settings { coordinates: CoordinateFormat::Dms, units: Units::Imperial,
        time_offset: TimeOffset::from_minutes(-330).unwrap(), brightness: Brightness::from_level(12).unwrap(),
        screen_timeout: ScreenTimeout::Never };
    assert_eq!(s.stored(SettingKey::Coordinates), StoredValue::U8(1));
    assert_eq!(s.stored(SettingKey::Units), StoredValue::U8(1));
    assert_eq!(s.stored(SettingKey::TimeOffset), StoredValue::I16(-330));
    assert_eq!(s.stored(SettingKey::Brightness), StoredValue::U8(12));
    assert_eq!(s.stored(SettingKey::ScreenTimeout), StoredValue::U16(0));
    assert_eq!(Settings::DEFAULT.stored(SettingKey::ScreenTimeout), StoredValue::U16(120));
}
```

Also: `every_choice_round_trips_through_its_stored_form` (for each key and each index below `choice_count`,
`with_choice` then `stored` then `set_stored` on `DEFAULT` gives the same `Settings`);
`invalid_stored_values_are_rejected_and_change_nothing` (each of `Coordinates U8(3)`, `Units U8(2)`,
`TimeOffset I16(10)`, `TimeOffset I16(-735)`, `TimeOffset I16(855)`, `Brightness U8(0)`, `Brightness U8(17)`,
`ScreenTimeout U16(45)`, `Coordinates I16(1)` returns `Err(Error::InvalidSetting { key })` with the right id, and the
settings stay `DEFAULT`); `choices_follow_the_design` (counts 3, 2, 105, 16, 6; `DEFAULT.choice(TimeOffset) == 48`;
`with_choice(TimeOffset, 0)` has -720 minutes and index 104 has 840; `with_choice(TimeOffset, 56)` is +120;
`DEFAULT.choice(ScreenTimeout) == 3`; `with_choice(Brightness, 11)` has level 12; `with_choice(Units, 2) == None`);
`time_offset_wraps_at_midnight` (23:30:15 at +60 gives 00:30:15; 00:10:00 at -330 gives 18:40:00; 23:59:59 at +840
gives 13:59:59; 00:00:00 at -720 gives 12:00:00; 12:00:60 at 0 gives 12:00:60).

- [ ] **Step 2: Run them and see them fail**

Run: `devbox run -- cargo test -p ariadna-core settings`
Expected: compile errors (the module does not exist).

- [ ] **Step 3: Implement `settings.rs` and the `Error` variant**

- [ ] **Step 4: Run the tests**

Run: `devbox run -- cargo test -p ariadna-core`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/core
git commit -m "feature: settings with fixed keys and stored values in core"
```

---

### Task 2: DMS, UTM and units in `core`

**Files:**

- Create: `crates/core/src/geo/mod.rs`, `crates/core/src/geo/dms.rs`, `crates/core/src/geo/utm.rs`,
  `crates/core/src/units.rs`
- Modify: `crates/core/src/lib.rs` (`pub mod geo; pub mod units;`)

**Interfaces:**

- Produces (in `ariadna_core`):
  - `geo::Dms { pub degrees: u8, pub minutes: u8, pub tenths: u16 }` (`tenths`: tenths of a second, 0..=599) and
    `geo::dms(degrees: f64) -> Option<Dms>`: the input is an absolute value, 0..=180; rounds to 0.1" and carries
    into the minutes and the degrees; `None` for NaN, infinity, a negative value or above 180.
  - `geo::Utm { pub zone: u8, pub band: char, pub easting_m: u32, pub northing_m: u32 }` and
    `geo::utm(latitude: f64, longitude: f64) -> Option<Utm>`: WGS84, Krüger series (Karney 2011) in `f64` with
    `libm`; whole metres, rounded to nearest; northing with the 10 000 000 m false northing south of the equator;
    bands C to X without I and O, X spans 72° to 84°; zones 1 to 60 with the Norway (32V: 56° to 64° N, 3° to 12° E)
    and Svalbard (31X, 33X, 35X, 37X) exceptions; longitude 180 is treated as -180. `None` outside -80 <= latitude <
    84, outside -180 <= longitude <= 180, or for NaN.
  - `units::feet(metres: f32) -> f32` (1 ft = 0.3048 m) and `units::miles_per_hour(speed_mps: f32) -> f32`
    (1 mile = 1609.344 m).

- [ ] **Step 1: Write the failing tests**

In `dms.rs`: `dms_rounds_to_a_tenth_of_a_second` (`dms(31.959057)` is 31°57'32.6" (`tenths` 326), `dms(34.799873)` is
34°47'59.5", `dms(0.0)` is 0°00'00.0"); `dms_carries_into_minutes_and_degrees` (`dms(31.99999)` is 32°00'00.0",
`dms(179.9999999)` is 180°00'00.0"); `dms_rejects_what_it_cannot_show` (NaN, infinity, -1.0, 180.001 give `None`).

In `utm.rs`, the reference values come from GeographicLib 2.7
(`nix shell nixpkgs#geographiclib -c GeoConvert -u -p 3`, input `lat lon`, run 2026-12-14); keep this command in a
comment:

```rust
#[test]
fn utm_matches_geographiclib() {
    // (latitude, longitude, zone, band, easting, northing) from GeoConvert -u -p 3
    let cases = [
        (31.959057, 34.799873, 36, 'R', 670095.523, 3537311.920),
        (60.0, 5.0, 32, 'V', 276979.926, 6658157.202),
        (78.0, 15.0, 33, 'X', 500000.000, 8658369.586),
        (-33.8688, 151.2093, 56, 'H', 334368.634, 6250948.345),
        (83.99, -179.99, 1, 'X', 465063.976, 9327884.235),
        (-79.99, 0.0, 31, 'C', 441810.254, 1118029.759),
        (0.0, -180.0, 1, 'N', 166021.443, 0.000),
        (56.0, 3.0, 32, 'V', 126049.971, 6222336.335),
        (37.7749, -122.4194, 10, 'S', 551130.768, 4180998.881),
        (51.4779, -0.0015, 30, 'U', 708213.495, 5707235.660),
    ];
    for (lat, lon, zone, band, easting, northing) in cases {
        let utm = utm(lat, lon).unwrap();
        assert_eq!((utm.zone, utm.band), (zone, band), "{lat} {lon}");
        assert!((f64::from(utm.easting_m) - easting).abs() <= 1.0, "{lat} {lon}: {}", utm.easting_m);
        assert!((f64::from(utm.northing_m) - northing).abs() <= 1.0, "{lat} {lon}: {}", utm.northing_m);
    }
}
```

Also `utm_rounds_the_ride_position` (`utm(31.959057, 34.799873)` gives exactly easting 670096 and northing 3537312)
and `utm_is_none_outside_its_range` (`(84.0, 0.0)`, `(-80.01, 0.0)`, `(f64::NAN, 0.0)`, `(0.0, 180.5)` give `None`;
`(-80.0, 0.0)` gives band `C`; `(0.0, 180.0)` gives zone 1).

In `units.rs`: `feet_and_miles_per_hour` (`feet(69.4)` within 0.01 of 227.69; `feet(0.3048)` within 1e-4 of 1.0;
`miles_per_hour(1.80621)` within 0.001 of 4.0404; `miles_per_hour(0.44704)` within 1e-4 of 1.0).

- [ ] **Step 2: Run them and see them fail**

Run: `devbox run -- cargo test -p ariadna-core geo units`
Expected: compile errors.

- [ ] **Step 3: Implement `dms`, `utm` and the units**

- [ ] **Step 4: Run the tests**

Run: `devbox run -- cargo test -p ariadna-core`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/core
git commit -m "feature: dms, utm and imperial units in core"
```

---

### Task 3: The button decoder

**Files:**

- Create: `crates/core/src/buttons.rs`
- Modify: `crates/core/src/lib.rs` (`pub mod buttons;`)

**Interfaces:**

- Consumes: `time::Instant` (existing).
- Produces (in `ariadna_core::buttons`):
  - `Button { Up, Down, Mode }` with `fn name(self) -> &'static str` (`up`, `down`, `mode`).
  - `ButtonEdge { pub button: Button, pub pressed: bool, pub at: Instant }` (the level read after the edge).
  - `ButtonEvent { Down(Button), Short(Button), Long(Button) }`.
  - `const DEBOUNCE_MS: u64 = 20`, `const LONG_PRESS_MS: u64 = 1_000`.
  - `Decoder` with `fn new() -> Decoder` (all buttons released), `fn edge(&mut self, edge: ButtonEdge)`,
    `fn poll(&mut self, now: Instant) -> Option<ButtonEvent>` (the earliest event due at or before `now`; call again
    until `None`), `fn deadline(&self) -> Option<Instant>` (when the next event can be due), and
    `fn any_down(&self) -> bool` (a button is debounced down).
  - All types derive `Debug`, `Clone`, `Copy`, `PartialEq`.

Rules (design 4.2, pinned here): each button is decoded on its own. A burst of edges ends when 20 ms pass after its
last edge with no new edge of that button; the button's level then becomes the level of that last edge. A burst that
ends in the level the button already had gives nothing. A burst that ends pressed gives `Down` at the end of the burst,
and the press counts from the first edge of the burst. `Long` comes at press start + 1000 ms if the button has not
started a release burst that ends released before then. A release burst that ends released gives `Short` if its first
edge came before press start + 1000 ms and no `Long` came. A `Long` press's release gives nothing. Events come out in
time order across buttons. Edges come in time order (one task records them).

- [ ] **Step 1: Write the failing tests** (in `buttons.rs`; `t(ms)` builds an `Instant`, `edge(b, pressed, ms)` a
      `ButtonEdge`, `drain(decoder, ms)` polls until `None` and returns the events)

```rust
#[test]
fn clean_short_press() {
    let mut d = Decoder::new();
    d.edge(edge(Button::Up, true, 0));
    d.edge(edge(Button::Up, false, 200));
    assert_eq!(drain(&mut d, 220), [ButtonEvent::Down(Button::Up), ButtonEvent::Short(Button::Up)]);
}

#[test]
fn long_press_fires_at_one_second_while_held() {
    let mut d = Decoder::new();
    d.edge(edge(Button::Mode, true, 0));
    assert_eq!(drain(&mut d, 999), [ButtonEvent::Down(Button::Mode)]);
    assert_eq!(d.deadline(), Some(t(1_000)));
    assert_eq!(drain(&mut d, 1_000), [ButtonEvent::Long(Button::Mode)]);
    d.edge(edge(Button::Mode, false, 1_500));
    assert!(drain(&mut d, 1_600).is_empty());
}
```

Also: `bounce_gives_one_press` (Up: pressed 0, released 3, pressed 5, released 8, pressed 12, then released 300,
pressed 304, released 309; `drain(400)` is `[Down(Up), Short(Up)]`); `long_press_counts_from_the_first_edge` (Up:
pressed 0, released 4, pressed 15; `drain(999)` is `[Down]`, `drain(1_000)` is `[Long]`);
`glitch_shorter_than_the_debounce_gives_nothing` (pressed 0, released 10; `drain(100)` is empty);
`late_processing_keeps_edge_times` (pressed 0 and released 300 both fed, then `drain(2_000)` is `[Down, Short]`, no
`Long`); `release_without_a_press_is_ignored` (first edge released 50; `drain(100)` is empty);
`two_buttons_in_time_order` (Up pressed 0, Mode pressed 10, Up released 100, Mode released 1_500; `drain(2_000)` is
`[Down(Up), Down(Mode), Short(Up), Long(Mode)]`); `deadline_follows_the_next_event` (after Up pressed 0 the deadline is
20; after `drain(20)` it is 1_000; after `drain(1_000)` it is `None`); `any_down_follows_the_debounced_level`.

- [ ] **Step 2: Run them and see them fail**

Run: `devbox run -- cargo test -p ariadna-core buttons`
Expected: compile errors.

- [ ] **Step 3: Implement the decoder**

- [ ] **Step 4: Run the tests**

Run: `devbox run -- cargo test -p ariadna-core`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/core
git commit -m "feature: button decoder with debounce and long press in core"
```

---

### Task 4: The `App`: screens, buttons, screen off and timeout

**Files:**

- Modify: `crates/core/src/app.rs` (split into `app/mod.rs` and submodules where it helps), `crates/core/tests/app.rs`,
  `crates/ui/src/status_bar.rs`, `crates/ui/src/position.rs`, `crates/ui/tests/snapshots.rs` (the `Snapshot`
  literals), `firmware/src/main.rs` (the `App::new` call)
- Create: `crates/core/tests/app_buttons.rs`

**Interfaces:**

- Consumes: `Settings`, `SettingKey` (Task 1), `Button`, `ButtonEdge`, `ButtonEvent`, `Decoder` (Task 3).
- Produces (in `ariadna_core::app`):
  - `Event { Gnss(GnssUpdate), Tick, Button(ButtonEdge) }`.
  - `Screen { Map, Position, Trip, Navigate, Settings }` with `fn next(self) -> Screen` (Map → Position → Trip →
    Navigate → Settings → Map) and `fn name(self) -> &'static str` (`map`, `position`, `trip`, `navigate`,
    `settings`).
  - `Menu { Values { key: SettingKey, highlight: usize }, About }` (Task 5 opens them).
  - `ScreenPower { On { level: u8 }, Off }`.
  - `Effects { pub render: bool, pub screen: Option<ScreenPower>, pub save_settings: bool, pub press:
Option<ButtonEvent> }` and `const NONE: Effects`.
  - `const SETTINGS_ROWS: usize = 6` (the five keys, then About), `const SAVE_FALLBACK_MS: u64 = 2_000`.
  - `Snapshot { pub gnss: GnssState, pub last: Option<GnssUpdate>, pub screen: Screen, pub menu: Option<Menu>,
pub settings_row: usize, pub settings: Settings, pub screen_on: bool }` and `const START: Snapshot` (`Waiting`,
    no update, Map, no menu, row 0, `Settings::DEFAULT`, on).
  - `App`: `fn new(settings: Settings, now: Instant) -> App`, `fn handle(&mut self, event: Event, now: Instant) ->
Effects`, `fn deadline(&self) -> Option<Instant>`, `fn settings(&self) -> Settings`, `fn snapshot(&self) ->
Snapshot`.

Rules for this task (design 4.3, 4.4):

- `handle` feeds an edge to the decoder, then applies at most one decoded event that is due at `now`, and reports it
  in `Effects.press` (`Down` events are applied but not reported). When more events are due, `deadline()` is at or
  before `now`, so the main loop calls `handle(Event::Tick, now)` again at once.
- `deadline()` is the earliest of: the decoder's deadline, the screen timeout (last edge + timeout, while the screen
  is on, no button is down and the timeout is not `Never`), and the save fallback (Task 5).
- Short Mode: next screen, `render`. Long Mode: screen off (`screen: Some(Off)`, no render). Up and Down, short or
  long, on Map, Position, Trip and Navigate: nothing (`Effects::NONE` apart from `press`).
- While off: a `Down` of any button turns the screen on (`screen: Some(On { level: brightness })`, `render: true`), and
  the `Short` or `Long` of that same press is swallowed. GNSS updates and ticks never render while off. The GNSS
  silence rule of M2 keeps running.
- The screen timeout counts from the last edge of any button. At the deadline a tick turns the screen off.

- [ ] **Step 1: Update the existing tests and write the failing ones**

`crates/core/tests/app.rs`: `App::new(Settings::DEFAULT, t(0.0))`, and the `Snapshot` comparisons on `gnss` and `last`
only (or with `..Snapshot::START`). `ui` call sites build `Snapshot { gnss, last, ..Snapshot::START }`.

`crates/core/tests/app_buttons.rs` (helpers: `press(app, button, from_ms, to_ms)` feeds a clean press and release,
calls `handle(Tick)` at each deadline up to `to_ms + 20`, and returns the `Effects` of the call whose `press` is the
`Short` or `Long` of that button, or `Effects::NONE`; `long(app, button, from_ms)` is `press` held for 1 500 ms;
`edge(button, pressed, ms)` builds a `ButtonEdge`; `t(ms)` an `Instant`):

```rust
#[test]
fn short_mode_goes_through_the_five_screens() {
    let mut app = App::new(Settings::DEFAULT, t(0));
    assert_eq!(app.snapshot().screen, Screen::Map);
    for (i, screen) in [Screen::Position, Screen::Trip, Screen::Navigate, Screen::Settings, Screen::Map]
        .into_iter().enumerate()
    {
        let effects = press(&mut app, Button::Mode, 1_000 * i as u64, 1_000 * i as u64 + 100);
        assert!(effects.render);
        assert_eq!(effects.press, Some(ButtonEvent::Short(Button::Mode)));
        assert_eq!(app.snapshot().screen, screen);
    }
}

#[test]
fn long_press_fires_without_another_event() {
    let mut app = App::new(Settings::DEFAULT, t(0));
    app.handle(Event::Button(edge(Button::Mode, true, 0)), t(0));
    assert_eq!(app.deadline(), Some(t(20)));
    app.handle(Event::Tick, t(20));
    assert_eq!(app.deadline(), Some(t(1_000)));
    let effects = app.handle(Event::Tick, t(1_000));
    assert_eq!(effects.screen, Some(ScreenPower::Off));
    assert_eq!(effects.press, Some(ButtonEvent::Long(Button::Mode)));
    assert!(!app.snapshot().screen_on);
}
```

Also: `starts_on_map_with_the_screen_on`; `up_and_down_do_nothing_on_the_four_screens` (no render, no screen change,
for short and long presses on Map, Position, Trip, Navigate); `any_press_turns_the_screen_on_and_does_nothing_else`
(after a long Mode: a short Up gives `On { level: 16 }` and a render at its `Down`, and its `Short` changes nothing;
the screen stays Map); `long_mode_that_wakes_does_not_turn_off_again` (off, then Mode held 1 500 ms: on at its `Down`,
its `Long` swallowed, still on); `gnss_updates_do_not_render_while_off`; `screen_timeout_turns_the_screen_off`
(default 2 min: a press released at 100 ms gives a deadline of 120 100 ms, and the tick there gives `Off`);
`held_button_keeps_the_screen_on` (Up held from 0 to 200 000 ms: no `Off`); `never_timeout_has_no_deadline`
(`ScreenTimeout::Never`, nothing pressed: `deadline()` is `None`); `edges_handled_late_give_a_short_press` (Mode
pressed at 0 and released at 300, both handled at 2 000 ms: `Short`, next screen, no `Off`).

- [ ] **Step 2: Run them and see them fail**

Run: `devbox run -- cargo test -p ariadna-core --test app_buttons`
Expected: compile errors.

- [ ] **Step 3: Implement, and fix the call sites in `ui` and `firmware/src/main.rs`**

`main.rs` only changes to `App::new(Settings::DEFAULT, gnss::now())`; Task 10 rewrites the loop.

- [ ] **Step 4: Run all checks**

Run: `devbox run -- just test` and `devbox run -- just check`
Expected: PASS; no reference PNG changes.

- [ ] **Step 5: Commit**

```bash
git add crates firmware
git commit -m "feature: app with five screens, button presses, screen off and timeout"
```

---

### Task 5: The `App`: Settings list, value menus, About and saves

**Files:**

- Modify: `crates/core/src/app.rs` (or its submodules)
- Create: `crates/core/tests/app_settings.rs`

**Interfaces:**

- Consumes: everything of Task 4, `Settings::choice_count`, `choice`, `with_choice` (Task 1).
- Produces: the behaviour below; no new public names beyond Task 4.

Rules (design 4.4, 4.5, 4.6):

- On Settings with no menu: short Up and Down move `settings_row` (0..=5), no wrap; a long Up on rows 0 to 4 opens
  `Menu::Values { key: SettingKey::ALL[row], highlight: settings.choice(key) }`, on row 5 `Menu::About`; a long Down
  does nothing; short Mode goes to Map and keeps `settings_row`; long Mode turns the screen off.
- In `Menu::Values`: short Up and Down move `highlight` (0..choice_count), no wrap; short Mode picks: the settings
  become `with_choice(key, highlight)`, the menu closes, and a changed value starts a pending save; long Mode closes
  without a change; long Up and long Down do nothing. Each change of the snapshot renders.
- Brightness preview: in the Brightness menu each move gives `screen: Some(On { level: highlight + 1 })`; a long Mode
  gives `On` with the saved level; a pick keeps the picked level (already shown).
- `Menu::About`: short or long Mode closes it; Up and Down do nothing.
- Screen off (long Mode outside a menu, or the timeout) closes any menu without a change. After it the screen comes
  back on the same screen, with the saved brightness.
- Saves: after a change, the next `Event::Gnss` gives `save_settings: true`; without one, the tick at change +
  2 000 ms does (that time is part of `deadline()`). Several changes before the save give one save. A pick of the
  value that is already saved starts no save.

- [ ] **Step 1: Write the failing tests** (`crates/core/tests/app_settings.rs`, with the `press`, `long`, `edge` and
      `t` helpers of Task 4 (copy them or share them in `tests/common/mod.rs`); `at_settings()` makes an `App` with
      `Settings::DEFAULT` and reaches Settings with four short Mode presses before 5 000 ms)

```rust
#[test]
fn menu_pick_saves_after_the_next_gnss_update() {
    let mut app = at_settings();
    let now = 10_000;
    press(&mut app, Button::Down, now, now + 100);
    press(&mut app, Button::Down, now + 1_000, now + 1_100);
    long(&mut app, Button::Up, now + 2_000);
    assert_eq!(app.snapshot().menu,
        Some(Menu::Values { key: SettingKey::TimeOffset, highlight: 48 }));
    press(&mut app, Button::Down, now + 4_000, now + 4_100);
    let effects = press(&mut app, Button::Mode, now + 5_000, now + 5_100);
    assert!(effects.render && !effects.save_settings);
    assert_eq!(app.settings().time_offset.minutes(), 15);
    assert_eq!(app.snapshot().menu, None);
    let effects = app.handle(Event::Gnss(GnssUpdate::EMPTY), t(now + 5_600));
    assert!(effects.save_settings);
}
```

Also: `without_gnss_the_save_comes_after_2_s` (pick at T, no GNSS: `deadline()` is T + 2 000, the tick there saves, a
later GNSS update does not save again); `picking_the_saved_value_saves_nothing`; `several_changes_give_one_save`;
`long_mode_closes_the_menu_without_a_change`; `brightness_previews_and_restores` (saved 16: Up twice in the
Brightness menu gives `On { level: 15 }` then `On { level: 14 }`, long Mode gives `On { level: 16 }` and the setting
stays 16); `brightness_pick_keeps_the_level`; `about_opens_on_its_row_and_closes_with_mode`;
`lists_do_not_wrap` (Up on row 0 and Down on row 5 change nothing; Up at highlight 0 and Down at the last choice
change nothing); `settings_row_is_kept_when_leaving`; `screen_off_closes_the_menu`;
`value_menu_opens_on_the_saved_value` (with +02:00 saved, the Time offset menu opens at 56);
`long_up_and_down_in_a_menu_do_nothing`; `long_mode_in_a_menu_does_not_turn_the_screen_off`.

- [ ] **Step 2: Run them and see them fail**

Run: `devbox run -- cargo test -p ariadna-core --test app_settings`
Expected: FAIL.

- [ ] **Step 3: Implement**

- [ ] **Step 4: Run all checks**

Run: `devbox run -- just test` and `devbox run -- just check`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/core
git commit -m "feature: settings list, value menus, about and saves in the app"
```

---

### Task 6: Position screen and status bar follow the settings

**Files:**

- Modify: `crates/ui/src/position.rs`, `crates/ui/src/status_bar.rs`, `crates/ui/src/fonts.rs` (only if a font is
  added), `crates/ui/tests/snapshots.rs`, `THIRD_PARTY_NOTICES.md` (only if a font is added)

**Interfaces:**

- Consumes: `Snapshot.settings` (Task 4), `TimeOffset::apply` (Task 1), `geo::dms`, `geo::utm`, `units::feet`,
  `units::miles_per_hour` (Task 2).
- Produces: `draw_position` and `StatusBar::from_snapshot` keep their signatures and read `snapshot.settings`.

Formats (design 4.7):

- Coordinates: Decimal as in M2. DMS: `31°57'32.6" N` and `34°47'59.5" E` (two-digit minutes and seconds). UTM: line
  1 `36R 670096 E` (zone, band, easting), line 2 `3537312 N` (northing). Where `utm` is `None`, the two lines are
  decimal degrees. Each format uses a font in which its widest line fits between the 8 px margins: DMS
  `179°59'59.9" W` (14 characters) does not fit the 16 px `COORDINATES` font, so DMS uses a narrower one (the 12 px
  `VALUE` font fits: 168 px); keep `COORDINATES` for decimal and UTM.
- Imperial: altitude in whole feet clamped to -9999..=99999 with unit `ft`; speed in mph with one decimal up to 999.9
  with unit `mph`; accuracy `±` whole feet from 1 to 999 with unit `ft`. Metric as in M2.
- Time offset: the status bar clock and the time row show `TimeOffset::apply` of the update time. The time row label
  is `TIME UTC` at offset 0, otherwise `TIME UTC+02:00` or `TIME UTC-05:30` (ASCII hyphen-minus). `shown_time` stays
  UTC (the log line uses it).

- [ ] **Step 1: Write the failing tests**

In `position.rs`: `dms_lines` (the ride position gives `["31°57'32.6\" N", "34°47'59.5\" E"]`; `-33.8688, 151.2093`
gives `33°52'07.7" S` and `151°12'33.5" E`); `utm_lines` (the ride position gives `["36R 670096 E", "3537312 N"]`);
`outside_utm_shows_decimal_degrees` (latitude 84.5 with UTM selected gives the decimal lines);
`imperial_rows` (the ride update with `Units::Imperial`: altitude `228` `ft`, speed `4.0` `mph`, accuracy `±N` `ft`
with N the metric accuracy of the update divided by 0.3048 and rounded);
`time_label_shows_the_offset` (0 gives `TIME UTC`, +120 `TIME UTC+02:00`, -330 `TIME UTC-05:30`, +840
`TIME UTC+14:00`); `time_row_applies_the_offset` (06:34:25 at +120 shows `08:34:25`); and `assert_fits` for the widest
DMS (`-89.99999, -179.99999`), UTM (`-79.99, 179.9`) and imperial (`altitude 30000 m`, `speed 1000 m/s`,
`accuracy 1500 m`) snapshots.

In `status_bar.rs`: `status_bar_clock_applies_the_offset` (23:30 at +60 shows 00:30).

In `tests/snapshots.rs`: `position_dms`, `position_utm`, `position_imperial`, `position_offset` (the ride update with
the setting; offset +120).

- [ ] **Step 2: Run them and see them fail**

Run: `devbox run -- cargo test -p ariadna-ui`
Expected: FAIL.

- [ ] **Step 3: Implement, then write the new references**

Run: `devbox run -- just ui::bless`, then `devbox run -- cargo test -p ariadna-ui`.
Expected: PASS; `git status` shows only the four new PNGs. A changed existing PNG (above all `position_ride.png`) is a
regression: fix it.

- [ ] **Step 4: (user) Review the four PNGs**

Show the user `crates/ui/tests/snapshots/position_dms.png`, `position_utm.png`, `position_imperial.png` and
`position_offset.png` (their paths; the user opens them). Apply what they ask, bless again.

- [ ] **Step 5: Commit**

```bash
git add crates/ui THIRD_PARTY_NOTICES.md
git commit -m "feature: position screen in dms, utm, imperial units and local time"
```

---

### Task 7: Settings, value menu, About and placeholder screens

**Files:**

- Create: `crates/ui/src/screen.rs` (`draw_screen`), `crates/ui/src/settings.rs`, `crates/ui/src/menu.rs`,
  `crates/ui/src/about.rs`, `crates/ui/src/placeholder.rs`
- Modify: `crates/ui/src/lib.rs`, `crates/ui/src/colors.rs`, `crates/ui/tests/snapshots.rs`

**Interfaces:**

- Consumes: `Snapshot`, `Screen`, `Menu`, `SETTINGS_ROWS` (Tasks 4, 5), `Settings`, `SettingKey`, `with_choice`
  (Task 1), `draw_position` (Task 6).
- Produces (in `ariadna_ui`): `fn draw_screen<D: DrawTarget<Color = Rgb565>>(target: &mut D, snapshot: &Snapshot,
version: &str) -> Result<(), DrawError<D::Error>>`: clears the target, then draws the open menu if there is one,
  otherwise the current screen (Position through `draw_position`), always with the status bar.

Look (design 3.4 and 4.10, the user picked these from mockups; fonts are those of M1 and M2):

- Settings: title `Settings` (large) under the status bar, a rule, then six 54 px rows like the Position rows: grey
  `LABEL` font on the left (`COORDINATES`, `UNITS`, `TIME OFFSET`, `BRIGHTNESS`, `SCREEN TIMEOUT`, `ABOUT`), the value
  in `VALUE` font on the right (`Decimal`/`DMS`/`UTM`, `Metric`/`Imperial`, `UTC+02:00`/`UTC-05:30`/`UTC+00:00`,
  `12 / 16`, `Never`/`30 s`/`1 min`/`2 min`/`5 min`/`10 min`, and `>` for About). The highlighted row is filled
  white with black text (`colors::HIGHLIGHT` and `colors::HIGHLIGHT_TEXT`). If the rows do not fit, the list scrolls
  so that the highlight stays visible.
- Value menu: a small grey `SETTINGS`, the setting's name large (`Coordinates`, `Units`, `Time offset`, `Brightness`,
  `Screen timeout`), a rule, then one row for each value (the same texts as the list) with as many as fit, scrolled
  so that the highlight stays visible; the saved value has a green dot (`colors::SAVED_MARK`, the `FIX_3D` green) in
  front of it; the highlight is the white row. A hint line at the bottom, above a rule: `MODE pick` on the left,
  `hold MODE back` on the right.
- About: small grey `SETTINGS`, `About` large, a rule, then label and value pairs: `VERSION` / `Ariadna {version}`,
  `BATTERY` / `--` (M3b fills it), `MAP DATA` / `© OpenStreetMap contributors`, `FONTS` / `Spleen © Frederic Cambus,
BSD-2-Clause. X11 misc-fixed, public domain` (wrapped), and the hint line with only `hold MODE back`.
- Placeholders: the name large in the middle (`MAP`, `TRIP`, `NAVIGATE`) and grey lines under it: `The offline map` /
  `comes in M4`, `Track and statistics` / `come in M6`, `Waypoints and routes` / `come in M7`.

- [ ] **Step 1: Write the failing tests**

In `settings.rs` (unit): `value_texts_follow_the_design` (each text above from the matching `Settings`);
`rows_fit` (every label and the widest value of each row keep 4 px between them and 4 px to the right edge).

In `tests/snapshots.rs` (each with the ride update, `GnssState::Receiving`, so the status bar shows `3D 9`, `06:34`,
`--%` as in Wokwi): `settings_ride` (row 0), `settings_about_row` (row 5, `Dms`, `Imperial`, +120, 12, Never so that
every value text differs from the default), `menu_time_offset_ride` (`Menu::Values { key: TimeOffset, highlight: 49
}`, default settings), `menu_brightness` (saved 12, highlight 11), `menu_coordinates` (saved Utm, highlight 0), `about`
(version `0.1.0`), `map_placeholder`, `trip_placeholder`, `navigate_placeholder`, and
`draw_screen_position_is_position_ride` (Position through `draw_screen` matches `position_ride.png` exactly).

- [ ] **Step 2: Run them and see them fail**

Run: `devbox run -- cargo test -p ariadna-ui`
Expected: FAIL.

- [ ] **Step 3: Implement, then write the new references**

Run: `devbox run -- just ui::bless`, then `devbox run -- cargo test -p ariadna-ui`.
Expected: PASS; only new PNGs in `git status`.

- [ ] **Step 4: (user) Review the PNGs**

Show the user the nine new PNG paths. Apply what they ask, bless again.

- [ ] **Step 5: Commit**

```bash
git add crates/ui
git commit -m "feature: settings, value menu, about and placeholder screens"
```

---

### Task 8: Charger set-up first in the start-up

**Files:**

- Create: `firmware/src/board/sy6970.rs`
- Modify: `firmware/src/board/mod.rs`, `firmware/src/main.rs`

**Interfaces:**

- Produces (in the firmware):
  - `board::sy6970::Sy6970` with `fn new(i2c: I2c<'static, Blocking>) -> Sy6970` and `fn set_up(&mut self) ->
Result<SetUp, Error>`; `SetUp { pub chip: u8, pub charge_current_ma: u16, pub watchdog_off: bool }` read back
    after the writes; `Error { I2c(esp_hal::i2c::master::Error), UnknownChip(u8) }` with `Display`.
  - `const ADDRESS: u8 = 0x6A`, `const CHARGE_CURRENT_MA: u16 = 192`.

`set_up` (Global Constraints, design 4.9): read REG14; bits 1:0 not 0 is `UnknownChip(value)` and nothing is written.
Then read-modify-write REG07 (bits 5:4 to 00), REG04 (bits 6:0 to 3, bit 7 kept), REG02 (bits 7 and 6 set). Read
REG04 and REG07 back into `SetUp` (current = (REG04 & 0x7F) × 64, watchdog off when REG07 bits 5:4 are 00).

`main.rs`: right after `logging::init` and the banner, before the heap: I2C0 blocking at 100 kHz on SDA GPIO5 and
SCL GPIO6 (`expect` for the configuration), `set_up`, then the info line
`battery: charger set up (REG14 0xNN, 192 mA, watchdog off)` with the read-back values, or the warning
`battery: no charger: {error}`. The `Sy6970` is dropped after the set-up in M3a (M3b keeps it for the battery task).

- [ ] **Step 1: Write `sy6970.rs` and the start-up step**

- [ ] **Step 2: Build and check**

Run: `devbox run -- just firmware::build` and `devbox run -- just check`
Expected: both pass.

- [ ] **Step 3: Flash the board and read the boot lines**

Run: `sg dialout -c 'devbox run -- bash -c "cd firmware && espflash flash --chip esp32s3 target/xtensa-esp32s3-none-elf/release/ariadna-firmware"'`,
then `sg dialout -c 'python3 /tmp/claude-1000/s/095340711354/scratchpad/bootlog.py 15'` (write the reader of "Where
this plan runs" first).
Expected: `battery: charger set up (REG14 0x.., 192 mA, watchdog off)` before `boot ok`, then the M2 lines. A warning
instead: record the error and stop and report (design 7: the chip may differ).

- [ ] **Step 4: Commit**

```bash
git add firmware
git commit -m "feature: charger set to 192 mA with the watchdog off first in the start-up"
```

---

### Task 9: Settings storage in flash

**Files:**

- Create: `firmware/src/settings.rs`
- Modify: `firmware/Cargo.toml`, `firmware/Cargo.lock`, `firmware/src/main.rs`, `wokwi/mod.just` (only if needed)

**Interfaces:**

- Consumes: `Settings`, `SettingKey`, `StoredValue`, `ValueKind` (Task 1).
- Produces (in the firmware):
  - `settings::Store` with `async fn open(flash: FLASH<'static>) -> Result<Store, Error>` (finds the `nvs` data
    partition through `esp_bootloader_esp_idf::partitions::read_partition_table` and `find_partition`, makes a
    `FlashRegion`, wraps it in `BlockingAsync`, makes a `MapStorage<u8, _, _>` over the whole partition, logs
    `settings: nvs at 0xOFFSET, N bytes`), `async fn load(&mut self) -> Settings`, `async fn save(&mut self, settings:
&Settings)`.
  - `async fn settings::load(flash: FLASH<'static>) -> (Option<Store>, Settings)`: `open` then `load`; on an `open`
    error it logs `settings: no storage: {error}` and returns `(None, Settings::DEFAULT)`.
  - `settings::Error` (the crate's error enum for storage: partition table, no `nvs` partition, flash, storage).

Dependencies: `sequential-storage = "8.0.2"`, `embassy-embedded-hal = "0.6.0"` (default features off if it allows),
and the feature `embedded-storage` on `esp-bootloader-esp-idf`. If `embassy-embedded-hal` 0.6 pulls a second
`embassy-sync` or `embedded-storage-async`, replace it with a local adapter of about 20 lines that implements the async
`NorFlash` traits over the blocking region, and record that in the task report. If `sequential-storage` does not build
or run on Xtensa, stop and report (design 7).

`load` (design 4.6): fetch each key of `SettingKey::ALL` with the type of its `kind()`; a missing key keeps the
default; a value that `set_stored` rejects keeps the default and logs `settings: bad value for <name>, default used`.
If a fetch reports the storage corrupted (after the crate's own repair), erase the whole partition once, log
`settings: unreadable, erased`, and return `Settings::DEFAULT`. `load` remembers the stored value of each key.

`save`: store only the keys whose `stored()` value differs from what `load` or the last `save` remembered; log
`settings saved` when it wrote something; a failure logs `settings: save failed: {error}` and keeps the old memory, so
the next save tries again.

`main.rs`: `settings::load(peripherals.FLASH)` after `boot ok` and before the GNSS executor and task start (the erase
must not cost GNSS bytes; today `main.rs` starts GNSS before the display, so move the GNSS start after the settings).
The backlight comes on at the loaded brightness (`set_level`). Until Task 10 the loaded settings go into
`App::new` and nothing saves.

- [ ] **Step 1: Check the APIs**

In `.devbox/.cargo/registry/src/*/`: `sequential-storage-8.0.2` (`MapStorage::new`, `MapConfig::new`, `Cache`,
`fetch_item`, `store_item`, `erase_all`, the `Error` variants for corruption), `esp-bootloader-esp-idf-0.7.0`
(`read_partition_table`, `PARTITION_TABLE_MAX_LEN`, `PartitionType::Data(DataPartitionSubType::Nvs)`,
`as_flash_region`), `esp-hal-1.3.0/src/flash/mod.rs` (`Flash::new(FLASH, Config)`), and the data buffer alignment
that `FlashRegion` needs (`WRITE_SIZE` 4).

- [ ] **Step 2: Write `settings.rs` and the start-up changes**

- [ ] **Step 3: Build and check**

Run: `devbox run -- just firmware::build` and `devbox run -- just check`
Expected: both pass.

- [ ] **Step 4: Flash the board and read the boot lines twice**

Flash as in Task 8, read 15 s, then reset again with the reader and read 15 s.
Expected: first boot `settings: nvs at 0x9000, 24576 bytes` (or the table's real values) and, if the partition held
old data, `settings: unreadable, erased`; second boot the same `nvs` line and no erase warning. Record the lines.

- [ ] **Step 5: See what Wokwi does with flash**

Run: `devbox run -- just wokwi::expect "display ok"` (one Wokwi run; count it)
Expected: exit 0. Record which settings line the log shows: `settings: nvs at ...` (Wokwi has a partition table) or
`settings: no storage: ...` (it does not; the settings stay in RAM in Wokwi, design 4.6). Either is fine for M3a.

- [ ] **Step 6: Commit**

```bash
git add firmware
git commit -m "feature: settings stored in the nvs partition with sequential-storage"
```

---

### Task 10: Buttons task and the main loop with the new `App`

**Files:**

- Create: `firmware/src/board/buttons.rs`, `firmware/src/buttons.rs`, `firmware/src/clock.rs`
- Modify: `firmware/src/main.rs`, `firmware/src/gnss.rs` (use `clock::now` and `clock::at`),
  `firmware/src/board/mod.rs`, `firmware/src/board/st7796.rs`, `firmware/src/board/backlight.rs`, `wokwi/diagram.json`

**Interfaces:**

- Consumes: `App`, `Event`, `Effects`, `ScreenPower`, `Snapshot`, `Screen`, `Menu` (Tasks 4, 5), `ButtonEdge`,
  `Button`, `ButtonEvent` (Task 3), `draw_screen` (Task 7), `settings::Store` (Task 9).
- Produces (in the firmware):
  - `clock::now() -> ariadna_core::time::Instant` and `async fn clock::at(deadline: Instant)`, both moved unchanged
    from `gnss.rs` (`at` already waits forever for `u64::MAX` ms, so the main loop passes
    `app.deadline().unwrap_or(Instant::from_millis(u64::MAX))`).
  - `board::buttons::Buttons` with `fn new(up: GPIO12<'static>, down: GPIO16<'static>, mode: GPIO0<'static>) ->
Buttons` (inputs with pull-ups; this signature is the GPIO-to-role table of main spec 7.2), `fn pressed(&self) ->
[(Button, bool); 3]` (low is pressed), `async fn wait_for_edge(&mut self)` (any edge on any of the three).
  - `buttons::EDGES: Channel<CriticalSectionRawMutex, ButtonEdge, 32>` and
    `#[embassy_executor::task] async fn buttons::run(buttons: Buttons)`.

The buttons task: read the three levels once at start (no edges for them). Then loop: `wait_for_edge`, read all three
levels, and send one `ButtonEdge { button, pressed, at: clock::now() }` for each button whose level differs from the
last one sent. Reading all three after every wake means an edge that comes while the task re-arms is not lost.
A full channel drops the new edge and logs `buttons: dropped an edge` (warn), once until an edge goes through again.
It runs on the GNSS `InterruptExecutor`. If an async GPIO wait does not wake a task there (Wokwi in Task 11 shows it),
stop and report (design 7).

The main loop (design 4.11): after `display ok` and the 2 s hold, make the `App` with the loaded settings, render the
first screen, then loop: `select` over `gnss::UPDATES.receive()`, `buttons::EDGES.receive()`, the 1 s `Ticker` and
`clock::at(app.deadline())` (the last two give `Event::Tick`); `app.handle(event, clock::now())`; then apply in this
order:

1. `effects.press`: log `button <name> short` or `button <name> long`.
2. `effects.screen`: `Off` → `backlight.off().await`, `display.sleep().await`, log `screen off`. `On` while off →
   `display.wake().await`, render, `backlight.set_level(level)`, log `screen on`. `On` while on →
   `backlight.set_level(level)`.
3. `effects.render` (and the screen is on, and step 2 did not just render): `draw_screen(&mut frame, &snapshot,
env!("CARGO_PKG_VERSION"))`, `flush`. After the flush, log the view when it changed since the last flushed view:
   `screen <name>` for Map, Position, Trip and Navigate; `screen settings row N`; `menu <name> N` for a value menu
   (N the highlight); `menu about`. `position HH:MM:SS` after each Position flush and `frame N ms` every 10 renders
   stay.
4. `effects.save_settings`: `store.save(&app.settings()).await` when there is a store.

Display and backlight errors log at error level and the loop goes on. Renders and flushes are never inside a `select`.

Held over from M1 (design 4.16): `St7796::command` sets CS high through a drop guard, so a dropped future cannot leave
it low; `Backlight::off` sets `level` to 0 before its wait. Remove the `#[expect(dead_code)]` attributes that no longer
apply.

Wokwi diagram (design 4.12): three `wokwi-pushbutton` parts `btn_up` (GPIO12, key `ArrowUp`), `btn_down` (GPIO16, key
`ArrowDown`), `btn_mode` (GPIO0, key `m`); contact `1.l` to the GPIO, `2.l` to a GND pin of the board; bounce left on
(the default). Look up the board's pin names for GPIO0, 12 and 16 and its free GND pins in the existing diagram and the
Wokwi ESP32-S3 DevKitC-1 part.

- [ ] **Step 1: Write the code and the diagram**

- [ ] **Step 2: Build and check**

Run: `devbox run -- just firmware::build`, `devbox run -- just check`, `devbox run -- just wokwi::chips`
Expected: all pass.

- [ ] **Step 3: (user) Flash the board and press the buttons (the agent reads the log)**

Flash as in Task 8, start `sg dialout -c 'devbox run -- just firmware::monitor'` in the background, and ask the user
to press Mode once briefly and hold Up for 2 s.
Expected: `button mode short`, `screen position`, `button up long`. Anything else: stop and report.

- [ ] **Step 4: Commit**

```bash
git add firmware wokwi/diagram.json
git commit -m "feature: buttons task and main loop with screens, menus, screen off and saves"
```

---

### Task 11: Wokwi scenarios

**Files:**

- Modify: `wokwi/scenarios/position.yaml`
- Create: `wokwi/scenarios/screens.yaml`

**Interfaces:**

- Consumes: the log lines of Task 10, the parts `lcd`, `btn_mode`, `btn_up`, `btn_down`, the references
  `position_ride.png`, `settings_ride.png`, `menu_time_offset_ride.png` (Tasks 6, 7).

A short press in a scenario is `set-control` `pressed` 1, `delay: 200ms`, `pressed` 0; a long press holds for
`1500ms`. Use `name:` (not `control:`) in `set-control`.

`position.yaml`: `wait-serial: "screen map"`, a short Mode press, `wait-serial: "screen position"`, then the M2 steps
(`wait-serial: "position 06:34:25"`, screenshot against `position_ride.png`).

`screens.yaml`: `wait-serial: "screen map"`; short Mode; `wait-serial: "position 06:34:25"` (the clock now shows
06:34, as in the references); three short Mode presses with `wait-serial` for `screen trip`, `screen navigate`,
`screen settings row 0`; screenshot against `settings_ride.png`; two short Down presses with `wait-serial` for
`screen settings row 1` and `screen settings row 2`; a long Up press and `wait-serial: "menu time offset 48"`; a
short Down press and `wait-serial: "menu time offset 49"`; screenshot against `menu_time_offset_ride.png`.

- [ ] **Step 1: Write both scenarios**

- [ ] **Step 2: Run them**

Run: `devbox run -- just wokwi::run position`, then `devbox run -- just wokwi::run screens`, then
`devbox run -- just wokwi::run display` (three Wokwi runs; check the count first; M3a total at most 6)
Expected: all exit 0. A `Screenshot mismatch` or a timeout: read the log, fix with a host test first where the fault is
in `core` or `ui`, and run again within the budget. If the clock in the screenshot has moved past 06:34, take the
screenshots earlier or add the minute to the host references, and say so in the report.

- [ ] **Step 3: Commit**

```bash
git add wokwi/scenarios
git commit -m "feature: wokwi scenarios press the buttons and compare the settings screens"
```

---

### Task 12: Board check (M3a)

**Files:** none (results go into the task report and Task 13).

- [ ] **Step 1: Flash and read the boot lines**

Flash as in Task 8 and read 20 s with the reader.
Expected: `battery: charger set up ...` before `boot ok`, `settings: nvs at ...`, no erase warning (Task 9 erased
already), `display ok`, `screen map`, no `ERROR`.

- [ ] **Step 2: (user) Go through design 4.14, first table**

With `just firmware::monitor` running (the agent reads the log), ask the user to do each row and say what they see:

| Check       | The user does                                                                                  | Expected                                                                                                     |
| ----------- | ---------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------ |
| Positions   | Presses the right top, right bottom, left bottom button once each                              | `button up short`, `button down short`, `button mode short` in that order                                    |
| Presses     | A short and a 2 s press on each button                                                         | One line each; the long one appears while the button is still down                                           |
| Screens     | Mode five times                                                                                | Map, Position, Trip, Navigate, Settings, Map                                                                 |
| Settings    | Each setting changed once; Position checked after each                                         | DMS, UTM, imperial units and the offset on Position; brightness previews while moving and stays after a pick |
| Screen off  | A long Mode press; any button; then timeout 30 s and wait                                      | Off; on without another action; off after 30 s                                                               |
| Persistence | RESET, then the power switch off and on, then `just firmware::flash` again (the agent flashes) | The changed settings stay each time                                                                          |
| Stays alive | Two minutes of use                                                                             | No `ERROR`, panic or restart                                                                                 |

If a position is wrong (the README frame meant the board turned sideways), swap the roles in `Buttons::new` and its
call (one table) and check again.

- [ ] **Step 3: Record the results**

Write each row's result into the task report, with the date.

---

### Task 13: Records and docs

**Files:**

- Modify: `docs/specs/2026-12-12-ariadna-v1-design.md`, `AGENTS.md`, `README.md`
- Vault (separate repo `~/code/second-brain`): `Projects/Ariadna/Decisions/Five screens and three buttons.md`; create
  `Projects/Ariadna/Decisions/Store each setting under its own key.md` and
  `Projects/Ariadna/Decisions/Set the clock with a UTC offset.md`

Main spec, M3a's part of design 4.15:

- 2.1: the button positions from the LilyGO README (RESET left top, GPIO0 left bottom, GPIO12 right top, GPIO16 right
  bottom, screen facing you), the button-order fact confirmed by the Task 12 check (with the date), and the SY6970
  set-up at start (watchdog off, 192 mA).
- 4: `sequential-storage` 8.0.2 on the `nvs` partition, `embassy-embedded-hal` 0.6.0 (or the local adapter of Task
  9).
- 5.1: the events and effects of M3a (`Event::Button`, `Effects { render, screen, save_settings, press }`,
  `deadline`).
- 5.2: one channel for each producer (GNSS, buttons), the main loop's `select`.
- 7.1: time offset instead of time zone; the settings that exist after M3a; the Settings list and the value menu.
- 7.2: Mode GPIO0, Up GPIO12, Down GPIO16; the long press fires at 1 s while held; the rules of design 4.4.
- 2.2: add the pending check "a settings save while the module streams gives no bad checksums".
- 9.1: the three pushbuttons with bounce on.

`AGENTS.md`: the layout (the new `core`, `ui` and `firmware` files) and any new commands. `README.md`: the state after
M3a (buttons, five screens, settings, screen off; the battery comes in M3b; the Wokwi scenarios `position` and
`screens`).

Vault (in the style of the other decision notes; status `accepted`, decided 2026-12-14; commit in `~/code/second-brain`
locally, no push):

- "Five screens and three buttons": the roles become Mode GPIO0 (left bottom), Up GPIO12 (right top), Down GPIO16
  (right bottom), with the reason (Up and Down on one side, easy with gloves; any of the three can wake from deep
  sleep) and the date. Keep the old text visible as changed, not deleted.
- "Store each setting under its own key": design 3.1.
- "Set the clock with a UTC offset": design 3.2.

- [ ] **Step 1: Write the doc changes**

- [ ] **Step 2: Format and check**

Run: `devbox run -- just fmt` and `devbox run -- just check`
Expected: pass.

- [ ] **Step 3: Commit both repos**

```bash
git add docs AGENTS.md README.md
git commit -m "docs: m3a buttons, screens and settings in the spec, agents and readme"
cd ~/code/second-brain && git add "Projects/Ariadna/Decisions" && git commit -m "ariadna: m3a decisions on buttons, settings and the clock"
```
