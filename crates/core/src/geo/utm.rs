use libm::asinh;
use libm::atan2;
use libm::atanh;
use libm::cos;
use libm::cosh;
use libm::floor;
use libm::round;
use libm::sin;
use libm::sinh;
use libm::sqrt;

const A: f64 = 6_378_137.0;
const F: f64 = 1.0 / 298.257_223_563;
const K0: f64 = 0.9996;
const FALSE_EASTING: f64 = 500_000.0;
const FALSE_NORTHING: f64 = 10_000_000.0;
const BANDS: &[u8; 20] = b"CDEFGHJKLMNPQRSTUVWX";

#[derive(Clone)]
#[derive(Copy)]
#[derive(Debug)]
#[derive(PartialEq)]
pub struct Utm {
    pub zone: u8,
    pub band: char,
    pub easting_m: u32,
    pub northing_m: u32,
}

/// WGS84 to UTM in whole metres, or `None` outside 80 S to 84 N.
pub fn utm(latitude: f64, longitude: f64) -> Option<Utm> {
    if !(-80.0..84.0).contains(&latitude) || !(-180.0..=180.0).contains(&longitude) {
        return None;
    }
    let longitude = if longitude == 180.0 { -180.0 } else { longitude };
    let band_index = (floor((latitude + 80.0) / 8.0) as usize).min(BANDS.len() - 1);
    let band = BANDS[band_index];
    let mut zone = (floor((longitude + 180.0) / 6.0) as u8 + 1).min(60);
    if band == b'V' && (3.0..12.0).contains(&longitude) {
        zone = 32;
    } else if band == b'X' {
        zone = match longitude {
            0.0..9.0 => 31,
            9.0..21.0 => 33,
            21.0..33.0 => 35,
            33.0..42.0 => 37,
            _ => zone,
        };
    }
    let central = f64::from(zone) * 6.0 - 183.0;
    let (easting, northing) = transverse_mercator(latitude, longitude - central);
    let northing = if latitude < 0.0 {
        northing + FALSE_NORTHING
    } else {
        northing
    };
    Some(Utm {
        zone,
        band: char::from(band),
        easting_m: round(easting) as u32,
        northing_m: round(northing) as u32,
    })
}

/// Krüger series to order 6 (Karney 2011). Returns (easting, northing) with the
/// false easting.
fn transverse_mercator(latitude: f64, delta_lon: f64) -> (f64, f64) {
    let n = F / (2.0 - F);
    let n2 = n * n;
    let n3 = n2 * n;
    let n4 = n3 * n;
    let n5 = n4 * n;
    let n6 = n5 * n;
    let e = sqrt(F * (2.0 - F));
    let a_hat = A / (1.0 + n) * (1.0 + n2 / 4.0 + n4 / 64.0 + n6 / 256.0);
    let alpha = [
        n / 2.0 - 2.0 * n2 / 3.0 + 5.0 * n3 / 16.0 + 41.0 * n4 / 180.0 - 127.0 * n5 / 288.0 + 7891.0 * n6 / 37800.0,
        13.0 * n2 / 48.0 - 3.0 * n3 / 5.0 + 557.0 * n4 / 1440.0 + 281.0 * n5 / 630.0 - 1_983_433.0 * n6 / 1_935_360.0,
        61.0 * n3 / 240.0 - 103.0 * n4 / 140.0 + 15061.0 * n5 / 26880.0 + 167_603.0 * n6 / 181_440.0,
        49561.0 * n4 / 161_280.0 - 179.0 * n5 / 168.0 + 6_601_661.0 * n6 / 7_257_600.0,
        34729.0 * n5 / 80640.0 - 3_418_889.0 * n6 / 1_995_840.0,
        212_378_941.0 * n6 / 319_334_400.0,
    ];

    let phi = latitude.to_radians();
    let lambda = delta_lon.to_radians();
    let sin_phi = sin(phi);
    let t = sinh(atanh(sin_phi) - e * atanh(e * sin_phi));
    let (sin_l, cos_l) = (sin(lambda), cos(lambda));
    let xi0 = atan2(t, cos_l);
    let eta0 = asinh(sin_l / sqrt(t * t + cos_l * cos_l));

    let mut xi = xi0;
    let mut eta = eta0;
    for (j, a) in alpha.iter().enumerate() {
        let k = 2.0 * (j as f64 + 1.0);
        xi += a * sin(k * xi0) * cosh(k * eta0);
        eta += a * cos(k * xi0) * sinh(k * eta0);
    }
    (FALSE_EASTING + K0 * a_hat * eta, K0 * a_hat * xi)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Reference values: GeographicLib 2.7, `nix shell nixpkgs#geographiclib -c
    // GeoConvert -u -p 3` (input `lat lon`), run 2026-12-14.
    #[test]
    fn utm_matches_geographiclib() {
        // (latitude, longitude, zone, band, easting, northing) from GeoConvert
        // -u -p 3
        let cases = [
            (31.959057, 34.799873, 36, 'R', 670095.523, 3537311.920),
            (60.0, 5.0, 32, 'V', 276979.926, 6658157.202),
            (78.0, 15.0, 33, 'X', 500000.000, 8658369.586),
            (-33.8688, 151.2093, 56, 'H', 334368.634, 6250948.345),
            (83.99, -179.99, 1, 'X', 465063.976, 9327884.235),
            (-79.99, 0.0, 31, 'C', 441810.254, 1118029.759),
            (0.0, -180.0, 1, 'N', 166021.443, 0.000),
            (56.0, 3.0, 32, 'V', 126049.971, 6222336.335),
            (37.7749, -122.4194, 10, 'S', 551130.768, 4180998.881),
            (51.4779, -0.0015, 30, 'U', 708213.495, 5707235.660),
        ];
        for (lat, lon, zone, band, easting, northing) in cases {
            let utm = utm(lat, lon).unwrap();
            assert_eq!((utm.zone, utm.band), (zone, band), "{lat} {lon}");
            assert!(
                (f64::from(utm.easting_m) - easting).abs() <= 1.0,
                "{lat} {lon}: {}",
                utm.easting_m
            );
            assert!(
                (f64::from(utm.northing_m) - northing).abs() <= 1.0,
                "{lat} {lon}: {}",
                utm.northing_m
            );
        }
    }

    #[test]
    fn utm_rounds_the_ride_position() {
        let utm = utm(31.959057, 34.799873).unwrap();
        assert_eq!((utm.easting_m, utm.northing_m), (670096, 3537312));
    }

    #[test]
    fn utm_is_none_outside_its_range() {
        for (lat, lon) in [(84.0, 0.0), (-80.01, 0.0), (f64::NAN, 0.0), (0.0, 180.5)] {
            assert_eq!(utm(lat, lon), None, "{lat} {lon}");
        }
        assert_eq!(utm(-80.0, 0.0).unwrap().band, 'C');
        assert_eq!(utm(0.0, 180.0).unwrap().zone, 1);
    }
}
