//! The Map, Trip and Navigate screens until their milestones: the name in
//! the middle and a grey note under it.

use ariadna_core::app::Screen;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;

use crate::DrawError;
use crate::colors;
use crate::fonts;
use crate::position::draw_text;
use crate::position::text_width;

const NAME_BASELINE: i32 = 230;
const NOTE_BASELINES: [i32; 2] = [264, 284];

/// The name and the two note lines of a placeholder screen.
fn texts(screen: Screen) -> Option<(&'static str, [&'static str; 2])> {
    match screen {
        Screen::Map => Some(("MAP", ["The offline map", "comes in M4"])),
        Screen::Trip => Some(("TRIP", ["Track and statistics", "come in M6"])),
        Screen::Navigate => Some(("NAVIGATE", ["Waypoints and routes", "come in M7"])),
        Screen::Position | Screen::Settings => None,
    }
}

/// Draws the placeholder of `screen`; nothing for the other screens.
pub(crate) fn draw_placeholder<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    screen: Screen,
) -> Result<(), DrawError<D::Error>> {
    let Some((name, notes)) = texts(screen) else {
        return Ok(());
    };
    let width = target.bounding_box().size.width as i32;
    let x = |font, text| (width - text_width(font, text)) / 2;
    draw_text(
        target,
        &fonts::COORDINATES,
        name,
        x(&fonts::COORDINATES, name),
        NAME_BASELINE,
        colors::TEXT,
    )?;
    for (note, baseline) in notes.into_iter().zip(NOTE_BASELINES) {
        draw_text(
            target,
            &fonts::LABEL,
            note,
            x(&fonts::LABEL, note),
            baseline,
            colors::LABEL,
        )?;
    }
    Ok(())
}
