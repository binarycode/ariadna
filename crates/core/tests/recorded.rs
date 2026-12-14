//! The recorded module output in `tests/data/*.nmea` (see the README there)
//! through `Splitter` and `Merger`.

use std::fs;
use std::path::Path;

use ariadna_core::gnss::Fix;
use ariadna_core::gnss::GnssUpdate;
use ariadna_core::gnss::Item;
use ariadna_core::gnss::Merger;
use ariadna_core::gnss::Splitter;

struct Replay {
    updates: Vec<GnssUpdate>,
    bad_checksums: u32,
    rejected: u32,
    /// Seconds of log: a log at 1 Hz holds one RMC for each second.
    seconds: usize,
}

/// Feeds the log line by line, each line ending in `\r\n` as the module sends
/// it. The burst ends before each RMC, the first sentence of a u-blox burst,
/// and at the end of the log: this suits logs with and without GST.
fn replay(log: &[u8]) -> Replay {
    let mut splitter = Splitter::new();
    let mut merger = Merger::new();
    let mut updates = Vec::new();
    let mut seconds = 0;
    for line in log.split(|&byte| byte == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        for &byte in line.iter().chain(b"\r\n") {
            let Some(Item::Nmea(sentence)) = splitter.push(byte) else {
                continue;
            };
            if sentence.get(3..6) == Some(b"RMC") {
                seconds += 1;
                updates.extend(merger.end_of_burst());
            }
            updates.extend(merger.sentence(sentence));
        }
    }
    updates.extend(merger.end_of_burst());
    Replay {
        updates,
        bad_checksums: splitter.counts().bad_checksums,
        rejected: merger.rejected(),
        seconds,
    }
}

#[test]
fn recorded_logs_parse_cleanly() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let mut logs = 0;
    for entry in fs::read_dir(&dir).expect("tests/data") {
        let path = entry.expect("directory entry").path();
        if path.extension().is_none_or(|extension| extension != "nmea") {
            continue;
        }
        logs += 1;
        let name = path.display();
        let replay = replay(&fs::read(&path).expect("log"));
        println!(
            "{name}: {} s, {} updates, {} bad checksums, {} rejected sentences",
            replay.seconds,
            replay.updates.len(),
            replay.bad_checksums,
            replay.rejected
        );
        assert_eq!(replay.bad_checksums, 0, "{name}: bad checksums");
        assert!(replay.seconds > 0, "{name}: no RMC");
        // At least one update for each 1.5 s of log.
        assert!(
            3 * replay.updates.len() >= 2 * replay.seconds,
            "{name}: {} updates in {} s",
            replay.updates.len(),
            replay.seconds
        );
        for update in &replay.updates {
            if update.fix != Fix::NoFix {
                let position = update
                    .position
                    .unwrap_or_else(|| panic!("{name}: fix without position {update:?}"));
                assert!(position.latitude.abs() <= 90.0, "{name}: {update:?}");
                assert!(position.longitude.abs() <= 180.0, "{name}: {update:?}");
                assert!(
                    update.satellites_in_view.is_some(),
                    "{name}: fix without satellites in view {update:?}"
                );
            }
            if let (Some(used), Some(in_view)) = (update.satellites_used, update.satellites_in_view) {
                assert!(used <= in_view, "{name}: {update:?}");
            }
        }
    }
    assert!(logs > 0, "no logs in {}", dir.display());
}
