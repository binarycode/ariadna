use super::stream::UbxFrame;
use crate::Error;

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

pub const BAUD_RATE: u32 = 115_200;

pub const BAUD_KEYS: [(u32, u64); 1] = [(UART1_BAUDRATE, BAUD_RATE as u64)];

pub const SETUP_KEYS: [(u32, u64); 13] = [
    (RATE_MEAS, 1000),
    (RATE_NAV, 1),
    (NMEA_PROTVER, 42),
    (UART1INPROT_UBX, 1),
    (UART1OUTPROT_UBX, 1),
    (UART1OUTPROT_NMEA, 1),
    (MSGOUT_RMC, 1),
    (MSGOUT_GGA, 1),
    (MSGOUT_GSA, 1),
    (MSGOUT_GSV, 1),
    (MSGOUT_GST, 1),
    (MSGOUT_VTG, 0),
    (MSGOUT_GLL, 0),
];

pub const MAX_FRAME: usize = 8 + 512;

pub const CLASS_CFG: u8 = 0x06;
pub const ID_VALSET: u8 = 0x8A;
const CLASS_ACK: u8 = 0x05;
const ID_NAK: u8 = 0x00;
const ID_ACK: u8 = 0x01;
const LAYER_RAM: u8 = 0x01;

pub fn checksum(class_to_payload_end: &[u8]) -> [u8; 2] {
    let mut a = 0u8;
    let mut b = 0u8;
    for &byte in class_to_payload_end {
        a = a.wrapping_add(byte);
        b = b.wrapping_add(a);
    }
    [a, b]
}

/// Writes the header and the checksum around a payload of `len` bytes that
/// already sits at `out[6..]`. `out` holds at least `len + 8` bytes.
fn finish(class: u8, id: u8, len: usize, out: &mut [u8]) -> usize {
    out[0] = 0xB5;
    out[1] = 0x62;
    out[2] = class;
    out[3] = id;
    out[4..6].copy_from_slice(&(len as u16).to_le_bytes());
    let sum = checksum(&out[2..6 + len]);
    out[6 + len..8 + len].copy_from_slice(&sum);
    len + 8
}

pub fn encode(class: u8, id: u8, payload: &[u8], out: &mut [u8]) -> Result<usize, Error> {
    if out.len() < payload.len() + 8 || payload.len() > u16::MAX as usize {
        return Err(Error::BufferTooSmall);
    }
    out[6..6 + payload.len()].copy_from_slice(payload);
    Ok(finish(class, id, payload.len(), out))
}

pub fn valset(keys: &[(u32, u64)], out: &mut [u8]) -> Result<usize, Error> {
    // The payload goes straight to `out[6..]`, so `finish` can frame it.
    let mut len = 0;
    let mut put = |bytes: &[u8], out: &mut [u8]| -> Result<(), Error> {
        let at = 6 + len;
        let end = at + bytes.len();
        if end + 2 > out.len() {
            return Err(Error::BufferTooSmall);
        }
        out[at..end].copy_from_slice(bytes);
        len += bytes.len();
        Ok(())
    };
    put(&[0x00, LAYER_RAM, 0x00, 0x00], out)?;
    for &(key, value) in keys {
        let size = match (key >> 28) & 0x7 {
            1 | 2 => 1,
            3 => 2,
            4 => 4,
            5 => 8,
            _ => return Err(Error::UnknownKeySize(key)),
        };
        put(&key.to_le_bytes(), out)?;
        put(&value.to_le_bytes()[..size], out)?;
    }
    if len > u16::MAX as usize {
        return Err(Error::BufferTooSmall);
    }
    Ok(finish(CLASS_CFG, ID_VALSET, len, out))
}

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub enum Ack {
    Ack { class: u8, id: u8 },
    Nak { class: u8, id: u8 },
}

pub fn ack(frame: &UbxFrame) -> Option<Ack> {
    if frame.class != CLASS_ACK {
        return None;
    }
    let &[class, id] = frame.payload else {
        return None;
    };
    match frame.id {
        ID_ACK => Some(Ack::Ack { class, id }),
        ID_NAK => Some(Ack::Nak { class, id }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gnss::Item;
    use crate::gnss::Splitter;

    #[test]
    fn baud_frame() {
        let mut out = [0u8; MAX_FRAME];
        let len = valset(&BAUD_KEYS, &mut out).unwrap();
        assert_eq!(&out[..len], &[
            0xB5, 0x62, 0x06, 0x8A, 0x0C, 0x00, 0x00, 0x01, 0x00, 0x00, 0x01, 0x00, 0x52, 0x40, 0x00, 0xC2, 0x01, 0x00,
            0xF3, 0xA5
        ]);
    }

    const SETUP_FRAME: [u8; 79] = [
        0xB5, 0x62, 0x06, 0x8A, 0x47, 0x00, 0x00, 0x01, 0x00, 0x00, 0x01, 0x00, 0x21, 0x30, 0xE8, 0x03, 0x02, 0x00,
        0x21, 0x30, 0x01, 0x00, 0x01, 0x00, 0x93, 0x20, 0x2A, 0x01, 0x00, 0x73, 0x10, 0x01, 0x01, 0x00, 0x74, 0x10,
        0x01, 0x02, 0x00, 0x74, 0x10, 0x01, 0xAC, 0x00, 0x91, 0x20, 0x01, 0xBB, 0x00, 0x91, 0x20, 0x01, 0xC0, 0x00,
        0x91, 0x20, 0x01, 0xC5, 0x00, 0x91, 0x20, 0x01, 0xD4, 0x00, 0x91, 0x20, 0x01, 0xB1, 0x00, 0x91, 0x20, 0x00,
        0xCA, 0x00, 0x91, 0x20, 0x00, 0xF0, 0x22,
    ];

    #[test]
    fn setup_frame() {
        let mut out = [0u8; MAX_FRAME];
        let len = valset(&SETUP_KEYS, &mut out).unwrap();
        assert_eq!(&out[..len], &SETUP_FRAME);
    }

    #[test]
    fn encode_frames_a_payload() {
        let mut out = [0u8; 16];
        let len = encode(0x05, 0x01, &[0x06, 0x8A], &mut out).unwrap();
        assert_eq!(&out[..len], &[
            0xB5, 0x62, 0x05, 0x01, 0x02, 0x00, 0x06, 0x8A, 0x98, 0xC1
        ]);
        assert_eq!(
            encode(0x05, 0x01, &[0x06, 0x8A], &mut [0u8; 9]),
            Err(Error::BufferTooSmall)
        );
    }

    #[test]
    fn ack_and_nak_decode() {
        let frame = |class, id, payload| UbxFrame { class, id, payload };
        assert_eq!(
            ack(&frame(0x05, 0x01, &[0x06, 0x8A])),
            Some(Ack::Ack { class: 0x06, id: 0x8A })
        );
        assert_eq!(
            ack(&frame(0x05, 0x00, &[0x06, 0x8A])),
            Some(Ack::Nak { class: 0x06, id: 0x8A })
        );
        assert_eq!(ack(&frame(0x06, 0x01, &[0x06, 0x8A])), None);
        assert_eq!(ack(&frame(0x05, 0x01, &[0x06, 0x8A, 0x00])), None);
    }

    #[test]
    fn unknown_key_size_is_an_error() {
        let mut out = [0u8; MAX_FRAME];
        assert_eq!(valset(&[(0x0000_0001, 1)], &mut out), Err(Error::UnknownKeySize(1)));
    }

    #[test]
    fn small_buffer_is_an_error() {
        assert_eq!(valset(&SETUP_KEYS, &mut [0u8; 20]), Err(Error::BufferTooSmall));
    }

    #[test]
    fn frames_pass_the_splitter() {
        let mut out = [0u8; MAX_FRAME];
        let len = valset(&SETUP_KEYS, &mut out).unwrap();
        let mut splitter = Splitter::new();
        let mut seen = 0;
        for &byte in &out[..len] {
            if let Some(item) = splitter.push(byte) {
                seen += 1;
                let Item::Ubx(frame) = item else {
                    panic!("expected a UBX frame");
                };
                assert_eq!((frame.class, frame.id, frame.payload.len()), (0x06, 0x8A, 71));
            }
        }
        assert_eq!(seen, 1);
    }
}
