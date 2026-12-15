//! Battery level from the SY6970 registers: decoding, a voltage table and
//! smoothing.

/// The charge state in REG0B bits 4:3.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
pub enum ChargeState {
    NotCharging,
    PreCharge,
    FastCharge,
    Done,
}

impl ChargeState {
    /// The name used in the log.
    pub fn name(self) -> &'static str {
        match self {
            ChargeState::NotCharging => "not charging",
            ChargeState::PreCharge => "pre-charge",
            ChargeState::FastCharge => "fast charge",
            ChargeState::Done => "charge done",
        }
    }
}

/// One reading of the charger chip.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
pub struct BatteryReading {
    /// Battery voltage in mV, `None` when the ADC has no reading.
    pub vbat_mv: Option<u16>,
    /// USB power is present.
    pub usb: bool,
    pub charge: ChargeState,
}

impl BatteryReading {
    /// Decodes REG0B, REG0E and REG11.
    pub fn from_registers(reg0b: u8, reg0e: u8, reg11: u8) -> BatteryReading {
        let raw = reg0e & 0x7F;
        let vbat_mv = if raw == 0 {
            None
        } else {
            Some(2304 + 20 * u16::from(raw))
        };
        // REG0B bits 7:5: 0 no input, 7 the OTG boost (from the battery),
        // any other value an input on VBUS.
        let vbus_status = reg0b >> 5;
        let usb = vbus_status != 7 && (vbus_status != 0 || reg11 & 0x80 != 0);
        let charge = match (reg0b >> 3) & 0b11 {
            0 => ChargeState::NotCharging,
            1 => ChargeState::PreCharge,
            2 => ChargeState::FastCharge,
            _ => ChargeState::Done,
        };
        BatteryReading { vbat_mv, usb, charge }
    }
}

/// Open-circuit voltage in mV of a typical Li+ cell at 0 %, 10 %, ..., 100 %.
///
/// From Analog Devices Application Note 4189, Table 1, as Zephyr uses it for
/// `BATTERY_OCV_CURVE_LITHIUM_ION_POLYMER_DEFAULT`
/// (`include/zephyr/dt-bindings/battery/battery.h`, Apache-2.0), rounded to
/// whole mV. The table is at rest; the device reads under load, so it shows a
/// little low.
pub const OCV_MV: [u16; 11] = [3306, 3687, 3741, 3775, 3793, 3821, 3884, 3945, 4008, 4086, 4177];

/// Percentage for a cell voltage: straight lines between the table points,
/// rounded down, clamped to 0..=100.
pub fn percent(mv: u16) -> u8 {
    if mv <= OCV_MV[0] {
        return 0;
    }
    if mv >= OCV_MV[10] {
        return 100;
    }
    for (i, pair) in OCV_MV.windows(2).enumerate() {
        let (low, high) = (pair[0], pair[1]);
        if mv < high {
            let step = u32::from(mv - low) * 10 / u32::from(high - low);
            return (i as u32 * 10 + step) as u8;
        }
    }
    100
}

/// What the status bar and About show.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
pub enum BatteryState {
    /// No reading yet.
    Unknown,
    /// The charger does not answer.
    Fault,
    /// USB power is present.
    Usb { charge: ChargeState },
    /// On battery. `millivolts` is the last reading.
    Battery { percent: u8, millivolts: u16 },
}

/// Smooths the readings so that noise does not move the level up and down.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
pub struct Gauge {
    /// `(smoothed, shown)` in mV, `None` before the first reading.
    levels: Option<(i32, i32)>,
}

impl Gauge {
    pub const fn new() -> Gauge {
        Gauge { levels: None }
    }

    /// Takes a reading. `None` means the state stays as it is.
    pub fn reading(&mut self, reading: BatteryReading) -> Option<BatteryState> {
        if reading.usb {
            self.reset();
            return Some(BatteryState::Usb { charge: reading.charge });
        }
        let millivolts = reading.vbat_mv?;
        let x = i32::from(millivolts);
        let (smoothed, shown) = match self.levels {
            None => (x, x),
            Some((smoothed, shown)) => {
                let smoothed = smoothed + (x - smoothed) / 4;
                let shown = if smoothed < shown || smoothed > shown + 40 {
                    smoothed
                } else {
                    shown
                };
                (smoothed, shown)
            }
        };
        self.levels = Some((smoothed, shown));
        // `shown` is a smoothed `u16` value, so it stays in range.
        Some(BatteryState::Battery {
            percent: percent(shown as u16),
            millivolts,
        })
    }

    /// The next reading shows at once.
    pub fn reset(&mut self) {
        self.levels = None;
    }
}

impl Default for Gauge {
    fn default() -> Gauge {
        Gauge::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on_battery(mv: u16) -> BatteryReading {
        BatteryReading {
            vbat_mv: Some(mv),
            usb: false,
            charge: ChargeState::NotCharging,
        }
    }

    fn percent_of(state: Option<BatteryState>) -> u8 {
        match state {
            Some(BatteryState::Battery { percent, .. }) => percent,
            other => panic!("not a battery state: {other:?}"),
        }
    }

    #[test]
    fn registers_decode_as_the_sy6970_table() {
        let reading = BatteryReading::from_registers(0b0000_0000, 80, 0);
        assert_eq!(reading, BatteryReading {
            vbat_mv: Some(3904),
            usb: false,
            charge: ChargeState::NotCharging
        });
        let charging = BatteryReading::from_registers(0b0011_0100, 0x80 | 95, 0x80 | 24);
        assert_eq!(charging, BatteryReading {
            vbat_mv: Some(4204),
            usb: true,
            charge: ChargeState::FastCharge
        });
        assert_eq!(BatteryReading::from_registers(0, 0, 0).vbat_mv, None);
        assert_eq!(BatteryReading::from_registers(0, 0xFF, 0).vbat_mv, Some(4844));
        assert!(BatteryReading::from_registers(0, 80, 0x80).usb);
        assert_eq!(
            BatteryReading::from_registers(0b0011_1000, 80, 0).charge,
            ChargeState::Done
        );
        assert_eq!(
            BatteryReading::from_registers(0b0010_1000, 80, 0).charge,
            ChargeState::PreCharge
        );
    }

    #[test]
    fn boost_output_is_not_usb_power() {
        // VBUS status 7 is the OTG boost, which runs from the battery; the
        // boost also drives VBUS, so REG11 bit 7 may be set.
        let boost = BatteryReading::from_registers(0b1110_0000, 80, 0x80 | 24);
        assert!(!boost.usb);
        assert_eq!(boost.vbat_mv, Some(3904));
        assert!(BatteryReading::from_registers(0b1100_0000, 80, 0).usb);
    }

    #[test]
    fn percent_follows_the_table() {
        assert_eq!(percent(3306), 0);
        assert_eq!(percent(3500), 5);
        assert_eq!(percent(3740), 19);
        assert_eq!(percent(3741), 20);
        assert_eq!(percent(3800), 42);
        assert_eq!(percent(3904), 63);
        assert_eq!(percent(4100), 91);
        assert_eq!(percent(4177), 100);
    }

    #[test]
    fn percent_clamps_outside_the_table() {
        for mv in [0, 2304, 3305] {
            assert_eq!(percent(mv), 0);
        }
        for mv in [4178, 4844, u16::MAX] {
            assert_eq!(percent(mv), 100);
        }
    }

    #[test]
    fn first_reading_shows_at_once() {
        let state = Gauge::new().reading(on_battery(3904));
        assert_eq!(
            state,
            Some(BatteryState::Battery {
                percent: 63,
                millivolts: 3904
            })
        );
    }

    #[test]
    fn noise_does_not_move_the_level_up_and_down() {
        let mut gauge = Gauge::new();
        let levels: Vec<u8> = (0..40)
            .map(|i| percent_of(gauge.reading(on_battery(if i % 2 == 0 { 3820 } else { 3780 }))))
            .collect();
        assert!(levels.windows(2).all(|pair| pair[1] <= pair[0]));
        assert!(levels[20..].iter().all(|level| *level == levels[39]));
        assert_eq!(levels[39], 41);

        let uneven = [
            3800, 3815, 3782, 3791, 3820, 3780, 3806, 3799, 3811, 3785, 3790, 3818, 3783, 3797, 3809, 3780, 3802, 3820,
            3787, 3795, 3813, 3781, 3804, 3819, 3786, 3792, 3808, 3784, 3817, 3796, 3801, 3780, 3814, 3789, 3820, 3794,
            3807, 3783, 3810, 3798,
        ];
        let mut gauge = Gauge::new();
        let levels: Vec<u8> = uneven
            .iter()
            .map(|mv| percent_of(gauge.reading(on_battery(*mv))))
            .collect();
        assert_eq!(levels.len(), 40);
        assert!(levels.windows(2).all(|pair| pair[1] <= pair[0]));
    }

    #[test]
    fn a_real_rise_shows() {
        let mut gauge = Gauge::new();
        let mut last = 0;
        for mv in [3800; 10].into_iter().chain([3900; 10]) {
            last = percent_of(gauge.reading(on_battery(mv)));
        }
        assert!((58..=63).contains(&last), "{last}");
    }

    #[test]
    fn usb_restarts_the_smoothing() {
        let mut gauge = Gauge::new();
        for _ in 0..3 {
            gauge.reading(on_battery(3800));
        }
        let usb = BatteryReading {
            vbat_mv: Some(4100),
            usb: true,
            charge: ChargeState::FastCharge,
        };
        assert_eq!(
            gauge.reading(usb),
            Some(BatteryState::Usb {
                charge: ChargeState::FastCharge
            })
        );
        assert_eq!(
            gauge.reading(on_battery(4100)),
            Some(BatteryState::Battery {
                percent: 91,
                millivolts: 4100
            })
        );
    }

    #[test]
    fn reset_restarts_the_smoothing() {
        let mut gauge = Gauge::new();
        for _ in 0..3 {
            gauge.reading(on_battery(3800));
        }
        gauge.reset();
        assert_eq!(
            gauge.reading(on_battery(4100)),
            Some(BatteryState::Battery {
                percent: 91,
                millivolts: 4100
            })
        );
    }

    #[test]
    fn no_reading_keeps_the_state() {
        let empty = BatteryReading {
            vbat_mv: None,
            usb: false,
            charge: ChargeState::NotCharging,
        };
        let mut gauge = Gauge::new();
        assert_eq!(gauge.reading(empty), None);
        gauge.reading(on_battery(3800));
        assert_eq!(gauge.reading(empty), None);
        let mut plain = Gauge::new();
        plain.reading(on_battery(3800));
        assert_eq!(gauge.reading(on_battery(3900)), plain.reading(on_battery(3900)));
    }

    #[test]
    fn charge_names_are_the_log_names() {
        assert_eq!(ChargeState::NotCharging.name(), "not charging");
        assert_eq!(ChargeState::PreCharge.name(), "pre-charge");
        assert_eq!(ChargeState::FastCharge.name(), "fast charge");
        assert_eq!(ChargeState::Done.name(), "charge done");
    }
}
