use std::collections::BTreeSet;
use std::sync::Arc;
use std::thread;
use std::thread::JoinHandle;

use anyhow::Result;
use shaku::Component;

use crate::Color;
use crate::Event;
use crate::IDisplay;
use crate::IEventBus;
use crate::ILog;
use crate::IStatusScreen;
use crate::Topic;

#[derive(Component)]
#[shaku(interface = IStatusScreen)]
pub struct RealStatusScreen {
    #[shaku(inject)]
    event_bus: Arc<dyn IEventBus>,
    #[shaku(inject)]
    display: Arc<dyn IDisplay>,
    #[shaku(inject)]
    log: Arc<dyn ILog>,
}

impl IStatusScreen for RealStatusScreen {
    fn run(&self) -> Result<JoinHandle<()>> {
        let event_bus = self.event_bus.clone();
        let display = self.display.clone();
        let log = self.log.clone();

        let f = move || {
            if let Err(e) = display.clear(Color::Blue) {
                log.error(&format!("Display clearing failure: {e:?}"));
                return;
            }

            let mut topics = BTreeSet::new();
            topics.insert(Topic::GnssFix);
            match event_bus.subscribe(topics) {
                Ok(receiver) => loop {
                    let event = receiver.recv().unwrap();

                    match *event {
                        Event::Halt => {
                            log.info("Halting Status Screen event loop");
                            break;
                        }
                        Event::GnssFix { latitude, longitude } => {
                            if let Err(e) = display.draw_text(
                                &format!("LAT: {latitude:+011.6}"),
                                0,
                                10,
                                Color::White,
                                Some(Color::Blue),
                            ) {
                                log.error(&format!("Draw text failure: {e:?}"));
                                return;
                            }

                            if let Err(e) = display.draw_text(
                                &format!("LNG: {longitude:+011.6}"),
                                0,
                                20,
                                Color::White,
                                Some(Color::Blue),
                            ) {
                                log.error(&format!("Draw text failure: {e:?}"));
                                return;
                            }
                        }
                        _ => {}
                    }
                },
                Err(e) => {
                    log.error(&format!("Subscribe failure: {e:?}"));
                }
            }
        };
        let handle = thread::Builder::new().stack_size(4096).spawn(f)?;

        Ok(handle)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::mpsc::channel;

    use mockall::Sequence;
    use mockall::predicate::*;
    use shaku::HasComponent;

    use super::RealStatusScreen;
    use crate::Color;
    use crate::Event;
    use crate::IDisplay;
    use crate::IEventBus;
    use crate::ILog;
    use crate::IStatusScreen;
    use crate::MockDisplay;
    use crate::MockEventBus;
    use crate::MockLog;

    shaku::module! {
        TestModule {
            components = [
                MockEventBus,
                MockDisplay,
                MockLog,
                RealStatusScreen,
            ],
            providers = []
        }
    }

    #[test]
    fn test_happy_path() {
        let mut mock_event_bus = MockEventBus::new();
        let mut mock_display = MockDisplay::new();
        let mut mock_log = MockLog::new();

        let (sender, receiver) = channel();

        let event = Arc::new(Event::GnssFix {
            latitude: 10.0,
            longitude: -120.0,
        });
        sender.send(event).unwrap();

        let event = Arc::new(Event::Halt);
        sender.send(event).unwrap();

        mock_event_bus
            .expect_subscribe()
            .times(1)
            .return_once(move |_| Ok(receiver));

        let mut sequence = Sequence::new();
        mock_display
            .expect_clear()
            .with(eq(Color::Blue))
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|_| Ok(()));
        mock_display
            .expect_draw_text()
            .with(
                eq("LAT: +010.000000"),
                eq(0),
                eq(10),
                eq(Color::White),
                eq(Some(Color::Blue)),
            )
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|_, _, _, _, _| Ok(()));
        mock_display
            .expect_draw_text()
            .with(
                eq("LNG: -120.000000"),
                eq(0),
                eq(20),
                eq(Color::White),
                eq(Some(Color::Blue)),
            )
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|_, _, _, _, _| Ok(()));

        mock_log
            .expect_info()
            .with(eq("Halting Status Screen event loop"))
            .times(1);

        let module = TestModule::builder()
            .with_component_override::<dyn IEventBus>(Box::new(mock_event_bus))
            .with_component_override::<dyn IDisplay>(Box::new(mock_display))
            .with_component_override::<dyn ILog>(Box::new(mock_log))
            .build();

        let handle = HasComponent::<dyn IStatusScreen>::resolve(&module).run().unwrap();

        handle.join().unwrap();
    }
}
