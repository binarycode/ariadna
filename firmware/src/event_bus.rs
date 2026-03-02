#[cfg(test)]
mod mock_event_bus;
mod real_event_bus;

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::Sender;

use anyhow::Result;
use shaku::Interface;

#[cfg(test)]
pub use self::mock_event_bus::MockEventBus;
pub use self::real_event_bus::RealEventBus as EventBus;

#[derive(Debug)]
#[derive(Clone)]
#[derive(Eq, PartialEq)]
#[derive(Ord, PartialOrd)]
pub enum Topic {
    GnssFix,
}

#[derive(Debug)]
#[derive(Clone)]
pub enum Event {
    GnssFix {
        latitude: f64,
        longitude: f64,
    },
    Halt,
    Subscribe {
        topics: BTreeSet<Topic>,
        sender: Sender<Arc<Event>>,
    },
}

impl Event {
    pub fn topic(&self) -> Option<Topic> {
        match self {
            Event::GnssFix { .. } => Some(Topic::GnssFix),
            _ => None,
        }
    }
}

pub trait IEventBus: Interface {
    fn init(&self) -> Result<()>;
    fn run(&self) -> Result<()>;
    fn sender(&self) -> Result<Sender<Arc<Event>>>;
    fn subscribe(&self, topics: BTreeSet<Topic>) -> Result<Receiver<Arc<Event>>>;
}
