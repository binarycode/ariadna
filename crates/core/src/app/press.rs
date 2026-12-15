//! What a press does: the screens, screen off and on, the Settings list, the
//! value menus with the brightness preview, and About.

use super::App;
use super::Effects;
use super::Menu;
use super::RENDER;
use super::SETTINGS_ROWS;
use super::Screen;
use super::ScreenPower;
use crate::buttons::Button;
use crate::buttons::ButtonEvent;
use crate::settings::SettingKey;
use crate::settings::Settings;
use crate::time::Instant;

impl App {
    /// Applies a decoded button event at `now`. While the screen is off, a
    /// `Down` turns it on, and that press does nothing else.
    pub(super) fn apply(&mut self, event: ButtonEvent, now: Instant) -> Effects {
        let button = match event {
            ButtonEvent::Down(button) => return self.down(button),
            ButtonEvent::Short(button) | ButtonEvent::Long(button) => button,
        };
        let effects = if self.waking == Some(button) {
            self.waking = None;
            Effects::NONE
        } else if self.view.screen_on {
            self.act(event, now)
        } else {
            Effects::NONE
        };
        Effects {
            press: Some(event),
            ..effects
        }
    }

    fn down(&mut self, button: Button) -> Effects {
        if self.view.screen_on {
            return Effects::NONE;
        }
        self.view.screen_on = true;
        self.waking = Some(button);
        Effects {
            render: true,
            screen: Some(ScreenPower::On {
                level: self.view.settings.brightness.level(),
            }),
            ..Effects::NONE
        }
    }

    /// A `Short` or `Long` press while the screen is on.
    fn act(&mut self, event: ButtonEvent, now: Instant) -> Effects {
        match self.view.menu {
            Some(Menu::Values { key, highlight }) => self.in_values(key, highlight, event, now),
            Some(Menu::About) => self.in_about(event),
            None => match event {
                ButtonEvent::Short(Button::Mode) => {
                    self.view.screen = self.view.screen.next();
                    RENDER
                }
                ButtonEvent::Long(Button::Mode) => self.screen_off(),
                _ if self.view.screen == Screen::Settings => self.in_settings_list(event),
                _ => Effects::NONE,
            },
        }
    }

    /// Up and Down on the Settings list: move the highlight, or open the
    /// value menu of the row (About on the last row) with a long Up press.
    fn in_settings_list(&mut self, event: ButtonEvent) -> Effects {
        let row = self.view.settings_row;
        if event == ButtonEvent::Long(Button::Up) {
            self.view.menu = Some(match SettingKey::ALL.get(row) {
                Some(&key) => Menu::Values {
                    key,
                    highlight: self.view.settings.choice(key),
                },
                None => Menu::About,
            });
            return RENDER;
        }
        match step(row, SETTINGS_ROWS, event) {
            Some(next) => {
                self.view.settings_row = next;
                RENDER
            }
            None => Effects::NONE,
        }
    }

    /// A press in the value menu of `key`: short Up and Down move the
    /// highlight, short Mode picks it, long Mode closes without a change.
    fn in_values(&mut self, key: SettingKey, highlight: usize, event: ButtonEvent, now: Instant) -> Effects {
        match event {
            ButtonEvent::Short(Button::Mode) => {
                if let Some(settings) = self.view.settings.with_choice(key, highlight) {
                    self.change(settings, now);
                }
                self.view.menu = None;
                // The backlight already shows a picked brightness.
                RENDER
            }
            ButtonEvent::Long(Button::Mode) => {
                self.view.menu = None;
                // The Brightness menu goes back to the saved level.
                Effects {
                    screen: self.preview(key, self.view.settings.choice(key)),
                    ..RENDER
                }
            }
            _ => match step(highlight, Settings::choice_count(key), event) {
                Some(next) => {
                    self.view.menu = Some(Menu::Values { key, highlight: next });
                    Effects {
                        screen: self.preview(key, next),
                        ..RENDER
                    }
                }
                None => Effects::NONE,
            },
        }
    }

    /// About closes with a short or long Mode press.
    fn in_about(&mut self, event: ButtonEvent) -> Effects {
        match event {
            ButtonEvent::Short(Button::Mode) | ButtonEvent::Long(Button::Mode) => {
                self.view.menu = None;
                RENDER
            }
            _ => Effects::NONE,
        }
    }

    /// The backlight at choice `highlight`, in the Brightness menu only.
    fn preview(&self, key: SettingKey, highlight: usize) -> Option<ScreenPower> {
        if key != SettingKey::Brightness {
            return None;
        }
        let settings = self.view.settings.with_choice(key, highlight)?;
        Some(ScreenPower::On {
            level: settings.brightness.level(),
        })
    }
}

/// The index after a short Up press (towards 0) or a short Down press
/// (towards `len - 1`), or `None` at the end of the list and for other
/// events. The lists do not wrap.
fn step(index: usize, len: usize, event: ButtonEvent) -> Option<usize> {
    match event {
        ButtonEvent::Short(Button::Up) => index.checked_sub(1),
        ButtonEvent::Short(Button::Down) => Some(index + 1).filter(|next| *next < len),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::step;
    use crate::buttons::Button;
    use crate::buttons::ButtonEvent;

    #[test]
    fn step_stops_at_both_ends() {
        let up = ButtonEvent::Short(Button::Up);
        let down = ButtonEvent::Short(Button::Down);
        assert_eq!(step(0, 3, up), None);
        assert_eq!(step(1, 3, up), Some(0));
        assert_eq!(step(1, 3, down), Some(2));
        assert_eq!(step(2, 3, down), None);
        assert_eq!(step(1, 3, ButtonEvent::Long(Button::Up)), None);
        assert_eq!(step(1, 3, ButtonEvent::Short(Button::Mode)), None);
    }
}
