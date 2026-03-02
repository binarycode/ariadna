#[cfg(test)]
mod mock_log;
mod real_log;

use shaku::Interface;

#[cfg(test)]
pub use self::mock_log::MockLog;
pub use self::real_log::RealLog as Log;

pub trait ILog: Interface {
    fn trace(&self, message: &str);
    fn debug(&self, message: &str);
    fn info(&self, message: &str);
    fn warn(&self, message: &str);
    fn error(&self, message: &str);
}
