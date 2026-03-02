use shaku::Component;

use crate::ILog;

#[derive(Component)]
#[shaku(interface = ILog)]
pub struct RealLog;

impl ILog for RealLog {
    fn trace(&self, message: &str) {
        log::trace!("{message}");
    }

    fn debug(&self, message: &str) {
        log::debug!("{message}");
    }

    fn info(&self, message: &str) {
        log::info!("{message}");
    }

    fn warn(&self, message: &str) {
        log::warn!("{message}");
    }

    fn error(&self, message: &str) {
        log::error!("{message}");
    }
}
