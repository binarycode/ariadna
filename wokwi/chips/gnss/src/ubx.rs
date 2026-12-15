//! The UBX side of the module: a frame parser, the `CFG-VALSET` reader and
//! the answer frames. The key IDs are the chip's own copy.

pub const CLASS_CFG: u8 = 0x06;
pub const ID_VALSET: u8 = 0x8A;
const CLASS_ACK: u8 = 0x05;
const ID_NAK: u8 = 0x00;
const ID_ACK: u8 = 0x01;

pub const UART1_BAUDRATE: u32 = 0x4052_0001;
pub const RATE_MEAS: u32 = 0x3021_0001;
pub const RATE_NAV: u32 = 0x3021_0002;
pub const NMEA_PROTVER: u32 = 0x2093_0001;
pub const UART1INPROT_UBX: u32 = 0x1073_0001;
pub const UART1OUTPROT_UBX: u32 = 0x1074_0001;
pub const UART1OUTPROT_NMEA: u32 = 0x1074_0002;
pub const MSGOUT_RMC: u32 = 0x2091_00ac;
pub const MSGOUT_GGA: u32 = 0x2091_00bb;
pub const MSGOUT_GSA: u32 = 0x2091_00c0;
pub const MSGOUT_GSV: u32 = 0x2091_00c5;
pub const MSGOUT_GST: u32 = 0x2091_00d4;
pub const MSGOUT_VTG: u32 = 0x2091_00b1;
pub const MSGOUT_GLL: u32 = 0x2091_00ca;

/// Every key the chip knows. The others get `ACK-NAK`.
pub const KNOWN_KEYS: [u32; 14] = [
    UART1_BAUDRATE,
    RATE_MEAS,
    RATE_NAV,
    NMEA_PROTVER,
    UART1INPROT_UBX,
    UART1OUTPROT_UBX,
    UART1OUTPROT_NMEA,
    MSGOUT_RMC,
    MSGOUT_GGA,
    MSGOUT_GSA,
    MSGOUT_GSV,
    MSGOUT_GST,
    MSGOUT_VTG,
    MSGOUT_GLL,
];

/// The longest payload the parser keeps. A longer frame is dropped.
const MAX_PAYLOAD: usize = 1024;

pub fn checksum(bytes: &[u8]) -> [u8; 2] {
    let (mut a, mut b) = (0u8, 0u8);
    for &byte in bytes {
        a = a.wrapping_add(byte);
        b = b.wrapping_add(a);
    }
    [a, b]
}

pub fn frame(class: u8, id: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![0xB5, 0x62, class, id];
    out.extend_from_slice(&(payload.len() as u16).to_le_bytes());
    out.extend_from_slice(payload);
    let sum = checksum(&out[2..]);
    out.extend_from_slice(&sum);
    out
}

/// `ACK-ACK` or `ACK-NAK` of a frame.
pub fn answer(accepted: bool, class: u8, id: u8) -> Vec<u8> {
    frame(CLASS_ACK, if accepted { ID_ACK } else { ID_NAK }, &[class, id])
}

#[derive(Debug)]
#[derive(Clone)]
#[derive(PartialEq)]
pub struct Frame {
    pub class: u8,
    pub id: u8,
    pub payload: Vec<u8>,
}

#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
enum State {
    Sync1,
    Sync2,
    Class,
    Id,
    LengthLow,
    LengthHigh,
    Payload,
    SumA,
    SumB,
}

/// Finds UBX frames in the bytes the firmware sends. Other bytes and frames
/// with a bad checksum are dropped.
pub struct Parser {
    state: State,
    body: Vec<u8>,
    length: usize,
    sum_a: u8,
}

impl Default for Parser {
    fn default() -> Parser {
        Parser {
            state: State::Sync1,
            body: Vec::new(),
            length: 0,
            sum_a: 0,
        }
    }
}

impl Parser {
    /// The frame that this byte completes, if any.
    pub fn push(&mut self, byte: u8) -> Option<Frame> {
        match self.state {
            State::Sync1 => {
                if byte == 0xB5 {
                    self.state = State::Sync2;
                }
            }
            State::Sync2 => {
                self.state = match byte {
                    0x62 => {
                        self.body.clear();
                        State::Class
                    }
                    0xB5 => State::Sync2,
                    _ => State::Sync1,
                };
            }
            State::Class => {
                self.body.push(byte);
                self.state = State::Id;
            }
            State::Id => {
                self.body.push(byte);
                self.state = State::LengthLow;
            }
            State::LengthLow => {
                self.body.push(byte);
                self.length = usize::from(byte);
                self.state = State::LengthHigh;
            }
            State::LengthHigh => {
                self.body.push(byte);
                self.length |= usize::from(byte) << 8;
                self.state = if self.length > MAX_PAYLOAD {
                    State::Sync1
                } else if self.length == 0 {
                    State::SumA
                } else {
                    State::Payload
                };
            }
            State::Payload => {
                self.body.push(byte);
                if self.body.len() == 4 + self.length {
                    self.state = State::SumA;
                }
            }
            State::SumA => {
                self.sum_a = byte;
                self.state = State::SumB;
            }
            State::SumB => {
                self.state = State::Sync1;
                if checksum(&self.body) == [self.sum_a, byte] {
                    return Some(Frame {
                        class: self.body[0],
                        id: self.body[1],
                        payload: self.body[4..].to_vec(),
                    });
                }
            }
        }
        None
    }
}

/// The key and value of each item of a `CFG-VALSET`. `None` when the version
/// is not 0, an item is cut short or a key is unknown.
pub fn valset_items(payload: &[u8]) -> Option<Vec<(u32, u64)>> {
    let (&version, mut rest) = payload.split_first()?;
    if version != 0 || rest.len() < 3 {
        return None;
    }
    rest = &rest[3..];
    let mut items = Vec::new();
    while !rest.is_empty() {
        let key = u32::from_le_bytes(rest.get(..4)?.try_into().ok()?);
        if !KNOWN_KEYS.contains(&key) {
            return None;
        }
        let size = match (key >> 28) & 0x7 {
            1 | 2 => 1,
            3 => 2,
            4 => 4,
            _ => return None,
        };
        let mut value = [0u8; 8];
        value[..size].copy_from_slice(rest.get(4..4 + size)?);
        items.push((key, u64::from_le_bytes(value)));
        rest = &rest[4 + size..];
    }
    Some(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(parser: &mut Parser, bytes: &[u8]) -> Vec<Frame> {
        bytes.iter().filter_map(|&byte| parser.push(byte)).collect()
    }

    #[test]
    fn frame_round_trips_through_the_parser() {
        let bytes = frame(0x06, 0x8A, &[1, 2, 3]);
        let mut parser = Parser::default();
        let frames = feed(&mut parser, &bytes);
        assert_eq!(frames, [Frame {
            class: 0x06,
            id: 0x8A,
            payload: vec![1, 2, 3]
        }]);
    }

    #[test]
    fn garbage_and_bad_checksums_give_no_frame() {
        let mut parser = Parser::default();
        let mut bad = frame(0x06, 0x8A, &[1, 2, 3]);
        *bad.last_mut().expect("byte") ^= 0xFF;
        assert!(feed(&mut parser, &bad).is_empty());
        assert!(feed(&mut parser, b"$GNRMC,junk\r\n\xB5\xB5\x00").is_empty());
        let good = frame(0x0A, 0x04, &[]);
        assert_eq!(feed(&mut parser, &good).len(), 1);
    }

    #[test]
    fn answers_match_the_manual_layout() {
        assert_eq!(answer(true, 0x06, 0x8A), [
            0xB5, 0x62, 0x05, 0x01, 0x02, 0x00, 0x06, 0x8A, 0x98, 0xC1
        ]);
        assert_eq!(answer(false, 0x06, 0x8A), [
            0xB5, 0x62, 0x05, 0x00, 0x02, 0x00, 0x06, 0x8A, 0x97, 0xBC
        ]);
    }
}
