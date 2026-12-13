#![no_std]
#![no_main]

extern crate alloc;

mod board;
mod logging;

use ariadna_ui::Framebuffer;
use ariadna_ui::SCREEN_HEIGHT;
use ariadna_ui::SCREEN_WIDTH;
use ariadna_ui::draw_display_test;
use board::Backlight;
use board::St7796;
use board::backlight::MAX_LEVEL;
use board::st7796::SPI_FREQUENCY_MHZ;
use embassy_executor::Spawner;
use embassy_time::Duration;
use embassy_time::Instant;
use embassy_time::Ticker;
use embassy_time::Timer;
use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_hal::gpio::Level;
use esp_hal::gpio::Output;
use esp_hal::gpio::OutputConfig;
use esp_hal::psram::Psram;
use esp_hal::psram::PsramConfig;
use esp_hal::psram::PsramMode;
use esp_hal::psram::PsramSize;
use esp_hal::spi::Mode;
use esp_hal::spi::master::Config;
use esp_hal::spi::master::Spi;
use esp_hal::time::Rate;
use esp_hal::timer::timg::TimerGroup;

esp_bootloader_esp_idf::esp_app_desc!();

const MIN_FREE_HEAP: usize = 8_000_000;
const BRIGHTNESS_STEP: Duration = Duration::from_millis(300);
const SLEEP_TEST: Duration = Duration::from_secs(2);
const FRAME_PERIOD: Duration = Duration::from_secs(1);
const FRAMES_PER_LOG: u32 = 10;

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
    backlight.on();
    log::info!("display: SPI {SPI_FREQUENCY_MHZ} MHz");

    for level in (1..=MAX_LEVEL).rev().chain(2..=MAX_LEVEL) {
        backlight.set_level(level);
        log::info!("backlight level {level}");
        Timer::after(BRIGHTNESS_STEP).await;
    }

    backlight.off().await;
    display.sleep().await.expect("display sleep");
    log::info!("display sleep");
    Timer::after(SLEEP_TEST).await;
    display.wake().await.expect("display wake");
    display.flush(&frame).await.expect("display frame after wake");
    backlight.on();
    log::info!("display wake");

    log::info!("display ok");

    // The test screen is redrawn each second only to measure the flush.
    let mut ticker = Ticker::every(FRAME_PERIOD);
    let mut frames: u32 = 0;
    loop {
        ticker.next().await;
        if let Err(error) = draw_display_test(&mut frame) {
            log::error!("display test screen failed: {error:?}");
        }
        let start = Instant::now();
        match display.flush(&frame).await {
            Ok(()) => {
                frames = frames.wrapping_add(1);
                if frames.is_multiple_of(FRAMES_PER_LOG) {
                    log::info!("frame {} ms", start.elapsed().as_millis());
                }
            }
            Err(error) => log::error!("display flush failed: {error}"),
        }
    }
}
