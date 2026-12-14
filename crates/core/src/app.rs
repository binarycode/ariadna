//! The application state: what the GNSS data says and when to redraw.

use crate::gnss::GnssUpdate;
use crate::time::Instant;

/// Milliseconds without an update (or since the start) until GNSS is silent.
pub const SILENCE_MS: u64 = 5_000;

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub enum Event {
    Gnss(GnssUpdate),
    Tick,
}

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub struct Effects {
    pub render: bool,
}

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub enum GnssState {
    Waiting,
    Receiving,
    Silent,
}

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub struct Snapshot {
    pub gnss: GnssState,
    pub last: Option<GnssUpdate>,
}

#[derive(Debug)]
#[derive(Clone)]
pub struct App {
    gnss: GnssState,
    last: Option<GnssUpdate>,
    /// The last update, or the start while there is none.
    heard_at: Instant,
}

impl App {
    pub fn new(now: Instant) -> App {
        App {
            gnss: GnssState::Waiting,
            last: None,
            heard_at: now,
        }
    }

    pub fn handle(&mut self, event: Event, now: Instant) -> Effects {
        match event {
            Event::Gnss(update) => {
                self.last = Some(update);
                self.heard_at = now;
                self.gnss = GnssState::Receiving;
                Effects { render: true }
            }
            Event::Tick => {
                let silent = now.millis_since(self.heard_at) >= SILENCE_MS;
                let changed = silent && self.gnss != GnssState::Silent;
                if changed {
                    self.gnss = GnssState::Silent;
                }
                Effects { render: changed }
            }
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            gnss: self.gnss,
            last: self.last,
        }
    }
}
