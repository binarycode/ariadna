//! The Position screen, layout A of design 4.9: the coordinates on top, then
//! one row for each value, the label on the left and the value on the right.
//! It draws only from the snapshot (no state, no clock), so the same snapshot
//! always gives the same pixels.

use alloc::format;
use alloc::string::String;

use ariadna_core::app::GnssState;
use ariadna_core::app::Snapshot;
use ariadna_core::geo;
use ariadna_core::gnss::Fix as GnssFix;
use ariadna_core::gnss::GnssUpdate;
use ariadna_core::gnss::TimeOfDay;
use ariadna_core::settings::CoordinateFormat;
use ariadna_core::settings::TimeOffset;
use ariadna_core::settings::Units;
use ariadna_core::units;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::PrimitiveStyle;
use embedded_graphics::primitives::Rectangle;
use u8g2_fonts::FontRenderer;
use u8g2_fonts::types::FontColor;
use u8g2_fonts::types::VerticalPosition;

use crate::DrawError;
use crate::StatusBar;
use crate::colors;
use crate::fonts;

/// Left and right margin of the texts and the rules.
pub(crate) const MARGIN: i32 = 8;
/// Between a value and its unit.
const UNIT_GAP: i32 = 6;
/// Baselines of the latitude and the longitude.
const COORDINATE_BASELINES: [i32; 2] = [53, 85];
/// Baseline of `NO GNSS DATA`, halfway between the coordinate lines.
const NO_DATA_BASELINE: i32 = (COORDINATE_BASELINES[0] + COORDINATE_BASELINES[1]) / 2;
/// The rule under the coordinates.
const RULE_Y: i32 = 101;
/// The seven rows fill the screen below the rule: 102 + 7 × 54 = 480.
const FIRST_ROW_TOP: i32 = 102;
pub(crate) const ROW_HEIGHT: i32 = 54;
/// From the top of a row to the baseline of its texts. The value digits
/// (15 px) sit in the middle of the row above its rule.
pub(crate) const ROW_BASELINE: i32 = 34;
/// Below this speed the course is noise.
const MIN_COURSE_SPEED_KMH: f32 = 1.0;

const DASHES: &str = "--";
const SPEED_DASHES: &str = "--.-";
const COORDINATE_DASHES: &str = "--.-----°";
const TIME_DASHES: &str = "--:--:--";
const NO_DATA: &str = "NO GNSS DATA";

/// Clears the target and draws the status bar and the Position screen of the
/// snapshot.
pub fn draw_position<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    snapshot: &Snapshot,
) -> Result<(), DrawError<D::Error>> {
    let width = target.bounding_box().size.width as i32;
    let screen = Screen::from_snapshot(snapshot);
    let coordinate_font = coordinate_font(snapshot.settings.coordinates);

    target.clear(Rgb565::BLACK).map_err(DrawError::Target)?;
    StatusBar::from_snapshot(snapshot).draw(target)?;

    match &screen.coordinates {
        Coordinates::Lines(lines) => {
            for (line, baseline) in lines.iter().zip(COORDINATE_BASELINES) {
                let span = coordinate_span(line, snapshot.settings.coordinates);
                draw_text(target, coordinate_font, line, span.start, baseline, colors::TEXT)?;
            }
        }
        Coordinates::NoData => draw_text(
            target,
            &fonts::COORDINATES,
            NO_DATA,
            MARGIN,
            NO_DATA_BASELINE,
            colors::FIX_NONE,
        )?,
    }
    draw_rule(target, RULE_Y, width, colors::RULE)?;

    for (index, row) in screen.rows.iter().enumerate() {
        let top = FIRST_ROW_TOP + index as i32 * ROW_HEIGHT;
        let baseline = top + ROW_BASELINE;
        let layout = row.layout(width);
        draw_text(
            target,
            &fonts::LABEL,
            &row.label,
            layout.label.start,
            baseline,
            colors::LABEL,
        )?;
        draw_text(
            target,
            &fonts::VALUE,
            &row.value,
            layout.value.start,
            baseline,
            colors::TEXT,
        )?;
        if let Some((unit, span)) = row.unit.zip(layout.unit) {
            draw_text(target, &fonts::LABEL, unit, span.start, baseline, colors::LABEL)?;
        }
        if index + 1 < screen.rows.len() {
            draw_rule(target, top + ROW_HEIGHT - 1, width, colors::ROW_RULE)?;
        }
    }
    Ok(())
}

/// The time that the screen shows: none while GNSS is silent.
pub fn shown_time(snapshot: &Snapshot) -> Option<TimeOfDay> {
    shown_update(snapshot).and_then(|update| update.time)
}

/// The update that the screen shows: none while GNSS is silent, whatever came
/// before.
fn shown_update(snapshot: &Snapshot) -> Option<GnssUpdate> {
    match snapshot.gnss {
        GnssState::Silent => None,
        GnssState::Waiting | GnssState::Receiving => snapshot.last,
    }
}

#[derive(Debug)]
#[derive(PartialEq)]
enum Coordinates {
    Lines([String; 2]),
    NoData,
}

#[derive(Debug)]
#[derive(PartialEq)]
struct Row {
    label: String,
    value: String,
    unit: Option<&'static str>,
}

/// The texts of the screen below the status bar.
#[derive(Debug)]
#[derive(PartialEq)]
struct Screen {
    coordinates: Coordinates,
    rows: [Row; 7],
}

impl Screen {
    fn from_snapshot(snapshot: &Snapshot) -> Screen {
        let update = shown_update(snapshot);
        let settings = &snapshot.settings;
        let imperial = settings.units == Units::Imperial;
        // Without a fix, the values that come from the position are dashes.
        let fixed = update.filter(|update| update.fix != GnssFix::NoFix);
        let or_dashes = |text: Option<String>| text.unwrap_or_else(|| String::from(DASHES));

        let coordinates = match snapshot.gnss {
            GnssState::Silent => Coordinates::NoData,
            GnssState::Waiting | GnssState::Receiving => {
                Coordinates::Lines(match fixed.and_then(|update| update.position) {
                    Some(position) => coordinate_lines(position.latitude, position.longitude, settings.coordinates),
                    None => [String::from(COORDINATE_DASHES), String::from(COORDINATE_DASHES)],
                })
            }
        };

        Screen {
            coordinates,
            rows: [
                Row {
                    label: String::from("ALTITUDE"),
                    value: or_dashes(fixed.and_then(|update| update.altitude_m).map(|altitude| {
                        if imperial {
                            altitude_feet_text(altitude)
                        } else {
                            altitude_text(altitude)
                        }
                    })),
                    unit: Some(if imperial { "ft" } else { "m" }),
                },
                Row {
                    label: String::from("SPEED"),
                    value: fixed.and_then(|update| update.speed_mps).map_or_else(
                        || String::from(SPEED_DASHES),
                        |speed| {
                            if imperial {
                                speed_mph_text(speed)
                            } else {
                                speed_text(speed)
                            }
                        },
                    ),
                    unit: Some(if imperial { "mph" } else { "km/h" }),
                },
                Row {
                    label: String::from("COURSE"),
                    value: or_dashes(fixed.and_then(|update| course_text(update.course_deg?, update.speed_mps?))),
                    unit: None,
                },
                Row {
                    label: String::from("ACCURACY"),
                    value: or_dashes(fixed.and_then(|update| update.accuracy_m).map(|accuracy| {
                        if imperial {
                            accuracy_feet_text(accuracy)
                        } else {
                            accuracy_text(accuracy)
                        }
                    })),
                    unit: Some(if imperial { "ft" } else { "m" }),
                },
                Row {
                    label: String::from("SATELLITES"),
                    value: satellites_text(
                        update.and_then(|update| update.satellites_used),
                        update.and_then(|update| update.satellites_in_view),
                    ),
                    unit: None,
                },
                Row {
                    label: String::from("FIX"),
                    value: or_dashes(update.map(|update| String::from(fix_text(update.fix)))),
                    unit: None,
                },
                Row {
                    label: time_label(settings.time_offset),
                    value: time_text(shown_time(snapshot).map(|time| settings.time_offset.apply(time))),
                    unit: None,
                },
            ],
        }
    }
}

/// The pixel columns that a text takes by its advance width, `end` excluded.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
struct Span {
    start: i32,
    end: i32,
}

impl Span {
    fn starting_at(start: i32, font: &FontRenderer, text: &str) -> Span {
        Span {
            start,
            end: start + text_width(font, text),
        }
    }

    fn ending_at(end: i32, font: &FontRenderer, text: &str) -> Span {
        Span {
            start: end - text_width(font, text),
            end,
        }
    }
}

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
struct RowLayout {
    label: Span,
    value: Span,
    unit: Option<Span>,
}

impl Row {
    /// The label from the left margin; the value, then its unit, up to the
    /// right margin.
    fn layout(&self, width: i32) -> RowLayout {
        let right = width - MARGIN;
        let unit = self.unit.map(|unit| Span::ending_at(right, &fonts::LABEL, unit));
        let value_end = unit.map_or(right, |unit| unit.start - UNIT_GAP);
        RowLayout {
            label: Span::starting_at(MARGIN, &fonts::LABEL, &self.label),
            value: Span::ending_at(value_end, &fonts::VALUE, &self.value),
            unit,
        }
    }
}

fn coordinate_span(line: &str, format: CoordinateFormat) -> Span {
    Span::starting_at(MARGIN, coordinate_font(format), line)
}

/// DMS lines are 14 characters wide, too wide for the 16 px font.
fn coordinate_font(format: CoordinateFormat) -> &'static FontRenderer {
    match format {
        CoordinateFormat::Dms => &fonts::VALUE,
        CoordinateFormat::Decimal | CoordinateFormat::Utm => &fonts::COORDINATES,
    }
}

pub(crate) fn text_width(font: &FontRenderer, text: &str) -> i32 {
    font.get_rendered_dimensions(text, Point::zero(), VerticalPosition::Baseline)
        .map(|dimensions| dimensions.advance.x)
        .unwrap_or(0)
}

pub(crate) fn draw_text<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    font: &FontRenderer,
    text: &str,
    x: i32,
    baseline: i32,
    color: Rgb565,
) -> Result<(), DrawError<D::Error>> {
    font.render(
        text,
        Point::new(x, baseline),
        VerticalPosition::Baseline,
        FontColor::Transparent(color),
        target,
    )?;
    Ok(())
}

/// A 1 px horizontal line between the margins.
pub(crate) fn draw_rule<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    y: i32,
    width: i32,
    color: Rgb565,
) -> Result<(), DrawError<D::Error>> {
    let length = (width - 2 * MARGIN).max(0) as u32;
    Rectangle::new(Point::new(MARGIN, y), Size::new(length, 1))
        .into_styled(PrimitiveStyle::with_fill(color))
        .draw(target)
        .map_err(DrawError::Target)
}

/// Rounds half away from zero. `as` saturates values beyond `i32`.
fn round(value: f32) -> i32 {
    if value < 0.0 {
        (value - 0.5) as i32
    } else {
        (value + 0.5) as i32
    }
}

fn latitude_text(latitude: f64) -> String {
    coordinate_text(latitude, 90.0, 'N', 'S')
}

fn longitude_text(longitude: f64) -> String {
    coordinate_text(longitude, 180.0, 'E', 'W')
}

/// Decimal degrees with 5 decimals (about 1 m) and the hemisphere letter.
/// Dashes beyond `limit` and for NaN.
fn coordinate_text(degrees: f64, limit: f64, positive: char, negative: char) -> String {
    if !(-limit..=limit).contains(&degrees) {
        return String::from(COORDINATE_DASHES);
    }
    let hemisphere = if degrees < 0.0 { negative } else { positive };
    format!("{:.5}° {hemisphere}", degrees.abs())
}

/// The two coordinate lines in the chosen format. UTM outside its zones (and
/// DMS out of range) fall back to decimal degrees.
fn coordinate_lines(latitude: f64, longitude: f64, format: CoordinateFormat) -> [String; 2] {
    let decimal = || [latitude_text(latitude), longitude_text(longitude)];
    match format {
        CoordinateFormat::Decimal => decimal(),
        CoordinateFormat::Dms => match (dms_text(latitude, 90.0, 'N', 'S'), dms_text(longitude, 180.0, 'E', 'W')) {
            (Some(latitude), Some(longitude)) => [latitude, longitude],
            _ => decimal(),
        },
        CoordinateFormat::Utm => match geo::utm(latitude, longitude) {
            Some(utm) => [
                format!("{}{} {} E", utm.zone, utm.band, utm.easting_m),
                format!("{} N", utm.northing_m),
            ],
            None => decimal(),
        },
    }
}

/// `31°57'32.6" N`, or `None` beyond `limit` and for NaN.
fn dms_text(degrees: f64, limit: f64, positive: char, negative: char) -> Option<String> {
    if !(-limit..=limit).contains(&degrees) {
        return None;
    }
    let hemisphere = if degrees < 0.0 { negative } else { positive };
    let dms = geo::dms(if degrees < 0.0 { -degrees } else { degrees })?;
    Some(format!(
        "{}°{:02}'{:02}.{}\" {hemisphere}",
        dms.degrees,
        dms.minutes,
        dms.tenths / 10,
        dms.tenths % 10,
    ))
}

/// Whole feet from -9999 to 99999; the unit is drawn apart.
fn altitude_feet_text(altitude_m: f32) -> String {
    if !altitude_m.is_finite() {
        return String::from(DASHES);
    }
    format!("{}", round(units::feet(altitude_m)).clamp(-9999, 99999))
}

/// mph with one decimal, up to 999.9; the unit is drawn apart.
fn speed_mph_text(speed_mps: f32) -> String {
    if !speed_mps.is_finite() {
        return String::from(SPEED_DASHES);
    }
    let tenths = round(units::miles_per_hour(speed_mps) * 10.0).clamp(0, 9999);
    format!("{}.{}", tenths / 10, tenths % 10)
}

/// Whole feet from 1 to 999; the unit is drawn apart.
fn accuracy_feet_text(accuracy_m: f32) -> String {
    if !accuracy_m.is_finite() {
        return String::from(DASHES);
    }
    format!("±{}", round(units::feet(accuracy_m)).clamp(1, 999))
}

/// `TIME UTC`, or `TIME UTC+02:00` with the offset.
fn time_label(offset: TimeOffset) -> String {
    if offset.minutes() == 0 {
        return String::from("TIME UTC");
    }
    format!("TIME {}", offset_text(offset))
}

/// `UTC+02:00`, `UTC-05:30`, `UTC+00:00`.
pub(crate) fn offset_text(offset: TimeOffset) -> String {
    let minutes = offset.minutes();
    let sign = if minutes < 0 { '-' } else { '+' };
    let minutes = minutes.unsigned_abs();
    format!("UTC{sign}{:02}:{:02}", minutes / 60, minutes % 60)
}

/// Whole metres from -999 to 9999; the unit is drawn apart.
fn altitude_text(altitude: f32) -> String {
    if !altitude.is_finite() {
        return String::from(DASHES);
    }
    format!("{}", round(altitude).clamp(-999, 9999))
}

/// km/h with one decimal, up to 999.9; the unit is drawn apart.
fn speed_text(speed_mps: f32) -> String {
    if !speed_mps.is_finite() {
        return String::from(SPEED_DASHES);
    }
    let tenths = round(speed_mps * 36.0).clamp(0, 9999);
    format!("{}.{}", tenths / 10, tenths % 10)
}

/// Whole degrees and the compass point, or `None` below 1 km/h.
fn course_text(course: f32, speed_mps: f32) -> Option<String> {
    let moving = speed_mps.is_finite() && speed_mps * 3.6 >= MIN_COURSE_SPEED_KMH;
    if !moving || !course.is_finite() {
        return None;
    }
    let degrees = round(course).rem_euclid(360);
    Some(format!("{degrees}° {}", compass_point(degrees)))
}

/// The 45° sector centred on a point of the compass, for 0..360 degrees.
fn compass_point(degrees: i32) -> &'static str {
    match degrees {
        23..=67 => "NE",
        68..=112 => "E",
        113..=157 => "SE",
        158..=202 => "S",
        203..=247 => "SW",
        248..=292 => "W",
        293..=337 => "NW",
        _ => "N",
    }
}

/// Whole metres from 1 to 999; the unit is drawn apart.
fn accuracy_text(accuracy: f32) -> String {
    if !accuracy.is_finite() {
        return String::from(DASHES);
    }
    format!("±{}", round(accuracy).clamp(1, 999))
}

fn satellites_text(used: Option<u8>, in_view: Option<u8>) -> String {
    let count = |count: Option<u8>| count.map_or_else(|| String::from(DASHES), |count| format!("{}", count.min(99)));
    format!("{} / {}", count(used), count(in_view))
}

fn fix_text(fix: GnssFix) -> &'static str {
    match fix {
        GnssFix::NoFix => "NO FIX",
        GnssFix::TwoD => "2D",
        GnssFix::ThreeD => "3D",
    }
}

fn time_text(time: Option<TimeOfDay>) -> String {
    match time {
        Some(time) => format!("{:02}:{:02}:{:02}", time.hours(), time.minutes(), time.seconds()),
        None => String::from(TIME_DASHES),
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;
    use alloc::vec::Vec;

    use ariadna_core::gnss::Date;
    use ariadna_core::gnss::Position;
    use ariadna_core::settings::Settings;

    use super::*;
    use crate::Framebuffer;
    use crate::SCREEN_HEIGHT;
    use crate::SCREEN_WIDTH;
    use crate::buffer_len;

    /// The `position_widest` snapshot of `tests/snapshots.rs`, with the same
    /// values.
    fn widest() -> Snapshot {
        Snapshot {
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
        }
    }

    fn fixed(update: GnssUpdate) -> Snapshot {
        Snapshot {
            gnss: GnssState::Receiving,
            last: Some(GnssUpdate {
                fix: GnssFix::ThreeD,
                ..update
            }),
            ..Snapshot::START
        }
    }

    fn draw(snapshot: &Snapshot) -> Result<(), DrawError<core::convert::Infallible>> {
        let mut bytes = vec![0u8; buffer_len(SCREEN_WIDTH, SCREEN_HEIGHT)];
        let mut frame = Framebuffer::new(&mut bytes, SCREEN_WIDTH, SCREEN_HEIGHT).unwrap();
        draw_position(&mut frame, snapshot)
    }

    fn values(screen: &Screen) -> Vec<&str> {
        screen.rows.iter().map(|row| row.value.as_str()).collect()
    }

    /// Labels end at least 4 px before their values, values and units end at
    /// least 4 px before the right edge.
    fn assert_fits(snapshot: &Snapshot) {
        let width = i32::from(SCREEN_WIDTH);
        let screen = Screen::from_snapshot(snapshot);
        if let Coordinates::Lines(lines) = &screen.coordinates {
            for line in lines {
                let span = coordinate_span(line, snapshot.settings.coordinates);
                assert!(span.start >= 4, "{line:?} starts at {}", span.start);
                assert!(span.end <= width - 4, "{line:?} ends at {}", span.end);
            }
        }
        for row in &screen.rows {
            let layout = row.layout(width);
            assert!(
                layout.label.end + 4 <= layout.value.start,
                "{}: label ends at {}, value {:?} starts at {}",
                row.label,
                layout.label.end,
                row.value,
                layout.value.start,
            );
            let end = layout.unit.map_or(layout.value.end, |unit| unit.end);
            assert!(end <= width - 4, "{}: {:?} ends at {end}", row.label, row.value);
        }
    }

    #[test]
    fn coordinate_text_has_five_decimals_and_the_hemisphere() {
        assert_eq!(latitude_text(31.959057), "31.95906° N");
        assert_eq!(latitude_text(-33.8688), "33.86880° S");
        assert_eq!(longitude_text(34.799873), "34.79987° E");
        assert_eq!(longitude_text(-122.41942), "122.41942° W");
        assert_eq!(latitude_text(0.0), "0.00000° N");
        assert_eq!(longitude_text(0.0), "0.00000° E");
    }

    #[test]
    fn altitude_text_shows_whole_metres() {
        assert_eq!(altitude_text(69.4), "69");
        assert_eq!(altitude_text(-418.4), "-418");
        assert_eq!(altitude_text(8848.0), "8848");
    }

    #[test]
    fn speed_text_shows_km_per_hour_with_one_decimal() {
        assert_eq!(speed_text(5.111), "18.4");
        assert_eq!(speed_text(34.278), "123.4");
    }

    #[test]
    fn course_text_shows_degrees_and_the_compass_point() {
        assert_eq!(course_text(42.0, 5.0).as_deref(), Some("42° NE"));
        assert_eq!(course_text(277.07, 1.806).as_deref(), Some("277° W"));
        assert_eq!(course_text(359.6, 5.0).as_deref(), Some("0° N"));
        assert_eq!(course_text(22.4, 5.0).as_deref(), Some("22° N"));
        assert_eq!(course_text(22.5, 5.0).as_deref(), Some("23° NE"));
        assert_eq!(course_text(42.0, 0.27), None);
    }

    #[test]
    fn compass_points_are_45_degree_sectors_centred_on_north() {
        for (first, last, point) in [
            (0, 22, "N"),
            (23, 67, "NE"),
            (68, 112, "E"),
            (113, 157, "SE"),
            (158, 202, "S"),
            (203, 247, "SW"),
            (248, 292, "W"),
            (293, 337, "NW"),
            (338, 359, "N"),
        ] {
            for degrees in [first, last] {
                let expected = alloc::format!("{degrees}° {point}");
                assert_eq!(course_text(degrees as f32, 5.0), Some(expected));
            }
        }
    }

    #[test]
    fn accuracy_text_shows_whole_metres_from_1_to_999() {
        assert_eq!(accuracy_text(2.766), "±3");
        assert_eq!(accuracy_text(0.2), "±1");
        assert_eq!(accuracy_text(1500.0), "±999");
    }

    #[test]
    fn satellites_text_shows_used_and_in_view() {
        assert_eq!(satellites_text(Some(9), Some(14)), "9 / 14");
        assert_eq!(satellites_text(None, Some(7)), "-- / 7");
        assert_eq!(satellites_text(Some(120), Some(200)), "99 / 99");
    }

    #[test]
    fn fix_text_names_the_fix() {
        assert_eq!(fix_text(GnssFix::NoFix), "NO FIX");
        assert_eq!(fix_text(GnssFix::TwoD), "2D");
        assert_eq!(fix_text(GnssFix::ThreeD), "3D");
    }

    #[test]
    fn time_text_pads_or_shows_dashes() {
        assert_eq!(time_text(TimeOfDay::new(6, 42, 15)), "06:42:15");
        assert_eq!(time_text(None), "--:--:--");
    }

    #[test]
    fn out_of_range_values_clamp_or_show_dashes() {
        assert_eq!(speed_text(1000.0), "999.9");
        assert_eq!(speed_text(-1.0), "0.0");
        assert_eq!(altitude_text(12000.0), "9999");
        assert_eq!(altitude_text(-5000.0), "-999");
        assert_eq!(speed_text(f32::NAN), "--.-");
        assert_eq!(accuracy_text(f32::NAN), "--");
        assert_eq!(altitude_text(f32::INFINITY), "--");
        assert_eq!(latitude_text(f64::NAN), "--.-----°");
        assert_eq!(latitude_text(90.5), "--.-----°");
        assert_eq!(longitude_text(-180.5), "--.-----°");
        assert_eq!(course_text(f32::INFINITY, 5.0), None);
        assert_eq!(course_text(42.0, f32::NAN), None);
        assert_eq!(satellites_text(Some(255), Some(255)), "99 / 99");

        let high = fixed(GnssUpdate {
            position: Some(Position {
                latitude: 1000.0,
                longitude: f64::INFINITY,
            }),
            altitude_m: Some(12000.0),
            speed_mps: Some(1000.0),
            course_deg: Some(1.0e9),
            accuracy_m: Some(f32::MAX),
            satellites_used: Some(255),
            satellites_in_view: Some(255),
            ..GnssUpdate::EMPTY
        });
        let low = fixed(GnssUpdate {
            position: Some(Position {
                latitude: f64::NAN,
                longitude: -1000.0,
            }),
            altitude_m: Some(-5000.0),
            speed_mps: Some(f32::NAN),
            course_deg: Some(f32::NEG_INFINITY),
            accuracy_m: Some(f32::NAN),
            ..GnssUpdate::EMPTY
        });
        for snapshot in [high, low] {
            assert!(draw(&snapshot).is_ok());
            assert_fits(&snapshot);
        }
    }

    #[test]
    fn fonts_have_degree_and_plus_minus() {
        let fonts: [(&str, &FontRenderer); 3] = [
            ("coordinates", &fonts::COORDINATES),
            ("value", &fonts::VALUE),
            ("label", &fonts::LABEL),
        ];
        for (name, font) in fonts {
            let mut bytes = vec![0u8; buffer_len(64, 40)];
            let mut frame = Framebuffer::new(&mut bytes, 64, 40).unwrap();
            let rendered = font.render(
                "°±",
                Point::new(0, 30),
                VerticalPosition::Baseline,
                FontColor::Transparent(colors::TEXT),
                &mut frame,
            );
            assert!(rendered.is_ok(), "{name}: {rendered:?}");
        }
    }

    #[test]
    fn widest_values_fit_the_screen() {
        assert_fits(&widest());
    }

    #[test]
    fn no_fix_shows_dashes_for_the_position_rows() {
        let snapshot = Snapshot {
            gnss: GnssState::Receiving,
            last: Some(GnssUpdate {
                date: Date::new(2025, 11, 12),
                time: TimeOfDay::new(6, 33, 55),
                satellites_used: Some(0),
                satellites_in_view: Some(7),
                // The merger clears these without a fix; the screen does not
                // rely on it.
                position: Some(Position {
                    latitude: 1.0,
                    longitude: 2.0,
                }),
                altitude_m: Some(3.0),
                speed_mps: Some(4.0),
                course_deg: Some(5.0),
                accuracy_m: Some(6.0),
                ..GnssUpdate::EMPTY
            }),
            ..Snapshot::START
        };
        let screen = Screen::from_snapshot(&snapshot);
        let lines = [String::from("--.-----°"), String::from("--.-----°")];
        assert_eq!(screen.coordinates, Coordinates::Lines(lines));
        assert_eq!(values(&screen), [
            "--", "--.-", "--", "--", "0 / 7", "NO FIX", "06:33:55"
        ]);
    }

    #[test]
    fn silent_shows_no_data_and_dashes_in_every_row() {
        let snapshot = Snapshot {
            gnss: GnssState::Silent,
            ..widest()
        };
        let screen = Screen::from_snapshot(&snapshot);
        assert_eq!(screen.coordinates, Coordinates::NoData);
        assert_eq!(values(&screen), ["--", "--.-", "--", "--", "-- / --", "--", "--:--:--"]);
    }

    #[test]
    fn waiting_without_an_update_shows_dashes_everywhere() {
        let snapshot = Snapshot {
            gnss: GnssState::Waiting,
            last: None,
            ..Snapshot::START
        };
        let screen = Screen::from_snapshot(&snapshot);
        let lines = [String::from("--.-----°"), String::from("--.-----°")];
        assert_eq!(screen.coordinates, Coordinates::Lines(lines));
        assert_eq!(values(&screen), ["--", "--.-", "--", "--", "-- / --", "--", "--:--:--"]);
    }

    fn ride_position() -> Position {
        Position {
            latitude: 31.959057,
            longitude: 34.799873,
        }
    }

    fn with_settings(mut snapshot: Snapshot, edit: impl FnOnce(&mut Settings)) -> Snapshot {
        edit(&mut snapshot.settings);
        snapshot
    }

    fn at_position(latitude: f64, longitude: f64) -> GnssUpdate {
        GnssUpdate {
            position: Some(Position { latitude, longitude }),
            time: TimeOfDay::new(6, 34, 25),
            altitude_m: Some(69.4),
            speed_mps: Some(1.806),
            accuracy_m: Some(2.766),
            ..GnssUpdate::EMPTY
        }
    }

    fn lines(latitude: f64, longitude: f64, format: CoordinateFormat) -> [String; 2] {
        coordinate_lines(latitude, longitude, format)
    }

    #[test]
    fn dms_lines() {
        let ride = ride_position();
        assert_eq!(lines(ride.latitude, ride.longitude, CoordinateFormat::Dms), [
            "31°57'32.6\" N",
            "34°47'59.5\" E"
        ]);
        assert_eq!(lines(-33.8688, 151.2093, CoordinateFormat::Dms), [
            "33°52'07.7\" S",
            "151°12'33.5\" E"
        ]);
    }

    #[test]
    fn utm_lines() {
        let ride = ride_position();
        assert_eq!(lines(ride.latitude, ride.longitude, CoordinateFormat::Utm), [
            "36R 670096 E",
            "3537312 N"
        ]);
    }

    #[test]
    fn outside_utm_shows_decimal_degrees() {
        assert_eq!(lines(84.5, 10.0, CoordinateFormat::Utm), ["84.50000° N", "10.00000° E"]);
    }

    #[test]
    fn imperial_rows() {
        let snapshot = with_settings(fixed(at_position(31.959057, 34.799873)), |settings| {
            settings.units = Units::Imperial;
        });
        let screen = Screen::from_snapshot(&snapshot);
        let expected_accuracy = alloc::format!("±{}", (2.766_f32 / 0.3048).round() as i32);
        assert_eq!(screen.rows[0].value, "228");
        assert_eq!(screen.rows[0].unit, Some("ft"));
        assert_eq!(screen.rows[1].value, "4.0");
        assert_eq!(screen.rows[1].unit, Some("mph"));
        assert_eq!(screen.rows[3].value, expected_accuracy);
        assert_eq!(screen.rows[3].unit, Some("ft"));
    }

    #[test]
    fn time_label_shows_the_offset() {
        let label = |minutes| time_label(TimeOffset::from_minutes(minutes).unwrap());
        assert_eq!(label(0), "TIME UTC");
        assert_eq!(label(120), "TIME UTC+02:00");
        assert_eq!(label(-330), "TIME UTC-05:30");
        assert_eq!(label(840), "TIME UTC+14:00");
    }

    #[test]
    fn time_row_applies_the_offset() {
        let snapshot = with_settings(fixed(at_position(1.0, 2.0)), |settings| {
            settings.time_offset = TimeOffset::from_minutes(120).unwrap();
        });
        let screen = Screen::from_snapshot(&snapshot);
        assert_eq!(screen.rows[6].value, "08:34:25");
        assert_eq!(screen.rows[6].label, "TIME UTC+02:00");
        assert_eq!(shown_time(&snapshot), TimeOfDay::new(6, 34, 25));
    }

    #[test]
    fn widest_formats_fit_the_screen() {
        let dms = with_settings(fixed(at_position(-89.99999, -179.99999)), |settings| {
            settings.coordinates = CoordinateFormat::Dms;
        });
        let utm = with_settings(fixed(at_position(-79.99, 179.9)), |settings| {
            settings.coordinates = CoordinateFormat::Utm;
        });
        let imperial = with_settings(
            fixed(GnssUpdate {
                altitude_m: Some(30000.0),
                speed_mps: Some(1000.0),
                accuracy_m: Some(1500.0),
                ..at_position(1.0, 2.0)
            }),
            |settings| {
                settings.units = Units::Imperial;
                settings.time_offset = TimeOffset::from_minutes(-330).unwrap();
            },
        );
        for snapshot in [dms, utm, imperial] {
            assert!(draw(&snapshot).is_ok());
            assert_fits(&snapshot);
        }
    }

    #[test]
    fn shown_time_is_hidden_when_silent() {
        let time = TimeOfDay::new(23, 59, 59);
        assert_eq!(shown_time(&widest()), time);
        let silent = Snapshot {
            gnss: GnssState::Silent,
            ..widest()
        };
        assert_eq!(shown_time(&silent), None);
        let waiting = Snapshot {
            gnss: GnssState::Waiting,
            last: None,
            ..Snapshot::START
        };
        assert_eq!(shown_time(&waiting), None);
    }
}
