use anyhow::Result;
use shaku::Component;

use crate::Color;
use crate::IDisplay;

#[derive(Component)]
#[shaku(interface = IDisplay)]
pub struct NullDisplay;

impl IDisplay for NullDisplay {
    fn clear(&self, _color: Color) -> Result<()> {
        Ok(())
    }

    fn draw_text(&self, _text: &str, _x: i32, _y: i32, _fg: Color, _bg: Option<Color>) -> Result<()> {
        Ok(())
    }
}
