use esp_idf_hal::delay::FreeRtos;
use esp_idf_svc::log::EspLogger;
use shaku::Component;

use crate::IEsp32;

#[derive(Component)]
#[shaku(interface = IEsp32)]
pub struct RealEsp32;

impl IEsp32 for RealEsp32 {
    fn init(&self) {
        esp_idf_svc::sys::link_patches();
        EspLogger::initialize_default();
    }

    fn halt(&self) {
        loop {
            FreeRtos::delay_ms(u32::MAX);
        }
    }

    fn sleep(&self, ms: u32) {
        FreeRtos::delay_ms(ms);
    }
}
