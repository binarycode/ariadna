//! The ST7796 chip for Wokwi. The panel model is plain Rust with no Wokwi
//! calls; the glue in `chip` runs only on `wasm32`.

mod backlight;
#[cfg(target_arch = "wasm32")]
mod chip;
mod panel;

pub use backlight::BacklightTimer;
pub use panel::Panel;

// The chip keeps its own copy of the panel geometry on purpose. It models the
// glass on its own, so a wrong offset or MADCTL in the firmware driver fails
// the Wokwi scenario. Sharing these constants with `ariadna-ui` or the
// firmware would hide that.

/// Visible width in pixels.
pub const WIDTH: u16 = 222;
/// Visible height in pixels.
pub const HEIGHT: u16 = 480;
/// First visible controller column.
pub const COLUMN_OFFSET: u16 = 49;

/// Where the shown pixels go.
pub trait Screen {
    fn set_pixel(&mut self, x: u16, y: u16, rgba: [u8; 4]);
}
