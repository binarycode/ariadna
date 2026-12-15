use crate::Error;

/// Mean Earth radius for the haversine distance.
const EARTH_RADIUS_M: f64 = 6_371_000.0;

/// What the module reports in one second of the track.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub struct Sample {
    pub date: (u16, u8, u8),
    pub time: (u8, u8, u8),
    pub latitude: f64,
    pub longitude: f64,
    pub elevation_m: f32,
    pub speed_mps: f32,
    pub course_deg: f32,
}

#[derive(Clone)]
#[derive(Copy)]
struct Point {
    latitude: f64,
    longitude: f64,
    elevation_m: f32,
}

/// One position for each second of the ride.
pub struct Track {
    /// Seconds since 1970-01-01 of the first point.
    start: i64,
    points: Vec<Point>,
}

impl Track {
    /// Reads the `trkpt` points of a GPX text. A repeated timestamp takes the
    /// last point, a gap holds the last position.
    pub fn parse(gpx: &str) -> Result<Track, Error> {
        let mut seconds: Vec<(i64, Point)> = Vec::new();
        let mut rest = gpx;
        while let Some(at) = rest.find("<trkpt") {
            rest = &rest[at + "<trkpt".len()..];
            let end = rest.find("</trkpt>").ok_or(Error::Gpx("unclosed trkpt"))?;
            let block = &rest[..end];
            rest = &rest[end..];

            let head_end = block.find('>').ok_or(Error::Gpx("unclosed trkpt tag"))?;
            let head = &block[..head_end];
            let point = Point {
                latitude: number(attribute(head, "lat")?)?,
                longitude: number(attribute(head, "lon")?)?,
                elevation_m: number(element(block, "ele")?)?,
            };
            let time = epoch(element(block, "time")?)?;
            seconds.push((time, point));
        }

        let &(start, _) = seconds.first().ok_or(Error::Gpx("no points"))?;
        let mut points: Vec<Point> = Vec::new();
        for &(time, point) in &seconds {
            let offset = time - start;
            let len = points.len() as i64;
            if offset < len - 1 {
                return Err(Error::Gpx("time goes backward"));
            }
            if offset == len - 1 {
                points[offset as usize] = point;
                continue;
            }
            // A gap holds the last position.
            while (points.len() as i64) < offset {
                let held = points[points.len() - 1];
                points.push(held);
            }
            points.push(point);
        }
        Ok(Track { start, points })
    }

    /// The length of the replay.
    pub fn seconds(&self) -> u32 {
        self.points.len() as u32
    }

    /// The sample of a track second. The replay loops, so `second` counts
    /// modulo [`Track::seconds`].
    pub fn sample(&self, second: u32) -> Sample {
        let index = (second % self.seconds()) as usize;
        let point = self.points[index];
        let (speed_mps, course_deg) = match self.points.get(index + 1) {
            Some(next) => (distance(point, *next) as f32, bearing(point, *next) as f32),
            None => (0.0, 0.0),
        };
        let epoch = self.start + index as i64;
        let (year, month, day) = civil_from_days(epoch.div_euclid(86_400));
        let of_day = epoch.rem_euclid(86_400);
        Sample {
            date: (year as u16, month, day),
            time: ((of_day / 3600) as u8, (of_day % 3600 / 60) as u8, (of_day % 60) as u8),
            latitude: point.latitude,
            longitude: point.longitude,
            elevation_m: point.elevation_m,
            speed_mps,
            course_deg,
        }
    }
}

/// The value of `name="..."` in a tag.
fn attribute<'a>(tag: &'a str, name: &str) -> Result<&'a str, Error> {
    let key = format!("{name}=\"");
    let at = tag.find(&key).ok_or(Error::Gpx("missing attribute"))? + key.len();
    let len = tag[at..].find('"').ok_or(Error::Gpx("unclosed attribute"))?;
    Ok(&tag[at..at + len])
}

/// The text of `<name>...</name>`.
fn element<'a>(block: &'a str, name: &str) -> Result<&'a str, Error> {
    let open = format!("<{name}>");
    let at = block.find(&open).ok_or(Error::Gpx("missing element"))? + open.len();
    let len = block[at..]
        .find(&format!("</{name}>"))
        .ok_or(Error::Gpx("unclosed element"))?;
    Ok(&block[at..at + len])
}

fn number<T: std::str::FromStr>(text: &str) -> Result<T, Error> {
    text.trim().parse().map_err(|_| Error::Gpx("bad number"))
}

/// Seconds since 1970-01-01 of `YYYY-MM-DDTHH:MM:SS...`, read as UTC.
fn epoch(text: &str) -> Result<i64, Error> {
    let part = |from: usize, to: usize| -> Result<i64, Error> {
        text.get(from..to)
            .and_then(|digits| digits.parse().ok())
            .ok_or(Error::Gpx("bad time"))
    };
    let days = days_from_civil(part(0, 4)?, part(5, 7)?, part(8, 10)?);
    Ok(days * 86_400 + part(11, 13)? * 3600 + part(14, 16)? * 60 + part(17, 19)?)
}

/// Days since 1970-01-01 of a civil date (proleptic Gregorian).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> (i64, u8, u8) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month as u8, day as u8)
}

/// Haversine distance in metres.
fn distance(from: Point, to: Point) -> f64 {
    let (lat1, lat2) = (from.latitude.to_radians(), to.latitude.to_radians());
    let delta_lat = lat2 - lat1;
    let delta_lon = (to.longitude - from.longitude).to_radians();
    let a = (delta_lat / 2.0).sin().powi(2) + lat1.cos() * lat2.cos() * (delta_lon / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_M * a.sqrt().asin()
}

/// Initial bearing in degrees from north, 0 to 360.
fn bearing(from: Point, to: Point) -> f64 {
    let (lat1, lat2) = (from.latitude.to_radians(), to.latitude.to_radians());
    let delta_lon = (to.longitude - from.longitude).to_radians();
    let y = delta_lon.sin() * lat2.cos();
    let x = lat1.cos() * lat2.sin() - lat1.sin() * lat2.cos() * delta_lon.cos();
    y.atan2(x).to_degrees().rem_euclid(360.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MORNING_RIDE;

    fn gpx(points: &[(&str, &str)]) -> String {
        let mut text = String::from("<gpx><trk><trkseg>\n");
        for (time, latitude) in points {
            text.push_str(&format!(
                "<trkpt lat=\"{latitude}\" lon=\"34.0\">\n<ele>10.0</ele>\n<time>2025-11-12T{time}Z</time>\n</trkpt>\n"
            ));
        }
        text.push_str("</trkseg></trk></gpx>\n");
        text
    }

    #[test]
    fn ride_has_one_sample_per_second() {
        let track = Track::parse(MORNING_RIDE).expect("track");
        assert_eq!(track.seconds(), 7485);
        let first = track.sample(0);
        assert_eq!(first.date, (2025, 11, 12));
        assert_eq!(first.time, (6, 33, 55));
        assert_eq!(first.latitude, 31.958_845_0);
        let last = track.sample(7484);
        assert_eq!(last.time, (8, 38, 39));
        assert_eq!(last.speed_mps, 0.0);
        assert_eq!(last.course_deg, 0.0);
    }

    #[test]
    fn second_30_is_the_screenshot_second() {
        let track = Track::parse(MORNING_RIDE).expect("track");
        let sample = track.sample(30);
        assert_eq!(sample.date, (2025, 11, 12));
        assert_eq!(sample.time, (6, 34, 25));
        assert_eq!(sample.latitude, 31.959_057_0);
        assert_eq!(sample.longitude, 34.799_873_0);
        assert_eq!(sample.elevation_m, 69.4);
        assert!((sample.speed_mps - 1.806).abs() < 0.01, "{}", sample.speed_mps);
        assert!((sample.course_deg - 277.07).abs() < 0.1, "{}", sample.course_deg);
    }

    #[test]
    fn repeated_timestamp_takes_the_last_point() {
        let text = gpx(&[("10:00:00", "31.0"), ("10:00:00", "32.0"), ("10:00:01", "33.0")]);
        let track = Track::parse(&text).expect("track");
        assert_eq!(track.seconds(), 2);
        assert_eq!(track.sample(0).latitude, 32.0);
        assert_eq!(track.sample(1).latitude, 33.0);
    }

    #[test]
    fn gap_holds_the_position() {
        let text = gpx(&[("10:00:00", "31.0"), ("10:00:03", "34.0")]);
        let track = Track::parse(&text).expect("track");
        assert_eq!(track.seconds(), 4);
        assert_eq!(track.sample(1).latitude, 31.0);
        assert_eq!(track.sample(2).latitude, 31.0);
        assert_eq!(track.sample(1).speed_mps, 0.0);
        assert_eq!(track.sample(3).latitude, 34.0);
        assert_eq!(track.sample(3).time, (10, 0, 3));
    }

    #[test]
    fn replay_loops() {
        let track = Track::parse(MORNING_RIDE).expect("track");
        assert_eq!(track.sample(7485), track.sample(0));
        assert_eq!(track.sample(7485 + 30), track.sample(30));
    }

    #[test]
    fn track_has_no_heart_rate() {
        assert!(!MORNING_RIDE.contains("hr>"));
        assert!(!MORNING_RIDE.contains("extensions"));
    }

    #[test]
    fn bad_gpx_is_an_error() {
        assert_eq!(Track::parse("<gpx></gpx>").err(), Some(Error::Gpx("no points")));
        let backward = gpx(&[("10:00:05", "31.0"), ("10:00:01", "32.0")]);
        assert_eq!(Track::parse(&backward).err(), Some(Error::Gpx("time goes backward")));
    }
}
