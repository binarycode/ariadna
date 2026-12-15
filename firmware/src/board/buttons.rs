//! The three buttons (design 4.2). Each pulls its pin low when pressed; the
//! internal pull-ups are on (the board may also have its own).
//!
//! RESET, left top, is not a GPIO.

use ariadna_core::buttons::Button;
use embassy_futures::select::select3;
use esp_hal::gpio::Input;
use esp_hal::gpio::InputConfig;
use esp_hal::gpio::Pull;
use esp_hal::peripherals::GPIO0;
use esp_hal::peripherals::GPIO12;
use esp_hal::peripherals::GPIO16;

/// The buttons in the order of the level arrays of [`Buttons`].
pub const BUTTONS: [Button; 3] = [Button::Up, Button::Down, Button::Mode];

pub struct Buttons {
    up: Input<'static>,
    down: Input<'static>,
    mode: Input<'static>,
}

impl Buttons {
    /// The GPIO of each role (main spec 7.2), with the screen facing you: Up
    /// GPIO12 (right top), Down GPIO16 (right bottom), Mode GPIO0 (left
    /// bottom).
    pub fn new(up: GPIO12<'static>, down: GPIO16<'static>, mode: GPIO0<'static>) -> Buttons {
        let config = InputConfig::default().with_pull(Pull::Up);
        Buttons {
            up: Input::new(up, config),
            down: Input::new(down, config),
            mode: Input::new(mode, config),
        }
    }

    /// Whether each button of [`BUTTONS`] is down now (its pin is low).
    pub fn pressed(&self) -> [bool; 3] {
        [self.up.is_low(), self.down.is_low(), self.mode.is_low()]
    }

    /// Waits until a button of [`BUTTONS`] is not at its level in `last`
    /// (pressed or not). The waits are for levels, not edges: one whose level
    /// already holds when it arms ends at once, so a change before the wait
    /// is not lost.
    pub async fn wait_for_change(&mut self, last: [bool; 3]) {
        let [up, down, mode] = last;
        select3(
            wait_for_other(&mut self.up, up),
            wait_for_other(&mut self.down, down),
            wait_for_other(&mut self.mode, mode),
        )
        .await;
    }
}

/// Waits for the level other than `pressed`: high (released) for a pressed
/// button, low (pressed) for a released one.
async fn wait_for_other(input: &mut Input<'static>, pressed: bool) {
    if pressed {
        input.wait_for_high().await;
    } else {
        input.wait_for_low().await;
    }
}
