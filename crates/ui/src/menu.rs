//! The value menu: the setting's name, then its values, one 40 px row each,
//! with a green dot in front of the saved one and a hint line at the bottom.

use ariadna_core::app::Snapshot;
use ariadna_core::settings::SettingKey;
use ariadna_core::settings::Settings;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Circle;
use embedded_graphics::primitives::PrimitiveStyle;
use u8g2_fonts::FontRenderer;

use crate::DrawError;
use crate::colors;
use crate::fonts;
use crate::position::MARGIN;
use crate::position::draw_rule;
use crate::position::draw_text;
use crate::position::text_width;
use crate::settings::draw_highlight;
use crate::settings::value_text;
use crate::settings::window_start;

/// Baseline of the small grey `SETTINGS`.
const HEAD_BASELINE: i32 = 34;
/// Baseline of the setting's name.
const NAME_BASELINE: i32 = 68;
/// The rule under the name.
pub(crate) const RULE_Y: i32 = 80;
const FIRST_ITEM_TOP: i32 = RULE_Y + 2;
const ITEM_HEIGHT: i32 = 40;
/// From the top of an item to the baseline of its text.
const ITEM_BASELINE: i32 = 28;
const DOT_DIAMETER: u32 = 10;
const TEXT_X: i32 = MARGIN + 24;
/// The rule above the hint line, and the baseline of the hint.
const HINT_RULE_Y: i32 = 446;
const HINT_BASELINE: i32 = 468;

/// The small grey `SETTINGS` and a large title, then a rule.
pub(crate) fn draw_header<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    title: &str,
) -> Result<(), DrawError<D::Error>> {
    let width = target.bounding_box().size.width as i32;
    draw_text(target, &fonts::LABEL, "SETTINGS", MARGIN, HEAD_BASELINE, colors::LABEL)?;
    draw_text(
        target,
        title_font(title, width),
        title,
        MARGIN,
        NAME_BASELINE,
        colors::TEXT,
    )?;
    draw_rule(target, RULE_Y, width, colors::RULE)
}

/// The large font when the title fits between the margins, else the value
/// font (`Screen timeout` is 224 px wide in the large one).
pub(crate) fn title_font(title: &str, width: i32) -> &'static FontRenderer {
    if text_width(&fonts::COORDINATES, title) <= width - 2 * MARGIN {
        &fonts::COORDINATES
    } else {
        &fonts::VALUE
    }
}

/// A rule and the hint line: `left` at the left margin, `right` at the right.
pub(crate) fn draw_hint<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    left: Option<&str>,
    right: &str,
) -> Result<(), DrawError<D::Error>> {
    let width = target.bounding_box().size.width as i32;
    draw_rule(target, HINT_RULE_Y, width, colors::RULE)?;
    if let Some(left) = left {
        draw_text(target, &fonts::LABEL, left, MARGIN, HINT_BASELINE, colors::LABEL)?;
    }
    let x = width - MARGIN - text_width(&fonts::LABEL, right);
    draw_text(target, &fonts::LABEL, right, x, HINT_BASELINE, colors::LABEL)
}

/// The name above the values: `Time offset`.
pub(crate) fn title(key: SettingKey) -> &'static str {
    match key {
        SettingKey::Coordinates => "Coordinates",
        SettingKey::Units => "Units",
        SettingKey::TimeOffset => "Time offset",
        SettingKey::Brightness => "Brightness",
        SettingKey::ScreenTimeout => "Screen timeout",
    }
}

pub(crate) fn draw_menu<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    snapshot: &Snapshot,
    key: SettingKey,
    highlight: usize,
) -> Result<(), DrawError<D::Error>> {
    draw_header(target, title(key))?;
    draw_hint(target, Some("MODE pick"), "hold MODE back")?;

    let count = Settings::choice_count(key);
    let saved = snapshot.settings.choice(key);
    let visible = ((HINT_RULE_Y - FIRST_ITEM_TOP) / ITEM_HEIGHT) as usize;
    let start = window_start(count, visible, highlight);
    for (slot, index) in (start..count.min(start + visible)).enumerate() {
        let Some(settings) = snapshot.settings.with_choice(key, index) else {
            continue;
        };
        let top = FIRST_ITEM_TOP + slot as i32 * ITEM_HEIGHT;
        let highlighted = index == highlight;
        if highlighted {
            draw_highlight(target, top, ITEM_HEIGHT)?;
        }
        if index == saved {
            let dot_top = top + (ITEM_HEIGHT - DOT_DIAMETER as i32) / 2;
            Circle::new(Point::new(MARGIN + 2, dot_top), DOT_DIAMETER)
                .into_styled(PrimitiveStyle::with_fill(colors::SAVED_MARK))
                .draw(target)
                .map_err(DrawError::Target)?;
        }
        let color = if highlighted {
            colors::HIGHLIGHT_TEXT
        } else {
            colors::TEXT
        };
        draw_text(
            target,
            &fonts::VALUE,
            &value_text(&settings, key),
            TEXT_X,
            top + ITEM_BASELINE,
            color,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SCREEN_WIDTH;

    #[test]
    fn titles_fit_between_the_margins() {
        let width = i32::from(SCREEN_WIDTH);
        let titles = SettingKey::ALL.map(title).into_iter().chain(["About"]);
        for title_text in titles {
            let font = title_font(title_text, width);
            assert!(
                MARGIN + text_width(font, title_text) + MARGIN <= width,
                "{title_text} is too wide"
            );
        }
        assert_eq!(text_width(title_font("Time offset", width), "Time offset"), 11 * 16);
    }
}
