const METRES_PER_FOOT: f32 = 0.3048;
const METRES_PER_MILE: f32 = 1609.344;

pub fn feet(metres: f32) -> f32 {
    metres / METRES_PER_FOOT
}

pub fn miles_per_hour(speed_mps: f32) -> f32 {
    speed_mps * 3600.0 / METRES_PER_MILE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feet_and_miles_per_hour() {
        assert!((feet(69.4) - 227.69).abs() < 0.01);
        assert!((feet(0.3048) - 1.0).abs() < 1e-4);
        assert!((miles_per_hour(1.80621) - 4.0404).abs() < 0.001);
        assert!((miles_per_hour(0.44704) - 1.0).abs() < 1e-4);
    }
}
