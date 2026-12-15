//! The application state: the GNSS data, the screen and the buttons, and what
//! the main loop has to do after each event.

mod press;
mod screen;

pub use screen::Menu;
pub use screen::Screen;

use crate::battery::BatteryReading;
use crate::battery::BatteryState;
use crate::battery::Gauge;
use crate::buttons::Button;
use crate::buttons::ButtonEdge;
use crate::buttons::ButtonEvent;
use crate::buttons::Decoder;
use crate::gnss::GnssUpdate;
use crate::settings::SettingKey;
use crate::settings::Settings;
use crate::time::Instant;

/// Milliseconds without an update (or since the start) until GNSS is silent.
pub const SILENCE_MS: u64 = 5_000;
/// Rows of the Settings screen: the five settings, then About.
pub const SETTINGS_ROWS: usize = 6;
const _: () = assert!(SETTINGS_ROWS == SettingKey::ALL.len() + 1);
/// Milliseconds from a change of the settings to their save, when no GNSS
/// update comes first.
pub const SAVE_FALLBACK_MS: u64 = 2_000;

/// A fault that the main loop reports.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
pub enum Fault {
    /// The charger chip does not answer.
    Battery,
}

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub enum Event {
    Gnss(GnssUpdate),
    /// The 1 s tick, or the deadline.
    Tick,
    Button(ButtonEdge),
    Battery(BatteryReading),
    Fault(Fault),
}

/// The display and backlight state the main loop sets.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
pub enum ScreenPower {
    /// The screen on with the backlight at `level`, 1 to 16; also a change of
    /// the level while it is on.
    On {
        level: u8,
    },
    Off,
}

/// What the main loop does after `App::handle`.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
pub struct Effects {
    /// Draw the snapshot. Never set while the screen is off.
    pub render: bool,
    pub screen: Option<ScreenPower>,
    /// Store the settings: right after a GNSS update, or
    /// [`SAVE_FALLBACK_MS`] after a change when no update comes first. Once
    /// for all the changes since the last save, also while the screen is off.
    pub save_settings: bool,
    /// The `Short` or `Long` press that `handle` decoded, for the log, also
    /// when it did nothing. `Down` is never reported.
    pub press: Option<ButtonEvent>,
}

impl Effects {
    pub const NONE: Effects = Effects {
        render: false,
        screen: None,
        save_settings: false,
        press: None,
    };
}

const RENDER: Effects = Effects {
    render: true,
    ..Effects::NONE
};

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub enum GnssState {
    Waiting,
    Receiving,
    Silent,
}

/// What the screens draw.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub struct Snapshot {
    pub gnss: GnssState,
    pub last: Option<GnssUpdate>,
    pub screen: Screen,
    pub menu: Option<Menu>,
    /// The highlighted row of the Settings screen, below [`SETTINGS_ROWS`].
    pub settings_row: usize,
    pub settings: Settings,
    pub screen_on: bool,
    pub battery: BatteryState,
}

impl Snapshot {
    /// The state at start-up, with the default settings.
    pub const START: Snapshot = Snapshot {
        gnss: GnssState::Waiting,
        last: None,
        screen: Screen::Map,
        menu: None,
        settings_row: 0,
        settings: Settings::DEFAULT,
        screen_on: true,
        battery: BatteryState::Unknown,
    };
}

/// The state machine that the main loop drives with [`App::handle`].
#[derive(Debug)]
#[derive(Clone)]
pub struct App {
    view: Snapshot,
    /// The last update, or the start while there is none.
    heard_at: Instant,
    decoder: Decoder,
    /// The last button edge, or the start if that is later.
    touched_at: Instant,
    /// The button whose press turned the screen on, until the `Short` or
    /// `Long` of that press.
    waking: Option<Button>,
    /// When the pending save is due if no GNSS update comes first: the first
    /// change since the last save, plus [`SAVE_FALLBACK_MS`].
    save_at: Option<Instant>,
    gauge: Gauge,
}

impl App {
    pub fn new(settings: Settings, now: Instant) -> App {
        App {
            view: Snapshot {
                settings,
                ..Snapshot::START
            },
            heard_at: now,
            decoder: Decoder::new(),
            touched_at: now,
            waking: None,
            save_at: None,
            gauge: Gauge::new(),
        }
    }

    /// Applies `event` and at most one button event that is due. When more
    /// are due, [`App::deadline`] is at or before `now`.
    pub fn handle(&mut self, event: Event, now: Instant) -> Effects {
        let effects = match event {
            Event::Gnss(update) => {
                self.view.last = Some(update);
                self.view.gnss = GnssState::Receiving;
                self.heard_at = now;
                Effects {
                    save_settings: self.save_at.take().is_some(),
                    ..RENDER
                }
            }
            Event::Tick => {
                let went_silent = self.check_silence(now);
                let effects = match self.decoder.poll(now) {
                    Some(event) => self.apply(event, now),
                    None => self.check_timeout(now),
                };
                Effects {
                    render: effects.render || went_silent,
                    save_settings: self.save_at.take_if(|at| *at <= now).is_some(),
                    ..effects
                }
            }
            Event::Button(edge) => {
                self.decoder.edge(edge);
                self.touched_at = self.touched_at.max(edge.at);
                // Edges come in time order, so what is due by `edge.at` is
                // final; what is due later waits for a tick.
                match self.decoder.poll(edge.at) {
                    Some(event) => self.apply(event, now),
                    None => Effects::NONE,
                }
            }
            Event::Battery(reading) => {
                let state = self.gauge.reading(reading);
                self.show_battery(state)
            }
            Event::Fault(Fault::Battery) => {
                self.gauge.reset();
                self.show_battery(Some(BatteryState::Fault))
            }
        };
        Effects {
            render: effects.render && self.view.screen_on,
            ..effects
        }
    }

    /// When `handle` must run again with `Event::Tick`: the next button
    /// decision, the screen timeout or the pending save, whichever comes
    /// first.
    pub fn deadline(&self) -> Option<Instant> {
        [self.decoder.deadline(), self.timeout_at(), self.save_at]
            .into_iter()
            .flatten()
            .min()
    }

    pub fn settings(&self) -> Settings {
        self.view.settings
    }

    pub fn snapshot(&self) -> Snapshot {
        self.view
    }

    /// Shows a new battery state. Renders only when it changed.
    fn show_battery(&mut self, state: Option<BatteryState>) -> Effects {
        match state {
            Some(state) if state != self.view.battery => {
                self.view.battery = state;
                RENDER
            }
            _ => Effects::NONE,
        }
    }

    /// The GNSS silence rule. `true` when GNSS has just gone silent.
    fn check_silence(&mut self, now: Instant) -> bool {
        let silent = now.millis_since(self.heard_at) >= SILENCE_MS;
        let changed = silent && self.view.gnss != GnssState::Silent;
        if changed {
            self.view.gnss = GnssState::Silent;
        }
        changed
    }

    fn check_timeout(&mut self, now: Instant) -> Effects {
        match self.timeout_at() {
            Some(at) if at <= now => self.screen_off(),
            _ => Effects::NONE,
        }
    }

    /// When the screen turns off: the timeout after the last edge, while the
    /// screen is on and no button is down.
    fn timeout_at(&self) -> Option<Instant> {
        if !self.view.screen_on || self.decoder.any_down() {
            return None;
        }
        let timeout = self.view.settings.screen_timeout.millis()?;
        Some(self.touched_at.add_millis(timeout))
    }

    /// Puts `settings` in effect at `now`. A change starts a pending save,
    /// or joins the one that is pending.
    fn change(&mut self, settings: Settings, now: Instant) {
        if settings != self.view.settings {
            self.view.settings = settings;
            self.save_at.get_or_insert(now.add_millis(SAVE_FALLBACK_MS));
        }
    }

    /// Turns the screen off. An open menu closes without a change.
    fn screen_off(&mut self) -> Effects {
        self.view.screen_on = false;
        self.view.menu = None;
        Effects {
            screen: Some(ScreenPower::Off),
            ..Effects::NONE
        }
    }
}
