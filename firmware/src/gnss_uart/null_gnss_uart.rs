use anyhow::Result;
use anyhow::bail;
use shaku::Component;

use crate::IGnssUart;

#[derive(Component)]
#[shaku(interface = IGnssUart)]
pub struct NullGnssUart;

impl IGnssUart for NullGnssUart {
    fn read(&self) -> Result<String> {
        bail!("null");
    }
}
