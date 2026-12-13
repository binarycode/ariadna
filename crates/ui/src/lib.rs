#![cfg_attr(not(test), no_std)]

extern crate alloc;

pub mod colors;
pub mod display_test;
pub mod fonts;
pub mod framebuffer;
pub mod status_bar;

pub use display_test::draw_display_test;
pub use framebuffer::Error;
pub use framebuffer::Framebuffer;
pub use framebuffer::SCREEN_HEIGHT;
pub use framebuffer::SCREEN_WIDTH;
pub use framebuffer::buffer_len;
pub use status_bar::Battery;
pub use status_bar::Clock;
pub use status_bar::DrawError;
pub use status_bar::Fix;
pub use status_bar::STATUS_BAR_HEIGHT;
pub use status_bar::StatusBar;
pub use status_bar::StatusBarLayout;
