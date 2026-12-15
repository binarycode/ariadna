#![no_std]
#![no_main]

extern crate alloc;

mod battery;
mod board;
mod buttons;
mod clock;
mod gnss;
mod logging;
mod settings;

use core::convert::Infallible;

use ariadna_core::app::App;
use ariadna_core::app::Effects;
use ariadna_core::app::Event;
use ariadna_core::app::Menu;
use ariadna_core::app::Screen;
use ariadna_core::app::ScreenPower;
use ariadna_core::app::Snapshot;
use ariadna_core::buttons::ButtonEvent;
use ariadna_core::settings::SettingKey;
use ariadna_core::time::Instant;
use ariadna_ui::Framebuffer;
use ariadna_ui::SCREEN_HEIGHT;
use ariadna_ui::SCREEN_WIDTH;
use ariadna_ui::draw_display_test;
use ariadna_ui::draw_screen;
use ariadna_ui::shown_time;
use board::Backlight;
use board::Buttons;
use board::GnssUart;
use board::St7796;
use board::Sy6970;
use board::st7796::SPI_FREQUENCY_MHZ;
use embassy_executor::Spawner;
use embassy_futures::select::Either5;
use embassy_futures::select::select5;
use embassy_time::Duration;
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

/// The executor of the GNSS, buttons and battery tasks: software interrupt 2 at
/// priority 2, above the main task. esp-hal keeps software interrupts 0 and 1
/// for its inter-processor calls, and esp-rtos switches tasks on the CPU's own
/// software interrupt.
static HIGH_EXECUTOR: StaticCell<InterruptExecutor<2>> = StaticCell::new();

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
    // The blocking bus: the future is ready at its first poll. The battery
    // task keeps the charger.
    let mut charger = Sy6970::new(i2c);
    let charger_set_up = match embassy_futures::block_on(charger.set_up()) {
        Ok(set_up) => {
            battery::log_set_up(set_up);
            true
        }
        Err(error) => {
            log::warn!("battery: no charger: {error}");
            false
        }
    };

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
    let boot_ok = free >= MIN_FREE_HEAP;
    if boot_ok {
        log::info!("boot ok");
    } else {
        log::error!("boot failed: PSRAM not available");
    }

    esp_rtos::start(TimerGroup::new(peripherals.TIMG0).timer0);
    if !boot_ok {
        // The framebuffer needs the PSRAM. The start-up stops here, before the
        // settings load can erase flash, and the main task waits for ever.
        match core::future::pending::<Infallible>().await {}
    }
    spawner.spawn(heartbeat().expect("spawn heartbeat"));

    // Before the GNSS task starts: an erase stops the code that runs from
    // flash, the GNSS UART interrupt included (design 4.6).
    let (mut store, settings) = settings::load(peripherals.FLASH).await;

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
    let buttons = Buttons::new(peripherals.GPIO12, peripherals.GPIO16, peripherals.GPIO0);
    let high = HIGH_EXECUTOR
        .init(InterruptExecutor::new(peripherals.FROM_CPU_INTR2))
        .start(Priority::Priority2);
    high.spawn(gnss::run(gnss_uart).expect("spawn gnss"));
    high.spawn(buttons::run(buttons).expect("spawn buttons"));
    high.spawn(battery::run(charger, charger_set_up).expect("spawn battery"));

    let mut app = App::new(settings, clock::now());
    let mut panel = Panel {
        display,
        backlight,
        frame,
        on: true,
        wake_pending: None,
        renders: 0,
        shown: None,
    };
    panel.render(&app.snapshot()).await;
    let mut ticker = Ticker::every(TICK_PERIOD);
    loop {
        let deadline = app.deadline().unwrap_or(Instant::from_millis(u64::MAX));
        // The edges before the tick and the deadline: a tick decides the
        // presses up to now, so the edges that came by then go in first.
        // Each branch takes its item only when it completes, so the branches
        // that lose drop nothing.
        let event = match select5(
            gnss::UPDATES.receive(),
            buttons::EDGES.receive(),
            battery::LATEST.wait(),
            ticker.next(),
            clock::at(deadline),
        )
        .await
        {
            Either5::First(update) => Event::Gnss(update),
            Either5::Second(edge) => Event::Button(edge),
            Either5::Third(event) => event,
            Either5::Fourth(()) | Either5::Fifth(()) => Event::Tick,
        };
        let effects = app.handle(event, clock::now());
        apply(effects, &app, &mut panel, store.as_mut()).await;
    }
}

/// Carries out what `handle` asked for, in this order: the log of the press,
/// the screen power, the render, the save. While a display wake is pending,
/// each call that does not turn the screen off tries the wake again.
async fn apply(effects: Effects, app: &App, panel: &mut Panel, store: Option<&mut settings::Store>) {
    match effects.press {
        Some(ButtonEvent::Short(button)) => log::info!("button {} short", button.name()),
        Some(ButtonEvent::Long(button)) => log::info!("button {} long", button.name()),
        Some(ButtonEvent::Down(_)) | None => {}
    }
    let rendered = match effects.screen {
        Some(ScreenPower::Off) => {
            panel.screen_off().await;
            false
        }
        Some(ScreenPower::On { level }) if !panel.on => {
            panel.screen_on(&app.snapshot(), level).await;
            true
        }
        Some(ScreenPower::On { level }) => {
            panel.backlight.set_level(level);
            false
        }
        None => match panel.wake_pending {
            Some(level) => {
                panel.screen_on(&app.snapshot(), level).await;
                true
            }
            None => false,
        },
    };
    if effects.render && panel.on && !rendered {
        panel.render(&app.snapshot()).await;
    }
    if effects.save_settings
        && let Some(store) = store
    {
        store.save(&app.settings()).await;
    }
}

/// The display, its backlight and the frame.
struct Panel {
    display: St7796,
    backlight: Backlight,
    frame: Framebuffer<'static>,
    /// Whether the display is awake and lit.
    on: bool,
    /// The backlight level of a screen-on request whose display wake failed.
    /// The screen stays off until a wake succeeds.
    wake_pending: Option<u8>,
    renders: u32,
    /// The view of the last frame sent, for the log.
    shown: Option<View>,
}

impl Panel {
    /// The backlight off first, so that the sleep does not show. Drops a
    /// pending wake.
    async fn screen_off(&mut self) {
        self.wake_pending = None;
        self.backlight.off().await;
        if let Err(error) = self.display.sleep().await {
            log::error!("display sleep failed: {error}");
        }
        self.on = false;
        log::info!("screen off");
    }

    /// The render before the light, so that the old frame does not show. A
    /// failed wake keeps the backlight off and the wake pending at `level`;
    /// only the first failure of a request logs, not the retries.
    async fn screen_on(&mut self, snapshot: &Snapshot, level: u8) {
        if let Err(error) = self.display.wake().await {
            if self.wake_pending.is_none() {
                log::error!("display wake failed: {error}");
            }
            self.wake_pending = Some(level);
            return;
        }
        self.wake_pending = None;
        self.render(snapshot).await;
        self.backlight.set_level(level);
        self.on = true;
        log::info!("screen on");
    }

    /// Draws the snapshot, sends the frame and logs what it shows. Runs to
    /// the end: never inside a `select`.
    async fn render(&mut self, snapshot: &Snapshot) {
        let start = embassy_time::Instant::now();
        if let Err(error) = draw_screen(&mut self.frame, snapshot, env!("CARGO_PKG_VERSION")) {
            log::error!("screen draw failed: {error:?}");
            return;
        }
        if let Err(error) = self.display.flush(&self.frame).await {
            log::error!("display flush failed: {error}");
            return;
        }
        self.renders = self.renders.wrapping_add(1);
        if self.renders.is_multiple_of(FRAMES_PER_LOG) {
            log::info!("frame {} ms", start.elapsed().as_millis());
        }
        let view = View::of(snapshot);
        if self.shown != Some(view) {
            self.shown = Some(view);
            log::info!("{view}");
        }
        if view == View::Screen(Screen::Position) {
            match shown_time(snapshot) {
                Some(time) => log::info!(
                    "position {:02}:{:02}:{:02}",
                    time.hours(),
                    time.minutes(),
                    time.seconds()
                ),
                None => log::info!("position --:--:--"),
            }
        }
    }
}

/// What a frame shows, for the `screen` and `menu` lines of the log.
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
enum View {
    /// Map, Position, Trip or Navigate.
    Screen(Screen),
    /// The Settings list with this row highlighted.
    Settings(usize),
    /// The value menu of the key with this choice highlighted.
    Values(SettingKey, usize),
    About,
}

impl View {
    fn of(snapshot: &Snapshot) -> View {
        match snapshot.menu {
            Some(Menu::Values { key, highlight }) => View::Values(key, highlight),
            Some(Menu::About) => View::About,
            None => match snapshot.screen {
                Screen::Settings => View::Settings(snapshot.settings_row),
                screen => View::Screen(screen),
            },
        }
    }
}

impl core::fmt::Display for View {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            View::Screen(screen) => write!(f, "screen {}", screen.name()),
            View::Settings(row) => write!(f, "screen settings row {row}"),
            View::Values(key, highlight) => write!(f, "menu {} {highlight}", key.name()),
            View::About => write!(f, "menu about"),
        }
    }
}
