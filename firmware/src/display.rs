#[cfg(test)]
mod mock_display;
#[cfg(not(target_arch = "xtensa"))]
mod null_display;
#[cfg(target_arch = "xtensa")]
mod real_display;

use anyhow::Result;
#[cfg(target_arch = "xtensa")]
use embedded_graphics::pixelcolor::Rgb565;
#[cfg(target_arch = "xtensa")]
use embedded_graphics::prelude::*;
use shaku::Interface;

#[cfg(test)]
pub use self::mock_display::MockDisplay;
#[cfg(not(target_arch = "xtensa"))]
pub use self::null_display::NullDisplay as Display;
#[cfg(target_arch = "xtensa")]
pub use self::real_display::RealDisplay as Display;
#[cfg(target_arch = "xtensa")]
pub use self::real_display::RealDisplayParameters as DisplayParameters;

#[derive(Debug)]
#[derive(PartialEq, Eq)]
pub enum Color {
    Black,
    White,
    Red,
    Green,
    Blue,
}

impl Color {
    #[cfg(target_arch = "xtensa")]
    pub fn to_rgb565(&self) -> Rgb565 {
        match self {
            Color::Black => Rgb565::BLACK,
            Color::White => Rgb565::WHITE,
            Color::Red => Rgb565::RED,
            Color::Green => Rgb565::GREEN,
            Color::Blue => Rgb565::BLUE,
        }
    }
}

pub trait IDisplay: Interface {
    fn clear(&self, color: Color) -> Result<()>;
    fn draw_text(&self, text: &str, x: i32, y: i32, fg: Color, bg: Option<Color>) -> Result<()>;
}
