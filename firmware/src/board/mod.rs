//! The hardware of the LilyGO T-Display S3 Pro.

pub mod backlight;
pub mod buttons;
pub mod gnss;
pub mod st7796;
pub mod sy6970;

use core::alloc::Layout;
use core::ptr::NonNull;

use ariadna_ui::SCREEN_HEIGHT;
use ariadna_ui::SCREEN_WIDTH;
use ariadna_ui::buffer_len;
pub use backlight::Backlight;
pub use buttons::Buttons;
use esp_alloc::MemoryCapability;
pub use gnss::GnssUart;
pub use st7796::St7796;
pub use sy6970::Sy6970;

/// The alignment of the framebuffer: one PSRAM cache line and DMA block.
const FRAMEBUFFER_ALIGN: usize = 64;

/// Allocates the zeroed bytes of a full-screen framebuffer in PSRAM, kept for
/// the life of the program.
///
/// Start-up only: each call allocates a new buffer and never frees it.
pub fn framebuffer_bytes() -> &'static mut [u8] {
    let len = buffer_len(SCREEN_WIDTH, SCREEN_HEIGHT);
    let layout = Layout::from_size_align(len, FRAMEBUFFER_ALIGN).expect("framebuffer layout");
    // SAFETY: the layout has a non-zero size.
    let block = unsafe { esp_alloc::HEAP.alloc_caps(MemoryCapability::External.into(), layout) };
    let block = NonNull::new(block).expect("framebuffer in PSRAM");
    // SAFETY: the block is `len` bytes long, valid for writes and owned by no
    // one else. It is never freed, so the slice may live for `'static`. The
    // bytes are zeroed before the slice is made.
    unsafe {
        block.as_ptr().write_bytes(0, len);
        core::slice::from_raw_parts_mut(block.as_ptr(), len)
    }
}
