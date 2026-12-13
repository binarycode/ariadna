/// Tracks the backlight pin. The pin low for 3 ms or more means dimmed.
#[derive(Debug)]
pub struct BacklightTimer {
    high: bool,
    low_since_ns: u64,
}

impl BacklightTimer {
    pub const OFF_AFTER_NS: u64 = 3_000_000;

    /// The pin is low at time 0.
    pub fn new() -> Self {
        Self {
            high: false,
            low_since_ns: 0,
        }
    }

    pub fn edge(&mut self, high: bool, now_ns: u64) {
        if self.high && !high {
            self.low_since_ns = now_ns;
        }
        self.high = high;
    }

    pub fn dimmed(&self, now_ns: u64) -> bool {
        !self.high && now_ns.saturating_sub(self.low_since_ns) >= Self::OFF_AFTER_NS
    }
}

impl Default for BacklightTimer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_dimmed_after_3_ms() {
        let timer = BacklightTimer::new();
        assert!(!timer.dimmed(2_999_999));
        assert!(timer.dimmed(3_000_000));
    }

    #[test]
    fn short_low_pulse_does_not_dim() {
        let mut timer = BacklightTimer::new();
        timer.edge(true, 0);
        timer.edge(false, 1_000_000);
        timer.edge(true, 1_002_000);
        assert!(!timer.dimmed(10_000_000));
    }

    #[test]
    fn low_for_3_ms_dims() {
        let mut timer = BacklightTimer::new();
        timer.edge(true, 0);
        timer.edge(false, 1_000_000);
        assert!(!timer.dimmed(3_999_999));
        assert!(timer.dimmed(4_000_000));
    }
}
