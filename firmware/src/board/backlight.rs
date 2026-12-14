//! The backlight on GPIO48, LilyGO's method for board V1.1
//! (`examples/AdjustBacklight/AdjustBacklight.ino`).
//!
//! A constant-current driver has 16 levels. After the pin goes high the level
//! is 16, each short low pulse steps one level down, and level 1 wraps to 16.
//! The pin low for more than about 3 ms turns the backlight off.

use embassy_time::Timer;
use esp_hal::delay::Delay;
use esp_hal::gpio::Output;

/// The brightest level.
pub const MAX_LEVEL: u8 = 16;
const MIN_LEVEL: u8 = 1;

const START_US: u32 = 30;
const PULSE_LOW_US: u32 = 2;
const PULSE_HIGH_US: u32 = 2;
const OFF_MS: u64 = 4;

pub struct Backlight {
    pin: Output<'static>,
    delay: Delay,
    /// 0 when off, else 1 to 16.
    level: u8,
}

impl Backlight {
    /// Takes the pin and drives it low: the backlight starts off.
    pub fn new(mut pin: Output<'static>) -> Self {
        pin.set_low();
        Self {
            pin,
            delay: Delay::new(),
            level: 0,
        }
    }

    /// Turns the backlight off: the pin low for longer than the off time.
    pub async fn off(&mut self) {
        self.pin.set_low();
        // Before the wait, so that a dropped future cannot leave the old
        // level here (design 4.16).
        self.level = 0;
        Timer::after_millis(OFF_MS).await;
    }

    /// Sets the level, clamped to 1 to 16.
    pub fn set_level(&mut self, level: u8) {
        let level = level.clamp(MIN_LEVEL, MAX_LEVEL);
        if self.level == 0 {
            self.pin.set_high();
            self.delay.delay_micros(START_US);
            self.level = MAX_LEVEL;
        }
        let pulses = (MAX_LEVEL + self.level - level) % MAX_LEVEL;
        // No interrupt may stretch a low pulse towards the off time.
        critical_section::with(|_| {
            for _ in 0..pulses {
                self.pin.set_low();
                self.delay.delay_micros(PULSE_LOW_US);
                self.pin.set_high();
                self.delay.delay_micros(PULSE_HIGH_US);
            }
        });
        self.level = level;
    }
}
