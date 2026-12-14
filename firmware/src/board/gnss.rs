//! The UART of the GNSS module: UART1, TX on GPIO43, RX on GPIO44 (the left
//! Qwiic port), 8N1.
//!
//! Moves bytes and sets the baud rate. The protocol is
//! `ariadna_core::gnss::Link`.
//!
//! An async driver of esp-hal cannot move to another executor (`Async` is not
//! `Send`), so start-up creates the UART in blocking mode, and the GNSS task
//! turns it async on its own executor with [`GnssUart::into_async`].

use esp_hal::Async;
use esp_hal::Blocking;
use esp_hal::DriverMode;
use esp_hal::peripherals::GPIO43;
use esp_hal::peripherals::GPIO44;
use esp_hal::peripherals::UART1;
use esp_hal::uart::Config;
use esp_hal::uart::RxConfig;
use esp_hal::uart::RxError;
use esp_hal::uart::RxErrorKind;
use esp_hal::uart::TxError;
use esp_hal::uart::Uart;

/// The rate at start-up, the first rate of the link's search.
const START_BAUD: u32 = 115_200;

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub enum Error {
    /// The UART cannot run at the rate.
    Config,
    Receive(RxError),
    Transmit(TxError),
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Config => write!(f, "the UART cannot run at this rate"),
            Self::Receive(error) => write!(f, "{error}"),
            Self::Transmit(error) => write!(f, "{error}"),
        }
    }
}

pub struct GnssUart<Dm: DriverMode> {
    uart: Uart<'static, Dm>,
}

impl GnssUart<Blocking> {
    /// Start-up only: panics if the UART does not take the configuration.
    pub fn new(uart: UART1<'static>, tx: GPIO43<'static>, rx: GPIO44<'static>) -> GnssUart<Blocking> {
        let uart = Uart::new(uart, config(START_BAUD))
            .expect("UART1 configuration")
            .with_tx(tx)
            .with_rx(rx);
        GnssUart { uart }
    }

    /// Binds the UART interrupt on the current core, at esp-hal's default
    /// priority (1).
    pub fn into_async(self) -> GnssUart<Async> {
        GnssUart {
            uart: self.uart.into_async(),
        }
    }
}

impl GnssUart<Async> {
    /// Sets the rate. The bytes that the receive FIFO holds are dropped, and
    /// so is any byte that [`GnssUart::send`] has not sent yet.
    pub fn set_baud(&mut self, rate: u32) -> Result<(), Error> {
        self.uart.apply_config(&config(rate)).map_err(|_| Error::Config)
    }

    /// Waits for at least one byte, then takes what the FIFO holds, up to
    /// `buf.len()`.
    ///
    /// Cancellation-safe: the bytes leave the FIFO only in the poll that
    /// returns them.
    pub async fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        self.uart.read_async(buf).await.map_err(Error::Receive)
    }

    /// Takes what the FIFO holds, up to `buf.len()`, without waiting. Returns
    /// 0 when the FIFO is empty.
    pub fn read_buffered(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        self.uart.read_buffered(buf).map_err(Error::Receive)
    }

    /// Returns when the stop bit of the last byte has left the pin.
    pub async fn send(&mut self, bytes: &[u8]) -> Result<(), Error> {
        let mut rest = bytes;
        while !rest.is_empty() {
            // Writes at least one byte: it waits for room in the FIFO.
            let written = self.uart.write_async(rest).await.map_err(Error::Transmit)?;
            rest = rest.get(written..).unwrap_or_default();
        }
        self.uart.flush_async().await.map_err(Error::Transmit)
    }
}

/// 8N1 at `rate`. Only a FIFO overflow fails a read: framing and parity errors
/// are what a wrong rate gives during the search, and the hardware drops
/// those bytes.
fn config(rate: u32) -> Config {
    Config::default()
        .with_baudrate(rate)
        .with_rx(RxConfig::default().with_reported_errors(RxErrorKind::FifoOverflowed))
}
