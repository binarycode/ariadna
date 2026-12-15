use ariadna_chip_sy6970::Charger;
use ariadna_core::battery::BatteryReading;
use ariadna_core::battery::ChargeState;

/// A charger after the set-up of the firmware: the ADC runs.
fn charger(vbat_mv: u32, usb: bool) -> Charger {
    let mut charger = Charger::new();
    charger.set_controls(vbat_mv, usb);
    assert!(charger.connect(false));
    for byte in [0x02, charger.register(0x02) | 0xC0] {
        assert!(charger.write(byte));
    }
    charger
}

fn reading(charger: &Charger) -> BatteryReading {
    BatteryReading::from_registers(charger.register(0x0B), charger.register(0x0E), charger.register(0x11))
}

#[test]
fn default_controls_read_back_as_3904_mv() {
    assert_eq!(reading(&charger(3900, false)), BatteryReading {
        vbat_mv: Some(3904),
        usb: false,
        charge: ChargeState::NotCharging,
    });
}

#[test]
fn usb_reads_back_as_charging() {
    let fast = reading(&charger(3900, true));
    assert!(fast.usb);
    assert_eq!(fast.charge, ChargeState::FastCharge);
    let done = reading(&charger(4400, true));
    assert!(done.usb);
    assert_eq!(done.charge, ChargeState::Done);
}

#[test]
fn every_slider_step_reads_back_within_10_mv() {
    for vbat_mv in (3000..=4400u32).step_by(20) {
        let read = reading(&charger(vbat_mv, false)).vbat_mv.expect("a reading");
        assert!(u32::from(read).abs_diff(vbat_mv) <= 10, "{vbat_mv} read as {read}");
    }
}
