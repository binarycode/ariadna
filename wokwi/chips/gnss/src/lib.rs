//! The GNSS chip for Wokwi: a fake u-blox M10 that replays a bike ride as
//! NMEA bursts and answers the UBX set-up frames. The model is plain Rust with
//! no Wokwi calls.
//!
//! The chip keeps its own NMEA writer, UBX parser and key IDs on purpose. It
//! models the module on its own, so a bug in `ariadna-core` is not mirrored
//! here.

#[cfg(target_arch = "wasm32")]
mod chip;
mod module;
mod nmea;
mod queue;
mod track;
mod ubx;

pub use module::Module;
pub use nmea::Signal;
pub use queue::WriteQueue;
pub use track::Sample;
pub use track::Track;

/// The cleaned ride, heart rate removed.
pub const MORNING_RIDE: &str = include_str!("../morning-ride.gpx");

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub enum Error {
    /// The GPX text is not a track this chip can replay.
    Gpx(&'static str),
}
