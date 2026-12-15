//! One entry point for every frame: the open menu if there is one, else the
//! current screen, always under the status bar.

use ariadna_core::app::Menu;
use ariadna_core::app::Screen;
use ariadna_core::app::Snapshot;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;

use crate::DrawError;
use crate::StatusBar;
use crate::about::draw_about;
use crate::draw_position;
use crate::menu::draw_menu;
use crate::placeholder::draw_placeholder;
use crate::settings::draw_settings;

/// Clears the target and draws the snapshot. `version` is the firmware
/// version for the About page.
pub fn draw_screen<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    snapshot: &Snapshot,
    version: &str,
) -> Result<(), DrawError<D::Error>> {
    if snapshot.menu.is_none() && snapshot.screen == Screen::Position {
        return draw_position(target, snapshot);
    }
    target.clear(Rgb565::BLACK).map_err(DrawError::Target)?;
    StatusBar::from_snapshot(snapshot).draw(target)?;
    match snapshot.menu {
        Some(Menu::Values { key, highlight }) => draw_menu(target, snapshot, key, highlight),
        Some(Menu::About) => draw_about(target, snapshot, version),
        None => match snapshot.screen {
            Screen::Settings => draw_settings(target, snapshot),
            Screen::Position => Ok(()),
            screen @ (Screen::Map | Screen::Trip | Screen::Navigate) => draw_placeholder(target, screen),
        },
    }
}
