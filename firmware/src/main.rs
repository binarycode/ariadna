#![no_std]
#![no_main]

extern crate alloc;

mod board;
mod gnss;
mod logging;
mod settings;

use ariadna_core::app::App;
use ariadna_core::app::Event;
use ariadna_ui::Framebuffer;
use ariadna_ui::SCREEN_HEIGHT;
use ariadna_ui::SCREEN_WIDTH;
use ariadna_ui::draw_display_test;
use ariadna_ui::draw_position;
use ariadna_ui::shown_time;
use board::Backlight;
use board::GnssUart;
use board::St7796;
use board::Sy6970;
use board::st7796::SPI_FREQUENCY_MHZ;
use embassy_executor::Spawner;
use embassy_futures::select::Either;
use embassy_futures::select::select;
use embassy_time::Duration;
use embassy_time::Instant;
use embassy_time::Ticker;
use embassy_time::Timer;
use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_hal::gpio::Level;
use esp_hal::gpio::Output;
use esp_hal::gpio::OutputConfig;
use esp_hal::i2c::master::Config as I2cConfig;
use esp_hal::i2c::master::I2c;
use esp_hal::interrupt::Priority;
use esp_hal::psram::Psram;
use esp_hal::psram::PsramConfig;
use esp_hal::psram::PsramMode;
use esp_hal::psram::PsramSize;
use esp_hal::spi::Mode;
use esp_hal::spi::master::Config;
use esp_hal::spi::master::Spi;
use esp_hal::time::Rate;
use esp_hal::timer::timg::TimerGroup;
use esp_rtos::embassy::InterruptExecutor;
use static_cell::StaticCell;

esp_bootloader_esp_idf::esp_app_desc!();

const MIN_FREE_HEAP: usize = 8_000_000;
/// How long the display test screen stays after `display ok`, so that the M1
/// Wokwi scenario still finds it.
const DISPLAY_TEST_HOLD: Duration = Duration::from_secs(2);
const TICK_PERIOD: Duration = Duration::from_secs(1);
const FRAMES_PER_LOG: u32 = 10;

/// The executor of the GNSS task: software interrupt 2 at priority 2, above
/// the main task. esp-hal keeps software interrupts 0 and 1 for its
/// inter-processor calls, and esp-rtos switches tasks on the CPU's own
/// software interrupt.
static GNSS_EXECUTOR: StaticCell<InterruptExecutor<2>> = StaticCell::new();

#[embassy_executor::task]
async fn heartbeat() {
    loop {
        log::info!("alive");
        Timer::after(Duration::from_secs(10)).await;
    }
}

#[esp_hal::main]
async fn main(spawner: Spawner) -> ! {
    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    logging::init(peripherals.USB_DEVICE, peripherals.GPIO20, peripherals.GPIO19);
    log::info!("{}", ariadna_core::Banner {
        version: env!("CARGO_PKG_VERSION")
    });

    // The charger runs at its default current, with its watchdog on, until
    // this step (design 4.9), so it comes first.
    let i2c = I2c::new(
        peripherals.I2C0,
        I2cConfig::default().with_frequency(Rate::from_khz(100)),
    )
    .expect("I2C0 configuration")
    .with_sda(peripherals.GPIO5)
    .with_scl(peripherals.GPIO6);
    match Sy6970::new(i2c).set_up() {
        Ok(set_up) => log::info!(
            "battery: charger set up (REG14 {:#04x}, {} mA, watchdog {})",
            set_up.chip,
            set_up.charge_current_ma,
            if set_up.watchdog_off { "off" } else { "on" }
        ),
        Err(error) => log::warn!("battery: no charger: {error}"),
    }

    // The reclaimed region on esp32s3 with esp-bootloader-esp-idf 0.7 is 65552
    // bytes, so 65536 fits; the plan's 73744 overflows.
    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 65536);
    let psram = Psram::new(peripherals.PSRAM, PsramConfig {
        mode: PsramMode::OctalSpi,
        size: PsramSize::AutoDetect,
        ..Default::default()
    });
    // A zero-size PSRAM region panics. AutoDetect plus this check makes a
    // missing or smaller PSRAM report `boot failed`.
    if psram.raw_parts().1 > 0 {
        esp_alloc::psram_allocator!(&psram);
    }

    let free = esp_alloc::HEAP.free();
    log::info!("heap free: {free} bytes");
    if free >= MIN_FREE_HEAP {
        log::info!("boot ok");
    } else {
        log::error!("boot failed: PSRAM not available");
    }

    esp_rtos::start(TimerGroup::new(peripherals.TIMG0).timer0);
    spawner.spawn(heartbeat().expect("spawn heartbeat"));

    // Before the GNSS task starts: an erase stops the code that runs from
    // flash, the GNSS UART interrupt included (design 4.6).
    let (_store, settings) = settings::load(peripherals.FLASH).await;

    let spi = Spi::new(
        peripherals.SPI2,
        Config::default()
            .with_frequency(Rate::from_mhz(SPI_FREQUENCY_MHZ))
            .with_mode(Mode::_0),
    )
    .expect("SPI2 configuration")
    .with_sck(peripherals.GPIO18)
    .with_mosi(peripherals.GPIO17)
    .with_dma(peripherals.DMA_CH0)
    .into_async();
    let cs = Output::new(peripherals.GPIO39, Level::High, OutputConfig::default());
    let dc = Output::new(peripherals.GPIO9, Level::High, OutputConfig::default());
    let rst = Output::new(peripherals.GPIO47, Level::High, OutputConfig::default());
    let mut backlight = Backlight::new(Output::new(peripherals.GPIO48, Level::Low, OutputConfig::default()));
    let mut display = St7796::new(spi, cs, dc, rst);

    // Start-up runs to `display ok`: a display that fails before it panics.
    let mut frame =
        Framebuffer::new(board::framebuffer_bytes(), SCREEN_WIDTH, SCREEN_HEIGHT).expect("framebuffer size");
    display.init().await.expect("display init");
    draw_display_test(&mut frame).expect("display test screen");
    display.flush(&frame).await.expect("display first frame");
    backlight.set_level(settings.brightness.level());
    log::info!("display: SPI {SPI_FREQUENCY_MHZ} MHz");
    log::info!("display ok");
    Timer::after(DISPLAY_TEST_HOLD).await;

    let gnss_uart = GnssUart::new(peripherals.UART1, peripherals.GPIO43, peripherals.GPIO44);
    GNSS_EXECUTOR
        .init(InterruptExecutor::new(peripherals.FROM_CPU_INTR2))
        .start(Priority::Priority2)
        .spawn(gnss::run(gnss_uart).expect("spawn gnss"));

    let mut app = App::new(settings, gnss::now());
    let mut ticker = Ticker::every(TICK_PERIOD);
    let mut renders: u32 = 0;
    let mut render = true;
    loop {
        if render {
            let start = Instant::now();
            let snapshot = app.snapshot();
            match draw_position(&mut frame, &snapshot) {
                Ok(()) => match display.flush(&frame).await {
                    Ok(()) => {
                        renders = renders.wrapping_add(1);
                        if renders.is_multiple_of(FRAMES_PER_LOG) {
                            log::info!("frame {} ms", start.elapsed().as_millis());
                        }
                        match shown_time(&snapshot) {
                            Some(time) => log::info!(
                                "position {:02}:{:02}:{:02}",
                                time.hours(),
                                time.minutes(),
                                time.seconds()
                            ),
                            None => log::info!("position --:--:--"),
                        }
                    }
                    Err(error) => log::error!("display flush failed: {error}"),
                },
                Err(error) => log::error!("position screen failed: {error:?}"),
            }
        }
        let event = match select(gnss::UPDATES.receive(), ticker.next()).await {
            Either::First(update) => Event::Gnss(update),
            Either::Second(()) => Event::Tick,
        };
        render = app.handle(event, gnss::now()).render;
    }
}
