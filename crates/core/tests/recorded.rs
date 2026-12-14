//! The recorded module output in `tests/data/*.nmea` (see the README there)
//! through `Splitter` and `Merger`.

use std::collections::BTreeMap;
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

/// For each second of a log, keyed by `hhmmss`: the satellites used in its
/// GGA and the sum of its GSA lists, counted from the raw fields. A second
/// starts at the RMC or GGA with its time; the GSA after it belong to it.
fn used_by_second(log: &str) -> BTreeMap<String, (Option<u32>, u32)> {
    let mut seconds = BTreeMap::new();
    let mut second: Option<String> = None;
    for line in log.lines() {
        let data = line.split('*').next().unwrap_or(line);
        let fields: Vec<&str> = data.split(',').collect();
        let kind = fields[0].get(3..).unwrap_or("");
        if kind == "RMC" || kind == "GGA" {
            second = fields.get(1).and_then(|time| time.get(..6)).map(str::to_owned);
        }
        let Some(key) = &second else {
            continue;
        };
        let (gga, gsa) = seconds.entry(key.clone()).or_insert((None, 0));
        match kind {
            "GGA" => *gga = fields[7].parse().ok(),
            // Fields 3 to 14 are the 12 PRN slots.
            "GSA" => *gsa += fields[3..15].iter().filter(|prn| !prn.is_empty()).count() as u32,
            _ => {}
        }
    }
    seconds
}

#[test]
fn satellites_used_is_the_larger_of_gga_and_the_gsa_lists() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/max-m10s-esp32-to-gps.nmea");
    let log = fs::read_to_string(&path).expect("log");
    let seconds = used_by_second(&log);
    // The first second, full in the capture: GGA says 12, the four GSA list
    // 7 + 6 + 4 + 1.
    assert_eq!(seconds.get("071435"), Some(&(Some(12), 18)));
    let updates = replay(log.as_bytes()).updates;
    assert_eq!(updates.len(), seconds.len());
    for update in &updates {
        let time = update.time.expect("time");
        let key = format!("{:02}{:02}{:02}", time.hours(), time.minutes(), time.seconds());
        let &(gga, gsa) = seconds.get(&key).unwrap_or_else(|| panic!("no second {key}"));
        let expected = gga.unwrap_or(0).max(gsa);
        assert_eq!(update.satellites_used, Some(expected as u8), "{key}: {update:?}");
    }
    assert_eq!(updates[0].satellites_used, Some(18));
}
