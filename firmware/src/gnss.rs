#[cfg(test)]
mod mock_gnss;
mod real_gnss;

use std::thread::JoinHandle;

use anyhow::Result;
use shaku::Interface;

#[cfg(test)]
pub use self::mock_gnss::MockGnss;
pub use self::real_gnss::RealGnss as Gnss;

pub trait IGnss: Interface {
    fn run(&self) -> Result<JoinHandle<()>>;
}
