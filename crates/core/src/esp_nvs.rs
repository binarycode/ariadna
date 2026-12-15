//! Pages of ESP-IDF NVS, the format of the factory data in the `nvs`
//! partition.
//!
//! A page is one flash sector. Its header (ESP-IDF `nvs_page.hpp` and
//! `nvs_types.hpp`) is 32 bytes: the page state (u32, little endian) at 0..4,
//! the sequence number at 4..8, the format version at 8, reserved bytes
//! (0xFF) at 9..28 and a CRC32 at 28..32.

use core::ops::Range;

/// The bytes of an ESP-IDF NVS page: one flash sector.
pub const PAGE_LEN: u32 = 4096;
/// The bytes of an ESP-IDF NVS page header.
pub const PAGE_HEADER_LEN: usize = 32;

const STATE: Range<usize> = 0..4;
const VERSION: usize = 8;
const RESERVED: Range<usize> = 9..28;

/// The states of a page that holds or held entries: active, full, freeing
/// and corrupt. Uninitialized (0xFFFF_FFFF) is a blank sector, and invalid (0)
/// is not a reliable sign.
const USED_STATES: [u32; 4] = [0xFFFF_FFFE, 0xFFFF_FFFC, 0xFFFF_FFF8, 0xFFFF_FFF0];
/// Format version 2 (0xFE) and version 1 (0xFF).
const VERSIONS: [u8; 2] = [0xFE, 0xFF];
const RESERVED_BYTE: u8 = 0xFF;

/// Whether `header`, the first bytes of a flash sector, is the header of a
/// used ESP-IDF NVS page: a used state, a known version and all reserved
/// bytes 0xFF. The CRC is not checked. A slice shorter than a header is not
/// one.
///
/// A page of the `sequential-storage` 8 map never matches. A page that the
/// map has used starts with its start marker, one flash word of 0x00 (4 bytes
/// on the ESP32-S3 flash region), so its state reads 0, and a page it has not
/// used is erased, so its state reads 0xFFFF_FFFF.
pub fn is_esp_idf_nvs_page(header: &[u8]) -> bool {
    let Some(header) = header.get(..PAGE_HEADER_LEN) else {
        return false;
    };
    let mut state = [0; 4];
    state.copy_from_slice(&header[STATE]);
    USED_STATES.contains(&u32::from_le_bytes(state))
        && VERSIONS.contains(&header[VERSION])
        && header[RESERVED].iter().all(|&byte| byte == RESERVED_BYTE)
}

#[cfg(test)]
mod tests {
    use super::PAGE_HEADER_LEN;
    use super::USED_STATES;
    use super::VERSIONS;
    use super::is_esp_idf_nvs_page;

    /// A header with this state and version, sequence number 1 and a CRC
    /// that is not checked.
    fn header(state: u32, version: u8) -> [u8; PAGE_HEADER_LEN] {
        let mut header = [0xFF; PAGE_HEADER_LEN];
        header[0..4].copy_from_slice(&state.to_le_bytes());
        header[4..8].copy_from_slice(&1u32.to_le_bytes());
        header[8] = version;
        header[28..32].copy_from_slice(&0x1234_5678u32.to_le_bytes());
        header
    }

    #[test]
    fn each_used_state_with_each_version_is_a_page() {
        for state in USED_STATES {
            for version in VERSIONS {
                assert!(is_esp_idf_nvs_page(&header(state, version)), "{state:#x} {version:#x}");
            }
        }
    }

    #[test]
    fn a_whole_sector_is_read_by_its_first_bytes() {
        let mut sector = [0xFF; 4096];
        sector[..PAGE_HEADER_LEN].copy_from_slice(&header(0xFFFF_FFFE, 0xFE));
        assert!(is_esp_idf_nvs_page(&sector));
    }

    #[test]
    fn a_blank_sector_is_not_a_page() {
        assert!(!is_esp_idf_nvs_page(&[0xFF; PAGE_HEADER_LEN]));
    }

    #[test]
    fn an_all_zero_sector_is_not_a_page() {
        assert!(!is_esp_idf_nvs_page(&[0; PAGE_HEADER_LEN]));
    }

    #[test]
    fn a_sequential_storage_page_is_not_a_page() {
        // The start marker, then the header of an item: data CRC, length 3,
        // the CRC of the length, then the key and a u16 value.
        let mut page = [0xFF; PAGE_HEADER_LEN];
        page[0..4].copy_from_slice(&[0; 4]);
        page[4..8].copy_from_slice(&0x0BAD_CAFEu32.to_le_bytes());
        page[8..10].copy_from_slice(&3u16.to_le_bytes());
        page[10..12].copy_from_slice(&[0x5A, 0xA5]);
        page[12..15].copy_from_slice(&[1, 0x2C, 0x01]);
        assert!(!is_esp_idf_nvs_page(&page));
    }

    #[test]
    fn a_wrong_version_is_not_a_page() {
        assert!(!is_esp_idf_nvs_page(&header(0xFFFF_FFFE, 0xFD)));
        assert!(!is_esp_idf_nvs_page(&header(0xFFFF_FFFE, 0x00)));
    }

    #[test]
    fn a_reserved_byte_that_is_not_ff_is_not_a_page() {
        for index in 9..28 {
            let mut header = header(0xFFFF_FFFC, 0xFE);
            header[index] = 0xFE;
            assert!(!is_esp_idf_nvs_page(&header), "byte {index}");
        }
    }

    #[test]
    fn an_unused_state_is_not_a_page() {
        assert!(!is_esp_idf_nvs_page(&header(0xFFFF_FFFF, 0xFE)));
        assert!(!is_esp_idf_nvs_page(&header(0, 0xFE)));
    }

    #[test]
    fn a_short_slice_is_not_a_page() {
        let header = header(0xFFFF_FFFE, 0xFE);
        assert!(!is_esp_idf_nvs_page(&header[..PAGE_HEADER_LEN - 1]));
        assert!(!is_esp_idf_nvs_page(&[]));
    }
}
