//! Splits the UART byte stream of the GNSS module into checked NMEA sentences
//! and UBX frames.

/// Bytes of a sentence from `$` to the last checksum digit.
pub const MAX_SENTENCE: usize = 120;
/// Largest UBX payload that the splitter accepts.
pub const MAX_UBX_PAYLOAD: usize = 512;
/// Largest UBX payload that the splitter skips whole, without looking for
/// items in it. A larger length skips only the header, so a false `B5 62` in
/// noise hides at most this many bytes.
const MAX_SKIPPED_UBX_PAYLOAD: usize = 4096;

const UBX_HEADER: usize = 6;
const BUFFER: usize = UBX_HEADER + MAX_UBX_PAYLOAD + 2;
const SYNC_1: u8 = 0xB5;
const SYNC_2: u8 = 0x62;

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub struct UbxFrame<'a> {
    pub class: u8,
    pub id: u8,
    pub payload: &'a [u8],
}

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub enum Item<'a> {
    /// The sentence from `$` to the two checksum digits, without `\r\n`.
    Nmea(&'a [u8]),
    Ubx(UbxFrame<'a>),
}

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Default)]
pub struct StreamCounts {
    pub items: u32,
    pub bad_checksums: u32,
    pub skipped_bytes: u32,
}

#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
enum State {
    Idle,
    Nmea,
    Ubx,
    /// The rest of a UBX frame too large to keep: `left` bytes to skip.
    SkipUbx {
        left: usize,
    },
}

enum Done {
    Nmea(usize),
    Ubx(usize),
}

pub struct Splitter {
    buf: [u8; BUFFER],
    len: usize,
    state: State,
    counts: StreamCounts,
}

impl Splitter {
    pub const fn new() -> Splitter {
        Splitter {
            buf: [0; BUFFER],
            len: 0,
            state: State::Idle,
            counts: StreamCounts {
                items: 0,
                bad_checksums: 0,
                skipped_bytes: 0,
            },
        }
    }

    pub fn counts(&self) -> StreamCounts {
        self.counts
    }

    /// Drops a partial item. The counts stay.
    pub fn reset(&mut self) {
        self.state = State::Idle;
        self.len = 0;
    }

    pub fn push(&mut self, byte: u8) -> Option<Item<'_>> {
        let done = match self.state {
            State::Idle => {
                self.idle(byte);
                None
            }
            State::Nmea => self.nmea(byte),
            State::Ubx => self.ubx(byte),
            State::SkipUbx { left } => {
                self.skip(1);
                self.state = if left > 1 {
                    State::SkipUbx { left: left - 1 }
                } else {
                    State::Idle
                };
                None
            }
        }?;
        self.counts.items = self.counts.items.saturating_add(1);
        match done {
            Done::Nmea(len) => Some(Item::Nmea(&self.buf[..len])),
            Done::Ubx(payload_len) => Some(Item::Ubx(UbxFrame {
                class: self.buf[2],
                id: self.buf[3],
                payload: &self.buf[UBX_HEADER..UBX_HEADER + payload_len],
            })),
        }
    }

    fn skip(&mut self, n: usize) {
        self.counts.skipped_bytes = self.counts.skipped_bytes.saturating_add(n as u32);
    }

    fn idle(&mut self, byte: u8) {
        match byte {
            b'$' => {
                self.state = State::Nmea;
                self.buf[0] = byte;
                self.len = 1;
            }
            SYNC_1 => {
                self.state = State::Ubx;
                self.buf[0] = byte;
                self.len = 1;
            }
            _ => self.skip(1),
        }
    }

    fn nmea(&mut self, byte: u8) -> Option<Done> {
        if byte == b'$' {
            self.skip(self.len);
            self.idle(byte);
            return None;
        }
        // The longest line: the sentence and `\r\n`.
        if self.len == MAX_SENTENCE + 2 {
            self.skip(self.len + 1);
            self.reset();
            return None;
        }
        self.buf[self.len] = byte;
        self.len += 1;
        if byte != b'\n' {
            return None;
        }
        let len = self.len;
        self.reset();
        let line = &self.buf[..len];
        if len < 6 || line[len - 2] != b'\r' {
            // A bare `\n` inside the sentence is not a line end; treat as
            // malformed.
            self.counts.bad_checksums = self.counts.bad_checksums.saturating_add(1);
            return None;
        }
        let sentence = &line[..len - 2];
        let star = sentence.len() - 3;
        let valid = sentence[star] == b'*'
            && match (hex(sentence[star + 1]), hex(sentence[star + 2])) {
                (Some(high), Some(low)) => sentence[1..star].iter().fold(0, |x, b| x ^ b) == (high << 4 | low),
                _ => false,
            };
        if valid {
            Some(Done::Nmea(len - 2))
        } else {
            self.counts.bad_checksums = self.counts.bad_checksums.saturating_add(1);
            None
        }
    }

    fn ubx(&mut self, byte: u8) -> Option<Done> {
        if self.len == 1 && byte != SYNC_2 {
            self.skip(1);
            self.reset();
            self.idle(byte);
            return None;
        }
        self.buf[self.len] = byte;
        self.len += 1;
        if self.len < UBX_HEADER {
            return None;
        }
        let payload_len = usize::from(self.buf[4]) | usize::from(self.buf[5]) << 8;
        if payload_len > MAX_UBX_PAYLOAD {
            self.skip(UBX_HEADER);
            self.reset();
            // A vendor frame (NAV-SAT, NAV-SIG, RXM) goes whole: its binary
            // payload holds `$` and `\n`, which would make false sentences.
            if payload_len <= MAX_SKIPPED_UBX_PAYLOAD {
                self.state = State::SkipUbx { left: payload_len + 2 };
            }
            return None;
        }
        if self.len < UBX_HEADER + payload_len + 2 {
            return None;
        }
        self.reset();
        let (mut a, mut b) = (0u8, 0u8);
        for &x in &self.buf[2..UBX_HEADER + payload_len] {
            a = a.wrapping_add(x);
            b = b.wrapping_add(a);
        }
        if self.buf[UBX_HEADER + payload_len] == a && self.buf[UBX_HEADER + payload_len + 1] == b {
            Some(Done::Ubx(payload_len))
        } else {
            self.counts.bad_checksums = self.counts.bad_checksums.saturating_add(1);
            None
        }
    }
}

impl Default for Splitter {
    fn default() -> Splitter {
        Splitter::new()
    }
}

fn hex(digit: u8) -> Option<u8> {
    match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'A'..=b'F' => Some(digit - b'A' + 10),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::Item;
    use super::Splitter;
    use super::StreamCounts;

    const GST: &[u8] = b"$GPGST,082356.00,1.8,,,,1.7,1.3,2.2*7E\r\n";
    const ACK: &[u8] = &[0xB5, 0x62, 0x05, 0x01, 0x02, 0x00, 0x06, 0x8A, 0x98, 0xC1];

    #[derive(Debug)]
    #[derive(PartialEq)]
    enum OwnedItem {
        Nmea(Vec<u8>),
        Ubx { class: u8, id: u8, payload: Vec<u8> },
    }

    fn items(bytes: &[u8]) -> (Vec<OwnedItem>, StreamCounts) {
        let mut splitter = Splitter::new();
        let mut out = Vec::new();
        for &byte in bytes {
            match splitter.push(byte) {
                Some(Item::Nmea(s)) => out.push(OwnedItem::Nmea(s.to_vec())),
                Some(Item::Ubx(f)) => out.push(OwnedItem::Ubx {
                    class: f.class,
                    id: f.id,
                    payload: f.payload.to_vec(),
                }),
                None => {}
            }
        }
        (out, splitter.counts())
    }

    fn gst_item() -> OwnedItem {
        OwnedItem::Nmea(GST[..GST.len() - 2].to_vec())
    }

    fn ack_item() -> OwnedItem {
        OwnedItem::Ubx {
            class: 0x05,
            id: 0x01,
            payload: vec![0x06, 0x8A],
        }
    }

    #[test]
    fn nmea_sentence_without_line_end() {
        let (got, counts) = items(GST);
        assert_eq!(got, vec![gst_item()]);
        assert_eq!(counts, StreamCounts {
            items: 1,
            bad_checksums: 0,
            skipped_bytes: 0
        });
    }

    #[test]
    fn lower_case_checksum_digits_are_accepted() {
        let (got, counts) = items(b"$GPGSA,A,3,23,29,07,08,09,18,26,28,,,,,1.94,1.18,1.54,1*1a\r\n");
        assert_eq!(got.len(), 0);
        assert_eq!(counts.bad_checksums, 1);
        let (got, _) = items(b"$GPGSA,A,3,23,29,07,08,09,18,26,28,,,,,1.94,1.18,1.54,1*10\r\n");
        assert_eq!(got.len(), 1);
        let (got, _) = items(b"$GPGSV,3,1,09,09,,,17,10,,,40,12,,,49,13,,,35,1*6f\r\n");
        assert_eq!(got.len(), 1);
    }

    #[test]
    fn sentence_without_checksum_is_counted() {
        let (got, counts) = items(b"$GPGST,1,2\r\n");
        assert!(got.is_empty());
        assert_eq!(counts.bad_checksums, 1);
    }

    #[test]
    fn ubx_frame() {
        let (got, counts) = items(ACK);
        assert_eq!(got, vec![ack_item()]);
        assert_eq!(counts, StreamCounts {
            items: 1,
            bad_checksums: 0,
            skipped_bytes: 0
        });
    }

    #[test]
    fn mixed_stream_keeps_the_order() {
        let bytes = [GST, ACK, GST].concat();
        let (got, counts) = items(&bytes);
        assert_eq!(got, vec![gst_item(), ack_item(), gst_item()]);
        assert_eq!(counts.items, 3);
    }

    #[test]
    fn bad_nmea_checksum_is_counted() {
        let mut bytes = GST.to_vec();
        bytes[GST.len() - 3] = b'F';
        let (got, counts) = items(&bytes);
        assert!(got.is_empty());
        assert_eq!(counts, StreamCounts {
            items: 0,
            bad_checksums: 1,
            skipped_bytes: 0
        });
    }

    #[test]
    fn bad_ubx_checksum_is_counted() {
        let mut bytes = ACK.to_vec();
        bytes[9] = 0xC2;
        let (got, counts) = items(&bytes);
        assert!(got.is_empty());
        assert_eq!(counts, StreamCounts {
            items: 0,
            bad_checksums: 1,
            skipped_bytes: 0
        });
    }

    #[test]
    fn garbage_between_items_is_skipped() {
        let bytes = [b"\x00\xffxyz".as_slice(), GST].concat();
        let (got, counts) = items(&bytes);
        assert_eq!(got, vec![gst_item()]);
        assert_eq!(counts.skipped_bytes, 5);
    }

    #[test]
    fn new_dollar_restarts_a_sentence() {
        let bytes = [b"$GPGS".as_slice(), GST].concat();
        let (got, counts) = items(&bytes);
        assert_eq!(got, vec![gst_item()]);
        assert_eq!(counts.skipped_bytes, 5);
    }

    #[test]
    fn sentence_longer_than_120_bytes_is_skipped() {
        let mut bytes = b"$".to_vec();
        bytes.extend([b'A'; 130]);
        bytes.extend(b"\r\n");
        bytes.extend(GST);
        let (got, counts) = items(&bytes);
        assert_eq!(got, vec![gst_item()]);
        assert_eq!(counts.skipped_bytes, 133);
    }

    #[test]
    fn ubx_length_over_512_is_skipped() {
        // A whole frame of 513 payload bytes whose payload holds `$` and `\n`:
        // nothing in it is read as a sentence.
        let mut frame = vec![0xB5, 0x62, 0x01, 0x35, 0x01, 0x02];
        frame.extend((0..513).map(|i| [b'$', b'G', b'P', b',', b'\r', b'\n', 0x24, 0x0A][i % 8]));
        let (mut a, mut b) = (0u8, 0u8);
        for &x in &frame[2..] {
            a = a.wrapping_add(x);
            b = b.wrapping_add(a);
        }
        frame.extend([a, b]);
        let bytes = [&frame[..], GST].concat();
        let (got, counts) = items(&bytes);
        assert_eq!(got, vec![gst_item()]);
        assert_eq!(counts, StreamCounts {
            items: 1,
            bad_checksums: 0,
            skipped_bytes: 6 + 513 + 2
        });
    }

    #[test]
    fn ubx_length_over_4096_skips_the_header_only() {
        // `B5 62` in noise with a length of 4097: only the header goes, and
        // the sentence right after it is found.
        let bytes = [&[0xB5, 0x62, 0x06, 0x8A, 0x01, 0x10][..], GST].concat();
        let (got, counts) = items(&bytes);
        assert_eq!(got, vec![gst_item()]);
        assert_eq!(counts, StreamCounts {
            items: 1,
            bad_checksums: 0,
            skipped_bytes: 6
        });
    }

    #[test]
    fn lone_sync_byte_is_skipped() {
        let bytes = [&[0xB5][..], GST].concat();
        let (got, counts) = items(&bytes);
        assert_eq!(got, vec![gst_item()]);
        assert_eq!(counts.skipped_bytes, 1);
    }

    #[test]
    fn ubx_frame_with_the_largest_payload() {
        let mut frame = vec![0xB5, 0x62, 0x01, 0x02, 0x00, 0x02];
        frame.extend([7u8; 512]);
        let (mut a, mut b) = (0u8, 0u8);
        for &x in &frame[2..] {
            a = a.wrapping_add(x);
            b = b.wrapping_add(a);
        }
        frame.extend([a, b]);
        let (got, counts) = items(&frame);
        assert_eq!(got.len(), 1);
        assert_eq!(counts.items, 1);
    }

    #[test]
    fn reset_drops_a_partial_item() {
        let mut splitter = Splitter::new();
        for &byte in &GST[..20] {
            assert!(splitter.push(byte).is_none());
        }
        splitter.reset();
        let mut n = 0;
        for &byte in GST {
            if splitter.push(byte).is_some() {
                n += 1;
            }
        }
        assert_eq!(n, 1);
        assert_eq!(splitter.counts().items, 1);
    }
}
