//! The Settings screen: the title, then one 54 px row for each setting, like
//! the Position rows. The highlighted row is white with black text.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use ariadna_core::app::SETTINGS_ROWS;
use ariadna_core::app::Snapshot;
use ariadna_core::settings::CoordinateFormat;
use ariadna_core::settings::ScreenTimeout;
use ariadna_core::settings::SettingKey;
use ariadna_core::settings::Settings;
use ariadna_core::settings::Units;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::PrimitiveStyle;
use embedded_graphics::primitives::Rectangle;

use crate::DrawError;
use crate::colors;
use crate::fonts;
use crate::position::MARGIN;
use crate::position::ROW_BASELINE;
use crate::position::ROW_HEIGHT;
use crate::position::draw_rule;
use crate::position::draw_text;
use crate::position::offset_text;
use crate::position::text_width;

/// Baseline of the title.
const TITLE_BASELINE: i32 = 54;
/// The rule under the title.
const RULE_Y: i32 = 66;
const FIRST_ROW_TOP: i32 = RULE_Y + 1;
/// The value of the About row.
const ABOUT_VALUE: &str = ">";

/// The labels of the rows, in the order of `SETTINGS_ROWS`.
const LABELS: [&str; SETTINGS_ROWS] = [
    "COORDINATES",
    "UNITS",
    "TIME OFFSET",
    "BRIGHTNESS",
    "SCREEN TIMEOUT",
    "ABOUT",
];

/// The text of the value of `key` in `settings`.
pub(crate) fn value_text(settings: &Settings, key: SettingKey) -> String {
    match key {
        SettingKey::Coordinates => String::from(match settings.coordinates {
            CoordinateFormat::Decimal => "Decimal",
            CoordinateFormat::Dms => "DMS",
            CoordinateFormat::Utm => "UTM",
        }),
        SettingKey::Units => String::from(match settings.units {
            Units::Metric => "Metric",
            Units::Imperial => "Imperial",
        }),
        SettingKey::TimeOffset => offset_text(settings.time_offset),
        SettingKey::Brightness => format!("{} / 16", settings.brightness.level()),
        SettingKey::ScreenTimeout => String::from(match settings.screen_timeout {
            ScreenTimeout::Never => "Never",
            ScreenTimeout::Seconds30 => "30 s",
            ScreenTimeout::Minutes1 => "1 min",
            ScreenTimeout::Minutes2 => "2 min",
            ScreenTimeout::Minutes5 => "5 min",
            ScreenTimeout::Minutes10 => "10 min",
        }),
    }
}

/// The value texts of the rows, About last.
fn row_values(settings: &Settings) -> Vec<String> {
    let mut values: Vec<String> = SettingKey::ALL.iter().map(|&key| value_text(settings, key)).collect();
    values.push(String::from(ABOUT_VALUE));
    values
}

/// Where a value starts: it ends at the right margin.
fn value_x(width: i32, value: &str) -> i32 {
    width - MARGIN - text_width(&fonts::VALUE, value)
}

/// The first of `visible` items out of `count` that keeps `highlight` in
/// view, as close to the middle as the ends allow.
pub(crate) fn window_start(count: usize, visible: usize, highlight: usize) -> usize {
    if count <= visible {
        return 0;
    }
    let highlight = highlight.min(count - 1);
    highlight.saturating_sub(visible / 2).min(count - visible)
}

/// A filled row over the whole width.
pub(crate) fn draw_highlight<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    top: i32,
    height: i32,
) -> Result<(), DrawError<D::Error>> {
    let width = target.bounding_box().size.width;
    Rectangle::new(Point::new(0, top), Size::new(width, height as u32))
        .into_styled(PrimitiveStyle::with_fill(colors::HIGHLIGHT))
        .draw(target)
        .map_err(DrawError::Target)
}

/// Draws the title and the rows below the status bar.
pub(crate) fn draw_settings<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    snapshot: &Snapshot,
) -> Result<(), DrawError<D::Error>> {
    let size = target.bounding_box().size;
    let width = size.width as i32;
    draw_text(
        target,
        &fonts::COORDINATES,
        "Settings",
        MARGIN,
        TITLE_BASELINE,
        colors::TEXT,
    )?;
    draw_rule(target, RULE_Y, width, colors::RULE)?;

    let values = row_values(&snapshot.settings);
    let visible = ((size.height as i32 - FIRST_ROW_TOP) / ROW_HEIGHT).max(1) as usize;
    let start = window_start(SETTINGS_ROWS, visible, snapshot.settings_row);
    for (slot, index) in (start..SETTINGS_ROWS.min(start + visible)).enumerate() {
        let top = FIRST_ROW_TOP + slot as i32 * ROW_HEIGHT;
        let baseline = top + ROW_BASELINE;
        let highlighted = index == snapshot.settings_row;
        let (label_color, value_color) = if highlighted {
            draw_highlight(target, top, ROW_HEIGHT)?;
            (colors::HIGHLIGHT_TEXT, colors::HIGHLIGHT_TEXT)
        } else {
            (colors::LABEL, colors::TEXT)
        };
        let value = &values[index];
        draw_text(target, &fonts::LABEL, LABELS[index], MARGIN, baseline, label_color)?;
        let value_x = value_x(width, value);
        draw_text(target, &fonts::VALUE, value, value_x, baseline, value_color)?;
        if !highlighted && index + 1 < SETTINGS_ROWS && index + 1 != snapshot.settings_row {
            draw_rule(target, top + ROW_HEIGHT - 1, width, colors::ROW_RULE)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use ariadna_core::settings::Brightness;
    use ariadna_core::settings::TimeOffset;

    use super::*;
    use crate::SCREEN_WIDTH;

    #[test]
    fn value_texts_follow_the_design() {
        let settings = Settings {
            coordinates: CoordinateFormat::Utm,
            units: Units::Imperial,
            time_offset: TimeOffset::from_minutes(-330).unwrap(),
            brightness: Brightness::from_level(12).unwrap(),
            screen_timeout: ScreenTimeout::Minutes5,
        };
        assert_eq!(row_values(&settings), [
            "UTM",
            "Imperial",
            "UTC-05:30",
            "12 / 16",
            "5 min",
            ">"
        ]);
        assert_eq!(row_values(&Settings::DEFAULT), [
            "Decimal",
            "Metric",
            "UTC+00:00",
            "16 / 16",
            "2 min",
            ">"
        ]);
        let value = |index: usize, key| value_text(&Settings::DEFAULT.with_choice(key, index).unwrap(), key);
        assert_eq!(value(1, SettingKey::Coordinates), "DMS");
        assert_eq!(value(104, SettingKey::TimeOffset), "UTC+14:00");
        assert_eq!(value(49, SettingKey::TimeOffset), "UTC+00:15");
        let timeouts: Vec<String> = (0..6).map(|i| value(i, SettingKey::ScreenTimeout)).collect();
        assert_eq!(timeouts, ["Never", "30 s", "1 min", "2 min", "5 min", "10 min"]);
    }

    #[test]
    fn rows_fit() {
        let width = i32::from(SCREEN_WIDTH);
        for (index, label) in LABELS.iter().enumerate() {
            let values: Vec<String> = match SettingKey::ALL.get(index) {
                Some(&key) => (0..Settings::choice_count(key))
                    .map(|choice| value_text(&Settings::DEFAULT.with_choice(key, choice).unwrap(), key))
                    .collect(),
                None => alloc::vec![String::from(ABOUT_VALUE)],
            };
            let label_end = MARGIN + text_width(&fonts::LABEL, label);
            for value in values {
                let start = value_x(width, &value);
                let end = start + text_width(&fonts::VALUE, &value);
                assert!(label_end + 4 <= start, "{label} / {value}: {label_end} against {start}");
                assert!(end + 4 <= width, "{label} / {value}: ends at {end}");
            }
        }
    }

    #[test]
    fn window_keeps_the_highlight_in_view() {
        assert_eq!(window_start(6, 7, 5), 0);
        assert_eq!(window_start(105, 9, 0), 0);
        assert_eq!(window_start(105, 9, 49), 45);
        assert_eq!(window_start(105, 9, 104), 96);
        for highlight in 0..105 {
            let start = window_start(105, 9, highlight);
            assert!((start..start + 9).contains(&highlight));
        }
    }
}
