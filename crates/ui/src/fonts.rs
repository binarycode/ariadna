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
//!
//! The Position screen needs `°` and `±`, so its fonts have the Latin-1
//! glyphs (`_mf` and `_tf`):
//!
//! - `COORDINATES` is `u8g2_font_spleen16x32_mf` and `VALUE` is
//!   `u8g2_font_spleen12x24_mf`, from Spleen by Frederic Cambus
//!   (<https://github.com/fcambus/spleen>). Licence: BSD-2-Clause, copyright
//!   Frederic Cambus; U8g2's font page `fntgrpspleen` names the same licence.
//!   A binary that contains these fonts reproduces that copyright notice and
//!   the licence in its documentation.
//! - `LABEL` (labels and units) is `u8g2_font_6x13_tf`, X11 misc-fixed `6x13`.
//!   Licence: public domain, like `7x14B` above ("Public domain font. Share and
//!   enjoy.").

use u8g2_fonts::FontRenderer;
use u8g2_fonts::fonts::u8g2_font_6x13_tf;
use u8g2_fonts::fonts::u8g2_font_7x14B_tr;
use u8g2_fonts::fonts::u8g2_font_spleen12x24_mf;
use u8g2_fonts::fonts::u8g2_font_spleen16x32_mf;

pub const TEXT: FontRenderer = FontRenderer::new::<u8g2_font_7x14B_tr>();
pub const COORDINATES: FontRenderer = FontRenderer::new::<u8g2_font_spleen16x32_mf>();
pub const VALUE: FontRenderer = FontRenderer::new::<u8g2_font_spleen12x24_mf>();
pub const LABEL: FontRenderer = FontRenderer::new::<u8g2_font_6x13_tf>();
