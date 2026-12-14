//! The GNSS task (design 4.8): runs the link of `ariadna_core::gnss` on the
//! UART and sends each [`GnssUpdate`] to the main task through [`UPDATES`].

use ariadna_core::gnss::GnssUpdate;
use ariadna_core::gnss::Link;
use ariadna_core::gnss::LinkCounts;
use ariadna_core::gnss::Output;
use ariadna_core::gnss::Report;
use ariadna_core::gnss::StreamCounts;
use ariadna_core::time::Instant;
use embassy_futures::select::Either;
use embassy_futures::select::select;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Channel;
use embassy_sync::channel::TrySendError;
use embassy_time::Timer;
use esp_hal::Async;
use esp_hal::Blocking;

use crate::board::GnssUart;

/// The updates for the main task. When it is full, the oldest update gives
/// way to the new one.
pub static UPDATES: Channel<CriticalSectionRawMutex, GnssUpdate, 8> = Channel::new();

/// Half the 128-byte receive FIFO. A read also sets the FIFO-full interrupt
/// to its length, so the task has 64 byte times (5.6 ms at 115200) to come
/// back before the FIFO overflows.
const READ_CHUNK: usize = 64;
/// The shortest time between two count lines in the log.
const COUNTS_PERIOD_MS: u64 = 10_000;

#[embassy_executor::task]
pub async fn run(uart: GnssUart<Blocking>) {
    let mut uart = uart.into_async();
    let mut link = Link::new(now());
    let mut counts_log = CountsLog::new(now());
    let mut dropped: u32 = 0;
    let mut buf = [0u8; READ_CHUNK];
    loop {
        carry_out(&mut link, &mut uart, &mut dropped).await;
        counts_log.counts(link.counts(), now());

        let deadline = link.deadline();
        let time = now();
        // A steady stream of bytes keeps the read ready, so the deadline
        // is checked before the wait, not only by the timer.
        if time >= deadline {
            tick(&mut link, &mut uart, &mut buf);
            continue;
        }
        match select(uart.read(&mut buf), at(deadline)).await {
            Either::First(Ok(len)) => link.received(buf.get(..len).unwrap_or_default(), now()),
            Either::First(Err(error)) => log::error!("gnss: UART receive error: {error}"),
            Either::Second(()) => tick(&mut link, &mut uart, &mut buf),
        }
    }
}

/// Feeds the link what the receive FIFO already holds, without waiting, then
/// ticks it. The read wakes only at 64 bytes or a pause, so up to 63 bytes
/// can wait there: an `ACK` that the tick must see, and bytes that would
/// leave too little room in the FIFO while the tick's set-up frame is sent.
fn tick(link: &mut Link, uart: &mut GnssUart<Async>, buf: &mut [u8]) {
    loop {
        match uart.read_buffered(buf) {
            Ok(len) => {
                link.received(buf.get(..len).unwrap_or_default(), now());
                // Only a full buffer may have left bytes behind.
                if len == 0 || len < buf.len() {
                    break;
                }
            }
            Err(error) => {
                log::error!("gnss: UART receive error: {error}");
                break;
            }
        }
    }
    link.tick(now());
}

/// Carries out the outputs of the link, oldest first, until none is left.
async fn carry_out(link: &mut Link, uart: &mut GnssUart<Async>, dropped: &mut u32) {
    while let Some(output) = link.poll_output() {
        match output {
            Output::SetBaud(rate) => {
                if let Err(error) = uart.set_baud(rate) {
                    log::error!("gnss: UART at {rate} baud: {error}");
                }
            }
            Output::Send(bytes) => {
                if let Err(error) = uart.send(bytes).await {
                    log::error!("gnss: UART send failed: {error}");
                }
                // Also after a failure: the link has no timeout of its own
                // while it waits for `sent`. And before the next read: an ACK
                // that comes before `sent` is lost.
                link.sent(now());
            }
            Output::Update(update) => publish(update, dropped),
            Output::Report(report) => log_report(report),
        }
    }
}

fn publish(update: GnssUpdate, dropped: &mut u32) {
    let Err(TrySendError::Full(update)) = UPDATES.try_send(update) else {
        return;
    };
    // The main task fell behind: the oldest update gives way.
    if UPDATES.try_receive().is_ok() {
        *dropped = dropped.saturating_add(1);
        log::warn!("gnss: dropped {dropped} updates");
    }
    // This task is the only sender, and the receive made room.
    if UPDATES.try_send(update).is_err() {
        *dropped = dropped.saturating_add(1);
        log::warn!("gnss: dropped {dropped} updates");
    }
}

fn log_report(report: Report) {
    match report {
        Report::DataAt(rate) => log::info!("gnss: data at {rate} baud"),
        Report::Configured => log::info!("gnss: configured"),
        Report::Rejected => log::warn!("gnss: set-up rejected"),
        Report::NoAnswer => log::warn!("gnss: no answer to set-up"),
        Report::Silent => log::warn!("gnss: silent"),
        Report::NoData => log::warn!("gnss: no data"),
    }
}

/// Waits until `deadline`. The link's "never" (`u64::MAX` ms) and any time
/// past what the timer can hold wait forever.
async fn at(deadline: Instant) {
    match embassy_time::Instant::try_from_millis(deadline.as_millis()) {
        Some(deadline) => Timer::at(deadline).await,
        None => core::future::pending().await,
    }
}

pub fn now() -> Instant {
    Instant::from_millis(embassy_time::Instant::now().as_millis())
}

/// The count lines of the log.
struct CountsLog {
    logged: StreamCounts,
    logged_at: Instant,
    streaming_bad_checksums: u32,
}

impl CountsLog {
    fn new(now: Instant) -> CountsLog {
        CountsLog {
            logged: StreamCounts::default(),
            logged_at: now,
            streaming_bad_checksums: 0,
        }
    }

    /// Logs each new bad checksum while streaming (lost bytes) at once, and
    /// the stream counts when they changed, at most once each
    /// [`COUNTS_PERIOD_MS`].
    fn counts(&mut self, counts: LinkCounts, now: Instant) {
        if counts.streaming_bad_checksums > self.streaming_bad_checksums {
            self.streaming_bad_checksums = counts.streaming_bad_checksums;
            log::error!(
                "gnss: bad checksum while streaming ({})",
                counts.streaming_bad_checksums
            );
        }
        if counts.stream != self.logged && now.millis_since(self.logged_at) >= COUNTS_PERIOD_MS {
            self.logged = counts.stream;
            self.logged_at = now;
            log::info!(
                "gnss: stream {} items, {} bad checksums, {} skipped bytes",
                counts.stream.items,
                counts.stream.bad_checksums,
                counts.stream.skipped_bytes
            );
        }
    }
}
