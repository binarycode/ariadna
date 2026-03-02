#[cfg(test)]
mod mock_status_screen;
mod real_status_screen;

use std::thread::JoinHandle;

use anyhow::Result;
use shaku::Interface;

#[cfg(test)]
pub use self::mock_status_screen::MockStatusScreen;
pub use self::real_status_screen::RealStatusScreen as StatusScreen;

pub trait IStatusScreen: Interface {
    fn run(&self) -> Result<JoinHandle<()>>;
}
