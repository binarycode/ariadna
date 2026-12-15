//! The battery task (design 4.9): reads the SY6970 charger at once and then
//! every 30 s, keeps it set up, and gives the main task the last reading or
//! fault through [`LATEST`].

use ariadna_core::app::Event;
use ariadna_core::app::Fault;
use ariadna_core::battery::BatteryReading;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::signal::Signal;
use embassy_time::Duration;
use embassy_time::Ticker;
use esp_hal::Async;
use esp_hal::Blocking;
use esp_hal::i2c::master::I2c;

use crate::board::Sy6970;
use crate::board::sy6970::Error;
use crate::board::sy6970::SetUp;

/// The last `Event::Battery` or `Event::Fault(Fault::Battery)` for the main
/// task. A new event replaces one that the main task has not taken.
pub static LATEST: Signal<CriticalSectionRawMutex, Event> = Signal::new();

/// The time between two readings (main spec 8.3).
const PERIOD: Duration = Duration::from_secs(30);

/// `set_up` is whether the start-up set the charger up. A failed start-up has
/// already logged `battery: no charger`.
#[embassy_executor::task]
pub async fn run(charger: Sy6970<I2c<'static, Blocking>>, set_up: bool) {
    let mut charger = charger.into_async();
    let mut rounds = Rounds {
        set_up,
        working: set_up,
    };
    let mut ticker = Ticker::every(PERIOD);
    loop {
        rounds.round(&mut charger).await;
        ticker.next().await;
    }
}

/// Logs the set-up line, at start-up and after a set-up that a round retried.
pub fn log_set_up(set_up: SetUp) {
    log::info!(
        "battery: charger set up (REG14 {:#04x}, {} mA, watchdog {})",
        set_up.chip,
        set_up.charge_current_ma,
        if set_up.watchdog_off { "off" } else { "on" }
    );
}

/// What the rounds keep from one to the next.
struct Rounds {
    /// The charger has been set up. Only a successful set-up sets it; a
    /// charger that loses its settings later is found by `check`.
    set_up: bool,
    /// The last round (or the start-up set-up) worked, so the next failure
    /// logs.
    working: bool,
}

impl Rounds {
    /// One round: the set-up or the check, then the reading. The main task
    /// gets the reading, or the fault on any error.
    async fn round(&mut self, charger: &mut Sy6970<I2c<'static, Async>>) {
        match self.read(charger).await {
            Ok(reading) => {
                log_reading(reading);
                LATEST.signal(Event::Battery(reading));
                self.working = true;
            }
            Err(error) => {
                if self.working {
                    log::warn!("battery: no answer: {error}");
                }
                LATEST.signal(Event::Fault(Fault::Battery));
                self.working = false;
            }
        }
    }

    async fn read(&mut self, charger: &mut Sy6970<I2c<'static, Async>>) -> Result<BatteryReading, Error> {
        if self.set_up {
            if let Some(lost) = charger.check().await? {
                log::warn!(
                    "battery: charger reset (REG02 {:#04x}, REG04 {:#04x}, REG07 {:#04x}), set up again",
                    lost.reg02,
                    lost.reg04,
                    lost.reg07
                );
            }
        } else {
            log_set_up(charger.set_up().await?);
            self.set_up = true;
        }
        charger.reading().await
    }
}

fn log_reading(reading: BatteryReading) {
    let usb = if reading.usb { "yes" } else { "no" };
    let charge = reading.charge.name();
    match reading.vbat_mv {
        Some(mv) => log::info!("battery: {mv} mV, usb {usb}, {charge}"),
        None => log::info!("battery: -- mV, usb {usb}, {charge}"),
    }
}
