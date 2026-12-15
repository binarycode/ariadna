//! The SY6970 battery charger chip for Wokwi: an I2C register file at 0x6A
//! with the status and ADC registers computed from two controls. The model is
//! plain Rust with no Wokwi calls.
//!
//! The chip keeps its own register numbers on purpose. It models the charger
//! on its own, so a bug in `ariadna-core` is not mirrored here.

mod charger;
#[cfg(target_arch = "wasm32")]
mod chip;

pub use charger::ADDRESS;
pub use charger::Charger;
