//! Fonts of the user interface.
//!
//! `TEXT` is `u8g2_font_7x14B_tr`, the bold 7x14 pixel font (X11 misc-fixed
//! `7x14B`) with the Latin-1 glyphs. Its glyphs are 14 px high and fit the
//! 18 px status bar. Licence: the BDF source of the font states "Public domain
//! font. Share and enjoy.", and U8g2's `LICENSE` file
//! (<https://github.com/olikraus/u8g2/blob/master/LICENSE>) lists no extra
//! condition for it. Only the X11 fonts `COUR`, `HELV`, `NCEN`, `TIM` and
//! `SYMB` carry the Adobe and Digital Equipment notice, so none of them is
//! used. The U8g2 code itself is BSD-2-Clause; this crate uses only the font
//! data of the `u8g2-fonts` crate (MIT OR Apache-2.0).

use u8g2_fonts::FontRenderer;
use u8g2_fonts::fonts::u8g2_font_7x14B_tr;

pub const TEXT: FontRenderer = FontRenderer::new::<u8g2_font_7x14B_tr>();
