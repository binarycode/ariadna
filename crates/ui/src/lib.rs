#![cfg_attr(not(test), no_std)]

extern crate alloc;

pub mod about;
pub mod colors;
pub mod display_test;
pub mod fonts;
pub mod framebuffer;
pub mod menu;
pub mod placeholder;
pub mod position;
pub mod screen;
pub mod settings;
pub mod status_bar;

#[derive(Debug)]
pub enum DrawError<E> {
    Target(E),
    Font,
}

impl<E> From<u8g2_fonts::Error<E>> for DrawError<E> {
    fn from(error: u8g2_fonts::Error<E>) -> Self {
        match error {
            u8g2_fonts::Error::DisplayError(e) => Self::Target(e),
            _ => Self::Font,
        }
    }
}

pub use display_test::draw_display_test;
pub use framebuffer::Error;
pub use framebuffer::Framebuffer;
pub use framebuffer::SCREEN_HEIGHT;
pub use framebuffer::SCREEN_WIDTH;
pub use framebuffer::buffer_len;
pub use position::draw_position;
pub use position::shown_time;
pub use screen::draw_screen;
pub use status_bar::Battery;
pub use status_bar::Clock;
pub use status_bar::Fix;
pub use status_bar::STATUS_BAR_HEIGHT;
pub use status_bar::StatusBar;
pub use status_bar::StatusBarLayout;
