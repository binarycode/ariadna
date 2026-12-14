//! The SY6970 charger at address 0x6A on I2C0 (SDA GPIO5, SCL GPIO6).
//!
//! The chip charges at its default current and stops when its I2C watchdog
//! expires, until firmware sets it up. [`Sy6970::set_up`] runs first in the
//! start-up: 192 mA charge current, watchdog off, ADC on.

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
const REG14: u8 = 0x14;

/// REG02 bit 7: start a conversion. Bit 6: convert continuously.
const REG02_ADC_START_CONTINUOUS: u8 = 0b1100_0000;
/// REG04 bits 6:0: the charge current in steps of 64 mA.
const REG04_CURRENT_MASK: u8 = 0x7F;
const CURRENT_STEP_MA: u16 = 64;
/// REG07 bits 5:4: the watchdog timer, 00 for off.
const REG07_WATCHDOG_MASK: u8 = 0b0011_0000;
/// REG14 bits 1:0: the device revision, 0 on the SY6970.
const REG14_CHIP_MASK: u8 = 0b11;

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

pub struct Sy6970 {
    i2c: I2c<'static, Blocking>,
}

impl Sy6970 {
    pub fn new(i2c: I2c<'static, Blocking>) -> Self {
        Self { i2c }
    }

    fn read(&mut self, register: u8) -> Result<u8, Error> {
        let mut value = [0];
        self.i2c.write_read(ADDRESS, &[register], &mut value)?;
        Ok(value[0])
    }

    /// Reads a register, replaces the bits of `mask` by those of `bits`, and
    /// writes it back.
    fn update(&mut self, register: u8, mask: u8, bits: u8) -> Result<(), Error> {
        let value = self.read(register)?;
        self.i2c.write(ADDRESS, &[register, (value & !mask) | (bits & mask)])?;
        Ok(())
    }

    /// Sets 192 mA and the watchdog off, starts the ADC, and reads the
    /// settings back. Writes nothing when REG14 does not match an SY6970.
    pub fn set_up(&mut self) -> Result<SetUp, Error> {
        let chip = self.read(REG14)?;
        if chip & REG14_CHIP_MASK != 0 {
            return Err(Error::UnknownChip(chip));
        }
        self.update(REG07, REG07_WATCHDOG_MASK, 0)?;
        self.update(REG04, REG04_CURRENT_MASK, (CHARGE_CURRENT_MA / CURRENT_STEP_MA) as u8)?;
        self.update(REG02, REG02_ADC_START_CONTINUOUS, REG02_ADC_START_CONTINUOUS)?;
        let reg04 = self.read(REG04)?;
        let reg07 = self.read(REG07)?;
        Ok(SetUp {
            chip,
            charge_current_ma: u16::from(reg04 & REG04_CURRENT_MASK) * CURRENT_STEP_MA,
            watchdog_off: reg07 & REG07_WATCHDOG_MASK == 0,
        })
    }
}
