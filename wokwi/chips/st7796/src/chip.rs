//! Wokwi glue: connects the pins, the SPI device, the framebuffer and a timer
//! to the panel model.

use std::cell::RefCell;
use std::ffi::c_void;
use std::slice;

use ariadna_wokwi_api as api;

use crate::BacklightTimer;
use crate::HEIGHT;
use crate::Panel;
use crate::Screen;
use crate::WIDTH;

const SPI_BUFFER_LEN: usize = 4096;

/// Receive buffer of the SPI device. The simulator writes into it between
/// callbacks, so Rust only reads it through raw pointers, in the done callback,
/// when no transaction runs.
static mut SPI_BUFFER: [u8; SPI_BUFFER_LEN] = [0; SPI_BUFFER_LEN];

thread_local! {
    /// The chip state. `spi_stop` calls the done callback, which borrows the
    /// state, so `spi_stop` is only called while the state is not borrowed.
    static CHIP: RefCell<Option<Chip>> = const { RefCell::new(None) };
}

struct Chip {
    panel: Panel,
    screen: Framebuffer,
    backlight: BacklightTimer,
    cs: api::PinId,
    dc: api::PinId,
    spi: api::SPIDevId,
    timer: api::TimerId,
    /// DC level of the bytes that the running transaction receives.
    data: bool,
    /// Set while a DC change stops the transaction, so that the done callback
    /// leaves the restart to it.
    switching_dc: bool,
}

impl Chip {
    fn start_spi(&self) {
        // SAFETY: the buffer is static, and Rust reads it only in the done
        // callback, when the transaction has ended.
        unsafe {
            api::spi_start(self.spi, (&raw mut SPI_BUFFER).cast(), SPI_BUFFER_LEN as u32);
        }
    }

    fn update_dimmed(&mut self, now_ns: u64) {
        let dimmed = self.backlight.dimmed(now_ns);
        self.panel.set_dimmed(dimmed, &mut self.screen);
    }
}

struct Framebuffer(api::BufferId);

impl Screen for Framebuffer {
    fn set_pixel(&mut self, x: u16, y: u16, rgba: [u8; 4]) {
        let offset = (u32::from(y) * u32::from(WIDTH) + u32::from(x)) * 4;
        api::buffer_write(self.0, offset, &rgba);
    }
}

fn with_chip<R>(f: impl FnOnce(&mut Chip) -> R) -> Option<R> {
    CHIP.with_borrow_mut(|chip| chip.as_mut().map(f))
}

#[unsafe(export_name = "chipInit")]
pub extern "C" fn chip_init() {
    let cs = api::pin_init("CS", api::INPUT);
    let dc = api::pin_init("DC", api::INPUT);
    let rst = api::pin_init("RST", api::INPUT);
    let bl = api::pin_init("BL", api::INPUT);
    let sck = api::pin_init("SCK", api::INPUT);
    let mosi = api::pin_init("MOSI", api::INPUT);
    let spi = api::spi_init(sck, mosi, api::NO_PIN, 0, on_spi_done);
    let (framebuffer, width, height) = api::framebuffer_init();
    if (width, height) != (u32::from(WIDTH), u32::from(HEIGHT)) {
        api::debug_print(&format!(
            "st7796: framebuffer is {width} x {height}, expected {WIDTH} x {HEIGHT}"
        ));
    }
    let timer = api::timer_init(on_backlight_timer);
    CHIP.set(Some(Chip {
        panel: Panel::new(),
        screen: Framebuffer(framebuffer),
        backlight: BacklightTimer::new(),
        cs,
        dc,
        spi,
        timer,
        data: false,
        switching_dc: false,
    }));
    api::pin_watch(cs, on_cs_change);
    api::pin_watch(dc, on_dc_change);
    api::pin_watch(rst, on_rst_change);
    api::pin_watch(bl, on_bl_change);
}

extern "C" fn on_cs_change(_user_data: *mut c_void, _pin: api::PinId, value: u32) {
    if value == api::LOW {
        with_chip(|chip| {
            chip.data = api::pin_read(chip.dc);
            chip.start_spi();
        });
    } else if let Some(spi) = with_chip(|chip| chip.spi) {
        // The done callback feeds the bytes received so far.
        api::spi_stop(spi);
    }
}

extern "C" fn on_dc_change(_user_data: *mut c_void, _pin: api::PinId, value: u32) {
    // With CS high no transaction runs: the next CS falling edge reads DC.
    let selected = with_chip(|chip| {
        chip.switching_dc = !api::pin_read(chip.cs);
        chip.switching_dc.then_some(chip.spi)
    });
    let Some(spi) = selected.flatten() else {
        return;
    };
    // The done callback feeds the bytes received so far with the old level.
    api::spi_stop(spi);
    with_chip(|chip| {
        chip.switching_dc = false;
        chip.data = value == api::HIGH;
        chip.start_spi();
    });
}

extern "C" fn on_spi_done(_user_data: *mut c_void, _buffer: *mut u8, count: u32) {
    let count = (count as usize).min(SPI_BUFFER_LEN);
    with_chip(|chip| {
        // SAFETY: the transaction has ended, so the simulator does not write
        // the buffer until the next `spi_start`, which comes after the last use
        // of `bytes`.
        let bytes = unsafe { slice::from_raw_parts((&raw const SPI_BUFFER).cast::<u8>(), count) };
        if chip.data {
            chip.panel.data(bytes, &mut chip.screen);
        } else {
            for &byte in bytes {
                chip.panel.command(byte, &mut chip.screen);
            }
        }
        if !chip.switching_dc && !api::pin_read(chip.cs) {
            chip.start_spi();
        }
    });
}

extern "C" fn on_rst_change(_user_data: *mut c_void, _pin: api::PinId, value: u32) {
    if value == api::LOW {
        with_chip(|chip| chip.panel.reset(&mut chip.screen));
    }
}

extern "C" fn on_bl_change(_user_data: *mut c_void, _pin: api::PinId, value: u32) {
    with_chip(|chip| {
        let now = api::sim_nanos();
        chip.backlight.edge(value == api::HIGH, now);
        api::timer_start_nanos(chip.timer, BacklightTimer::OFF_AFTER_NS, false);
        chip.update_dimmed(now);
    });
}

extern "C" fn on_backlight_timer(_user_data: *mut c_void) {
    with_chip(|chip| chip.update_dimmed(api::sim_nanos()));
}
