//! The display test screen of the board checks. It stays constant: no version,
//! no time, no counters.

use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::PrimitiveStyle;
use embedded_graphics::primitives::Rectangle;
use u8g2_fonts::types::FontColor;
use u8g2_fonts::types::HorizontalAlignment;
use u8g2_fonts::types::VerticalPosition;

use crate::StatusBar;
use crate::fonts;
use crate::status_bar::DrawError;

const BAR_X: i32 = 80;
const BAR_RIGHT: i32 = 213;
const LABEL_X: i32 = 8;
const CENTER_X: i32 = 111;
const TITLE_ROW: i32 = 300;

/// Bars as (first row, last row, colour, label).
const BARS: [(i32, i32, Rgb565, &str); 3] = [
    (40, 89, Rgb565::RED, "RED"),
    (100, 149, Rgb565::GREEN, "GREEN"),
    (160, 209, Rgb565::BLUE, "BLUE"),
];

pub fn draw_display_test<D: DrawTarget<Color = Rgb565>>(target: &mut D) -> Result<(), DrawError<D::Error>> {
    let bounds = target.bounding_box();

    target.clear(Rgb565::BLACK).map_err(DrawError::Target)?;
    StatusBar::START.draw(target)?;

    for (first, last, color, label) in BARS {
        Rectangle::new(
            Point::new(BAR_X, first),
            Size::new((BAR_RIGHT - BAR_X + 1) as u32, (last - first + 1) as u32),
        )
        .into_styled(PrimitiveStyle::with_fill(color))
        .draw(target)
        .map_err(DrawError::Target)?;
        fonts::TEXT.render_aligned(
            label,
            Point::new(LABEL_X, (first + last + 1) / 2),
            VerticalPosition::Center,
            HorizontalAlignment::Left,
            FontColor::Transparent(Rgb565::WHITE),
            target,
        )?;
    }

    fonts::TEXT.render_aligned(
        "Ariadna display test",
        Point::new(CENTER_X, TITLE_ROW),
        VerticalPosition::Center,
        HorizontalAlignment::Center,
        FontColor::Transparent(Rgb565::WHITE),
        target,
    )?;

    bounds
        .into_styled(PrimitiveStyle::with_stroke(Rgb565::WHITE, 1))
        .draw(target)
        .map_err(DrawError::Target)
}

#[cfg(test)]
mod tests {
    use embedded_graphics::pixelcolor::Rgb565;

    use super::*;
    use crate::Framebuffer;
    use crate::SCREEN_HEIGHT;
    use crate::SCREEN_WIDTH;
    use crate::buffer_len;

    #[test]
    fn edges_bars_and_body_have_the_right_colours() {
        let mut bytes = alloc::vec![0u8; buffer_len(SCREEN_WIDTH, SCREEN_HEIGHT)];
        let mut frame = Framebuffer::new(&mut bytes, SCREEN_WIDTH, SCREEN_HEIGHT).unwrap();
        draw_display_test(&mut frame).unwrap();
        for (x, y) in [
            (0, 0),
            (221, 0),
            (0, 479),
            (221, 479),
            (0, 240),
            (221, 240),
            (111, 0),
            (111, 479),
        ] {
            assert_eq!(frame.pixel(x, y), Some(Rgb565::WHITE), "edge at {x},{y}");
        }
        assert_eq!(frame.pixel(150, 64), Some(Rgb565::RED));
        assert_eq!(frame.pixel(150, 124), Some(Rgb565::GREEN));
        assert_eq!(frame.pixel(150, 184), Some(Rgb565::BLUE));
        assert_eq!(frame.pixel(150, 400), Some(Rgb565::BLACK));
    }
}
