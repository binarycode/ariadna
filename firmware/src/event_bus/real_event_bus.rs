use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::Sender;
use std::sync::mpsc::channel;

use anyhow::Context;
use anyhow::Result;
use shaku::Component;

use crate::Event;
use crate::IEventBus;
use crate::Topic;

#[derive(Component)]
#[shaku(interface = IEventBus)]
pub struct RealEventBus {
    #[shaku(default)]
    receiver: Mutex<Option<Receiver<Arc<Event>>>>,
    #[shaku(default)]
    sender: Mutex<Option<Sender<Arc<Event>>>>,
}

impl IEventBus for RealEventBus {
    fn init(&self) -> Result<()> {
        let (sender, receiver) = channel::<Arc<Event>>();

        *self.sender.lock().unwrap() = Some(sender);
        *self.receiver.lock().unwrap() = Some(receiver);

        Ok(())
    }

    fn run(&self) -> Result<()> {
        let guard = self.receiver.lock().unwrap();
        let receiver = guard.as_ref().context("Event Bus is not initialized")?;

        let mut subscribers: Vec<Sender<Arc<Event>>> = Vec::new();
        let mut subscriptions: BTreeMap<Topic, Vec<Sender<Arc<Event>>>> = BTreeMap::new();

        loop {
            let event = receiver.recv()?;

            match *event {
                Event::Halt => {
                    subscribers.retain(|sender| sender.send(Arc::clone(&event)).is_ok());

                    break;
                }
                Event::Subscribe { ref sender, ref topics } => {
                    subscribers.push(sender.clone());
                    for topic in topics {
                        subscriptions.entry(topic.clone()).or_default().push(sender.clone());
                    }
                }
                _ => {
                    if let Some(topic) = event.topic()
                        && let Some(senders) = subscriptions.get_mut(&topic)
                    {
                        senders.retain(|sender| sender.send(Arc::clone(&event)).is_ok());
                    }
                }
            }
        }

        Ok(())
    }

    fn sender(&self) -> Result<Sender<Arc<Event>>> {
        let guard = self.sender.lock().unwrap();
        let sender = guard.as_ref().context("Event Bus is not initialized")?;

        Ok(sender.clone())
    }

    fn subscribe(&self, topics: BTreeSet<Topic>) -> Result<Receiver<Arc<Event>>> {
        let (sender, receiver) = channel::<Arc<Event>>();

        let event = Event::Subscribe { topics, sender };
        let event = Arc::new(event);
        self.sender()?.send(event)?;

        Ok(receiver)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::Arc;

    use shaku::HasComponent;

    use super::RealEventBus;
    use crate::Event;
    use crate::IEventBus;
    use crate::Topic;

    shaku::module! {
        TestModule {
            components = [RealEventBus],
            providers = []
        }
    }

    #[test]
    fn test_happy_path() {
        let module = TestModule::builder().build();

        let event_bus = HasComponent::<dyn IEventBus>::resolve(&module);

        event_bus.init().unwrap();

        let sender = event_bus.sender().unwrap();

        let event = Arc::new(Event::Halt);
        sender.send(event).unwrap();

        event_bus.run().unwrap();
    }

    #[test]
    fn test_not_initialized_failure() {
        let module = TestModule::builder().build();

        let event_bus = HasComponent::<dyn IEventBus>::resolve(&module);

        let result = event_bus.run();
        assert_eq!(result.unwrap_err().to_string(), "Event Bus is not initialized");
    }

    #[test]
    fn test_subscription() {
        let module = TestModule::builder().build();

        let event_bus = HasComponent::<dyn IEventBus>::resolve(&module);

        event_bus.init().unwrap();

        let mut topics = BTreeSet::new();
        topics.insert(Topic::GnssFix);
        let receiver1 = event_bus.subscribe(topics).unwrap();

        let topics = BTreeSet::new();
        let receiver2 = event_bus.subscribe(topics).unwrap();

        let sender = event_bus.sender().unwrap();

        let event = Arc::new(Event::GnssFix {
            latitude: 45.5,
            longitude: -122.7,
        });
        sender.send(event).unwrap();

        let event = Arc::new(Event::Halt);
        sender.send(event).unwrap();

        event_bus.run().unwrap();

        let event = receiver1.recv().unwrap();
        assert!(matches!(
            *event,
            Event::GnssFix {
                latitude,
                longitude,
            } if latitude == 45.5 && longitude == -122.7
        ));

        let event = receiver1.recv().unwrap();
        assert!(matches!(*event, Event::Halt));

        let event = receiver2.recv().unwrap();
        assert!(matches!(*event, Event::Halt));
    }
}
