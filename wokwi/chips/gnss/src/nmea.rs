use crate::Sample;

/// Metres per second in one knot.
const KNOT_MPS: f32 = 0.514_444;

// The fixed sky: GPS 6 in view and 4 used, Galileo 5 and 3, BeiDou 3 and 2.
const GSA_GPS: &str = "02,05,13,15,,,,,,,,";
const GSA_GALILEO: &str = "04,09,11,,,,,,,,,";
const GSA_BEIDOU: &str = "08,21,,,,,,,,,,";
const GSV: [&str; 5] = [
    "$GPGSV,2,1,06,02,45,123,40,05,30,210,38,13,60,045,42,15,20,300,35,1",
    "$GPGSV,2,2,06,18,10,090,28,29,05,180,22,1",
    "$GAGSV,2,1,05,04,50,100,41,09,35,200,39,11,25,280,36,19,15,020,30,7",
    "$GAGSV,2,2,05,36,08,150,25,7",
    "$GBGSV,1,1,03,08,55,060,40,21,40,240,37,26,12,330,27,1",
];
/// Satellites used, as GGA counts them.
const USED: &str = "09";

/// What the `signal` control sets.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub enum Signal {
    /// No output at all.
    Silent,
    /// Sentences without a position, satellites still in view.
    NoFix,
    Fix,
}

impl Signal {
    /// 0 is silent, 1 is no fix, anything else is a fix.
    pub fn from_level(level: u32) -> Signal {
        match level {
            0 => Signal::Silent,
            1 => Signal::NoFix,
            _ => Signal::Fix,
        }
    }
}

/// The sentences `CFG-MSGOUT` keys switch on and off. The u-blox default has
/// every sentence on except GST.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub struct Messages {
    pub rmc: bool,
    pub gga: bool,
    pub gsa: bool,
    pub gsv: bool,
    pub gst: bool,
    pub vtg: bool,
    pub gll: bool,
}

impl Default for Messages {
    fn default() -> Messages {
        Messages {
            rmc: true,
            gga: true,
            gsa: true,
            gsv: true,
            gst: false,
            vtg: true,
            gll: true,
        }
    }
}

/// `$body*HH\r\n`, with the XOR checksum of the body.
fn sentence(body: &str) -> String {
    let checksum = body.bytes().fold(0u8, |sum, byte| sum ^ byte);
    format!("${body}*{checksum:02X}\r\n")
}

/// `ddmm.mmmmm,N` or `dddmm.mmmmm,E`: `degree_digits` is 2 or 3.
fn coordinate(value: f64, degree_digits: usize, signs: [char; 2]) -> String {
    let units = (value.abs() * 60.0 * 100_000.0).round() as u64;
    let degrees = units / 6_000_000;
    let minutes = units % 6_000_000;
    let sign = if value < 0.0 { signs[1] } else { signs[0] };
    format!(
        "{degrees:0degree_digits$}{:02}.{:05},{sign}",
        minutes / 100_000,
        minutes % 100_000
    )
}

fn latitude(value: f64) -> String {
    coordinate(value, 2, ['N', 'S'])
}

fn longitude(value: f64) -> String {
    coordinate(value, 3, ['E', 'W'])
}

/// The sentences of one second.
pub fn burst(sample: &Sample, signal: Signal, messages: &Messages) -> String {
    if signal == Signal::Silent {
        return String::new();
    }
    let fix = signal == Signal::Fix;
    let (hour, minute, second) = sample.time;
    let time = format!("{hour:02}{minute:02}{second:02}.00");
    let (year, month, day) = sample.date;
    let date = format!("{day:02}{month:02}{:02}", year % 100);
    let knots = sample.speed_mps / KNOT_MPS;
    let kmh = sample.speed_mps * 3.6;
    let position = format!("{},{}", latitude(sample.latitude), longitude(sample.longitude));

    let mut out = String::new();
    let mut put = |enabled: bool, body: String| {
        if enabled {
            out.push_str(&sentence(&body));
        }
    };
    if fix {
        put(
            messages.rmc,
            format!(
                "GNRMC,{time},A,{position},{knots:.3},{:.2},{date},,,A,V",
                sample.course_deg
            ),
        );
        put(
            messages.vtg,
            format!("GNVTG,{:.2},T,,M,{knots:.3},N,{kmh:.3},K,A", sample.course_deg),
        );
        put(
            messages.gga,
            format!(
                "GNGGA,{time},{position},1,{USED},1.10,{:.1},M,17.6,M,,",
                sample.elevation_m
            ),
        );
        let dops = "1.90,1.10,1.55";
        put(messages.gsa, format!("GNGSA,A,3,{GSA_GPS},{dops},1"));
        put(messages.gsa, format!("GNGSA,A,3,{GSA_GALILEO},{dops},3"));
        put(messages.gsa, format!("GNGSA,A,3,{GSA_BEIDOU},{dops},4"));
    } else {
        put(messages.rmc, format!("GNRMC,{time},V,,,,,,,{date},,,N,V"));
        put(messages.vtg, "GNVTG,,T,,M,,N,,K,N".to_string());
        put(messages.gga, format!("GNGGA,{time},,,,,0,00,99.99,,,,,,"));
        for system in [1, 3, 4] {
            put(
                messages.gsa,
                format!("GNGSA,A,1,,,,,,,,,,,,,99.99,99.99,99.99,{system}"),
            );
        }
    }
    for line in GSV {
        put(messages.gsv, line.strip_prefix('$').unwrap_or(line).to_string());
    }
    if fix {
        put(messages.gll, format!("GNGLL,{position},{time},A,A"));
        put(messages.gst, format!("GNGST,{time},2.8,3.0,2.0,45.0,2.1,1.8,3.5"));
    } else {
        put(messages.gll, format!("GNGLL,,,,,{time},V,N"));
        put(messages.gst, format!("GNGST,{time},,,,,,,"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MORNING_RIDE;
    use crate::Track;

    fn second_30() -> Sample {
        Track::parse(MORNING_RIDE).expect("track").sample(30)
    }

    #[test]
    fn every_sentence_has_a_valid_checksum() {
        let messages = Messages {
            gst: true,
            ..Messages::default()
        };
        for signal in [Signal::Fix, Signal::NoFix] {
            let text = burst(&second_30(), signal, &messages);
            assert!(!text.is_empty());
            assert!(text.ends_with("\r\n"));
            for line in text.split_inclusive("\r\n") {
                let line = line.strip_suffix("\r\n").expect("crlf");
                let body = line.strip_prefix('$').expect("dollar");
                let (body, checksum) = body.split_once('*').expect("star");
                let xor = body.bytes().fold(0u8, |sum, byte| sum ^ byte);
                assert_eq!(format!("{xor:02X}"), checksum, "{line}");
            }
        }
    }

    #[test]
    fn latitude_and_longitude_use_degrees_and_minutes() {
        assert_eq!(latitude(31.959_057), "3157.54342,N");
        assert_eq!(longitude(34.799_873), "03447.99238,E");
        assert_eq!(latitude(-33.8688), "3352.12800,S");
        assert_eq!(longitude(-122.41942), "12225.16520,W");
    }
}
