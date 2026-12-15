use crate::Error;
use crate::gnss::TimeOfDay;

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
pub enum CoordinateFormat {
    Decimal,
    Dms,
    Utm,
}

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
pub enum Units {
    Metric,
    Imperial,
}

/// Minutes east of UTC, -720 to 840 in steps of 15.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
pub struct TimeOffset(i16);

impl TimeOffset {
    const MAX: i16 = 840;
    const MIN: i16 = -720;
    const STEP: i16 = 15;
    pub const UTC: TimeOffset = TimeOffset(0);

    pub fn from_minutes(minutes: i16) -> Option<TimeOffset> {
        if (Self::MIN..=Self::MAX).contains(&minutes) && minutes % Self::STEP == 0 {
            Some(TimeOffset(minutes))
        } else {
            None
        }
    }

    pub fn minutes(self) -> i16 {
        self.0
    }

    /// Adds the offset to hours and minutes and wraps at midnight. The seconds
    /// stay, a leap second too.
    pub fn apply(self, time: TimeOfDay) -> TimeOfDay {
        let day = 24 * 60;
        let total = i32::from(time.hours()) * 60 + i32::from(time.minutes()) + i32::from(self.0);
        let total = total.rem_euclid(day);
        let hours = (total / 60) as u8;
        let minutes = (total % 60) as u8;
        TimeOfDay::new(hours, minutes, time.seconds()).unwrap_or(time)
    }
}

/// Backlight level, 1 to 16.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
pub struct Brightness(u8);

impl Brightness {
    pub const MAX: Brightness = Brightness(16);

    pub fn from_level(level: u8) -> Option<Brightness> {
        if (1..=16).contains(&level) {
            Some(Brightness(level))
        } else {
            None
        }
    }

    pub fn level(self) -> u8 {
        self.0
    }
}

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
pub enum ScreenTimeout {
    Never,
    Seconds30,
    Minutes1,
    Minutes2,
    Minutes5,
    Minutes10,
}

impl ScreenTimeout {
    const ALL: [ScreenTimeout; 6] = [
        ScreenTimeout::Never,
        ScreenTimeout::Seconds30,
        ScreenTimeout::Minutes1,
        ScreenTimeout::Minutes2,
        ScreenTimeout::Minutes5,
        ScreenTimeout::Minutes10,
    ];

    pub fn millis(self) -> Option<u64> {
        match self.seconds() {
            0 => None,
            seconds => Some(u64::from(seconds) * 1000),
        }
    }

    pub fn seconds(self) -> u16 {
        match self {
            ScreenTimeout::Never => 0,
            ScreenTimeout::Seconds30 => 30,
            ScreenTimeout::Minutes1 => 60,
            ScreenTimeout::Minutes2 => 120,
            ScreenTimeout::Minutes5 => 300,
            ScreenTimeout::Minutes10 => 600,
        }
    }

    pub fn from_seconds(seconds: u16) -> Option<ScreenTimeout> {
        Self::ALL.into_iter().find(|timeout| timeout.seconds() == seconds)
    }
}

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
pub enum ValueKind {
    U8,
    I16,
    U16,
}

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
pub enum StoredValue {
    U8(u8),
    I16(i16),
    U16(u16),
}

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
pub enum SettingKey {
    Coordinates,
    Units,
    TimeOffset,
    Brightness,
    ScreenTimeout,
}

impl SettingKey {
    pub const ALL: [SettingKey; 5] = [
        SettingKey::Coordinates,
        SettingKey::Units,
        SettingKey::TimeOffset,
        SettingKey::Brightness,
        SettingKey::ScreenTimeout,
    ];

    pub fn id(self) -> u8 {
        match self {
            SettingKey::Coordinates => 1,
            SettingKey::Units => 2,
            SettingKey::TimeOffset => 3,
            SettingKey::Brightness => 4,
            SettingKey::ScreenTimeout => 5,
        }
    }

    pub fn from_id(id: u8) -> Option<SettingKey> {
        Self::ALL.into_iter().find(|key| key.id() == id)
    }

    pub fn kind(self) -> ValueKind {
        match self {
            SettingKey::Coordinates | SettingKey::Units | SettingKey::Brightness => ValueKind::U8,
            SettingKey::TimeOffset => ValueKind::I16,
            SettingKey::ScreenTimeout => ValueKind::U16,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            SettingKey::Coordinates => "coordinates",
            SettingKey::Units => "units",
            SettingKey::TimeOffset => "time offset",
            SettingKey::Brightness => "brightness",
            SettingKey::ScreenTimeout => "screen timeout",
        }
    }
}

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub struct Settings {
    pub coordinates: CoordinateFormat,
    pub units: Units,
    pub time_offset: TimeOffset,
    pub brightness: Brightness,
    pub screen_timeout: ScreenTimeout,
}

impl Settings {
    pub const DEFAULT: Settings = Settings {
        coordinates: CoordinateFormat::Decimal,
        units: Units::Metric,
        time_offset: TimeOffset::UTC,
        brightness: Brightness::MAX,
        screen_timeout: ScreenTimeout::Minutes2,
    };

    pub fn stored(&self, key: SettingKey) -> StoredValue {
        match key {
            SettingKey::Coordinates => StoredValue::U8(match self.coordinates {
                CoordinateFormat::Decimal => 0,
                CoordinateFormat::Dms => 1,
                CoordinateFormat::Utm => 2,
            }),
            SettingKey::Units => StoredValue::U8(match self.units {
                Units::Metric => 0,
                Units::Imperial => 1,
            }),
            SettingKey::TimeOffset => StoredValue::I16(self.time_offset.minutes()),
            SettingKey::Brightness => StoredValue::U8(self.brightness.level()),
            SettingKey::ScreenTimeout => StoredValue::U16(self.screen_timeout.seconds()),
        }
    }

    /// A wrong kind or value is an error and leaves `self` unchanged.
    pub fn set_stored(&mut self, key: SettingKey, value: StoredValue) -> Result<(), Error> {
        let invalid = Error::InvalidSetting { key: key.id() };
        match (key, value) {
            (SettingKey::Coordinates, StoredValue::U8(0)) => self.coordinates = CoordinateFormat::Decimal,
            (SettingKey::Coordinates, StoredValue::U8(1)) => self.coordinates = CoordinateFormat::Dms,
            (SettingKey::Coordinates, StoredValue::U8(2)) => self.coordinates = CoordinateFormat::Utm,
            (SettingKey::Units, StoredValue::U8(0)) => self.units = Units::Metric,
            (SettingKey::Units, StoredValue::U8(1)) => self.units = Units::Imperial,
            (SettingKey::TimeOffset, StoredValue::I16(minutes)) => {
                self.time_offset = TimeOffset::from_minutes(minutes).ok_or(invalid)?;
            }
            (SettingKey::Brightness, StoredValue::U8(level)) => {
                self.brightness = Brightness::from_level(level).ok_or(invalid)?;
            }
            (SettingKey::ScreenTimeout, StoredValue::U16(seconds)) => {
                self.screen_timeout = ScreenTimeout::from_seconds(seconds).ok_or(invalid)?;
            }
            _ => return Err(invalid),
        }
        Ok(())
    }

    pub fn choice_count(key: SettingKey) -> usize {
        match key {
            SettingKey::Coordinates => 3,
            SettingKey::Units => 2,
            SettingKey::TimeOffset => 105,
            SettingKey::Brightness => 16,
            SettingKey::ScreenTimeout => ScreenTimeout::ALL.len(),
        }
    }

    /// The index of the current value among the choices of `key`.
    pub fn choice(&self, key: SettingKey) -> usize {
        match self.stored(key) {
            StoredValue::U8(value) if key == SettingKey::Brightness => usize::from(value) - 1,
            StoredValue::U8(value) => usize::from(value),
            StoredValue::I16(minutes) => ((minutes - TimeOffset::MIN) / TimeOffset::STEP) as usize,
            StoredValue::U16(seconds) => ScreenTimeout::ALL
                .iter()
                .position(|timeout| timeout.seconds() == seconds)
                .unwrap_or(0),
        }
    }

    /// The settings with choice `index` of `key`, or `None` past the last
    /// choice.
    pub fn with_choice(&self, key: SettingKey, index: usize) -> Option<Settings> {
        if index >= Self::choice_count(key) {
            return None;
        }
        let value = match key {
            SettingKey::Coordinates | SettingKey::Units => StoredValue::U8(index as u8),
            SettingKey::TimeOffset => StoredValue::I16(TimeOffset::MIN + index as i16 * TimeOffset::STEP),
            SettingKey::Brightness => StoredValue::U8(index as u8 + 1),
            SettingKey::ScreenTimeout => StoredValue::U16(ScreenTimeout::ALL[index].seconds()),
        };
        let mut settings = *self;
        settings.set_stored(key, value).ok()?;
        Some(settings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_follow_the_design() {
        let d = Settings::DEFAULT;
        assert_eq!(d.coordinates, CoordinateFormat::Decimal);
        assert_eq!(d.units, Units::Metric);
        assert_eq!(d.time_offset.minutes(), 0);
        assert_eq!(d.brightness.level(), 16);
        assert_eq!(d.screen_timeout, ScreenTimeout::Minutes2);
    }

    #[test]
    fn keys_have_fixed_ids_and_kinds() {
        let ids: Vec<u8> = SettingKey::ALL.iter().map(|key| key.id()).collect();
        assert_eq!(ids, [1, 2, 3, 4, 5]);
        assert_eq!(SettingKey::from_id(3), Some(SettingKey::TimeOffset));
        assert_eq!(SettingKey::from_id(6), None);
        assert_eq!(SettingKey::from_id(0), None);
        let kinds = SettingKey::ALL.map(SettingKey::kind);
        assert_eq!(kinds, [
            ValueKind::U8,
            ValueKind::U8,
            ValueKind::I16,
            ValueKind::U8,
            ValueKind::U16
        ]);
    }

    #[test]
    fn key_names_are_the_log_names() {
        let names = SettingKey::ALL.map(SettingKey::name);
        assert_eq!(names, [
            "coordinates",
            "units",
            "time offset",
            "brightness",
            "screen timeout"
        ]);
    }

    #[test]
    fn stored_forms_match_the_design() {
        let s = Settings {
            coordinates: CoordinateFormat::Dms,
            units: Units::Imperial,
            time_offset: TimeOffset::from_minutes(-330).unwrap(),
            brightness: Brightness::from_level(12).unwrap(),
            screen_timeout: ScreenTimeout::Never,
        };
        assert_eq!(s.stored(SettingKey::Coordinates), StoredValue::U8(1));
        assert_eq!(s.stored(SettingKey::Units), StoredValue::U8(1));
        assert_eq!(s.stored(SettingKey::TimeOffset), StoredValue::I16(-330));
        assert_eq!(s.stored(SettingKey::Brightness), StoredValue::U8(12));
        assert_eq!(s.stored(SettingKey::ScreenTimeout), StoredValue::U16(0));
        assert_eq!(
            Settings::DEFAULT.stored(SettingKey::ScreenTimeout),
            StoredValue::U16(120)
        );
    }

    #[test]
    fn every_choice_round_trips_through_its_stored_form() {
        for key in SettingKey::ALL {
            for index in 0..Settings::choice_count(key) {
                let chosen = Settings::DEFAULT.with_choice(key, index).unwrap();
                assert_eq!(chosen.choice(key), index);
                let mut restored = Settings::DEFAULT;
                restored.set_stored(key, chosen.stored(key)).unwrap();
                assert_eq!(restored, chosen);
            }
        }
    }

    #[test]
    fn invalid_stored_values_are_rejected_and_change_nothing() {
        let cases = [
            (SettingKey::Coordinates, StoredValue::U8(3)),
            (SettingKey::Units, StoredValue::U8(2)),
            (SettingKey::TimeOffset, StoredValue::I16(10)),
            (SettingKey::TimeOffset, StoredValue::I16(-735)),
            (SettingKey::TimeOffset, StoredValue::I16(855)),
            (SettingKey::Brightness, StoredValue::U8(0)),
            (SettingKey::Brightness, StoredValue::U8(17)),
            (SettingKey::ScreenTimeout, StoredValue::U16(45)),
            (SettingKey::Coordinates, StoredValue::I16(1)),
        ];
        for (key, value) in cases {
            let mut settings = Settings::DEFAULT;
            assert_eq!(
                settings.set_stored(key, value),
                Err(Error::InvalidSetting { key: key.id() })
            );
            assert_eq!(settings, Settings::DEFAULT);
        }
    }

    #[test]
    fn choices_follow_the_design() {
        let counts = SettingKey::ALL.map(Settings::choice_count);
        assert_eq!(counts, [3, 2, 105, 16, 6]);
        let d = Settings::DEFAULT;
        assert_eq!(d.choice(SettingKey::TimeOffset), 48);
        assert_eq!(
            d.with_choice(SettingKey::TimeOffset, 0).unwrap().time_offset.minutes(),
            -720
        );
        assert_eq!(
            d.with_choice(SettingKey::TimeOffset, 104)
                .unwrap()
                .time_offset
                .minutes(),
            840
        );
        assert_eq!(
            d.with_choice(SettingKey::TimeOffset, 56).unwrap().time_offset.minutes(),
            120
        );
        assert_eq!(d.with_choice(SettingKey::TimeOffset, 105), None);
        assert_eq!(d.choice(SettingKey::ScreenTimeout), 3);
        assert_eq!(
            d.with_choice(SettingKey::Brightness, 11).unwrap().brightness.level(),
            12
        );
        assert_eq!(d.with_choice(SettingKey::Units, 2), None);
    }

    #[test]
    fn screen_timeout_durations() {
        assert_eq!(ScreenTimeout::Never.millis(), None);
        assert_eq!(ScreenTimeout::Seconds30.millis(), Some(30_000));
        assert_eq!(ScreenTimeout::Minutes10.millis(), Some(600_000));
        assert_eq!(ScreenTimeout::from_seconds(300), Some(ScreenTimeout::Minutes5));
        assert_eq!(ScreenTimeout::from_seconds(45), None);
    }

    #[test]
    fn time_offset_wraps_at_midnight() {
        let at = |h, m, s, offset: i16| {
            let time = TimeOfDay::new(h, m, s).unwrap();
            let shifted = TimeOffset::from_minutes(offset).unwrap().apply(time);
            (shifted.hours(), shifted.minutes(), shifted.seconds())
        };
        assert_eq!(at(23, 30, 15, 60), (0, 30, 15));
        assert_eq!(at(0, 10, 0, -330), (18, 40, 0));
        assert_eq!(at(23, 59, 59, 840), (13, 59, 59));
        assert_eq!(at(0, 0, 0, -720), (12, 0, 0));
        assert_eq!(at(12, 0, 60, 0), (12, 0, 60));
    }
}
