use ariadna_chip_gnss::MORNING_RIDE;
use ariadna_chip_gnss::Module;
use ariadna_chip_gnss::Signal;
use ariadna_chip_gnss::Track;
use ariadna_core::gnss::Date;
use ariadna_core::gnss::Fix;
use ariadna_core::gnss::GnssUpdate;
use ariadna_core::gnss::Item;
use ariadna_core::gnss::Merger;
use ariadna_core::gnss::Splitter;
use ariadna_core::gnss::TimeOfDay;
use ariadna_core::gnss::ubx::SETUP_KEYS;
use ariadna_core::gnss::ubx::valset;

/// A module after the set-up of the firmware, and its burst at second 30.
fn ride_burst() -> String {
    let mut module = Module::new(Track::parse(MORNING_RIDE).expect("track"));
    let mut frame = [0u8; 256];
    let len = valset(&SETUP_KEYS, &mut frame).expect("set-up frame");
    let answers: Vec<Vec<u8>> = frame[..len].iter().filter_map(|&byte| module.receive(byte)).collect();
    assert_eq!(answers.len(), 1);
    module.burst(30, Signal::Fix)
}

#[test]
fn ride_second_parses_in_core() {
    let burst = ride_burst();
    let mut splitter = Splitter::new();
    let mut merger = Merger::new();
    let mut updates: Vec<GnssUpdate> = Vec::new();
    for &byte in burst.as_bytes() {
        if let Some(Item::Nmea(sentence)) = splitter.push(byte) {
            updates.extend(merger.sentence(sentence));
        }
    }
    updates.extend(merger.end_of_burst());

    let [update] = updates.as_slice() else {
        panic!("one update, got {updates:?}");
    };
    assert_eq!(update.date, Date::new(2025, 11, 12));
    assert_eq!(update.time, TimeOfDay::new(6, 34, 25));
    assert_eq!(update.fix, Fix::ThreeD);
    let position = update.position.expect("position");
    assert!((position.latitude - 31.959_057).abs() < 1e-6);
    assert!((position.longitude - 34.799_873).abs() < 1e-6);
    assert_eq!(update.altitude_m, Some(69.4));
    assert!((update.speed_mps.expect("speed") - 1.806).abs() < 0.01);
    assert!((update.course_deg.expect("course") - 277.07).abs() < 0.1);
    assert!((update.accuracy_m.expect("accuracy") - 2.766).abs() < 0.01);
    assert_eq!(update.satellites_used, Some(9));
    assert_eq!(update.satellites_in_view, Some(14));
    assert_eq!(splitter.counts().bad_checksums, 0);
    assert_eq!(merger.rejected(), 0);
}

/// The reference Position screen is drawn from this file, and the Wokwi
/// scenario compares the simulated screen with that reference, so the file is
/// exactly the burst of the chip. `ARIADNA_BLESS=1` writes it.
#[test]
fn ride_second_matches_the_ui_fixture() {
    let path = format!(
        "{}/../../../crates/ui/tests/data/position_ride.nmea",
        env!("CARGO_MANIFEST_DIR")
    );
    let burst = ride_burst();
    if std::env::var_os("ARIADNA_BLESS").is_some_and(|value| value == "1") {
        std::fs::write(&path, &burst).expect("write fixture");
        return;
    }
    let fixture = std::fs::read_to_string(&path).expect("fixture, run with ARIADNA_BLESS=1");
    assert_eq!(burst, fixture);
}
