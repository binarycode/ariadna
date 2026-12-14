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

    /// Whether each button is down now (its pin is low).
    pub fn pressed(&self) -> [(Button, bool); 3] {
        [
            (Button::Up, self.up.is_low()),
            (Button::Down, self.down.is_low()),
            (Button::Mode, self.mode.is_low()),
        ]
    }

    /// Waits for an edge, either way, on any of the three pins. The waits arm
    /// at the first poll: an edge before that does not end this wait.
    pub async fn wait_for_edge(&mut self) {
        select3(
            self.up.wait_for_any_edge(),
            self.down.wait_for_any_edge(),
            self.mode.wait_for_any_edge(),
        )
        .await;
    }
}
