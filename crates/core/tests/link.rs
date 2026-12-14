//! The GNSS link against a fake u-blox module, on a virtual clock.

use std::collections::VecDeque;

use ariadna_core::gnss::BAUD_RATES;
use ariadna_core::gnss::BURST_GAP_MS;
use ariadna_core::gnss::GnssUpdate;
use ariadna_core::gnss::Link;
use ariadna_core::gnss::Output;
use ariadna_core::gnss::Report;
use ariadna_core::gnss::ubx;
use ariadna_core::time::Instant;

const STEP_MS: u64 = 10;

/// The sentences of one second, from `$` to the checksum, as in the merger
/// tests. The module puts its own time in place of `063425.00` and computes
/// the checksums.
const BURST: [&str; 11] = [
    "GNRMC,063425.00,A,3157.54342,N,03447.99238,E,3.511,277.07,121125,,,A,V",
    "GNGGA,063425.00,3157.54342,N,03447.99238,E,1,09,1.10,69.4,M,17.6,M,,",
    "GNGSA,A,3,02,05,13,15,,,,,,,,,1.90,1.10,1.55,1",
    "GNGSA,A,3,04,09,11,,,,,,,,,,1.90,1.10,1.55,3",
    "GNGSA,A,3,08,21,,,,,,,,,,,1.90,1.10,1.55,4",
    "GPGSV,2,1,06,02,45,123,40,05,30,210,38,13,60,045,42,15,20,300,35,1",
    "GPGSV,2,2,06,18,10,090,28,29,05,180,22,1",
    "GAGSV,2,1,05,04,50,100,41,09,35,200,39,11,25,280,36,19,15,020,30,7",
    "GAGSV,2,2,05,36,08,150,25,7",
    "GBGSV,1,1,03,08,55,060,40,21,40,240,37,26,12,330,27,1",
    "GNGST,063425.00,2.8,3.0,2.0,45.0,2.1,1.8,3.5",
];
const BURST_TIME: &str = "063425.00";
/// 06:34:25 in seconds of the day.
const FIRST_SECOND: u32 = 6 * 3600 + 34 * 60 + 25;
/// The module's own copies of the keys it acts on.
const UART1_BAUDRATE: u32 = 0x4052_0001;
const UART1OUTPROT_NMEA: u32 = 0x1074_0002;

#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
enum Answer {
    Ack,
    Nak,
    Silent,
}

/// A u-blox receiver on a UART: one burst each 1000 ms at its own baud rate,
/// and the answers to `CFG-VALSET`.
struct Module {
    rate: u32,
    answer: Answer,
    nmea: bool,
    /// A UBX NAV frame between the GGA and the first GSA.
    nav: bool,
    /// A NAV-SAT frame larger than the splitter keeps, between the last GSA
    /// and the first GSV.
    nav_sat: bool,
    /// False: the module sends nothing.
    on: bool,
    /// Random bytes that fill each second instead of the output.
    noise: bool,
    ignore_baud_key: bool,
    /// Changes one byte of one sentence of the next burst.
    corrupt_next_burst: bool,
    /// Seconds since 06:34:25.
    second: u32,
    next_burst_ms: u64,
    out: VecDeque<u8>,
    credit_bits: u64,
    seed: u32,
}

impl Module {
    fn at(rate: u32) -> Module {
        Module {
            rate,
            answer: Answer::Ack,
            nmea: true,
            nav: false,
            nav_sat: false,
            on: true,
            noise: false,
            ignore_baud_key: false,
            corrupt_next_burst: false,
            second: 0,
            next_burst_ms: 250,
            out: VecDeque::new(),
            credit_bits: 0,
            seed: 0x2545_f491,
        }
    }

    /// A power loss: the factory rate and output, the clock goes on.
    fn restart(&mut self, rate: u32) {
        *self = Module {
            second: self.second,
            next_burst_ms: self.next_burst_ms,
            ..Module::at(rate)
        };
    }

    /// The bytes that leave the module in the step that ends at `now_ms`.
    fn transmit(&mut self, now_ms: u64) -> Vec<u8> {
        if now_ms >= self.next_burst_ms {
            if self.on {
                let burst = self.burst();
                self.out.extend(burst);
            }
            self.second += 1;
            self.next_burst_ms += 1000;
        }
        if self.out.is_empty() {
            self.credit_bits = 0;
            return Vec::new();
        }
        // 10 bits for each byte (8N1).
        self.credit_bits += u64::from(self.rate) * STEP_MS / 1000;
        let n = ((self.credit_bits / 10) as usize).min(self.out.len());
        self.credit_bits %= 10;
        self.out.drain(..n).collect()
    }

    fn idle(&self) -> bool {
        self.out.is_empty()
    }

    fn burst(&mut self) -> Vec<u8> {
        if self.noise {
            let n = self.rate / 10;
            return (0..n).map(|_| self.random()).collect();
        }
        let time = time_field(self.second);
        let mut out = Vec::new();
        for (index, body) in BURST.iter().enumerate() {
            if self.nmea {
                let body = body.replace(BURST_TIME, &time);
                let mut sentence = format!("${body}*{:02X}\r\n", nmea_checksum(&body)).into_bytes();
                if self.corrupt_next_burst && index == 6 {
                    // `$GPGSV,2,...` becomes `$GPGSV,3,...`.
                    sentence[7] ^= 0x01;
                }
                out.extend(sentence);
            }
            if self.nav && index == 1 {
                let payload: Vec<u8> = (0..92).collect();
                out.extend(ubx_frame(0x01, 0x07, &payload));
            }
            if self.nav_sat && index == 4 {
                out.extend(nav_sat());
            }
        }
        self.corrupt_next_burst = false;
        out
    }

    /// A frame from the link, sent at the module's rate.
    fn receive(&mut self, frame: &[u8]) {
        let Some(keys) = valset_keys(frame) else {
            return;
        };
        if keys.contains(&(UART1OUTPROT_NMEA, 1)) {
            self.nmea = true;
        }
        if let Some(&(_, rate)) = keys.iter().find(|(key, _)| *key == UART1_BAUDRATE) {
            // The baud frame: the new rate holds from the next byte on.
            if !self.ignore_baud_key {
                self.rate = rate as u32;
            }
            return;
        }
        match self.answer {
            Answer::Ack => self.out.extend(ubx_frame(0x05, 0x01, &[0x06, 0x8A])),
            Answer::Nak => self.out.extend(ubx_frame(0x05, 0x00, &[0x06, 0x8A])),
            Answer::Silent => {}
        }
    }

    fn random(&mut self) -> u8 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as u8
    }
}

fn time_field(second: u32) -> String {
    let time = FIRST_SECOND + second;
    format!("{:02}{:02}{:02}.00", time / 3600 % 24, time / 60 % 60, time % 60)
}

fn nmea_checksum(body: &str) -> u8 {
    body.bytes().fold(0, |sum, byte| sum ^ byte)
}

fn fletcher(bytes: &[u8]) -> [u8; 2] {
    let (mut a, mut b) = (0u8, 0u8);
    for &byte in bytes {
        a = a.wrapping_add(byte);
        b = b.wrapping_add(a);
    }
    [a, b]
}

fn ubx_frame(class: u8, id: u8, payload: &[u8]) -> Vec<u8> {
    let mut frame = vec![0xB5, 0x62, class, id];
    frame.extend((payload.len() as u16).to_le_bytes());
    frame.extend(payload);
    frame.extend(fletcher(&frame[2..]));
    frame
}

/// A UBX-NAV-SAT frame of 45 satellites (548 payload bytes), as a vendor may
/// leave on. Its payload is full of `$` (`0x24`) and `\n` (`0x0A`).
fn nav_sat() -> Vec<u8> {
    let mut payload = vec![0x10, 0x27, 0x00, 0x00, 0x01, 45, 0x00, 0x00];
    for sv in 0..45u8 {
        payload.extend([sv % 7, 0x24, 0x0A, sv, 0x24, 0x00, 0x0D, 0x0A, 0x24, 0x31, 0x0A, 0x00]);
    }
    assert_eq!(payload.len(), 548);
    ubx_frame(0x01, 0x35, &payload)
}

/// The key and value pairs of a `CFG-VALSET` frame with a valid checksum.
fn valset_keys(frame: &[u8]) -> Option<Vec<(u32, u64)>> {
    let [0xB5, 0x62, 0x06, 0x8A, low, high, ..] = *frame else {
        return None;
    };
    let len = usize::from(u16::from_le_bytes([low, high]));
    if frame.len() != len + 8 || fletcher(&frame[2..6 + len]) != frame[6 + len..] {
        return None;
    }
    // Version, layer and two reserved bytes come first.
    let mut data = &frame[10..6 + len];
    let mut keys = Vec::new();
    while data.len() >= 4 {
        let key = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
        let size = match (key >> 28) & 0x7 {
            1 | 2 => 1,
            3 => 2,
            4 => 4,
            5 => 8,
            _ => return None,
        };
        let mut value = [0u8; 8];
        value[..size].copy_from_slice(data.get(4..4 + size)?);
        keys.push((key, u64::from_le_bytes(value)));
        data = &data[4 + size..];
    }
    Some(keys)
}

fn frame(keys: &[(u32, u64)]) -> Vec<u8> {
    let mut out = [0u8; ubx::MAX_FRAME];
    let len = ubx::valset(keys, &mut out).expect("frame");
    out[..len].to_vec()
}

struct Sent {
    at: u64,
    rate: u32,
    bytes: Vec<u8>,
}

/// Steps a virtual clock and carries out what the link asks for.
struct Harness {
    now: u64,
    /// The baud rate of the link's UART.
    rate: u32,
    link: Link,
    module: Module,
    reports: Vec<(u64, Report)>,
    bauds: Vec<(u64, u32)>,
    sends: Vec<Sent>,
    updates: Vec<(u64, GnssUpdate)>,
    /// The times of the last byte of each burst.
    burst_ends: Vec<u64>,
}

impl Harness {
    fn new(module: Module) -> Harness {
        let mut harness = Harness {
            now: 0,
            rate: 0,
            link: Link::new(Instant::from_millis(0)),
            module,
            reports: Vec::new(),
            bauds: Vec::new(),
            sends: Vec::new(),
            updates: Vec::new(),
            burst_ends: Vec::new(),
        };
        harness.carry_out();
        harness
    }

    fn run_for(&mut self, ms: u64) {
        for _ in 0..ms / STEP_MS {
            self.now += STEP_MS;
            self.step();
        }
    }

    fn step(&mut self) {
        let now = Instant::from_millis(self.now);
        let bytes = self.module.transmit(self.now);
        if !bytes.is_empty() {
            if self.module.idle() {
                self.burst_ends.push(self.now);
            }
            let heard: Vec<u8> = if self.rate == self.module.rate {
                bytes
            } else {
                bytes
                    .iter()
                    .map(|byte| if byte & 1 == 0 { 0x00 } else { 0xFF })
                    .collect()
            };
            self.link.received(&heard, now);
            self.carry_out();
        }
        if self.link.deadline() <= now {
            self.link.tick(now);
            self.carry_out();
        }
    }

    fn carry_out(&mut self) {
        let now = Instant::from_millis(self.now);
        while let Some(output) = self.link.poll_output() {
            match output {
                Output::SetBaud(rate) => {
                    self.rate = rate;
                    self.bauds.push((self.now, rate));
                }
                Output::Send(bytes) => {
                    let bytes = bytes.to_vec();
                    if self.rate == self.module.rate {
                        self.module.receive(&bytes);
                    }
                    self.sends.push(Sent {
                        at: self.now,
                        rate: self.rate,
                        bytes,
                    });
                    self.link.sent(now);
                }
                Output::Update(update) => self.updates.push((self.now, update)),
                Output::Report(report) => self.reports.push((self.now, report)),
            }
        }
    }

    fn reports(&self) -> Vec<Report> {
        self.reports.iter().map(|&(_, report)| report).collect()
    }

    /// The time of the last `report`.
    fn at(&self, report: Report) -> u64 {
        self.reports
            .iter()
            .rev()
            .find(|&&(_, r)| r == report)
            .map(|&(at, _)| at)
            .unwrap_or_else(|| panic!("no {report:?} in {:?}", self.reports))
    }

    fn bauds(&self) -> Vec<u32> {
        self.bauds.iter().map(|&(_, rate)| rate).collect()
    }

    fn sends_of(&self, keys: &[(u32, u64)]) -> Vec<&Sent> {
        let frame = frame(keys);
        self.sends.iter().filter(|sent| sent.bytes == frame).collect()
    }

    fn updates_after(&self, at: u64) -> Vec<(u64, GnssUpdate)> {
        self.updates.iter().copied().filter(|&(t, _)| t > at).collect()
    }

    /// One update for each burst that ended after `at`, each with the next
    /// second.
    fn assert_one_update_each_second_after(&self, at: u64) {
        let ends: Vec<u64> = self
            .burst_ends
            .iter()
            .copied()
            .filter(|&end| end >= at && end + BURST_GAP_MS <= self.now)
            .collect();
        let updates = self.updates_after(at);
        assert!(ends.len() >= 3, "bursts {ends:?}");
        assert_eq!(updates.len(), ends.len(), "updates {updates:?}, bursts {ends:?}");
        for pair in updates.windows(2) {
            assert_eq!(pair[1].0 - pair[0].0, 1_000, "{pair:?}");
            let seconds = |update: &GnssUpdate| {
                let time = update.time.expect("time");
                u32::from(time.hours()) * 3600 + u32::from(time.minutes()) * 60 + u32::from(time.seconds())
            };
            assert_eq!(seconds(&pair[1].1), seconds(&pair[0].1) + 1, "{pair:?}");
        }
        for (_, update) in &updates {
            assert!(update.position.is_some(), "{update:?}");
            assert_eq!(update.satellites_in_view, Some(14), "{update:?}");
        }
    }

    /// No bad checksum and no rejected sentence.
    fn assert_clean(&self) {
        let counts = self.link.counts();
        assert_eq!(counts.stream.bad_checksums, 0);
        assert_eq!(counts.streaming_bad_checksums, 0);
        assert_eq!(counts.rejected_sentences, 0);
    }
}

fn run(module: Module, ms: u64) -> Harness {
    let mut harness = Harness::new(module);
    harness.run_for(ms);
    harness
}

fn near(a: u64, b: u64) -> bool {
    a.abs_diff(b) <= STEP_MS
}

#[test]
fn module_at_115200_is_configured() {
    let h = run(Module::at(115_200), 10_000);
    assert_eq!(h.reports(), [Report::DataAt(115_200), Report::Configured]);
    assert!(h.at(Report::Configured) < 3_000);
    assert_eq!(h.bauds(), [115_200]);
    h.assert_one_update_each_second_after(h.at(Report::Configured));
    h.assert_clean();
}

#[test]
fn module_at_38400_is_switched() {
    let h = run(Module::at(38_400), 10_000);
    assert_eq!(h.reports(), [
        Report::DataAt(38_400),
        Report::DataAt(115_200),
        Report::Configured
    ]);
    let baud = h.sends_of(&ubx::BAUD_KEYS);
    assert_eq!(baud.len(), 1);
    assert_eq!(baud[0].rate, 38_400);
    assert_eq!(h.sends_of(&ubx::SETUP_KEYS)[0].rate, 115_200);
    assert_eq!(h.module.rate, 115_200);
    assert_eq!(h.rate, 115_200);
    h.assert_one_update_each_second_after(h.at(Report::Configured));
    h.assert_clean();
}

#[test]
fn module_at_9600_is_switched() {
    let h = run(Module::at(9_600), 10_000);
    assert_eq!(h.reports(), [
        Report::DataAt(9_600),
        Report::DataAt(115_200),
        Report::Configured
    ]);
    let baud = h.sends_of(&ubx::BAUD_KEYS);
    assert_eq!(baud.len(), 1);
    assert_eq!(baud[0].rate, 9_600);
    assert_eq!(h.module.rate, 115_200);
    assert_eq!(h.rate, 115_200);
    h.assert_one_update_each_second_after(h.at(Report::Configured));
    h.assert_clean();
}

#[test]
fn ubx_only_module_is_found() {
    let mut module = Module::at(38_400);
    module.nmea = false;
    module.nav = true;
    let h = run(module, 10_000);
    assert_eq!(h.reports(), [
        Report::DataAt(38_400),
        Report::DataAt(115_200),
        Report::Configured
    ]);
    let setup = h.sends_of(&ubx::SETUP_KEYS);
    assert_eq!(setup.len(), 1);
    assert!(h.updates.iter().all(|&(at, _)| at > setup[0].at), "{:?}", h.updates);
    // The burst that ends with the ACK has no sentence yet.
    h.assert_one_update_each_second_after(h.at(Report::Configured) + STEP_MS);
    h.assert_clean();
}

#[test]
fn module_that_keeps_its_rate_is_used_at_that_rate() {
    let mut module = Module::at(38_400);
    module.ignore_baud_key = true;
    let h = run(module, 12_000);
    assert_eq!(h.reports(), [
        Report::DataAt(38_400),
        Report::DataAt(38_400),
        Report::Configured
    ]);
    assert_eq!(h.sends_of(&ubx::BAUD_KEYS).len(), 1);
    assert_eq!(h.sends_of(&ubx::SETUP_KEYS)[0].rate, 38_400);
    assert_eq!(h.module.rate, 38_400);
    assert_eq!(h.rate, 38_400);
    h.assert_one_update_each_second_after(h.at(Report::Configured));
    h.assert_clean();
}

#[test]
fn nak_reports_and_streams() {
    let mut module = Module::at(115_200);
    module.answer = Answer::Nak;
    let h = run(module, 8_000);
    assert_eq!(h.reports(), [Report::DataAt(115_200), Report::Rejected]);
    assert_eq!(h.sends_of(&ubx::SETUP_KEYS).len(), 1);
    h.assert_one_update_each_second_after(h.at(Report::Rejected));
    h.assert_clean();
}

#[test]
fn no_answer_after_three_retries() {
    let mut module = Module::at(115_200);
    module.answer = Answer::Silent;
    let h = run(module, 10_000);
    assert_eq!(h.reports(), [Report::DataAt(115_200), Report::NoAnswer]);
    let setup = h.sends_of(&ubx::SETUP_KEYS);
    assert_eq!(setup.len(), 4);
    for pair in setup.windows(2) {
        assert!(near(pair[1].at - pair[0].at, 1_000), "{} {}", pair[0].at, pair[1].at);
    }
    assert!(near(h.at(Report::NoAnswer) - setup[3].at, 1_000));
    // Through the retries and after.
    h.assert_one_update_each_second_after(setup[0].at);
    h.assert_clean();
}

#[test]
fn no_data_reports_once_and_keeps_trying() {
    let mut module = Module::at(38_400);
    module.on = false;
    let mut h = Harness::new(module);
    h.run_for(60_000);
    assert_eq!(h.reports(), [Report::NoData]);
    let bauds = h.bauds();
    assert!(
        bauds.chunks(3).all(|cycle| cycle == &BAUD_RATES[..cycle.len()]),
        "{bauds:?}"
    );
    // Each 9600 ends a cycle.
    assert!(bauds.iter().filter(|&&rate| rate == 9_600).count() >= 6, "{bauds:?}");
    assert!(h.updates.is_empty());

    h.module.on = true;
    h.run_for(20_000);
    assert_eq!(h.reports(), [
        Report::NoData,
        Report::DataAt(38_400),
        Report::DataAt(115_200),
        Report::Configured
    ]);
    h.assert_one_update_each_second_after(h.at(Report::Configured));
    h.assert_clean();
}

#[test]
fn noise_at_every_rate_is_no_data() {
    let mut module = Module::at(38_400);
    module.noise = true;
    let h = run(module, 30_000);
    assert_eq!(h.reports(), [Report::NoData]);
    assert!(h.updates.is_empty());
    assert!(h.sends.is_empty());
    let counts = h.link.counts();
    assert_eq!(counts.stream.items, 0);
    assert!(counts.stream.skipped_bytes > 0);
    assert_eq!(counts.streaming_bad_checksums, 0);
}

#[test]
fn silence_while_streaming_restarts_the_search() {
    let mut h = run(Module::at(115_200), 5_000);
    let last_byte = *h.burst_ends.last().expect("a burst");
    h.module.on = false;
    h.run_for(12_000);
    h.module.on = true;
    h.run_for(15_000);
    // The module comes back while the search listens at 38400 and 9600, so
    // that pass ends without data.
    assert_eq!(h.reports(), [
        Report::DataAt(115_200),
        Report::Configured,
        Report::Silent,
        Report::NoData,
        Report::DataAt(115_200),
        Report::Configured
    ]);
    assert!(near(h.at(Report::Silent) - last_byte, 10_000));
    h.assert_one_update_each_second_after(h.at(Report::Configured));
    h.assert_clean();
}

#[test]
fn module_back_at_factory_rate_is_found_again() {
    // Found at 38400 and switched: the search after the silence switches it
    // again.
    let mut h = run(Module::at(38_400), 5_000);
    assert_eq!(h.module.rate, 115_200);
    h.module.restart(38_400);
    h.run_for(20_000);
    assert_eq!(h.reports(), [
        Report::DataAt(38_400),
        Report::DataAt(115_200),
        Report::Configured,
        Report::Silent,
        Report::DataAt(38_400),
        Report::DataAt(115_200),
        Report::Configured
    ]);
    assert_eq!(h.module.rate, 115_200);
    h.assert_one_update_each_second_after(h.at(Report::Configured));
    h.assert_clean();
}

#[test]
fn update_leaves_50_ms_after_the_burst() {
    let h = run(Module::at(115_200), 6_000);
    let updates = h.updates_after(h.at(Report::Configured));
    assert!(updates.len() >= 5);
    for (at, _) in updates {
        let end = h.burst_ends.iter().rev().find(|&&end| end < at).expect("burst");
        assert!(near(at - end, 50), "update at {at}, burst end at {end}");
    }
}

#[test]
fn bad_checksum_while_streaming_is_counted() {
    let mut h = run(Module::at(115_200), 3_000);
    h.module.corrupt_next_burst = true;
    h.run_for(3_000);
    assert_eq!(h.reports(), [Report::DataAt(115_200), Report::Configured]);
    let counts = h.link.counts();
    assert_eq!(counts.streaming_bad_checksums, 1);
    assert_eq!(counts.stream.bad_checksums, 1);
    assert_eq!(counts.rejected_sentences, 0);
}

#[test]
fn ubx_output_between_sentences_changes_nothing() {
    let plain = run(Module::at(115_200), 6_000);
    let mut module = Module::at(115_200);
    module.nav = true;
    let with_nav = run(module, 6_000);
    assert_eq!(with_nav.reports(), plain.reports());
    let values = |h: &Harness| h.updates.iter().map(|&(_, update)| update).collect::<Vec<_>>();
    assert!(values(&plain).len() >= 5);
    assert_eq!(values(&with_nav), values(&plain));
    // Each NAV frame is an item of its own.
    let bursts = with_nav.burst_ends.len() as u32;
    assert_eq!(
        with_nav.link.counts().stream.items,
        plain.link.counts().stream.items + bursts
    );
    with_nav.assert_clean();
}

#[test]
fn large_vendor_ubx_frames_are_skipped_whole() {
    // NAV-SAT from 3 s on, after the set-up: its payload makes no sentence and
    // no bad checksum.
    const ON_AT: u64 = 3_000;
    let plain = run(Module::at(115_200), ON_AT + 10_000);
    let mut with_sat = run(Module::at(115_200), ON_AT);
    assert_eq!(with_sat.reports(), [Report::DataAt(115_200), Report::Configured]);
    with_sat.module.nav_sat = true;
    with_sat.run_for(10_000);
    assert_eq!(with_sat.link.counts().streaming_bad_checksums, 0);
    assert_eq!(with_sat.reports(), plain.reports());
    let values = |h: &Harness| h.updates.iter().map(|&(_, update)| update).collect::<Vec<_>>();
    assert!(values(&plain).len() >= 10);
    assert_eq!(values(&with_sat), values(&plain));
    with_sat.assert_clean();
    let frames = with_sat.burst_ends.iter().filter(|&&end| end > ON_AT).count() as u32;
    assert!(frames >= 9, "{frames} frames");
    let (with_sat, plain) = (with_sat.link.counts().stream, plain.link.counts().stream);
    assert_eq!(with_sat.items, plain.items);
    assert_eq!(with_sat.skipped_bytes, plain.skipped_bytes + frames * (548 + 8));
}
