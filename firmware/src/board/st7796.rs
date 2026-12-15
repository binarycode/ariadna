//! The driver of the ST7796 panel controller on SPI2 with DMA.
//!
//! CS is a plain GPIO output, so that the SD card can share the bus later.

use ariadna_ui::Framebuffer;
use ariadna_ui::SCREEN_HEIGHT;
use ariadna_ui::SCREEN_WIDTH;
use embassy_time::Timer;
use esp_hal::Async;
use esp_hal::gpio::Output;
use esp_hal::spi;
use esp_hal::spi::master::SpiDma;

/// The SPI clock at start-up.
pub const SPI_FREQUENCY_MHZ: u32 = 80;
/// The first of the controller's 320 columns that the glass shows.
pub const COLUMN_OFFSET: u16 = 49;
/// MX and BGR: portrait, rotation 0 in LilyGO's code.
pub const MADCTL: u8 = 0x48;

const SLPIN: u8 = 0x10;
const SLPOUT: u8 = 0x11;
const DISPOFF: u8 = 0x28;
const DISPON: u8 = 0x29;
const CASET: u8 = 0x2A;
const RASET: u8 = 0x2B;
const RAMWR: u8 = 0x2C;

const RESET_LOW_MS: u64 = 10;
const RESET_WAIT_MS: u64 = 120;
const SLEEP_WAIT_MS: u64 = 120;

/// LilyGO's init sequence (`ST7796_Init.h`, setup 214) as (command, data,
/// wait in ms after it).
const INIT: &[(u8, &[u8], u64)] = &[
    // 1. SWRESET
    (0x01, &[], 120),
    // 2. SLPOUT
    (SLPOUT, &[], 120),
    // 3. Command set control: unlock the vendor commands.
    (0xF0, &[0xC3], 0),
    (0xF0, &[0x96], 0),
    // 4. MADCTL
    (0x36, &[MADCTL], 0),
    // 5. COLMOD: 16 bits for each pixel.
    (0x3A, &[0x55], 0),
    // 6. Column inversion
    (0xB4, &[0x01], 0),
    // 7. Display function control
    (0xB6, &[0x80, 0x02, 0x3B], 0),
    // 8. Display output control adjust
    (0xE8, &[0x40, 0x8A, 0x00, 0x00, 0x29, 0x19, 0xA5, 0x33], 0),
    // 9. Power control 2, power control 3, VCOM
    (0xC1, &[0x06], 0),
    (0xC2, &[0xA7], 0),
    (0xC5, &[0x18], 120),
    // 10. Positive gamma
    (
        0xE0,
        &[
            0xF0, 0x09, 0x0B, 0x06, 0x04, 0x15, 0x2F, 0x54, 0x42, 0x3C, 0x17, 0x14, 0x18, 0x1B,
        ],
        0,
    ),
    // 11. Negative gamma
    (
        0xE1,
        &[
            0xE0, 0x09, 0x0B, 0x06, 0x04, 0x03, 0x2B, 0x43, 0x42, 0x3B, 0x16, 0x14, 0x17, 0x1B,
        ],
        120,
    ),
    // 12. Command set control: lock the vendor commands.
    (0xF0, &[0x3C], 0),
    (0xF0, &[0x69], 0),
    // 13. INVON
    (0x21, &[], 0),
    // 14. DISPON
    (DISPON, &[], 120),
];

/// The longest data of an init step.
const MAX_INIT_DATA: usize = 14;

const _: () = {
    let mut step = 0;
    while step < INIT.len() {
        assert!(INIT[step].1.len() <= MAX_INIT_DATA);
        step += 1;
    }
};

#[derive(Debug)]
pub enum Error {
    Spi(spi::Error),
}

impl From<spi::Error> for Error {
    fn from(error: spi::Error) -> Self {
        Self::Spi(error)
    }
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Spi(error) => write!(f, "SPI {error:?}"),
        }
    }
}

pub struct St7796 {
    spi: SpiDma<'static, Async>,
    cs: Output<'static>,
    dc: Output<'static>,
    rst: Output<'static>,
}

impl St7796 {
    pub fn new(spi: SpiDma<'static, Async>, cs: Output<'static>, dc: Output<'static>, rst: Output<'static>) -> Self {
        Self { spi, cs, dc, rst }
    }

    /// Resets the controller with RST, then sends the init sequence.
    pub async fn init(&mut self) -> Result<(), Error> {
        self.rst.set_low();
        Timer::after_millis(RESET_LOW_MS).await;
        self.rst.set_high();
        Timer::after_millis(RESET_WAIT_MS).await;

        for &(command, data, wait_ms) in INIT {
            // The table is in flash, which the DMA cannot read: the data goes
            // through a buffer in RAM.
            let mut buffer = [0; MAX_INIT_DATA];
            let buffer = &mut buffer[..data.len()];
            buffer.copy_from_slice(data);
            self.command(command, buffer).await?;
            if wait_ms > 0 {
                Timer::after_millis(wait_ms).await;
            }
        }
        Ok(())
    }

    /// Sends a full-screen frame.
    pub async fn flush(&mut self, frame: &Framebuffer<'_>) -> Result<(), Error> {
        let columns = window(COLUMN_OFFSET, COLUMN_OFFSET + SCREEN_WIDTH - 1);
        let rows = window(0, SCREEN_HEIGHT - 1);
        self.command(CASET, &columns).await?;
        self.command(RASET, &rows).await?;
        // The frame is the data of RAMWR: one DMA write with CS low.
        self.command(RAMWR, frame.as_bytes()).await
    }

    /// Display off, then sleep in.
    pub async fn sleep(&mut self) -> Result<(), Error> {
        self.command(DISPOFF, &[]).await?;
        self.command(SLPIN, &[]).await?;
        Timer::after_millis(SLEEP_WAIT_MS).await;
        Ok(())
    }

    /// Sleep out, then display on. The RAM keeps the last frame.
    pub async fn wake(&mut self) -> Result<(), Error> {
        self.command(SLPOUT, &[]).await?;
        Timer::after_millis(SLEEP_WAIT_MS).await;
        self.command(DISPON, &[]).await
    }

    /// Sends a command and its data with CS low: the command byte with DC low,
    /// the data with DC high. The data must be in RAM (internal or PSRAM),
    /// because the DMA cannot read flash.
    async fn command(&mut self, command: u8, data: &[u8]) -> Result<(), Error> {
        let _selected = Selected::new(&mut self.cs);
        self.dc.set_low();
        self.spi.write_async(&[command]).await?;
        self.dc.set_high();
        self.spi.write_async(data).await?;
        Ok(())
    }
}

/// CS low while it lives. It sets CS high when dropped, also when a future
/// that sends is dropped before its end (design 4.16).
struct Selected<'a> {
    cs: &'a mut Output<'static>,
}

impl<'a> Selected<'a> {
    fn new(cs: &'a mut Output<'static>) -> Selected<'a> {
        cs.set_low();
        Selected { cs }
    }
}

impl Drop for Selected<'_> {
    fn drop(&mut self) {
        self.cs.set_high();
    }
}

/// The data of CASET or RASET: first and last address, high byte first.
fn window(first: u16, last: u16) -> [u8; 4] {
    let [first_high, first_low] = first.to_be_bytes();
    let [last_high, last_low] = last.to_be_bytes();
    [first_high, first_low, last_high, last_low]
}
