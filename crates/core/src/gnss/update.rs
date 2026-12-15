#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub struct Date {
    year: u16,
    month: u8,
    day: u8,
}

impl Date {
    pub fn new(year: u16, month: u8, day: u8) -> Option<Date> {
        if (1..=12).contains(&month) && (1..=31).contains(&day) {
            Some(Date { year, month, day })
        } else {
            None
        }
    }

    pub fn year(&self) -> u16 {
        self.year
    }

    pub fn month(&self) -> u8 {
        self.month
    }

    pub fn day(&self) -> u8 {
        self.day
    }
}

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub struct TimeOfDay {
    hours: u8,
    minutes: u8,
    seconds: u8,
}

impl TimeOfDay {
    /// Seconds up to 60 are accepted for a leap second.
    pub fn new(hours: u8, minutes: u8, seconds: u8) -> Option<TimeOfDay> {
        if hours < 24 && minutes < 60 && seconds <= 60 {
            Some(TimeOfDay {
                hours,
                minutes,
                seconds,
            })
        } else {
            None
        }
    }

    pub fn hours(&self) -> u8 {
        self.hours
    }

    pub fn minutes(&self) -> u8 {
        self.minutes
    }

    pub fn seconds(&self) -> u8 {
        self.seconds
    }
}

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub enum Fix {
    NoFix,
    TwoD,
    ThreeD,
}

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub struct Position {
    pub latitude: f64,
    pub longitude: f64,
}

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub struct GnssUpdate {
    pub date: Option<Date>,
    pub time: Option<TimeOfDay>,
    pub fix: Fix,
    pub position: Option<Position>,
    pub altitude_m: Option<f32>,
    pub speed_mps: Option<f32>,
    pub course_deg: Option<f32>,
    pub accuracy_m: Option<f32>,
    pub satellites_used: Option<u8>,
    pub satellites_in_view: Option<u8>,
}

impl GnssUpdate {
    pub const EMPTY: GnssUpdate = GnssUpdate {
        date: None,
        time: None,
        fix: Fix::NoFix,
        position: None,
        altitude_m: None,
        speed_mps: None,
        course_deg: None,
        accuracy_m: None,
        satellites_used: None,
        satellites_in_view: None,
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_of_day_checks_ranges() {
        assert!(TimeOfDay::new(23, 59, 59).is_some());
        assert!(TimeOfDay::new(24, 0, 0).is_none());
        assert!(TimeOfDay::new(0, 60, 0).is_none());
        assert!(TimeOfDay::new(0, 0, 61).is_none());
    }

    #[test]
    fn time_of_day_accepts_a_leap_second() {
        assert_eq!(TimeOfDay::new(23, 59, 60).map(|time| time.seconds()), Some(60));
    }

    #[test]
    fn date_checks_ranges() {
        assert!(Date::new(2025, 11, 12).is_some());
        assert!(Date::new(2025, 13, 1).is_none());
        assert!(Date::new(2025, 0, 1).is_none());
        assert!(Date::new(2025, 1, 32).is_none());
    }
}
