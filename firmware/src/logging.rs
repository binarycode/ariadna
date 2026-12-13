//! The logger on USB-Serial-JTAG, with `\r\n` line endings.

use esp_hal::Blocking;
use esp_hal::peripherals::GPIO19;
use esp_hal::peripherals::GPIO20;
use esp_hal::peripherals::USB_DEVICE;
use esp_hal::usb::usb_serial_jtag::UsbSerialJtag;
use esp_hal::usb::usb_serial_jtag::UsbSerialJtagTx;
use static_cell::StaticCell;

static WRITER: StaticCell<CrLf<UsbSerialJtagTx<'static, Blocking>>> = StaticCell::new();

/// Installs the logger on USB-Serial-JTAG (D+ is GPIO20, D- is GPIO19 on the
/// ESP32-S3).
///
/// `esp-log` ends each line with `\n` only. The Wokwi terminal in VS Code then
/// shows the lines as a staircase, so the writer sends `\r\n` instead.
pub fn init(usb_device: USB_DEVICE<'static>, dp: GPIO20<'static>, dm: GPIO19<'static>) {
    let usb = UsbSerialJtag::new(usb_device, dp, dm, Default::default()).expect("USB-Serial-JTAG configuration");
    let (_, tx) = usb.split();
    esp_log::init(WRITER.init(CrLf(tx)));
}

struct CrLf<W>(W);

impl<W: embedded_io::ErrorType> embedded_io::ErrorType for CrLf<W> {
    type Error = W::Error;
}

impl<W: embedded_io::Write> embedded_io::Write for CrLf<W> {
    fn write(&mut self, buf: &[u8]) -> Result<usize, Self::Error> {
        let mut result = Ok(());
        ariadna_core::crlf::write_crlf(buf, |piece| {
            if result.is_ok() {
                result = self.0.write_all(piece);
            }
        });
        result.map(|()| buf.len())
    }

    fn flush(&mut self) -> Result<(), Self::Error> {
        self.0.flush()
    }
}
