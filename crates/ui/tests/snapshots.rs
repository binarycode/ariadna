use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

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
fn display_test() {
    let mut bytes = vec![0xAA; buffer_len(SCREEN_WIDTH, SCREEN_HEIGHT)];
    let mut frame = Framebuffer::new(&mut bytes, SCREEN_WIDTH, SCREEN_HEIGHT).expect("frame size");
    draw_display_test(&mut frame).expect("draw display test");
    assert_snapshot("display_test", &frame);
}
