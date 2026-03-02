use std::sync::Arc;

use shaku::Component;
use shaku::Interface;

use crate::IEsp32;
use crate::IEventBus;
use crate::IGnss;
use crate::ILog;
use crate::IStatusScreen;

pub trait IApplication: Interface {
    fn run(&self);
}

#[derive(Component)]
#[shaku(interface = IApplication)]
pub struct Application {
    #[shaku(inject)]
    esp32: Arc<dyn IEsp32>,
    #[shaku(inject)]
    event_bus: Arc<dyn IEventBus>,
    #[shaku(inject)]
    gnss: Arc<dyn IGnss>,
    #[shaku(inject)]
    log: Arc<dyn ILog>,
    #[shaku(inject)]
    status_screen: Arc<dyn IStatusScreen>,
}

impl IApplication for Application {
    fn run(&self) {
        self.esp32.init();

        if let Err(e) = self.event_bus.init() {
            self.log.error(&format!("Event Bus failure: {e:?}"));
        } else {
            if let Err(e) = self.gnss.run() {
                self.log.error(&format!("GNSS failure: {e:?}"));
            }

            if let Err(e) = self.status_screen.run() {
                self.log.error(&format!("Status screen failure: {e:?}"));
            }

            if let Err(e) = self.event_bus.run() {
                self.log.error(&format!("Event Bus failure: {e:?}"));
            }
        }

        self.esp32.halt();
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use anyhow::bail;
    use mockall::Sequence;
    use mockall::predicate::eq;
    use shaku::HasComponent;

    use crate::Application;
    use crate::IApplication;
    use crate::IEsp32;
    use crate::IEventBus;
    use crate::IGnss;
    use crate::ILog;
    use crate::IStatusScreen;
    use crate::MockEsp32;
    use crate::MockEventBus;
    use crate::MockGnss;
    use crate::MockLog;
    use crate::MockStatusScreen;

    shaku::module! {
        TestModule {
            components = [
                Application,
                MockEsp32,
                MockEventBus,
                MockGnss,
                MockLog,
                MockStatusScreen,
            ],
            providers = []
        }
    }

    #[test]
    fn test_happy_path() {
        let mut mock_esp32 = MockEsp32::new();
        let mut mock_event_bus = MockEventBus::new();
        let mut mock_gnss = MockGnss::new();
        let mut mock_status_screen = MockStatusScreen::new();

        let mut sequence = Sequence::new();
        mock_esp32
            .expect_init()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| ());
        mock_event_bus
            .expect_init()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| Ok(()));
        mock_gnss
            .expect_run()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| {
                let handle = thread::spawn(|| {});
                Ok(handle)
            });
        mock_status_screen
            .expect_run()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| {
                let handle = thread::spawn(|| {});
                Ok(handle)
            });
        mock_event_bus
            .expect_run()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| Ok(()));
        mock_esp32
            .expect_halt()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| ());

        let module = TestModule::builder()
            .with_component_override::<dyn IEsp32>(Box::new(mock_esp32))
            .with_component_override::<dyn IEventBus>(Box::new(mock_event_bus))
            .with_component_override::<dyn IGnss>(Box::new(mock_gnss))
            .with_component_override::<dyn IStatusScreen>(Box::new(mock_status_screen))
            .build();

        HasComponent::<dyn IApplication>::resolve(&module).run();
    }

    #[test]
    fn test_event_bus_init_failure() {
        let mut mock_esp32 = MockEsp32::new();
        let mut mock_event_bus = MockEventBus::new();
        let mut mock_log = MockLog::new();

        let mut sequence = Sequence::new();
        mock_esp32
            .expect_init()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| ());
        mock_event_bus
            .expect_init()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .times(1)
            .in_sequence(&mut sequence)
            .with(eq("Event Bus failure: oops"))
            .returning(|_| ());
        mock_esp32
            .expect_halt()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| ());

        let module = TestModule::builder()
            .with_component_override::<dyn IEsp32>(Box::new(mock_esp32))
            .with_component_override::<dyn IEventBus>(Box::new(mock_event_bus))
            .with_component_override::<dyn ILog>(Box::new(mock_log))
            .build();

        HasComponent::<dyn IApplication>::resolve(&module).run();
    }

    #[test]
    fn test_gnss_run_failure() {
        let mut mock_esp32 = MockEsp32::new();
        let mut mock_event_bus = MockEventBus::new();
        let mut mock_gnss = MockGnss::new();
        let mut mock_log = MockLog::new();
        let mut mock_status_screen = MockStatusScreen::new();

        let mut sequence = Sequence::new();
        mock_esp32
            .expect_init()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| ());
        mock_event_bus
            .expect_init()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| Ok(()));
        mock_gnss
            .expect_run()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .times(1)
            .in_sequence(&mut sequence)
            .with(eq("GNSS failure: oops"))
            .returning(|_| ());
        mock_status_screen
            .expect_run()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| {
                let handle = thread::spawn(|| {});
                Ok(handle)
            });
        mock_event_bus
            .expect_run()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| Ok(()));
        mock_esp32
            .expect_halt()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| ());

        let module = TestModule::builder()
            .with_component_override::<dyn IEsp32>(Box::new(mock_esp32))
            .with_component_override::<dyn IEventBus>(Box::new(mock_event_bus))
            .with_component_override::<dyn IGnss>(Box::new(mock_gnss))
            .with_component_override::<dyn ILog>(Box::new(mock_log))
            .with_component_override::<dyn IStatusScreen>(Box::new(mock_status_screen))
            .build();

        HasComponent::<dyn IApplication>::resolve(&module).run();
    }

    #[test]
    fn test_status_screen_run_failure() {
        let mut mock_esp32 = MockEsp32::new();
        let mut mock_event_bus = MockEventBus::new();
        let mut mock_gnss = MockGnss::new();
        let mut mock_log = MockLog::new();
        let mut mock_status_screen = MockStatusScreen::new();

        let mut sequence = Sequence::new();
        mock_esp32
            .expect_init()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| ());
        mock_event_bus
            .expect_init()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| Ok(()));
        mock_gnss
            .expect_run()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| {
                let handle = thread::spawn(|| {});
                Ok(handle)
            });
        mock_status_screen
            .expect_run()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .times(1)
            .in_sequence(&mut sequence)
            .with(eq("Status screen failure: oops"))
            .returning(|_| ());
        mock_event_bus
            .expect_run()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| Ok(()));
        mock_esp32
            .expect_halt()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| ());

        let module = TestModule::builder()
            .with_component_override::<dyn IEsp32>(Box::new(mock_esp32))
            .with_component_override::<dyn IEventBus>(Box::new(mock_event_bus))
            .with_component_override::<dyn IGnss>(Box::new(mock_gnss))
            .with_component_override::<dyn ILog>(Box::new(mock_log))
            .with_component_override::<dyn IStatusScreen>(Box::new(mock_status_screen))
            .build();

        HasComponent::<dyn IApplication>::resolve(&module).run();
    }

    #[test]
    fn test_event_bus_run_failure() {
        let mut mock_esp32 = MockEsp32::new();
        let mut mock_event_bus = MockEventBus::new();
        let mut mock_gnss = MockGnss::new();
        let mut mock_log = MockLog::new();
        let mut mock_status_screen = MockStatusScreen::new();

        let mut sequence = Sequence::new();
        mock_esp32
            .expect_init()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| ());
        mock_event_bus
            .expect_init()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| Ok(()));
        mock_gnss
            .expect_run()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| {
                let handle = thread::spawn(|| {});
                Ok(handle)
            });
        mock_status_screen
            .expect_run()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| {
                let handle = thread::spawn(|| {});
                Ok(handle)
            });
        mock_event_bus
            .expect_run()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .times(1)
            .in_sequence(&mut sequence)
            .with(eq("Event Bus failure: oops"))
            .returning(|_| ());
        mock_esp32
            .expect_halt()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| ());

        let module = TestModule::builder()
            .with_component_override::<dyn IEsp32>(Box::new(mock_esp32))
            .with_component_override::<dyn IEventBus>(Box::new(mock_event_bus))
            .with_component_override::<dyn IGnss>(Box::new(mock_gnss))
            .with_component_override::<dyn ILog>(Box::new(mock_log))
            .with_component_override::<dyn IStatusScreen>(Box::new(mock_status_screen))
            .build();

        HasComponent::<dyn IApplication>::resolve(&module).run();
    }
}
