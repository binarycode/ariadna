#![no_std]
#![no_main]

extern crate alloc;

mod logging;

use embassy_executor::Spawner;
use embassy_time::Duration;
use embassy_time::Timer;
use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_hal::psram::Psram;
use esp_hal::psram::PsramConfig;
use esp_hal::psram::PsramMode;
use esp_hal::psram::PsramSize;
use esp_hal::timer::timg::TimerGroup;

esp_bootloader_esp_idf::esp_app_desc!();

const MIN_FREE_HEAP: usize = 8_000_000;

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

    loop {
        Timer::after(Duration::from_secs(60)).await;
    }
}
