use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use ariadna_core::app::GnssState;
use ariadna_core::app::Menu;
use ariadna_core::app::Screen;
use ariadna_core::app::Snapshot;
use ariadna_core::battery::BatteryReading;
use ariadna_core::battery::BatteryState;
use ariadna_core::battery::ChargeState;
use ariadna_core::battery::Gauge;
use ariadna_core::gnss::Date;
use ariadna_core::gnss::Fix as GnssFix;
use ariadna_core::gnss::GnssUpdate;
use ariadna_core::gnss::Item;
use ariadna_core::gnss::Merger;
use ariadna_core::gnss::Position;
use ariadna_core::gnss::Splitter;
use ariadna_core::gnss::TimeOfDay;
use ariadna_core::settings::Brightness;
use ariadna_core::settings::CoordinateFormat;
use ariadna_core::settings::ScreenTimeout;
use ariadna_core::settings::SettingKey;
use ariadna_core::settings::Settings;
use ariadna_core::settings::TimeOffset;
use ariadna_core::settings::Units;
use ariadna_ui::Battery;
use ariadna_ui::Clock;
use ariadna_ui::Fix;
use ariadna_ui::Framebuffer;
use ariadna_ui::SCREEN_HEIGHT;
use ariadna_ui::SCREEN_WIDTH;
use ariadna_ui::STATUS_BAR_HEIGHT;
use ariadna_ui::StatusBar;
use ariadna_ui::buffer_len;
use ariadna_ui::draw_display_test;
use ariadna_ui::draw_position;
use ariadna_ui::draw_screen;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::pixelcolor::Rgb888;
use embedded_graphics::prelude::*;

const WIDTH: u16 = 222;

/// Compares the frame with `tests/snapshots/<name>.png`. `ARIADNA_BLESS=1`
/// writes the reference instead.
fn assert_snapshot(name: &str, frame: &Framebuffer) {
    let reference = format!("{}/tests/snapshots/{name}.png", env!("CARGO_MANIFEST_DIR"));
    let actual = rgb_bytes(frame);
    let (width, height) = (u32::from(frame.width()), u32::from(frame.height()));

    if std::env::var_os("ARIADNA_BLESS").is_some_and(|value| value == "1") {
        write_png(&reference, width, height, &actual);
        return;
    }
    if !Path::new(&reference).exists() {
        panic!("missing reference {reference}, run just ui::bless");
    }

    let (expected_width, expected_height, expected) = read_png(&reference);
    if (expected_width, expected_height) != (width, height) {
        let actual_path = reference.replace(".png", ".actual.png");
        write_png(&actual_path, width, height, &actual);
        panic!("{name}: size is {width}x{height}, reference is {expected_width}x{expected_height}, see {actual_path}");
    }

    let differences: Vec<usize> = (0..actual.len() / 3)
        .filter(|&pixel| actual[pixel * 3..pixel * 3 + 3] != expected[pixel * 3..pixel * 3 + 3])
        .collect();
    if let Some(&first) = differences.first() {
        let actual_path = reference.replace(".png", ".actual.png");
        write_png(&actual_path, width, height, &actual);
        let colour = |bytes: &[u8]| format!("{:?}", &bytes[first * 3..first * 3 + 3]);
        panic!(
            "{name}: {} pixels differ, first at ({}, {}): actual {}, reference {}, see {actual_path}",
            differences.len(),
            first as u32 % width,
            first as u32 / width,
            colour(&actual),
            colour(&expected),
        );
    }
}

fn rgb_bytes(frame: &Framebuffer) -> Vec<u8> {
    let mut bytes = Vec::new();
    for y in 0..frame.height() {
        for x in 0..frame.width() {
            let pixel = frame.pixel(x, y).unwrap_or(Rgb565::BLACK);
            let rgb = Rgb888::from(pixel);
            bytes.extend([rgb.r(), rgb.g(), rgb.b()]);
        }
    }
    bytes
}

fn write_png(path: &str, width: u32, height: u32, rgb: &[u8]) {
    let file = BufWriter::new(File::create(path).expect("create png"));
    let mut encoder = png::Encoder::new(file, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("write png header");
    writer.write_image_data(rgb).expect("write png data");
}

fn read_png(path: &str) -> (u32, u32, Vec<u8>) {
    let decoder = png::Decoder::new(std::io::BufReader::new(File::open(path).expect("open png")));
    let mut reader = decoder.read_info().expect("read png header");
    let mut buffer = vec![0; reader.output_buffer_size().expect("png size")];
    let info = reader.next_frame(&mut buffer).expect("read png data");
    buffer.truncate(info.buffer_size());
    (info.width, info.height, buffer)
}

fn check_status_bar(name: &str, bar: StatusBar) {
    let mut bytes = vec![0xAA; buffer_len(WIDTH, STATUS_BAR_HEIGHT)];
    let mut frame = Framebuffer::new(&mut bytes, WIDTH, STATUS_BAR_HEIGHT).expect("frame size");
    bar.draw(&mut frame).expect("draw status bar");
    assert_snapshot(name, &frame);
}

#[test]
fn status_bar_start() {
    check_status_bar("status_bar_start", StatusBar::START);
}

#[test]
fn status_bar_typical() {
    check_status_bar("status_bar_typical", StatusBar {
        fix: Fix::ThreeD,
        satellites: 9,
        recording: true,
        clock: Some(Clock::new(12, 34).unwrap()),
        battery: Battery::Level(87),
    });
}

#[test]
fn status_bar_no_gnss() {
    check_status_bar("status_bar_no_gnss", StatusBar {
        fix: Fix::NoGnss,
        satellites: 0,
        recording: false,
        clock: None,
        battery: Battery::Unknown,
    });
}

#[test]
fn status_bar_searching() {
    check_status_bar("status_bar_searching", StatusBar {
        fix: Fix::None,
        satellites: 4,
        recording: false,
        clock: None,
        battery: Battery::Charging,
    });
}

#[test]
fn status_bar_low() {
    check_status_bar("status_bar_low", StatusBar {
        fix: Fix::TwoD,
        satellites: 5,
        recording: false,
        clock: Some(Clock::new(18, 5).unwrap()),
        battery: Battery::Level(9),
    });
}

#[test]
fn status_bar_widest() {
    check_status_bar("status_bar_widest", StatusBar {
        fix: Fix::None,
        satellites: 99,
        recording: true,
        clock: Some(Clock::new(23, 59).unwrap()),
        battery: Battery::Level(100),
    });
}

#[test]
fn status_bar_at_20() {
    check_status_bar("status_bar_at_20", StatusBar {
        fix: Fix::ThreeD,
        satellites: 9,
        recording: false,
        clock: Some(Clock::new(12, 34).unwrap()),
        battery: Battery::Level(20),
    });
}

#[test]
fn status_bar_fault() {
    check_status_bar("status_bar_fault", StatusBar {
        fix: Fix::ThreeD,
        satellites: 9,
        recording: false,
        clock: Some(Clock::new(12, 34).unwrap()),
        battery: Battery::Fault,
    });
}

#[test]
fn display_test() {
    let mut bytes = vec![0xAA; buffer_len(SCREEN_WIDTH, SCREEN_HEIGHT)];
    let mut frame = Framebuffer::new(&mut bytes, SCREEN_WIDTH, SCREEN_HEIGHT).expect("frame size");
    draw_display_test(&mut frame).expect("draw display test");
    assert_snapshot("display_test", &frame);
}

fn check_position(name: &str, snapshot: Snapshot) {
    let mut bytes = vec![0xAA; buffer_len(SCREEN_WIDTH, SCREEN_HEIGHT)];
    let mut frame = Framebuffer::new(&mut bytes, SCREEN_WIDTH, SCREEN_HEIGHT).expect("frame size");
    draw_position(&mut frame, &snapshot).expect("draw position");
    assert_snapshot(name, &frame);
}

/// The burst that the Wokwi `gnss` chip sends at second 30 of the ride.
fn ride_update() -> GnssUpdate {
    let burst = include_bytes!("data/position_ride.nmea");
    let mut splitter = Splitter::new();
    let mut merger = Merger::new();
    for &byte in burst {
        if let Some(Item::Nmea(sentence)) = splitter.push(byte) {
            assert_eq!(merger.sentence(sentence), None, "the burst is one second");
        }
    }
    merger.end_of_burst().expect("an update at the end of the burst")
}

/// What the Wokwi `sy6970` chip gives at its default 3900 mV.
fn ride_battery() -> BatteryState {
    Gauge::new()
        .reading(BatteryReading {
            vbat_mv: Some(3904),
            usb: false,
            charge: ChargeState::NotCharging,
        })
        .expect("a state for the first reading")
}

#[test]
fn position_ride() {
    check_position("position_ride", Snapshot {
        gnss: GnssState::Receiving,
        last: Some(ride_update()),
        battery: ride_battery(),
        ..Snapshot::START
    });
}

fn check_ride(name: &str, settings: Settings) {
    check_position(name, Snapshot {
        gnss: GnssState::Receiving,
        last: Some(ride_update()),
        settings,
        ..Snapshot::START
    });
}

#[test]
fn position_dms() {
    check_ride("position_dms", Settings {
        coordinates: CoordinateFormat::Dms,
        ..Settings::DEFAULT
    });
}

#[test]
fn position_utm() {
    check_ride("position_utm", Settings {
        coordinates: CoordinateFormat::Utm,
        ..Settings::DEFAULT
    });
}

#[test]
fn position_imperial() {
    check_ride("position_imperial", Settings {
        units: Units::Imperial,
        ..Settings::DEFAULT
    });
}

#[test]
fn position_offset() {
    check_ride("position_offset", Settings {
        time_offset: TimeOffset::from_minutes(120).expect("a valid offset"),
        ..Settings::DEFAULT
    });
}

#[test]
fn position_no_fix() {
    check_position("position_no_fix", Snapshot {
        gnss: GnssState::Receiving,
        last: Some(GnssUpdate {
            date: Date::new(2025, 11, 12),
            time: TimeOfDay::new(6, 33, 55),
            fix: GnssFix::NoFix,
            satellites_used: Some(0),
            satellites_in_view: Some(7),
            ..GnssUpdate::EMPTY
        }),
        ..Snapshot::START
    });
}

#[test]
fn position_no_data() {
    check_position("position_no_data", Snapshot {
        gnss: GnssState::Silent,
        last: Some(ride_update()),
        ..Snapshot::START
    });
}

/// The widest text of every row. `widest` in `src/position.rs` has the same
/// values.
#[test]
fn position_widest() {
    check_position("position_widest", Snapshot {
        gnss: GnssState::Receiving,
        last: Some(GnssUpdate {
            date: None,
            time: TimeOfDay::new(23, 59, 59),
            fix: GnssFix::ThreeD,
            position: Some(Position {
                latitude: -89.99999,
                longitude: -122.41942,
            }),
            altitude_m: Some(-418.4),
            speed_mps: Some(34.278),
            course_deg: Some(337.0),
            accuracy_m: Some(1500.0),
            satellites_used: Some(32),
            satellites_in_view: Some(64),
        }),
        ..Snapshot::START
    });
}

fn check_screen(name: &str, snapshot: Snapshot) {
    let mut bytes = vec![0xAA; buffer_len(SCREEN_WIDTH, SCREEN_HEIGHT)];
    let mut frame = Framebuffer::new(&mut bytes, SCREEN_WIDTH, SCREEN_HEIGHT).expect("frame size");
    draw_screen(&mut frame, &snapshot, "0.1.0").expect("draw screen");
    assert_snapshot(name, &frame);
}

fn ride(screen: Screen) -> Snapshot {
    Snapshot {
        gnss: GnssState::Receiving,
        last: Some(ride_update()),
        battery: ride_battery(),
        screen,
        ..Snapshot::START
    }
}

#[test]
fn settings_ride() {
    check_screen("settings_ride", Snapshot {
        battery: BatteryState::Usb {
            charge: ChargeState::FastCharge,
        },
        ..ride(Screen::Settings)
    });
}

#[test]
fn settings_about_row() {
    check_screen("settings_about_row", Snapshot {
        settings_row: 5,
        settings: Settings {
            coordinates: CoordinateFormat::Dms,
            units: Units::Imperial,
            time_offset: TimeOffset::from_minutes(120).expect("a valid offset"),
            brightness: Brightness::from_level(12).expect("a valid level"),
            screen_timeout: ScreenTimeout::Never,
        },
        ..ride(Screen::Settings)
    });
}

#[test]
fn menu_time_offset_ride() {
    check_screen("menu_time_offset_ride", Snapshot {
        menu: Some(Menu::Values {
            key: SettingKey::TimeOffset,
            highlight: 49,
        }),
        battery: BatteryState::Usb {
            charge: ChargeState::FastCharge,
        },
        ..ride(Screen::Settings)
    });
}

#[test]
fn menu_brightness() {
    check_screen("menu_brightness", Snapshot {
        menu: Some(Menu::Values {
            key: SettingKey::Brightness,
            highlight: 11,
        }),
        settings: Settings {
            brightness: Brightness::from_level(12).expect("a valid level"),
            ..Settings::DEFAULT
        },
        ..ride(Screen::Settings)
    });
}

#[test]
fn menu_screen_timeout() {
    check_screen("menu_screen_timeout", Snapshot {
        menu: Some(Menu::Values {
            key: SettingKey::ScreenTimeout,
            highlight: 3,
        }),
        ..ride(Screen::Settings)
    });
}

#[test]
fn menu_coordinates() {
    check_screen("menu_coordinates", Snapshot {
        menu: Some(Menu::Values {
            key: SettingKey::Coordinates,
            highlight: 0,
        }),
        settings: Settings {
            coordinates: CoordinateFormat::Utm,
            ..Settings::DEFAULT
        },
        ..ride(Screen::Settings)
    });
}

#[test]
fn about() {
    check_screen("about", Snapshot {
        menu: Some(Menu::About),
        battery: BatteryState::Unknown,
        ..ride(Screen::Settings)
    });
}

#[test]
fn about_battery() {
    check_screen("about_battery", Snapshot {
        menu: Some(Menu::About),
        ..ride(Screen::Settings)
    });
}

#[test]
fn about_usb_charging() {
    check_screen("about_usb_charging", Snapshot {
        menu: Some(Menu::About),
        battery: BatteryState::Usb {
            charge: ChargeState::FastCharge,
        },
        ..ride(Screen::Settings)
    });
}

#[test]
fn map_placeholder() {
    check_screen("map_placeholder", ride(Screen::Map));
}

#[test]
fn trip_placeholder() {
    check_screen("trip_placeholder", ride(Screen::Trip));
}

#[test]
fn navigate_placeholder() {
    check_screen("navigate_placeholder", ride(Screen::Navigate));
}

#[test]
fn draw_screen_position_is_position_ride() {
    check_screen("position_ride", ride(Screen::Position));
}
