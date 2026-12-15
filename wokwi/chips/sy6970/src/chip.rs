//! Wokwi glue: connects the I2C device and the attributes to the charger
//! model.

use std::cell::RefCell;
use std::ffi::c_void;

use ariadna_wokwi_api as api;

use crate::ADDRESS;
use crate::Charger;

thread_local! {
    static CHIP: RefCell<Option<Chip>> = const { RefCell::new(None) };
}

struct Chip {
    charger: Charger,
    vbat: api::AttrId,
    usb: api::AttrId,
}

fn with_chip<R>(f: impl FnOnce(&mut Chip) -> R) -> Option<R> {
    CHIP.with_borrow_mut(|chip| chip.as_mut().map(f))
}

#[unsafe(export_name = "chipInit")]
pub extern "C" fn chip_init() {
    // The pins are declared for the diagram. The I2C device drives them.
    api::pin_init("VCC", api::INPUT);
    api::pin_init("GND", api::INPUT);
    let sda = api::pin_init("SDA", api::INPUT_PULLUP);
    let scl = api::pin_init("SCL", api::INPUT_PULLUP);
    let vbat = api::attr_init("vbat", 3900.0);
    let usb = api::attr_init("usb", 0.0);
    CHIP.set(Some(Chip {
        charger: Charger::new(),
        vbat,
        usb,
    }));
    api::i2c_init(ADDRESS, scl, sda, api::I2cCallbacks {
        connect: on_connect,
        read: on_read,
        write: on_write,
        disconnect: on_disconnect,
    });
}

extern "C" fn on_connect(_user_data: *mut c_void, _address: u32, read: bool) -> bool {
    with_chip(|chip| {
        let vbat = api::attr_read(chip.vbat);
        let usb = api::attr_read(chip.usb) != 0;
        chip.charger.set_controls(vbat, usb);
        chip.charger.connect(read)
    })
    .unwrap_or(false)
}

extern "C" fn on_read(_user_data: *mut c_void) -> u8 {
    with_chip(|chip| chip.charger.read()).unwrap_or(0)
}

extern "C" fn on_write(_user_data: *mut c_void, data: u8) -> bool {
    with_chip(|chip| chip.charger.write(data)).unwrap_or(false)
}

extern "C" fn on_disconnect(_user_data: *mut c_void) {}
