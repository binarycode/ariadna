//! The SY6970 charger at address 0x6A on I2C0 (SDA GPIO5, SCL GPIO6).
//!
//! The chip charges at its default current and stops when its I2C watchdog
//! expires, until firmware sets it up. [`Sy6970::set_up`] runs first in the
//! start-up: 192 mA charge current, watchdog off, ADC on.
//!
//! The driver runs on a [`Bus`]. Start-up uses the blocking I2C, whose futures
//! are ready at their first poll. An async driver of esp-hal cannot move to
//! another executor (`Async` is not `Send`), so the battery task turns the bus
//! async on its own executor with [`Sy6970::into_async`].

use ariadna_core::battery::BatteryReading;
use esp_hal::Async;
use esp_hal::Blocking;
use esp_hal::i2c::master::Error as I2cError;
use esp_hal::i2c::master::I2c;

/// The 7-bit I2C address.
pub const ADDRESS: u8 = 0x6A;
/// The charge current that `set_up` sets, in mA.
pub const CHARGE_CURRENT_MA: u16 = 192;

const REG02: u8 = 0x02;
const REG04: u8 = 0x04;
const REG07: u8 = 0x07;
const REG0B: u8 = 0x0B;
const REG0E: u8 = 0x0E;
const REG11: u8 = 0x11;
const REG14: u8 = 0x14;

/// REG02 bit 7: start a conversion. Bit 6: convert continuously.
const REG02_ADC_START_CONTINUOUS: u8 = 0b1100_0000;
/// REG02 bit 6 alone: the setting that stays, which `check` looks at.
const REG02_ADC_CONTINUOUS: u8 = 0b0100_0000;
/// REG04 bits 6:0: the charge current in steps of 64 mA.
const REG04_CURRENT_MASK: u8 = 0x7F;
const CURRENT_STEP_MA: u16 = 64;
/// REG04 bits 6:0 after `set_up`: 3 steps, 192 mA.
const REG04_CURRENT: u8 = (CHARGE_CURRENT_MA / CURRENT_STEP_MA) as u8;
/// REG07 bits 5:4: the watchdog timer, 00 for off.
const REG07_WATCHDOG_MASK: u8 = 0b0011_0000;
/// REG14 bits 1:0: the device revision, 0 on the SY6970.
const REG14_CHIP_MASK: u8 = 0b11;

/// The I2C transactions the driver needs, blocking or async.
pub(crate) trait Bus {
    /// Writes `bytes`, then reads `buffer` full, in one transaction.
    async fn write_read(&mut self, address: u8, bytes: &[u8], buffer: &mut [u8]) -> Result<(), I2cError>;

    async fn write(&mut self, address: u8, bytes: &[u8]) -> Result<(), I2cError>;
}

/// The blocking calls: each future is ready at its first poll.
impl Bus for I2c<'static, Blocking> {
    async fn write_read(&mut self, address: u8, bytes: &[u8], buffer: &mut [u8]) -> Result<(), I2cError> {
        I2c::write_read(self, address, bytes, buffer)
    }

    async fn write(&mut self, address: u8, bytes: &[u8]) -> Result<(), I2cError> {
        I2c::write(self, address, bytes)
    }
}

impl Bus for I2c<'static, Async> {
    async fn write_read(&mut self, address: u8, bytes: &[u8], buffer: &mut [u8]) -> Result<(), I2cError> {
        self.write_read_async(address, bytes, buffer).await
    }

    async fn write(&mut self, address: u8, bytes: &[u8]) -> Result<(), I2cError> {
        self.write_async(address, bytes).await
    }
}

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub enum Error {
    I2c(I2cError),
    /// REG14 bits 1:0 are not 0: this is not an SY6970.
    UnknownChip(u8),
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::I2c(error) => write!(f, "i2c: {error}"),
            Self::UnknownChip(value) => write!(f, "unknown chip (REG14 {value:#04x})"),
        }
    }
}

impl From<I2cError> for Error {
    fn from(error: I2cError) -> Self {
        Self::I2c(error)
    }
}

/// What the registers say after `set_up`.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub struct SetUp {
    /// REG14.
    pub chip: u8,
    pub charge_current_ma: u16,
    pub watchdog_off: bool,
}

/// The settings that `check` found lost, before it set the chip up again.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub struct Lost {
    pub reg02: u8,
    pub reg04: u8,
    pub reg07: u8,
}

pub struct Sy6970<B> {
    bus: B,
}

impl<B: Bus> Sy6970<B> {
    pub fn new(bus: B) -> Self {
        Self { bus }
    }

    async fn read(&mut self, register: u8) -> Result<u8, Error> {
        let mut value = [0];
        self.bus.write_read(ADDRESS, &[register], &mut value).await?;
        Ok(value[0])
    }

    /// Reads a register, replaces the bits of `mask` by those of `bits`, and
    /// writes it back.
    async fn update(&mut self, register: u8, mask: u8, bits: u8) -> Result<(), Error> {
        let value = self.read(register).await?;
        self.bus
            .write(ADDRESS, &[register, (value & !mask) | (bits & mask)])
            .await?;
        Ok(())
    }

    /// Sets 192 mA and the watchdog off, starts the ADC, and reads the
    /// settings back. Writes nothing when REG14 does not match an SY6970.
    pub async fn set_up(&mut self) -> Result<SetUp, Error> {
        let chip = self.read(REG14).await?;
        if chip & REG14_CHIP_MASK != 0 {
            return Err(Error::UnknownChip(chip));
        }
        self.update(REG07, REG07_WATCHDOG_MASK, 0).await?;
        self.update(REG04, REG04_CURRENT_MASK, REG04_CURRENT).await?;
        self.update(REG02, REG02_ADC_START_CONTINUOUS, REG02_ADC_START_CONTINUOUS)
            .await?;
        let reg04 = self.read(REG04).await?;
        let reg07 = self.read(REG07).await?;
        Ok(SetUp {
            chip,
            charge_current_ma: u16::from(reg04 & REG04_CURRENT_MASK) * CURRENT_STEP_MA,
            watchdog_off: reg07 & REG07_WATCHDOG_MASK == 0,
        })
    }

    /// Reads REG0B, REG0E and REG11, one register in each transaction.
    pub async fn reading(&mut self) -> Result<BatteryReading, Error> {
        let reg0b = self.read(REG0B).await?;
        let reg0e = self.read(REG0E).await?;
        let reg11 = self.read(REG11).await?;
        Ok(BatteryReading::from_registers(reg0b, reg0e, reg11))
    }

    /// Whether the chip still holds the settings of `set_up`: the continuous
    /// ADC, the charge current and the watchdog off. A chip that lost any of
    /// them (a reset of its registers, or a set-up that an I2C error cut
    /// short) is set up again, and the values found come back as [`Lost`].
    pub async fn check(&mut self) -> Result<Option<Lost>, Error> {
        let reg02 = self.read(REG02).await?;
        let reg04 = self.read(REG04).await?;
        let reg07 = self.read(REG07).await?;
        if reg02 & REG02_ADC_CONTINUOUS != 0
            && reg04 & REG04_CURRENT_MASK == REG04_CURRENT
            && reg07 & REG07_WATCHDOG_MASK == 0
        {
            return Ok(None);
        }
        self.set_up().await?;
        Ok(Some(Lost { reg02, reg04, reg07 }))
    }
}

impl Sy6970<I2c<'static, Blocking>> {
    /// Binds the I2C interrupt on the current core, at esp-hal's default
    /// priority (1).
    pub fn into_async(self) -> Sy6970<I2c<'static, Async>> {
        Sy6970 {
            bus: self.bus.into_async(),
        }
    }
}
