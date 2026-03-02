use shaku::Component;

use crate::IEsp32;

#[derive(Component)]
#[shaku(interface = IEsp32)]
pub struct NullEsp32;

impl IEsp32 for NullEsp32 {
    fn init(&self) {}

    fn halt(&self) {}

    fn sleep(&self, _ms: u32) {}
}
