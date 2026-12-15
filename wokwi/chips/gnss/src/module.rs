use crate::Signal;
use crate::nmea::Messages;
use crate::nmea::{self};
use crate::track::Track;
use crate::ubx::Parser;
use crate::ubx::{self};

/// The most seconds the track clock moves in one burst.
const MAX_SPEED: u32 = 20;

/// The fake u-blox module: the track, the output settings and the UBX input.
pub struct Module {
    track: Track,
    /// The track second of the next burst.
    second: u32,
    messages: Messages,
    parser: Parser,
}

impl Module {
    pub fn new(track: Track) -> Module {
        Module {
            track,
            second: 0,
            messages: Messages::default(),
            parser: Parser::default(),
        }
    }

    /// The burst of the current track second, empty when silent. Then the
    /// track clock moves `speed` seconds (1 to 20).
    pub fn tick(&mut self, speed: u32, signal: Signal) -> String {
        let burst = self.burst(self.second, signal);
        self.second = (self.second + speed.clamp(1, MAX_SPEED)) % self.track.seconds();
        burst
    }

    /// The burst of a track second with the current output settings.
    pub fn burst(&self, second: u32, signal: Signal) -> String {
        nmea::burst(&self.track.sample(second), signal, &self.messages)
    }

    /// One byte from the firmware. The answer frame comes when a UBX frame
    /// completes and the module has one for it.
    pub fn receive(&mut self, byte: u8) -> Option<Vec<u8>> {
        let frame = self.parser.push(byte)?;
        if (frame.class, frame.id) != (ubx::CLASS_CFG, ubx::ID_VALSET) {
            return None;
        }
        let items = ubx::valset_items(&frame.payload);
        if let Some(items) = &items {
            for &(key, value) in items {
                self.apply(key, value != 0);
            }
        }
        Some(ubx::answer(items.is_some(), frame.class, frame.id))
    }

    /// The message keys switch sentences. The module stays at 115200 baud,
    /// 1 Hz and NMEA 4.11 whatever the other keys say.
    fn apply(&mut self, key: u32, on: bool) {
        let messages = &mut self.messages;
        match key {
            ubx::MSGOUT_RMC => messages.rmc = on,
            ubx::MSGOUT_GGA => messages.gga = on,
            ubx::MSGOUT_GSA => messages.gsa = on,
            ubx::MSGOUT_GSV => messages.gsv = on,
            ubx::MSGOUT_GST => messages.gst = on,
            ubx::MSGOUT_VTG => messages.vtg = on,
            ubx::MSGOUT_GLL => messages.gll = on,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MORNING_RIDE;

    const ACK: [u8; 10] = [0xB5, 0x62, 0x05, 0x01, 0x02, 0x00, 0x06, 0x8A, 0x98, 0xC1];
    const NAK: [u8; 10] = [0xB5, 0x62, 0x05, 0x00, 0x02, 0x00, 0x06, 0x8A, 0x97, 0xBC];

    fn module() -> Module {
        Module::new(Track::parse(MORNING_RIDE).expect("track"))
    }

    /// A `CFG-VALSET` frame, with each item as the key and its value bytes.
    fn valset(items: &[(u32, &[u8])]) -> Vec<u8> {
        let mut payload = vec![0x00, 0x01, 0x00, 0x00];
        for (key, value) in items {
            payload.extend_from_slice(&key.to_le_bytes());
            payload.extend_from_slice(value);
        }
        ubx::frame(0x06, 0x8A, &payload)
    }

    fn setup() -> Vec<u8> {
        valset(&[
            (0x3021_0001, &[0xE8, 0x03]),
            (0x3021_0002, &[0x01, 0x00]),
            (0x2093_0001, &[42]),
            (0x1073_0001, &[1]),
            (0x1074_0001, &[1]),
            (0x1074_0002, &[1]),
            (0x2091_00ac, &[1]),
            (0x2091_00bb, &[1]),
            (0x2091_00c0, &[1]),
            (0x2091_00c5, &[1]),
            (0x2091_00d4, &[1]),
            (0x2091_00b1, &[0]),
            (0x2091_00ca, &[0]),
        ])
    }

    fn send(module: &mut Module, bytes: &[u8]) -> Vec<Vec<u8>> {
        bytes.iter().filter_map(|&byte| module.receive(byte)).collect()
    }

    fn ids(burst: &str) -> Vec<&str> {
        burst.lines().map(|line| line.split(',').next().expect("id")).collect()
    }

    #[test]
    fn fix_burst_has_the_m10_sentences() {
        let burst = module().burst(30, Signal::Fix);
        assert_eq!(ids(&burst), [
            "$GNRMC", "$GNVTG", "$GNGGA", "$GNGSA", "$GNGSA", "$GNGSA", "$GPGSV", "$GPGSV", "$GAGSV", "$GAGSV",
            "$GBGSV", "$GNGLL",
        ]);
        assert!(
            burst
                .lines()
                .next()
                .expect("rmc")
                .starts_with("$GNRMC,063425.00,A,3157.54342,N,")
        );
    }

    #[test]
    fn no_fix_burst_has_no_position() {
        let mut module = module();
        send(&mut module, &setup());
        let burst = module.burst(30, Signal::NoFix);
        let lines: Vec<&str> = burst.lines().collect();
        assert!(lines[0].starts_with("$GNRMC,063425.00,V,,,,,,,121125,,,N,V*"));
        assert!(lines[1].starts_with("$GNGGA,063425.00,,,,,0,00,99.99,"));
        assert!(lines[2].starts_with("$GNGSA,A,1,,,,,,,,,,,,,"));
        assert_eq!(ids(&burst).iter().filter(|id| id.ends_with("GSV")).count(), 5);
        assert!(lines.last().expect("gst").starts_with("$GNGST,063425.00,,,,,,,*"));
        assert!(!burst.contains("3157"));
    }

    #[test]
    fn silent_sends_nothing() {
        assert_eq!(module().tick(1, Signal::Silent), "");
    }

    #[test]
    fn speed_moves_the_track_clock() {
        let mut module = module();
        assert!(module.tick(5, Signal::Fix).contains("$GNRMC,063355.00,"));
        assert!(module.tick(5, Signal::Fix).contains("$GNRMC,063400.00,"));
        assert!(module.tick(100, Signal::Fix).contains("$GNRMC,063405.00,"));
        assert!(module.tick(1, Signal::Fix).contains("$GNRMC,063425.00,"));
    }

    #[test]
    fn known_keys_are_acked_and_applied() {
        let mut module = module();
        assert_eq!(send(&mut module, &setup()), [ACK]);
        let burst = module.burst(30, Signal::Fix);
        let ids = ids(&burst);
        assert!(ids.contains(&"$GNGST"));
        assert!(!ids.contains(&"$GNVTG"));
        assert!(!ids.contains(&"$GNGLL"));
        assert_eq!(ids.last(), Some(&"$GNGST"));
    }

    #[test]
    fn baud_key_is_acked() {
        let mut module = module();
        let frame = valset(&[(0x4052_0001, &115_200u32.to_le_bytes())]);
        assert_eq!(send(&mut module, &frame), [ACK]);
    }

    #[test]
    fn unknown_key_is_naked_and_nothing_applied() {
        let mut module = module();
        let frame = valset(&[(0x2091_00ca, &[0]), (0x1011_0013, &[1])]);
        assert_eq!(send(&mut module, &frame), [NAK]);
        assert!(module.burst(30, Signal::Fix).contains("$GNGLL"));
    }

    #[test]
    fn other_frames_and_garbage_get_no_answer() {
        let mut module = module();
        assert!(send(&mut module, &ubx::frame(0x0A, 0x04, &[])).is_empty());
        assert!(send(&mut module, b"$GNRMC,hello\r\n\xB5\x00\xFF").is_empty());
        let mut bad = setup();
        *bad.last_mut().expect("byte") ^= 1;
        assert!(send(&mut module, &bad).is_empty());
        assert!(module.burst(30, Signal::Fix).contains("$GNVTG"));
    }
}
