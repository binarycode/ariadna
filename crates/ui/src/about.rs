//! The About page: version, battery, and the notices that the licences of the
//! map data and the fonts ask for.

use alloc::string::String;
use alloc::vec::Vec;

use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use u8g2_fonts::FontRenderer;

use crate::DrawError;
use crate::colors;
use crate::fonts;
use crate::menu::RULE_Y;
use crate::menu::draw_header;
use crate::menu::draw_hint;
use crate::position::MARGIN;
use crate::position::draw_text;
use crate::position::text_width;

/// Line heights of the values: the large font, and the small one of the
/// notices (the 7x14B font has no `©`).
const VALUE_LINE_HEIGHT: i32 = 28;
const NOTICE_LINE_HEIGHT: i32 = 17;
/// From the top of a pair to the baseline of its label.
const LABEL_BASELINE: i32 = 14;
/// Space under the last line of a pair.
const PAIR_GAP: i32 = 14;

const MAP_DATA: &str = "© OpenStreetMap contributors";
const FONTS: &str = "Spleen © Frederic Cambus, BSD-2-Clause. X11 misc-fixed, public domain";
/// The battery line stays empty until M3b has a reading.
const BATTERY: &str = "--";

/// Breaks `text` at spaces into lines of at most `max_width` pixels. A word
/// wider than that gets a line of its own.
fn wrap(font: &FontRenderer, text: &str, max_width: i32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split(' ') {
        match lines.last_mut() {
            Some(line) if text_width(font, &alloc::format!("{line} {word}")) <= max_width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(String::from(word)),
        }
    }
    lines
}

pub(crate) fn draw_about<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    version: &str,
) -> Result<(), DrawError<D::Error>> {
    let width = target.bounding_box().size.width as i32;
    draw_header(target, "About")?;
    draw_hint(target, None, "hold MODE back")?;

    let version = alloc::format!("Ariadna {version}");
    let pairs = [
        ("VERSION", version.as_str(), &fonts::VALUE, VALUE_LINE_HEIGHT),
        ("BATTERY", BATTERY, &fonts::VALUE, VALUE_LINE_HEIGHT),
        ("MAP DATA", MAP_DATA, &fonts::LABEL, NOTICE_LINE_HEIGHT),
        ("FONTS", FONTS, &fonts::LABEL, NOTICE_LINE_HEIGHT),
    ];
    let mut top = RULE_Y + 4;
    for (label, value, font, line_height) in pairs {
        draw_text(
            target,
            &fonts::LABEL,
            label,
            MARGIN,
            top + LABEL_BASELINE,
            colors::LABEL,
        )?;
        let mut baseline = top + LABEL_BASELINE + line_height;
        for line in wrap(font, value, width - 2 * MARGIN) {
            draw_text(target, font, &line, MARGIN, baseline, colors::TEXT)?;
            baseline += line_height;
        }
        top = baseline - line_height + PAIR_GAP;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_wrap_inside_the_screen() {
        let width = i32::from(crate::SCREEN_WIDTH) - 2 * MARGIN;
        assert_eq!(wrap(&fonts::LABEL, MAP_DATA, width), [MAP_DATA]);
        assert_eq!(wrap(&fonts::LABEL, FONTS, width), [
            "Spleen © Frederic Cambus,",
            "BSD-2-Clause. X11 misc-fixed,",
            "public domain"
        ]);
    }
}
