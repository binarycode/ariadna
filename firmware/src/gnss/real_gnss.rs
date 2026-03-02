use std::sync::Arc;
use std::thread;
use std::thread::JoinHandle;

use anyhow::Result;
use nmea::ParseResult;
use shaku::Component;

use crate::Event;
use crate::IEsp32;
use crate::IEventBus;
use crate::IGnss;
use crate::IGnssUart;
use crate::ILog;

const MAX_RETRIES: u32 = 6;
const INITIAL_BACKOFF_MS: u32 = 100;
const MAX_BACKOFF_MS: u32 = 3200;

#[derive(Component)]
#[shaku(interface = IGnss)]
pub struct RealGnss {
    #[shaku(inject)]
    esp32: Arc<dyn IEsp32>,
    #[shaku(inject)]
    event_bus: Arc<dyn IEventBus>,
    #[shaku(inject)]
    log: Arc<dyn ILog>,
    #[shaku(inject)]
    uart: Arc<dyn IGnssUart>,
}

impl IGnss for RealGnss {
    fn run(&self) -> Result<JoinHandle<()>> {
        let sender = self.event_bus.sender()?;

        let esp32 = self.esp32.clone();
        let uart = self.uart.clone();
        let log = self.log.clone();

        let f = move || {
            let mut consecutive_errors: u32 = 0;
            let mut backoff_ms = INITIAL_BACKOFF_MS;

            loop {
                match uart.read() {
                    Ok(line) => {
                        consecutive_errors = 0;
                        backoff_ms = INITIAL_BACKOFF_MS;

                        let line = line.trim_end();

                        match nmea::parse_str(line) {
                            Ok(ParseResult::GGA(gga)) => match (gga.latitude, gga.longitude) {
                                (Some(latitude), Some(longitude)) => {
                                    let event = Event::GnssFix { latitude, longitude };
                                    let event = Arc::new(event);
                                    if let Err(e) = sender.send(event) {
                                        log.error(&format!("Failed to send GNSS fix event: {e:?}"));
                                        return;
                                    }
                                }
                                _ => {
                                    log.warn(&format!("Missing coordinates in GGA sentence: {gga:?}"));
                                }
                            },
                            Ok(_) => {}
                            Err(e) => {
                                log.warn(&format!("NMEA sentence parse error: {e:?}"));
                            }
                        }
                    }
                    Err(e) => {
                        consecutive_errors += 1;

                        if consecutive_errors >= MAX_RETRIES {
                            log.error(&format!(
                                "UART read error (attempt {consecutive_errors}/{MAX_RETRIES}): {e:?}, giving up"
                            ));
                            return;
                        }

                        log.error(&format!(
                            "UART read error (attempt {consecutive_errors}/{MAX_RETRIES}): {e:?}, retrying in {backoff_ms}ms"
                        ));
                        esp32.sleep(backoff_ms);
                        backoff_ms = (backoff_ms * 2).min(MAX_BACKOFF_MS);
                    }
                }
            }
        };
        let handle = thread::Builder::new().stack_size(4096).spawn(f)?;

        Ok(handle)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use anyhow::bail;
    use mockall::Sequence;
    use mockall::predicate::*;
    use shaku::HasComponent;

    use super::RealGnss;
    use crate::Event;
    use crate::IEsp32;
    use crate::IEventBus;
    use crate::IGnss;
    use crate::IGnssUart;
    use crate::ILog;
    use crate::MockEsp32;
    use crate::MockEventBus;
    use crate::MockGnssUart;
    use crate::MockLog;

    shaku::module! {
        TestModule {
            components = [
                MockEsp32,
                MockEventBus,
                MockGnssUart,
                MockLog,
                RealGnss,
            ],
            providers = []
        }
    }

    #[test]
    fn test_happy_path() {
        let mut mock_esp32 = MockEsp32::new();
        let mut mock_event_bus = MockEventBus::new();
        let mut mock_gnss_uart = MockGnssUart::new();
        let mut mock_log = MockLog::new();

        let (sender, receiver) = channel();
        mock_event_bus
            .expect_sender()
            .times(1)
            .returning(move || Ok(sender.clone()));

        let mut sequence = Sequence::new();
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| Ok("$GPGGA,123519.00,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*69".to_string()));
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .with(eq("UART read error (attempt 1/6): oops, retrying in 100ms"))
            .times(1)
            .in_sequence(&mut sequence);
        mock_esp32
            .expect_sleep()
            .with(eq(100u32))
            .times(1)
            .in_sequence(&mut sequence);
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .with(eq("UART read error (attempt 2/6): oops, retrying in 200ms"))
            .times(1)
            .in_sequence(&mut sequence);
        mock_esp32
            .expect_sleep()
            .with(eq(200u32))
            .times(1)
            .in_sequence(&mut sequence);
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .with(eq("UART read error (attempt 3/6): oops, retrying in 400ms"))
            .times(1)
            .in_sequence(&mut sequence);
        mock_esp32
            .expect_sleep()
            .with(eq(400u32))
            .times(1)
            .in_sequence(&mut sequence);
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .with(eq("UART read error (attempt 4/6): oops, retrying in 800ms"))
            .times(1)
            .in_sequence(&mut sequence);
        mock_esp32
            .expect_sleep()
            .with(eq(800u32))
            .times(1)
            .in_sequence(&mut sequence);
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .with(eq("UART read error (attempt 5/6): oops, retrying in 1600ms"))
            .times(1)
            .in_sequence(&mut sequence);
        mock_esp32
            .expect_sleep()
            .with(eq(1600u32))
            .times(1)
            .in_sequence(&mut sequence);
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .with(eq("UART read error (attempt 6/6): oops, giving up"))
            .times(1)
            .in_sequence(&mut sequence);

        let module = TestModule::builder()
            .with_component_override::<dyn IEsp32>(Box::new(mock_esp32))
            .with_component_override::<dyn IEventBus>(Box::new(mock_event_bus))
            .with_component_override::<dyn IGnssUart>(Box::new(mock_gnss_uart))
            .with_component_override::<dyn ILog>(Box::new(mock_log))
            .build();

        let handle = HasComponent::<dyn IGnss>::resolve(&module).run().unwrap();

        let event = receiver.recv().unwrap();
        assert!(matches!(
            *event,
            Event::GnssFix {
                latitude,
                longitude,
            } if (latitude - 48.1173).abs() < 0.001 && (longitude - 11.5166).abs() < 0.001
        ));

        handle.join().unwrap();
    }

    #[test]
    fn test_transient_uart_error_recovers() {
        let mut mock_esp32 = MockEsp32::new();
        let mut mock_event_bus = MockEventBus::new();
        let mut mock_gnss_uart = MockGnssUart::new();
        let mut mock_log = MockLog::new();

        let (sender, receiver) = channel();
        mock_event_bus
            .expect_sender()
            .times(1)
            .returning(move || Ok(sender.clone()));

        let mut sequence = Sequence::new();
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| Ok("$GPGGA,123519.00,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*69".to_string()));
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("transient"));
        mock_log
            .expect_error()
            .with(eq("UART read error (attempt 1/6): transient, retrying in 100ms"))
            .times(1)
            .in_sequence(&mut sequence);
        mock_esp32
            .expect_sleep()
            .with(eq(100u32))
            .times(1)
            .in_sequence(&mut sequence)
            .return_const(());
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| Ok("$GPGGA,123520.00,5000.000,N,01000.000,E,1,08,0.9,545.4,M,46.9,M,,*65".to_string()));
        // Fatal errors to terminate the loop
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .with(eq("UART read error (attempt 1/6): oops, retrying in 100ms"))
            .times(1)
            .in_sequence(&mut sequence);
        mock_esp32
            .expect_sleep()
            .with(eq(100u32))
            .times(1)
            .in_sequence(&mut sequence)
            .return_const(());
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .with(eq("UART read error (attempt 2/6): oops, retrying in 200ms"))
            .times(1)
            .in_sequence(&mut sequence);
        mock_esp32
            .expect_sleep()
            .with(eq(200u32))
            .times(1)
            .in_sequence(&mut sequence)
            .return_const(());
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .with(eq("UART read error (attempt 3/6): oops, retrying in 400ms"))
            .times(1)
            .in_sequence(&mut sequence);
        mock_esp32
            .expect_sleep()
            .with(eq(400u32))
            .times(1)
            .in_sequence(&mut sequence)
            .return_const(());
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .with(eq("UART read error (attempt 4/6): oops, retrying in 800ms"))
            .times(1)
            .in_sequence(&mut sequence);
        mock_esp32
            .expect_sleep()
            .with(eq(800u32))
            .times(1)
            .in_sequence(&mut sequence)
            .return_const(());
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .with(eq("UART read error (attempt 5/6): oops, retrying in 1600ms"))
            .times(1)
            .in_sequence(&mut sequence);
        mock_esp32
            .expect_sleep()
            .with(eq(1600u32))
            .times(1)
            .in_sequence(&mut sequence)
            .return_const(());
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .with(eq("UART read error (attempt 6/6): oops, giving up"))
            .times(1)
            .in_sequence(&mut sequence);

        let module = TestModule::builder()
            .with_component_override::<dyn IEsp32>(Box::new(mock_esp32))
            .with_component_override::<dyn IEventBus>(Box::new(mock_event_bus))
            .with_component_override::<dyn IGnssUart>(Box::new(mock_gnss_uart))
            .with_component_override::<dyn ILog>(Box::new(mock_log))
            .build();

        let handle = HasComponent::<dyn IGnss>::resolve(&module).run().unwrap();

        let event = receiver.recv().unwrap();
        assert!(matches!(
            *event,
            Event::GnssFix { latitude, longitude }
            if (latitude - 48.1173).abs() < 0.001 && (longitude - 11.5166).abs() < 0.001
        ));

        let event = receiver.recv().unwrap();
        assert!(matches!(
            *event,
            Event::GnssFix { latitude, longitude }
            if (latitude - 50.0).abs() < 0.001 && (longitude - 10.0).abs() < 0.001
        ));

        handle.join().unwrap();
    }

    #[test]
    fn test_backoff_resets_after_recovery() {
        let mut mock_esp32 = MockEsp32::new();
        let mut mock_event_bus = MockEventBus::new();
        let mut mock_gnss_uart = MockGnssUart::new();
        let mut mock_log = MockLog::new();

        let (sender, receiver) = channel();
        mock_event_bus
            .expect_sender()
            .times(1)
            .returning(move || Ok(sender.clone()));

        let mut sequence = Sequence::new();
        // First error: starts backoff at 100ms
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("error1"));
        mock_log
            .expect_error()
            .with(eq("UART read error (attempt 1/6): error1, retrying in 100ms"))
            .times(1)
            .in_sequence(&mut sequence);
        mock_esp32
            .expect_sleep()
            .with(eq(100u32))
            .times(1)
            .in_sequence(&mut sequence)
            .return_const(());
        // Recovery read: a valid GGA sentence
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| Ok("$GPGGA,123519.00,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*69".to_string()));
        // Second error after recovery: backoff should reset to 100ms (not continue at
        // 200ms)
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("error2"));
        mock_log
            .expect_error()
            .with(eq("UART read error (attempt 1/6): error2, retrying in 100ms"))
            .times(1)
            .in_sequence(&mut sequence);
        mock_esp32
            .expect_sleep()
            .with(eq(100u32))
            .times(1)
            .in_sequence(&mut sequence)
            .return_const(());
        // Recovery read again
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| Ok("$GPGGA,123520.00,5000.000,N,01000.000,E,1,08,0.9,545.4,M,46.9,M,,*65".to_string()));
        // Fatal errors to terminate the loop
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .with(eq("UART read error (attempt 1/6): oops, retrying in 100ms"))
            .times(1)
            .in_sequence(&mut sequence);
        mock_esp32
            .expect_sleep()
            .with(eq(100u32))
            .times(1)
            .in_sequence(&mut sequence)
            .return_const(());
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .with(eq("UART read error (attempt 2/6): oops, retrying in 200ms"))
            .times(1)
            .in_sequence(&mut sequence);
        mock_esp32
            .expect_sleep()
            .with(eq(200u32))
            .times(1)
            .in_sequence(&mut sequence)
            .return_const(());
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .with(eq("UART read error (attempt 3/6): oops, retrying in 400ms"))
            .times(1)
            .in_sequence(&mut sequence);
        mock_esp32
            .expect_sleep()
            .with(eq(400u32))
            .times(1)
            .in_sequence(&mut sequence)
            .return_const(());
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .with(eq("UART read error (attempt 4/6): oops, retrying in 800ms"))
            .times(1)
            .in_sequence(&mut sequence);
        mock_esp32
            .expect_sleep()
            .with(eq(800u32))
            .times(1)
            .in_sequence(&mut sequence)
            .return_const(());
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .with(eq("UART read error (attempt 5/6): oops, retrying in 1600ms"))
            .times(1)
            .in_sequence(&mut sequence);
        mock_esp32
            .expect_sleep()
            .with(eq(1600u32))
            .times(1)
            .in_sequence(&mut sequence)
            .return_const(());
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .with(eq("UART read error (attempt 6/6): oops, giving up"))
            .times(1)
            .in_sequence(&mut sequence);

        let module = TestModule::builder()
            .with_component_override::<dyn IEsp32>(Box::new(mock_esp32))
            .with_component_override::<dyn IEventBus>(Box::new(mock_event_bus))
            .with_component_override::<dyn IGnssUart>(Box::new(mock_gnss_uart))
            .with_component_override::<dyn ILog>(Box::new(mock_log))
            .build();

        let handle = HasComponent::<dyn IGnss>::resolve(&module).run().unwrap();

        let event = receiver.recv().unwrap();
        assert!(matches!(
            *event,
            Event::GnssFix { latitude, longitude }
            if (latitude - 48.1173).abs() < 0.001 && (longitude - 11.5166).abs() < 0.001
        ));

        let event = receiver.recv().unwrap();
        assert!(matches!(
            *event,
            Event::GnssFix { latitude, longitude }
            if (latitude - 50.0).abs() < 0.001 && (longitude - 10.0).abs() < 0.001
        ));

        handle.join().unwrap();
    }

    #[test]
    fn test_intermittent_problems_do_not_break_monitoring() {
        let mut mock_esp32 = MockEsp32::new();
        let mut mock_event_bus = MockEventBus::new();
        let mut mock_gnss_uart = MockGnssUart::new();
        let mut mock_log = MockLog::new();

        let (sender, receiver) = channel();
        mock_event_bus
            .expect_sender()
            .times(1)
            .returning(move || Ok(sender.clone()));

        let mut sequence = Sequence::new();
        // First call: normal GPGGA data
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| Ok("$GPGGA,123519.00,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*69".to_string()));
        // Second call: GPGGA without coordinates
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| Ok("$GPGGA,123519.00,,,,,0,00,99.99,,,,,,*6B".to_string()));
        mock_log
            .expect_warn()
            .with(eq("Missing coordinates in GGA sentence: GgaData { fix_time: Some(12:35:19), fix_type: Some(Invalid), latitude: None, longitude: None, fix_satellites: Some(0), hdop: Some(99.99), altitude: None, geoid_separation: None }"))
            .times(1)
            .in_sequence(&mut sequence);
        // Third call: invalid NMEA sentence
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| Ok("garbage data".to_string()));
        mock_log
            .expect_warn()
            .with(eq(
                "NMEA sentence parse error: ParsingError(Error(Error { input: \"garbage data\", code: Char }))",
            ))
            .times(1)
            .in_sequence(&mut sequence);
        // Fourth call: normal GPGGA data again (different coordinates)
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| Ok("$GPGGA,123520.00,5000.000,N,01000.000,E,1,08,0.9,545.4,M,46.9,M,,*65".to_string()));
        // Break the loop
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .with(eq("UART read error (attempt 1/6): oops, retrying in 100ms"))
            .times(1)
            .in_sequence(&mut sequence);
        mock_esp32
            .expect_sleep()
            .with(eq(100u32))
            .times(1)
            .in_sequence(&mut sequence);
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .with(eq("UART read error (attempt 2/6): oops, retrying in 200ms"))
            .times(1)
            .in_sequence(&mut sequence);
        mock_esp32
            .expect_sleep()
            .with(eq(200u32))
            .times(1)
            .in_sequence(&mut sequence);
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .with(eq("UART read error (attempt 3/6): oops, retrying in 400ms"))
            .times(1)
            .in_sequence(&mut sequence);
        mock_esp32
            .expect_sleep()
            .with(eq(400u32))
            .times(1)
            .in_sequence(&mut sequence);
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .with(eq("UART read error (attempt 4/6): oops, retrying in 800ms"))
            .times(1)
            .in_sequence(&mut sequence);
        mock_esp32
            .expect_sleep()
            .with(eq(800u32))
            .times(1)
            .in_sequence(&mut sequence);
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .with(eq("UART read error (attempt 5/6): oops, retrying in 1600ms"))
            .times(1)
            .in_sequence(&mut sequence);
        mock_esp32
            .expect_sleep()
            .with(eq(1600u32))
            .times(1)
            .in_sequence(&mut sequence);
        mock_gnss_uart
            .expect_read()
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|| bail!("oops"));
        mock_log
            .expect_error()
            .with(eq("UART read error (attempt 6/6): oops, giving up"))
            .times(1)
            .in_sequence(&mut sequence);

        let module = TestModule::builder()
            .with_component_override::<dyn IEsp32>(Box::new(mock_esp32))
            .with_component_override::<dyn IEventBus>(Box::new(mock_event_bus))
            .with_component_override::<dyn IGnssUart>(Box::new(mock_gnss_uart))
            .with_component_override::<dyn ILog>(Box::new(mock_log))
            .build();

        let handle = HasComponent::<dyn IGnss>::resolve(&module).run().unwrap();

        // First event from first read_line
        let event = receiver.recv().unwrap();
        assert!(matches!(
            *event,
            Event::GnssFix {
                latitude,
                longitude,
            } if (latitude - 48.1173).abs() < 0.001 && (longitude - 11.5166).abs() < 0.001
        ));

        // Second event from fourth read_line
        let event = receiver.recv().unwrap();
        assert!(matches!(
            *event,
            Event::GnssFix {
                latitude,
                longitude,
            } if (latitude - 50.0).abs() < 0.001 && (longitude - 10.0).abs() < 0.001
        ));

        handle.join().unwrap();
    }
}
