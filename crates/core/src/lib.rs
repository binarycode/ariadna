#![cfg_attr(not(test), no_std)]

pub mod app;
pub mod battery;
pub mod buttons;
pub mod crlf;
pub mod esp_nvs;
pub mod geo;
pub mod gnss;
pub mod settings;
pub mod time;
pub mod units;

use core::fmt;

#[derive(Debug)]
#[derive(PartialEq)]
pub enum Error {
    BufferTooSmall,
    UnknownKeySize(u32),
    InvalidSetting { key: u8 },
}

pub struct Banner<'a> {
    pub version: &'a str,
}

impl fmt::Display for Banner<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Ariadna {}", self.version)
    }
}

#[cfg(test)]
mod tests {
    use super::Banner;

    #[test]
    fn banner_shows_name_and_version() {
        let banner = Banner { version: "0.1.0" };
        assert_eq!(banner.to_string(), "Ariadna 0.1.0");
    }
}
