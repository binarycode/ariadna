#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
#[derive(PartialOrd)]
#[derive(Ord)]
pub struct Instant(u64);

impl Instant {
    pub const fn from_millis(ms: u64) -> Instant {
        Instant(ms)
    }

    pub const fn as_millis(self) -> u64 {
        self.0
    }

    pub fn add_millis(self, ms: u64) -> Instant {
        Instant(self.0.saturating_add(ms))
    }

    pub fn millis_since(self, earlier: Instant) -> u64 {
        self.0.saturating_sub(earlier.0)
    }
}

#[cfg(test)]
mod tests {
    use super::Instant;

    #[test]
    fn millis_since_saturates() {
        assert_eq!(Instant::from_millis(5).millis_since(Instant::from_millis(9)), 0);
        assert_eq!(Instant::from_millis(9).millis_since(Instant::from_millis(5)), 4);
    }

    #[test]
    fn add_millis_saturates() {
        assert_eq!(Instant::from_millis(u64::MAX).add_millis(1).as_millis(), u64::MAX);
    }
}
