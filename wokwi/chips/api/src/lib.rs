//! Safe functions over the Wokwi custom chip API (`wokwi_chip_ll`).
//!
//! Only for `wasm32`, so that host builds and tests never link the Wokwi
//! imports. Callbacks get a null `user_data`: each chip keeps its state in one
//! static.

#![cfg(target_arch = "wasm32")]

use std::ffi::CString;
use std::ffi::c_void;
use std::ptr;

pub use wokwi_chip_ll::AttrId;
pub use wokwi_chip_ll::BufferId;
pub use wokwi_chip_ll::HIGH;
pub use wokwi_chip_ll::I2CDevId;
pub use wokwi_chip_ll::INPUT;
pub use wokwi_chip_ll::INPUT_PULLUP;
pub use wokwi_chip_ll::LOW;
pub use wokwi_chip_ll::NO_PIN;
pub use wokwi_chip_ll::PinId;
pub use wokwi_chip_ll::SPIDevId;
pub use wokwi_chip_ll::TimerId;
pub use wokwi_chip_ll::UARTDevId;

/// Called with the new level (`LOW` or `HIGH`) of a watched pin.
pub type PinChange = extern "C" fn(user_data: *mut c_void, pin: PinId, value: u32);
/// Called when an SPI transaction ends, with the number of bytes received.
pub type SpiDone = extern "C" fn(user_data: *mut c_void, buffer: *mut u8, count: u32);
/// Called with each byte received on the UART RX pin.
pub type UartRxData = extern "C" fn(user_data: *mut c_void, byte: u8);
/// Called when a UART write has ended.
pub type UartWriteDone = extern "C" fn(user_data: *mut c_void);
/// Called when a timer fires.
pub type TimerCallback = extern "C" fn(user_data: *mut c_void);

/// Prints to the simulator log. A message with a NUL byte is dropped.
pub fn debug_print(message: &str) {
    if let Ok(message) = CString::new(message) {
        // SAFETY: the string is NUL-terminated and outlives the call.
        unsafe { wokwi_chip_ll::debugPrint(message.as_ptr()) }
    }
}

/// Only valid inside `chip_init`.
pub fn pin_init(name: &str, mode: u32) -> PinId {
    let name = CString::new(name).expect("pin names have no NUL byte");
    // SAFETY: the string is NUL-terminated and outlives the call.
    unsafe { wokwi_chip_ll::pinInit(name.as_ptr(), mode) }
}

/// Whether the pin is high.
pub fn pin_read(pin: PinId) -> bool {
    // SAFETY: plain value call.
    unsafe { wokwi_chip_ll::pinRead(pin) == HIGH }
}

/// Calls `pin_change` on both edges. Returns false if the pin already has a
/// watch.
pub fn pin_watch(pin: PinId, pin_change: PinChange) -> bool {
    let config = wokwi_chip_ll::WatchConfig {
        user_data: ptr::null(),
        edge: wokwi_chip_ll::BOTH,
        pin_change,
    };
    // SAFETY: the simulator copies the config during the call.
    unsafe { wokwi_chip_ll::pinWatch(pin, &config) }
}

/// Only valid inside `chip_init`.
pub fn spi_init(sck: PinId, mosi: PinId, miso: PinId, mode: u32, done: SpiDone) -> SPIDevId {
    let config = wokwi_chip_ll::SPIConfig {
        user_data: ptr::null(),
        sck,
        mosi,
        miso,
        mode,
        done,
    };
    // SAFETY: the simulator copies the config during the call.
    unsafe { wokwi_chip_ll::spiInit(&config) }
}

/// Starts an SPI transaction that receives up to `count` bytes into `buffer`.
/// The `done` callback runs when the buffer is full or on `spi_stop`.
///
/// # Safety
///
/// `buffer` must be valid for writes of `count` bytes until the `done`
/// callback, and no Rust reference to that memory may be used until then: the
/// simulator writes into it between callbacks.
pub unsafe fn spi_start(dev: SPIDevId, buffer: *mut u8, count: u32) {
    // SAFETY: the caller keeps the buffer valid and untouched until `done`.
    unsafe { wokwi_chip_ll::spiStart(dev, buffer.cast_const(), count) }
}

/// Ends the running transaction. The simulator calls `done` with the bytes
/// received so far before this returns.
pub fn spi_stop(dev: SPIDevId) {
    // SAFETY: plain value call.
    unsafe { wokwi_chip_ll::spiStop(dev) }
}

/// Returns the framebuffer with its width and height in pixels (`display` in
/// the chip json). Only valid inside `chip_init`.
pub fn framebuffer_init() -> (BufferId, u32, u32) {
    let mut width = 0;
    let mut height = 0;
    // SAFETY: both pointers are valid for the call.
    let buffer = unsafe { wokwi_chip_ll::framebufferInit(&mut width, &mut height) };
    (buffer, width, height)
}

/// Copies `data` into the framebuffer at byte `offset`. RGBA, 4 bytes per
/// pixel.
pub fn buffer_write(buffer: BufferId, offset: u32, data: &[u8]) {
    let len = u32::try_from(data.len()).expect("framebuffer writes are smaller than 4 GB");
    // SAFETY: the simulator copies `len` bytes from `data` during the call.
    unsafe { wokwi_chip_ll::bufferWrite(buffer, offset, data.as_ptr(), len) };
}

/// Only valid inside `chip_init`.
pub fn timer_init(callback: TimerCallback) -> TimerId {
    let config = wokwi_chip_ll::TimerConfig {
        user_data: ptr::null(),
        callback,
    };
    // SAFETY: the simulator copies the config during the call.
    unsafe { wokwi_chip_ll::timerInit(&config) }
}

/// Fires the timer after `nanos` of simulated time. Restarts a running timer.
pub fn timer_start_nanos(timer: TimerId, nanos: u64, repeat: bool) {
    // SAFETY: plain value call.
    unsafe { wokwi_chip_ll::timerStartNanos(timer, nanos as f64, repeat) }
}

pub fn timer_stop(timer: TimerId) {
    // SAFETY: plain value call.
    unsafe { wokwi_chip_ll::timerStop(timer) }
}

/// Simulated time in nanoseconds.
pub fn sim_nanos() -> u64 {
    // SAFETY: plain value call.
    unsafe { wokwi_chip_ll::getSimNanos() as u64 }
}

/// Only valid inside `chip_init`.
pub fn uart_init(rx: PinId, tx: PinId, baud_rate: u32, rx_data: UartRxData, write_done: UartWriteDone) -> UARTDevId {
    let config = wokwi_chip_ll::UARTConfig {
        user_data: ptr::null(),
        rx,
        tx,
        baud_rate,
        rx_data,
        write_done,
    };
    // SAFETY: the simulator copies the config during the call.
    unsafe { wokwi_chip_ll::uartInit(&config) }
}

/// Starts a UART write of `count` bytes. Returns false, and writes nothing,
/// while an earlier write runs. The `write_done` callback runs when the bytes
/// are out.
///
/// # Safety
///
/// `data` must be valid for reads of `count` bytes and unchanged until the
/// `write_done` callback, because the API does not say that the simulator
/// copies the bytes.
pub unsafe fn uart_write(dev: UARTDevId, data: *const u8, count: u32) -> bool {
    // SAFETY: the caller keeps the bytes valid and unchanged until
    // `write_done`.
    unsafe { wokwi_chip_ll::uartWrite(dev, data, count) }
}

/// Declares the attribute `name` (a `controls` entry of the chip json) with a
/// default value. Only valid inside `chip_init`.
pub fn attr_init(name: &str, default: f64) -> AttrId {
    let name = CString::new(name).expect("attribute names have no NUL byte");
    // SAFETY: the string is NUL-terminated and outlives the call.
    unsafe { wokwi_chip_ll::attrInit(name.as_ptr(), default) }
}

/// The current value of the attribute, as an integer.
pub fn attr_read(attr: AttrId) -> u32 {
    // SAFETY: plain value call.
    unsafe { wokwi_chip_ll::attrRead(attr) }
}

/// The callbacks of an I2C device.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
pub struct I2cCallbacks {
    /// A transaction starts. `read` is true for a read. Return true to
    /// acknowledge.
    pub connect: extern "C" fn(user_data: *mut c_void, address: u32, read: bool) -> bool,
    /// The master reads a byte.
    pub read: extern "C" fn(user_data: *mut c_void) -> u8,
    /// The master writes a byte. Return true to acknowledge.
    pub write: extern "C" fn(user_data: *mut c_void, data: u8) -> bool,
    /// The transaction ends.
    pub disconnect: extern "C" fn(user_data: *mut c_void),
}

/// Answers on the 7-bit `address`. Only valid inside `chip_init`.
pub fn i2c_init(address: u8, scl: PinId, sda: PinId, callbacks: I2cCallbacks) -> I2CDevId {
    let config = wokwi_chip_ll::I2CConfig {
        user_data: ptr::null(),
        address: u32::from(address),
        scl,
        sda,
        connect: callbacks.connect,
        read: callbacks.read,
        write: callbacks.write,
        disconnect: callbacks.disconnect,
    };
    // SAFETY: the simulator copies the config during the call.
    unsafe { wokwi_chip_ll::i2cInit(&config) }
}
