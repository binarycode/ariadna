use std::io::BufRead;
use std::io::BufReader;
use std::sync::Mutex;

use anyhow::Context;
use anyhow::Result;
use embedded_io_adapters::std::ToStd;
use esp_idf_hal::gpio::AnyIOPin;
use esp_idf_hal::uart::UartDriver;
use esp_idf_hal::uart::config::Config as UartConfig;
use esp_idf_hal::units::FromValueType;
use shaku::Component;

use crate::IGnssUart;

#[derive(Component)]
#[shaku(interface = IGnssUart)]
pub struct RealGnssUart {
    #[shaku(default)]
    reader: Mutex<Option<BufReader<ToStd<UartDriver<'static>>>>>,
}

pub type Uart<'a> = esp_idf_hal::uart::UART1<'a>;
pub type TxPin<'a> = esp_idf_hal::gpio::Gpio43<'a>;
pub type RxPin<'a> = esp_idf_hal::gpio::Gpio44<'a>;

impl RealGnssUart {
    pub fn build_parameters(uart: Uart<'static>, tx: TxPin<'static>, rx: RxPin<'static>) -> RealGnssUartParameters {
        let config = UartConfig::default().baudrate(9600.Hz());
        let driver = UartDriver::new(
            uart,
            tx,
            rx,
            Option::<AnyIOPin<'static>>::None,
            Option::<AnyIOPin<'static>>::None,
            &config,
        )
        .unwrap();
        let reader = BufReader::new(ToStd::new(driver));

        RealGnssUartParameters {
            reader: Mutex::new(Some(reader)),
        }
    }
}

impl IGnssUart for RealGnssUart {
    fn read(&self) -> Result<String> {
        let mut guard = self.reader.lock().unwrap();
        let reader = guard.as_mut().context("GNSS UART is not initialized")?;

        let mut line = String::new();
        reader.read_line(&mut line)?;

        Ok(line)
    }
}
