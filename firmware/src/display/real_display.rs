use std::sync::Mutex;

use anyhow::Context;
use anyhow::Result;
use anyhow::anyhow;
use embedded_graphics::Drawable;
use embedded_graphics::draw_target::DrawTarget;
use embedded_graphics::geometry::Point;
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::mono_font::ascii::FONT_6X10;
use embedded_graphics::text::Text;
use esp_idf_hal::delay::FreeRtos;
use esp_idf_hal::gpio::AnyIOPin;
use esp_idf_hal::gpio::PinDriver;
use esp_idf_hal::spi::SpiDeviceDriver;
use esp_idf_hal::spi::SpiDriver;
use esp_idf_hal::spi::SpiDriverConfig;
use esp_idf_hal::spi::config::Config as SpiConfig;
use esp_idf_hal::units::FromValueType;
use mipidsi::interface::SpiInterface;
use mipidsi::models::ILI9341Rgb565;
use mipidsi::options::ColorOrder;
use mipidsi::options::Orientation;
use shaku::Component;

use crate::Color;
use crate::IDisplay;

pub type Spi<'a> = esp_idf_hal::spi::SPI2<'a>;
pub type SclkPin<'a> = esp_idf_hal::gpio::Gpio10<'a>;
pub type MosiPin<'a> = esp_idf_hal::gpio::Gpio11<'a>;
pub type DcPin<'a> = esp_idf_hal::gpio::Gpio12<'a>;
pub type RstPin<'a> = esp_idf_hal::gpio::Gpio13<'a>;
pub type CsPin<'a> = esp_idf_hal::gpio::Gpio14<'a>;

type Display<'a> = mipidsi::Display<
    SpiInterface<'a, SpiDeviceDriver<'a, SpiDriver<'a>>, PinDriver<'a, esp_idf_hal::gpio::Output>>,
    ILI9341Rgb565,
    PinDriver<'a, esp_idf_hal::gpio::Output>,
>;

#[derive(Component)]
#[shaku(interface = IDisplay)]
pub struct RealDisplay {
    #[shaku(default)]
    display: Mutex<Option<Display<'static>>>,
}

impl RealDisplay {
    pub fn build_parameters(
        spi: Spi<'static>,
        sclk: SclkPin<'static>,
        mosi: MosiPin<'static>,
        dc: DcPin<'static>,
        rst: RstPin<'static>,
        cs: CsPin<'static>,
    ) -> RealDisplayParameters {
        let dc = PinDriver::output(dc).unwrap();
        let rst = PinDriver::output(rst).unwrap();

        let config = SpiConfig::new().baudrate(40.MHz().into());
        let driver = SpiDeviceDriver::new_single(
            spi,
            sclk,
            mosi,
            Option::<AnyIOPin<'static>>::None,
            Some(cs),
            &SpiDriverConfig::new(),
            &config,
        )
        .unwrap();

        let buffer = Box::leak(Box::new([0u8; 512]));
        let spi_interface = SpiInterface::new(driver, dc, buffer);
        let display = mipidsi::Builder::new(ILI9341Rgb565, spi_interface)
            .reset_pin(rst)
            .orientation(Orientation::new().flip_horizontal())
            .color_order(ColorOrder::Bgr)
            .init(&mut FreeRtos)
            .unwrap();

        RealDisplayParameters {
            display: Mutex::new(Some(display)),
        }
    }
}

impl IDisplay for RealDisplay {
    fn clear(&self, color: Color) -> Result<()> {
        let mut guard = self.display.lock().unwrap();
        let display = guard.as_mut().context("Display is not initialized")?;

        let color = color.to_rgb565();
        display.clear(color).map_err(|e| anyhow!("{e:?}"))?;

        Ok(())
    }

    fn draw_text(&self, text: &str, x: i32, y: i32, fg: Color, bg: Option<Color>) -> Result<()> {
        let mut guard = self.display.lock().unwrap();
        let display = guard.as_mut().context("Display is not initialized")?;

        let color = fg.to_rgb565();
        let mut style = MonoTextStyle::new(&FONT_6X10, color);
        style.background_color = bg.map(|c| c.to_rgb565());

        Text::new(text, Point::new(x, y), style)
            .draw(display)
            .map_err(|e| anyhow!("{e:?}"))?;

        Ok(())
    }
}
