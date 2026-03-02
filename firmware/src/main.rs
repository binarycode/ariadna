pub mod application;
pub mod display;
pub mod esp32;
pub mod event_bus;
pub mod gnss;
pub mod gnss_uart;
pub mod log;
pub mod status_screen;

#[cfg(target_arch = "xtensa")]
use esp_idf_svc::hal::peripherals::Peripherals;
use shaku::HasComponent;

pub use self::application::Application;
pub use self::application::IApplication;
pub use self::display::Color;
pub use self::display::Display;
pub use self::display::IDisplay;
#[cfg(test)]
pub use self::display::MockDisplay;
pub use self::esp32::Esp32;
pub use self::esp32::IEsp32;
#[cfg(test)]
pub use self::esp32::MockEsp32;
pub use self::event_bus::Event;
pub use self::event_bus::EventBus;
pub use self::event_bus::IEventBus;
#[cfg(test)]
pub use self::event_bus::MockEventBus;
pub use self::event_bus::Topic;
pub use self::gnss::Gnss;
pub use self::gnss::IGnss;
#[cfg(test)]
pub use self::gnss::MockGnss;
pub use self::gnss_uart::GnssUart;
pub use self::gnss_uart::IGnssUart;
#[cfg(test)]
pub use self::gnss_uart::MockGnssUart;
pub use self::log::ILog;
pub use self::log::Log;
#[cfg(test)]
pub use self::log::MockLog;
pub use self::status_screen::IStatusScreen;
#[cfg(test)]
pub use self::status_screen::MockStatusScreen;
pub use self::status_screen::StatusScreen;

shaku::module! {
    pub Module {
        components = [
            Application,
            Display,
            Esp32,
            EventBus,
            Gnss,
            GnssUart,
            Log,
            StatusScreen,
        ],
        providers = []
    }
}

fn main() {
    #[cfg(not(target_arch = "xtensa"))]
    let builder = Module::builder();
    #[cfg(target_arch = "xtensa")]
    let mut builder = Module::builder();
    #[cfg(target_arch = "xtensa")]
    {
        let peripherals = Peripherals::take().unwrap();

        let parameters =
            GnssUart::build_parameters(peripherals.uart1, peripherals.pins.gpio43, peripherals.pins.gpio44);
        builder = builder.with_component_parameters::<GnssUart>(parameters);

        let parameters = Display::build_parameters(
            peripherals.spi2,
            peripherals.pins.gpio10,
            peripherals.pins.gpio11,
            peripherals.pins.gpio12,
            peripherals.pins.gpio13,
            peripherals.pins.gpio14,
        );
        builder = builder.with_component_parameters::<Display>(parameters);
    }
    let module = builder.build();

    HasComponent::<dyn IApplication>::resolve(&module).run();
}
