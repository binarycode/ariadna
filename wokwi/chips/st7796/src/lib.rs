//! Panel model of the ST7796 chip for Wokwi. Plain Rust, no Wokwi calls.

mod backlight;
mod panel;

pub use backlight::BacklightTimer;
pub use panel::Panel;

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
