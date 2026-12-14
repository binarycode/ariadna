//! The time of the tasks as `ariadna_core::time::Instant`: the milliseconds of
//! the embassy clock since boot.

use ariadna_core::time::Instant;
use embassy_time::Timer;

/// Waits until `deadline`. "Never" (`u64::MAX` ms) and any time past what the
/// timer can hold wait forever.
pub async fn at(deadline: Instant) {
    match embassy_time::Instant::try_from_millis(deadline.as_millis()) {
        Some(deadline) => Timer::at(deadline).await,
        None => core::future::pending().await,
    }
}

pub fn now() -> Instant {
    Instant::from_millis(embassy_time::Instant::now().as_millis())
}
