//! Merges the NMEA sentences of one second into a [`GnssUpdate`].
//!
//! The crate is `::nmea`: the name `nmea` alone is this module. Its times and
//! dates are `chrono` types, whose fields only `chrono` traits read, and
//! `chrono` cannot be a dependency of `core` (`cargo deny`: unmaintained). So
//! the merger reads the time and date digits from the sentence, once `nmea`
//! has accepted it.

use ::nmea::ParseResult;
use ::nmea::sentences::FixType;
use ::nmea::sentences::GgaData;
use ::nmea::sentences::GnssType;
use ::nmea::sentences::GsaData;
use ::nmea::sentences::GstData;
use ::nmea::sentences::GsvData;
use ::nmea::sentences::RmcData;
use ::nmea::sentences::gsa::GsaMode2;

use super::Date;
use super::Fix;
use super::GnssUpdate;
use super::Position;
use super::TimeOfDay;

const MPS_PER_KNOT: f32 = 0.514_444;
/// The field of the time in RMC, GGA and GST.
const TIME: usize = 1;
/// The field of the date in RMC.
const RMC_DATE: usize = 9;
const TALKERS: usize = GnssType::ALL_TYPES.len();

/// Turns the sentences of one second (one burst of the module) into one
/// [`GnssUpdate`].
///
/// RMC, GGA and GST carry the UTC time of their second and open it. The time
/// counts with its hundredths: at a rate above 1 Hz, each burst is a second
/// of its own, and only [`GnssUpdate::time`] drops the fraction. GSA and
/// GSV have no time: they join the open second, or, with none open, are held
/// for the next one. A second goes out when a timed sentence with another time
/// comes, or at the end of the burst, if it has an RMC or a GGA.
pub struct Merger {
    open: Option<Second>,
    held: Satellites,
    /// The second of the update that went out last. A burst cut by a pause
    /// completes it: a timed sentence with its (known) time reopens it.
    last: Option<Second>,
    rejected: u32,
}

impl Merger {
    pub const fn new() -> Merger {
        Merger {
            open: None,
            held: Satellites::NONE,
            last: None,
            rejected: 0,
        }
    }

    /// Takes a sentence from `$` to the checksum digits. Returns the update of
    /// the second that a sentence with a new time closes.
    pub fn sentence(&mut self, sentence: &[u8]) -> Option<GnssUpdate> {
        let time = || stamp(field(sentence, TIME));
        match ::nmea::parse_bytes(sentence) {
            Ok(ParseResult::RMC(rmc)) => {
                let date = date(field(sentence, RMC_DATE));
                self.timed(time(), |second| second.rmc(&rmc, date))
            }
            Ok(ParseResult::GGA(gga)) => self.timed(time(), |second| second.gga(&gga)),
            Ok(ParseResult::GST(gst)) => self.timed(time(), |second| second.gst(&gst)),
            Ok(ParseResult::GSA(gsa)) => {
                self.satellites().gsa(&gsa);
                None
            }
            Ok(ParseResult::GSV(gsv)) => {
                self.satellites().gsv(&gsv);
                None
            }
            _ => {
                self.rejected = self.rejected.saturating_add(1);
                None
            }
        }
    }

    /// The module has paused after a burst. Returns the update of the open
    /// second. GSA and GSV still held are dropped: they belong to no later
    /// second.
    pub fn end_of_burst(&mut self) -> Option<GnssUpdate> {
        self.held = Satellites::NONE;
        self.close()
    }

    /// Sentences that `nmea` rejects or that M2 does not use.
    pub fn rejected(&self) -> u32 {
        self.rejected
    }

    fn satellites(&mut self) -> &mut Satellites {
        match &mut self.open {
            Some(second) => &mut second.satellites,
            None => &mut self.held,
        }
    }

    fn timed(&mut self, time: Option<Stamp>, add: impl FnOnce(&mut Second)) -> Option<GnssUpdate> {
        let closed = match self.open {
            Some(second) if second.time != time => self.close(),
            _ => None,
        };
        if self.open.is_none() {
            // Only a known time reopens: cold-start seconds have none, and
            // each is an update of its own.
            let mut second = match self.last {
                Some(last) if time.is_some() && last.time == time => last,
                _ => Second::new(time),
            };
            second.satellites.join(&self.held);
            self.held = Satellites::NONE;
            self.open = Some(second);
        }
        if let Some(second) = &mut self.open {
            add(second);
        }
        closed
    }

    /// Ends the open second. It goes out if it has an RMC or a GGA.
    fn close(&mut self) -> Option<GnssUpdate> {
        let second = self.open.take()?;
        if !second.has_rmc_or_gga {
            return None;
        }
        self.last = Some(second);
        Some(second.update())
    }
}

impl Default for Merger {
    fn default() -> Merger {
        Merger::new()
    }
}

#[derive(Clone)]
#[derive(Copy)]
struct Second {
    /// From the timed sentence that opened the second.
    time: Option<Stamp>,
    date: Option<Date>,
    has_rmc_or_gga: bool,
    rmc_position: Option<Position>,
    speed_mps: Option<f32>,
    course_deg: Option<f32>,
    gga_position: Option<Position>,
    altitude_m: Option<f32>,
    /// The fix from the GGA quality, used without GSA.
    gga_fix: Option<Fix>,
    gga_used: Option<u32>,
    accuracy_m: Option<f32>,
    satellites: Satellites,
}

impl Second {
    fn new(time: Option<Stamp>) -> Second {
        Second {
            time,
            date: None,
            has_rmc_or_gga: false,
            rmc_position: None,
            speed_mps: None,
            course_deg: None,
            gga_position: None,
            altitude_m: None,
            gga_fix: None,
            gga_used: None,
            accuracy_m: None,
            satellites: Satellites::NONE,
        }
    }

    fn rmc(&mut self, rmc: &RmcData, date: Option<Date>) {
        self.has_rmc_or_gga = true;
        self.date = date;
        self.rmc_position = position(rmc.lat, rmc.lon);
        self.speed_mps = rmc.speed_over_ground.map(|knots| knots * MPS_PER_KNOT);
        self.course_deg = rmc.true_course;
    }

    fn gga(&mut self, gga: &GgaData) {
        self.has_rmc_or_gga = true;
        self.gga_position = position(gga.latitude, gga.longitude);
        self.altitude_m = gga.altitude;
        self.gga_fix = Some(match gga.fix_type {
            None | Some(FixType::Invalid) => Fix::NoFix,
            Some(_) if gga.altitude.is_some() => Fix::ThreeD,
            Some(_) => Fix::TwoD,
        });
        self.gga_used = gga.fix_satellites;
    }

    fn gst(&mut self, gst: &GstData) {
        self.accuracy_m = gst
            .lat_sd
            .zip(gst.long_sd)
            .map(|(lat, long)| libm::sqrtf(lat * lat + long * long));
    }

    fn update(&self) -> GnssUpdate {
        let fix = self.satellites.mode.or(self.gga_fix).unwrap_or(Fix::NoFix);
        let fixed = fix != Fix::NoFix;
        GnssUpdate {
            date: self.date,
            time: self.time.map(|stamp| stamp.time),
            fix,
            position: self.rmc_position.or(self.gga_position).filter(|_| fixed),
            altitude_m: self.altitude_m.filter(|_| fixed),
            speed_mps: self.speed_mps.filter(|_| fixed),
            course_deg: self.course_deg.filter(|_| fixed),
            accuracy_m: self.accuracy_m.filter(|_| fixed),
            satellites_used: self.gga_used.max(self.satellites.used).map(saturate),
            satellites_in_view: self.satellites.in_view(),
        }
    }
}

/// The time field of a timed sentence. Two bursts of one second at a rate
/// above 1 Hz differ only in `hundredths`.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
struct Stamp {
    time: TimeOfDay,
    /// `ss` of `hhmmss.ss`; 0 without a fraction.
    hundredths: u8,
}

/// What GSA and GSV say about the satellites of a second.
#[derive(Clone)]
#[derive(Copy)]
struct Satellites {
    /// The navigation mode of the first GSA.
    mode: Option<Fix>,
    /// The sum of the GSA lists (one GSA for each system).
    used: Option<u32>,
    /// For each talker, the largest count of its GSV groups (one group for
    /// each signal).
    in_view: [Option<u16>; TALKERS],
}

impl Satellites {
    const NONE: Satellites = Satellites {
        mode: None,
        used: None,
        in_view: [None; TALKERS],
    };

    fn gsa(&mut self, gsa: &GsaData) {
        self.mode.get_or_insert(match gsa.mode2 {
            GsaMode2::NoFix => Fix::NoFix,
            GsaMode2::Fix2D => Fix::TwoD,
            GsaMode2::Fix3D => Fix::ThreeD,
        });
        let listed = gsa.fix_sats_prn.len() as u32;
        self.used = Some(self.used.unwrap_or(0).saturating_add(listed));
    }

    fn gsv(&mut self, gsv: &GsvData) {
        // `ALL_TYPES` holds each type today; an index past it is skipped, not
        // a panic.
        if let Some(count) = self.in_view.get_mut(gsv.gnss_type as usize) {
            *count = (*count).max(Some(gsv.sats_in_view));
        }
    }

    /// Adds `other`, which came later in the second.
    fn join(&mut self, other: &Satellites) {
        self.mode = self.mode.or(other.mode);
        self.used = match (self.used, other.used) {
            (Some(a), Some(b)) => Some(a.saturating_add(b)),
            (a, b) => a.or(b),
        };
        for (count, other) in self.in_view.iter_mut().zip(other.in_view) {
            *count = (*count).max(other);
        }
    }

    fn in_view(&self) -> Option<u8> {
        self.in_view
            .iter()
            .flatten()
            .map(|&count| u32::from(count))
            .reduce(|sum, count| sum + count)
            .map(saturate)
    }
}

/// Field `index` of a sentence, counted from the address field (`$GNRMC`).
fn field(sentence: &[u8], index: usize) -> &[u8] {
    let data = sentence.split(|&byte| byte == b'*').next().unwrap_or(sentence);
    data.split(|&byte| byte == b',').nth(index).unwrap_or(&[])
}

/// An `hhmmss.ss` time. No leap second gets here: `nmea` 0.8 rejects `ss` 60.
fn stamp(field: &[u8]) -> Option<Stamp> {
    let [hours, minutes, seconds] = three_pairs(field)?;
    let time = TimeOfDay::new(hours, minutes, seconds)?;
    let fraction = match field.get(6) {
        Some(b'.') => field.get(7..).unwrap_or(&[]),
        _ => &[],
    };
    let digit = |at: usize| {
        fraction
            .get(at)
            .filter(|digit| digit.is_ascii_digit())
            .map_or(0, |digit| digit - b'0')
    };
    Some(Stamp {
        time,
        hundredths: digit(0) * 10 + digit(1),
    })
}

/// A `ddmmyy` date. The century is the one `nmea` takes: 83 to 99
/// are 19xx (NMEA 0183 dates from 1983), the others 20xx.
fn date(field: &[u8]) -> Option<Date> {
    let [day, month, year] = three_pairs(field)?;
    let century = if year >= 83 { 1900 } else { 2000 };
    Date::new(century + u16::from(year), month, day)
}

/// The three two-digit numbers at the start of a field.
fn three_pairs(field: &[u8]) -> Option<[u8; 3]> {
    let digits = field.get(..6)?;
    if !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let pair = |at: usize| (digits[at] - b'0') * 10 + (digits[at + 1] - b'0');
    Some([pair(0), pair(2), pair(4)])
}

fn position(latitude: Option<f64>, longitude: Option<f64>) -> Option<Position> {
    let (latitude, longitude) = latitude.zip(longitude)?;
    Some(Position { latitude, longitude })
}

fn saturate(count: u32) -> u8 {
    u8::try_from(count).unwrap_or(u8::MAX)
}

#[cfg(test)]
mod tests {
    use ::nmea::ParseResult;
    use ::nmea::parse_str;
    use ::nmea::sentences::gsa::GsaMode2;

    use super::Merger;
    use super::RMC_DATE;
    use super::Stamp;
    use super::TIME;
    use super::date;
    use super::field;
    use super::stamp;
    use crate::gnss::Date;
    use crate::gnss::Fix;
    use crate::gnss::GnssUpdate;
    use crate::gnss::TimeOfDay;

    const BURST: [&str; 11] = [
        "$GNRMC,063425.00,A,3157.54342,N,03447.99238,E,3.511,277.07,121125,,,A,V*02",
        "$GNGGA,063425.00,3157.54342,N,03447.99238,E,1,09,1.10,69.4,M,17.6,M,,*7F",
        "$GNGSA,A,3,02,05,13,15,,,,,,,,,1.90,1.10,1.55,1*09",
        "$GNGSA,A,3,04,09,11,,,,,,,,,,1.90,1.10,1.55,3*07",
        "$GNGSA,A,3,08,21,,,,,,,,,,,1.90,1.10,1.55,4*06",
        "$GPGSV,2,1,06,02,45,123,40,05,30,210,38,13,60,045,42,15,20,300,35,1*68",
        "$GPGSV,2,2,06,18,10,090,28,29,05,180,22,1*6E",
        "$GAGSV,2,1,05,04,50,100,41,09,35,200,39,11,25,280,36,19,15,020,30,7*72",
        "$GAGSV,2,2,05,36,08,150,25,7*48",
        "$GBGSV,1,1,03,08,55,060,40,21,40,240,37,26,12,330,27,1*48",
        "$GNGST,063425.00,2.8,3.0,2.0,45.0,2.1,1.8,3.5*79",
    ];
    const NEXT_RMC: &str = "$GNRMC,063426.00,A,3157.54354,N,03447.99124,E,3.340,280.10,121125,,,A,V*04";
    const NO_FIX: [&str; 4] = [
        "$GNRMC,063427.00,V,,,,,,,121125,,,N,V*19",
        "$GNGGA,063427.00,,,,,0,00,99.99,,,,,,*7C",
        "$GNGSA,A,1,,,,,,,,,,,,,99.99,99.99,99.99,1*33",
        "$GPGSV,2,1,07,02,45,123,20,05,30,210,18,13,60,045,22,15,20,300,15,1*69",
    ];
    const COLD_RMC: &str = "$GNRMC,,V,,,,,,,,,,N,V*37";
    const COLD_GGA: &str = "$GNGGA,,,,,,0,00,99.99,,,,,,*56";
    /// Examples of the u-blox M10 interface description: several GPS groups
    /// (signal IDs 1 and 5) and an empty Galileo group.
    const U_BLOX_GSV: [&str; 5] = [
        "$GPGSV,3,1,09,09,,,17,10,,,40,12,,,49,13,,,35,1*6F",
        "$GPGSV,3,2,09,15,,,44,17,,,45,19,,,44,24,,,50,1*64",
        "$GPGSV,3,3,09,25,,,40,1*6E",
        "$GPGSV,1,1,03,12,,,42,24,,,47,32,,,37,5*66",
        "$GAGSV,1,1,00,2*76",
    ];

    fn feed(merger: &mut Merger, sentences: &[&str]) {
        for sentence in sentences {
            assert_eq!(merger.sentence(sentence.as_bytes()), None, "{sentence}");
        }
    }

    fn update_of(sentences: &[&str]) -> GnssUpdate {
        let mut merger = Merger::new();
        feed(&mut merger, sentences);
        merger.end_of_burst().expect("update")
    }

    /// `sentence` of [`BURST`] at another `time`, with its checksum.
    fn at(sentence: &str, time: &str) -> String {
        let body = sentence[1..sentence.len() - 3].replace("063425.00", time);
        let sum = body.bytes().fold(0, |sum, byte| sum ^ byte);
        format!("${body}*{sum:02X}")
    }

    #[test]
    fn u_blox_examples_parse() {
        let ParseResult::GSA(gsa) = parse_str("$GPGSA,A,3,23,29,07,08,09,18,26,28,,,,,1.94,1.18,1.54,1*10").unwrap()
        else {
            panic!("GSA")
        };
        assert_eq!(gsa.mode2, GsaMode2::Fix3D);
        assert_eq!(gsa.fix_sats_prn.len(), 8);
        let ParseResult::GSV(gsv) = parse_str("$GPGSV,3,1,09,09,,,17,10,,,40,12,,,49,13,,,35,1*6F").unwrap() else {
            panic!("GSV")
        };
        assert_eq!(gsv.sats_in_view, 9);
        let ParseResult::GSV(gsv) = parse_str("$GPGSV,1,1,03,12,,,42,24,,,47,32,,,37,5*66").unwrap() else {
            panic!("GSV signal 5")
        };
        assert_eq!(gsv.sats_in_view, 3);
        let ParseResult::GSV(gsv) = parse_str("$GAGSV,1,1,00,2*76").unwrap() else {
            panic!("empty GSV")
        };
        assert_eq!(gsv.sats_in_view, 0);
        let ParseResult::GST(gst) = parse_str("$GPGST,082356.00,1.8,,,,1.7,1.3,2.2*7E").unwrap() else {
            panic!("GST")
        };
        assert_eq!((gst.lat_sd, gst.long_sd), (Some(1.7), Some(1.3)));
        let ParseResult::RMC(rmc) =
            parse_str("$GPRMC,083559.00,A,4717.11437,N,00833.91522,E,0.004,77.52,091202,,,A,V*2D").unwrap()
        else {
            panic!("RMC")
        };
        assert!((rmc.lat.unwrap() - 47.285_239_5).abs() < 1e-6);
        assert_eq!(rmc.true_course, Some(77.52));
        let ParseResult::RMC(rmc) =
            parse_str("$GNRMC,014230.00,A,4722.80340,N,00831.68218,E,0.000,,120477,,,A,V*14").unwrap()
        else {
            panic!("RMC no course")
        };
        assert_eq!(rmc.true_course, None);
        let ParseResult::GGA(gga) =
            parse_str("$GPGGA,092725.00,4717.11399,N,00833.91590,E,1,08,1.01,499.6,M,48.0,M,,*5B").unwrap()
        else {
            panic!("GGA")
        };
        assert_eq!((gga.fix_satellites, gga.altitude), (Some(8), Some(499.6)));
    }

    #[test]
    fn time_and_date_are_read_from_their_digits() {
        let stamp_of = |hours, minutes, seconds, hundredths| {
            TimeOfDay::new(hours, minutes, seconds).map(|time| Stamp { time, hundredths })
        };
        assert_eq!(stamp(field(BURST[10].as_bytes(), TIME)), stamp_of(6, 34, 25, 0));
        assert_eq!(stamp(b"235959.99"), stamp_of(23, 59, 59, 99));
        assert_eq!(stamp(b"063425.2"), stamp_of(6, 34, 25, 20));
        assert_eq!(stamp(b"063425"), stamp_of(6, 34, 25, 0));
        assert_eq!(stamp(field(COLD_GGA.as_bytes(), TIME)), None);
        assert_eq!(date(field(BURST[0].as_bytes(), RMC_DATE)), Date::new(2025, 11, 12));
        assert_eq!(date(b"311299"), Date::new(1999, 12, 31));
        assert_eq!(date(b"010182"), Date::new(2082, 1, 1));
        assert_eq!(date(b""), None);
    }

    #[test]
    fn burst_becomes_one_update_at_end_of_burst() {
        let mut merger = Merger::new();
        feed(&mut merger, &BURST);
        let update = merger.end_of_burst().expect("update");
        assert_eq!(update.date, Date::new(2025, 11, 12));
        assert_eq!(update.time, TimeOfDay::new(6, 34, 25));
        assert_eq!(update.fix, Fix::ThreeD);
        let position = update.position.expect("position");
        assert!((position.latitude - 31.959_057).abs() < 1e-6);
        assert!((position.longitude - 34.799_873).abs() < 1e-6);
        assert_eq!(update.altitude_m, Some(69.4));
        assert!((update.speed_mps.expect("speed") - 1.8062).abs() < 0.001);
        assert_eq!(update.course_deg, Some(277.07));
        assert!((update.accuracy_m.expect("accuracy") - 2.7659).abs() < 0.001);
        assert_eq!(update.satellites_used, Some(9));
        assert_eq!(update.satellites_in_view, Some(14));
        assert_eq!(merger.end_of_burst(), None);
        assert_eq!(merger.rejected(), 0);
    }

    #[test]
    fn new_time_closes_the_previous_second() {
        let mut merger = Merger::new();
        feed(&mut merger, &BURST);
        let closed = merger.sentence(NEXT_RMC.as_bytes()).expect("closed second");
        assert_eq!(closed, update_of(&BURST));
        let next = merger.end_of_burst().expect("next second");
        assert_eq!(next.time, TimeOfDay::new(6, 34, 26));
    }

    #[test]
    fn burst_split_by_a_gap_completes_the_same_second() {
        let mut merger = Merger::new();
        feed(&mut merger, &BURST[..2]);
        let first = merger.end_of_burst().expect("first half");
        assert!(first.position.is_some());
        assert_eq!(first.satellites_in_view, None);
        feed(&mut merger, &BURST[2..]);
        let second = merger.end_of_burst().expect("second half");
        assert_eq!(second.time, TimeOfDay::new(6, 34, 25));
        assert_eq!(second.position, first.position);
        assert_eq!(second.satellites_in_view, Some(14));
        assert!(second.accuracy_m.is_some());
        assert_eq!(second, update_of(&BURST));
    }

    #[test]
    fn bursts_above_1_hz_are_updates_of_their_own() {
        // A vendor rate of 5 Hz, kept when the set-up is rejected: the bursts
        // of one second differ only in the hundredths. With and without a
        // pause after each burst.
        for pause in [true, false] {
            let mut merger = Merger::new();
            let mut updates = Vec::new();
            for time in ["063425.00", "063425.20", "063425.40", "063425.60", "063425.80"] {
                for sentence in BURST {
                    updates.extend(merger.sentence(at(sentence, time).as_bytes()));
                }
                if pause {
                    updates.extend(merger.end_of_burst());
                }
            }
            updates.extend(merger.end_of_burst());
            assert_eq!(updates.len(), 5, "pause {pause}: {updates:?}");
            for update in updates {
                assert_eq!(update.satellites_used, Some(9), "pause {pause}: {update:?}");
                assert_eq!(update.time, TimeOfDay::new(6, 34, 25));
            }
        }
    }

    #[test]
    fn leap_second_is_rejected() {
        // `nmea` 0.8 takes no second 60, so the merger never sees 23:59:60.
        let mut merger = Merger::new();
        for sentence in [BURST[0], BURST[1]] {
            assert_eq!(merger.sentence(at(sentence, "235960.00").as_bytes()), None);
        }
        assert_eq!(merger.rejected(), 2);
        assert_eq!(merger.end_of_burst(), None);
    }

    #[test]
    fn satellites_before_the_first_timed_sentence_join_its_second() {
        let mut sentences = BURST[2..10].to_vec();
        sentences.extend([BURST[0], BURST[1], BURST[10]]);
        assert_eq!(update_of(&sentences), update_of(&BURST));
    }

    #[test]
    fn satellites_left_at_the_end_of_a_burst_join_no_later_second() {
        let mut merger = Merger::new();
        feed(&mut merger, &BURST);
        assert!(merger.end_of_burst().is_some());
        // The rest of a split burst whose GST was lost: no timed sentence
        // claims these.
        feed(&mut merger, &BURST[2..10]);
        assert_eq!(merger.end_of_burst(), None);
        feed(&mut merger, &NO_FIX);
        assert_eq!(merger.end_of_burst(), Some(update_of(&NO_FIX)));
    }

    #[test]
    fn no_fix_second_has_time_and_satellites_but_no_position() {
        assert_eq!(update_of(&NO_FIX), GnssUpdate {
            date: Date::new(2025, 11, 12),
            time: TimeOfDay::new(6, 34, 27),
            fix: Fix::NoFix,
            satellites_used: Some(0),
            satellites_in_view: Some(7),
            ..GnssUpdate::EMPTY
        });
    }

    #[test]
    fn cold_start_without_time_still_reports_satellites() {
        let update = update_of(&[COLD_RMC, COLD_GGA, NO_FIX[3]]);
        assert_eq!(update.time, None);
        assert_eq!(update.date, None);
        assert_eq!(update.satellites_in_view, Some(7));
        assert_eq!(update, GnssUpdate {
            satellites_used: Some(0),
            satellites_in_view: Some(7),
            ..GnssUpdate::EMPTY
        });
    }

    #[test]
    fn cold_start_bursts_never_merge() {
        // A second without a time never reopens the last update: each cold
        // burst is an update of its own, with its own satellites.
        let mut merger = Merger::new();
        feed(&mut merger, &[COLD_RMC, COLD_GGA, NO_FIX[3]]);
        assert_eq!(merger.end_of_burst().expect("first").satellites_in_view, Some(7));
        feed(&mut merger, &[COLD_RMC, COLD_GGA, U_BLOX_GSV[3]]);
        assert_eq!(merger.end_of_burst().expect("second").satellites_in_view, Some(3));
    }

    #[test]
    fn gsv_groups_of_one_talker_count_once() {
        let mut sentences = vec![BURST[0]];
        sentences.extend(U_BLOX_GSV);
        assert_eq!(update_of(&sentences).satellites_in_view, Some(9));
    }

    #[test]
    fn gga_quality_gives_the_fix_without_gsa() {
        assert_eq!(update_of(&BURST[..2]).fix, Fix::ThreeD);
        let without_altitude = "$GNGGA,063425.00,3157.54342,N,03447.99238,E,1,04,2.50,,,,,,*7E";
        let update = update_of(&[without_altitude]);
        assert_eq!(update.fix, Fix::TwoD);
        assert!(update.position.is_some());
        assert_eq!(update_of(&[COLD_GGA]).fix, Fix::NoFix);
    }

    #[test]
    fn satellites_in_view_saturate() {
        let sentences = [BURST[0], "$GPGSV,1,1,200,1*56", "$GAGSV,1,1,200,7*41"];
        assert_eq!(update_of(&sentences).satellites_in_view, Some(255));
    }

    #[test]
    fn other_sentences_are_counted_and_ignored() {
        let mut sentences = BURST.to_vec();
        sentences.insert(1, "$GPTXT,01,01,02,ANTARIS ATR0620 HW 00000040*67");
        sentences.insert(3, "$GNVTG,277.07,T,,M,3.511,N,6.502,K,A*21");
        sentences.insert(6, "$GNRMC,xx*79");
        let mut merger = Merger::new();
        feed(&mut merger, &sentences);
        assert_eq!(merger.end_of_burst(), Some(update_of(&BURST)));
        assert_eq!(merger.rejected(), 3);
    }
}
