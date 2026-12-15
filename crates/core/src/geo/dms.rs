#[derive(Clone)]
#[derive(Copy)]
#[derive(Debug)]
#[derive(PartialEq)]
pub struct Dms {
    pub degrees: u8,
    pub minutes: u8,
    /// Tenths of a second, 0..=599.
    pub tenths: u16,
}

/// Splits an absolute angle (0..=180 degrees) into degrees, minutes and tenths
/// of a second.
pub fn dms(degrees: f64) -> Option<Dms> {
    if !(0.0..=180.0).contains(&degrees) {
        return None;
    }
    let total = libm::round(degrees * 36_000.0) as u32;
    Some(Dms {
        degrees: (total / 36_000) as u8,
        minutes: (total / 600 % 60) as u8,
        tenths: (total % 600) as u16,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(degrees: u8, minutes: u8, tenths: u16) -> Option<Dms> {
        Some(Dms {
            degrees,
            minutes,
            tenths,
        })
    }

    #[test]
    fn dms_rounds_to_a_tenth_of_a_second() {
        assert_eq!(dms(31.959057), d(31, 57, 326));
        assert_eq!(dms(34.799873), d(34, 47, 595));
        assert_eq!(dms(0.0), d(0, 0, 0));
    }

    #[test]
    fn dms_carries_into_minutes_and_degrees() {
        assert_eq!(dms(31.99999), d(32, 0, 0));
        assert_eq!(dms(179.9999999), d(180, 0, 0));
    }

    #[test]
    fn dms_rejects_what_it_cannot_show() {
        for value in [f64::NAN, f64::INFINITY, -1.0, 180.001] {
            assert_eq!(dms(value), None, "{value}");
        }
    }
}
