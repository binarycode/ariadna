#[cfg(test)]
mod mock_gnss_uart;
#[cfg(not(target_arch = "xtensa"))]
mod null_gnss_uart;
#[cfg(target_arch = "xtensa")]
mod real_gnss_uart;

use anyhow::Result;
use shaku::Interface;

#[cfg(test)]
pub use self::mock_gnss_uart::MockGnssUart;
#[cfg(not(target_arch = "xtensa"))]
pub use self::null_gnss_uart::NullGnssUart as GnssUart;
#[cfg(target_arch = "xtensa")]
pub use self::real_gnss_uart::RealGnssUart as GnssUart;
#[cfg(target_arch = "xtensa")]
pub use self::real_gnss_uart::RealGnssUartParameters as GnssUartParameters;

pub trait IGnssUart: Interface {
    fn read(&self) -> Result<String>;
}
