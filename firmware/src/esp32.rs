#[cfg(test)]
mod mock_esp32;
#[cfg(not(target_arch = "xtensa"))]
mod null_esp32;
#[cfg(target_arch = "xtensa")]
mod real_esp32;

use shaku::Interface;

#[cfg(test)]
pub use self::mock_esp32::MockEsp32;
#[cfg(not(target_arch = "xtensa"))]
pub use self::null_esp32::NullEsp32 as Esp32;
#[cfg(target_arch = "xtensa")]
pub use self::real_esp32::RealEsp32 as Esp32;

pub trait IEsp32: Interface {
    fn init(&self);
    fn halt(&self);
    fn sleep(&self, ms: u32);
}
