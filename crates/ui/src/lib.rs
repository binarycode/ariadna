#![cfg_attr(not(test), no_std)]

extern crate alloc;

pub mod framebuffer;

pub use framebuffer::Error;
pub use framebuffer::Framebuffer;
pub use framebuffer::SCREEN_HEIGHT;
pub use framebuffer::SCREEN_WIDTH;
pub use framebuffer::buffer_len;
