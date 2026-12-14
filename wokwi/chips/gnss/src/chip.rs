//! Wokwi glue: connects the UART, the attributes and a timer to the module
//! model.

use std::cell::RefCell;
use std::ffi::c_void;

use ariadna_wokwi_api as api;

use crate::MORNING_RIDE;
use crate::Module;
use crate::Signal;
use crate::Track;
use crate::WriteQueue;

const BAUD_RATE: u32 = 115_200;
const SECOND_NS: u64 = 1_000_000_000;

thread_local! {
    /// The chip state. `uart_write` is called with the state not borrowed,
    /// because the simulator may call `write_done` before it returns.
    static CHIP: RefCell<Option<Chip>> = const { RefCell::new(None) };
}

struct Chip {
    /// `None` when the track did not parse: the chip stays silent.
    module: Option<Module>,
    queue: WriteQueue,
    uart: api::UARTDevId,
    speed: api::AttrId,
    signal: api::AttrId,
}

fn with_chip<R>(f: impl FnOnce(&mut Chip) -> R) -> Option<R> {
    CHIP.with_borrow_mut(|chip| chip.as_mut().map(f))
}

/// Starts a write when none runs. The piece stays in the queue until
/// `write_done`, so the pointer stays valid and the bytes unchanged. A refused
/// write goes back to the queue and goes out at the next `write_done`.
fn start_write() {
    let Some((uart, piece)) = with_chip(|chip| {
        let uart = chip.uart;
        chip.queue
            .next_piece()
            .map(|piece| (uart, (piece.as_ptr(), piece.len())))
    })
    .flatten() else {
        return;
    };
    let (data, len) = piece;
    // SAFETY: the queue keeps the piece, its heap buffer not moved, until
    // `done` in the `write_done` callback, and `push` only touches other
    // queue memory.
    let started = unsafe { api::uart_write(uart, data, len as u32) };
    if !started {
        with_chip(|chip| chip.queue.cancel());
    }
}

#[unsafe(export_name = "chipInit")]
pub extern "C" fn chip_init() {
    let rx = api::pin_init("RX", api::INPUT_PULLUP);
    let tx = api::pin_init("TX", api::INPUT_PULLUP);
    let uart = api::uart_init(rx, tx, BAUD_RATE, on_rx_data, on_write_done);
    let speed = api::attr_init("speed", 1.0);
    let signal = api::attr_init("signal", 2.0);
    let module = match Track::parse(MORNING_RIDE) {
        Ok(track) => Some(Module::new(track)),
        Err(error) => {
            api::debug_print(&format!("gnss: the track does not parse: {error:?}"));
            None
        }
    };
    let silent = module.is_none();
    CHIP.set(Some(Chip {
        module,
        queue: WriteQueue::default(),
        uart,
        speed,
        signal,
    }));
    if !silent {
        let timer = api::timer_init(on_timer);
        api::timer_start_nanos(timer, SECOND_NS, true);
    }
}

extern "C" fn on_timer(_user_data: *mut c_void) {
    with_chip(|chip| {
        let speed = api::attr_read(chip.speed);
        let signal = Signal::from_level(api::attr_read(chip.signal));
        if let Some(module) = chip.module.as_mut() {
            let burst = module.tick(speed, signal);
            chip.queue.push(burst.as_bytes());
        }
    });
    start_write();
}

extern "C" fn on_rx_data(_user_data: *mut c_void, byte: u8) {
    let queued = with_chip(|chip| {
        let answer = chip.module.as_mut()?.receive(byte)?;
        chip.queue.push(&answer);
        Some(())
    });
    if queued.flatten().is_some() {
        start_write();
    }
}

extern "C" fn on_write_done(_user_data: *mut c_void) {
    with_chip(|chip| chip.queue.done());
    start_write();
}
