//! The link to the GNSS module (design 4.6): finds its baud rate, switches it
//! to 115200, sets it up with `CFG-VALSET`, then streams [`GnssUpdate`]s.
//!
//! The link does no IO. The firmware feeds it the bytes that it reads
//! ([`Link::received`]), calls [`Link::tick`] once [`Link::deadline`] has
//! passed, and carries out each [`Output`] of [`Link::poll_output`], oldest
//! first, before the next call.

use super::GnssUpdate;
use super::Item;
use super::Merger;
use super::Splitter;
use super::StreamCounts;
use super::ubx;
use super::ubx::Ack;
use crate::time::Instant;

/// How long the search listens at each rate.
pub const LISTEN_MS: u64 = 1_500;
/// The wait after the baud frame has left, before the UART switches.
pub const SWITCH_PAUSE_MS: u64 = 100;
/// How long the link waits for the answer to the set-up frame.
pub const ACK_TIMEOUT_MS: u64 = 1_000;
/// Set-up frames sent again without an answer, after the first one.
pub const SETUP_RETRIES: u32 = 3;
/// No valid item for this long while streaming starts a new search.
pub const STREAM_SILENCE_MS: u64 = 10_000;
/// The wait after a search without data at any rate.
pub const NO_DATA_PAUSE_MS: u64 = 5_000;
/// No byte for this long ends the burst of a second.
pub const BURST_GAP_MS: u64 = 50;
/// The rates of the search, in order.
pub const BAUD_RATES: [u32; 3] = [115_200, 38_400, 9_600];

/// Outputs held at most. One call queues at most two outputs that are not
/// updates, so a caller that takes them all after each call loses none.
const QUEUE: usize = 8;
const NEVER: Instant = Instant::from_millis(u64::MAX);

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub enum Output<'a> {
    /// Set the UART to this rate.
    SetBaud(u32),
    /// Send these bytes, then call [`Link::sent`].
    Send(&'a [u8]),
    Update(GnssUpdate),
    /// Log this, once.
    Report(Report),
}

/// A change of state, for the log.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
pub enum Report {
    /// A valid item came at this rate: `gnss: data at N baud`.
    DataAt(u32),
    /// `ACK-ACK` for the set-up: `gnss: configured`.
    Configured,
    /// `ACK-NAK` for the set-up: `gnss: set-up rejected`.
    Rejected,
    /// No answer to any set-up frame: `gnss: no answer to set-up`.
    NoAnswer,
    /// No valid item for [`STREAM_SILENCE_MS`]: `gnss: silent`.
    Silent,
    /// No valid item at any rate: `gnss: no data`.
    NoData,
}

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub struct LinkCounts {
    pub stream: StreamCounts,
    /// Sentences that the merger rejects or that M2 does not use.
    pub rejected_sentences: u32,
    /// Bad checksums since the first update at the rate in use: lost bytes.
    pub streaming_bad_checksums: u32,
}

#[derive(Clone)]
#[derive(Copy)]
enum State {
    /// Step 1: listening at `BAUD_RATES[index]`.
    Listening { index: usize, until: Instant },
    /// No data at any rate: waiting before the next search.
    Pausing { until: Instant },
    /// Step 2: the baud frame is on its way out.
    SendingBaud,
    /// Step 2: the baud frame has left, and the module switches.
    Switching { until: Instant },
    /// Step 3: set-up frame number `sends` is on its way out.
    SendingSetup { sends: u32 },
    /// Step 3: waiting for the answer to set-up frame number `sends`.
    AwaitingAck { sends: u32, until: Instant },
    /// Step 4.
    Streaming,
}

#[derive(Clone)]
#[derive(Copy)]
enum Queued {
    SetBaud(u32),
    /// The frame in `Link::frame`.
    Send,
    Update(GnssUpdate),
    Report(Report),
}

pub struct Link {
    state: State,
    /// The rate of the UART.
    rate: u32,
    splitter: Splitter,
    merger: Merger,
    /// A sentence went to the merger since the last end of burst.
    burst_open: bool,
    last_byte: Instant,
    last_item: Instant,
    /// The rate of the module before the last baud frame. A module found
    /// there again kept it, and is set up at that rate.
    switched_from: Option<u32>,
    no_data_reported: bool,
    /// An update went out since the last [`Report::DataAt`].
    updated: bool,
    streaming_bad_checksums: u32,
    frame: [u8; ubx::MAX_FRAME],
    frame_len: usize,
    queue: [Queued; QUEUE],
    queued: usize,
}

impl Link {
    /// The first output is `SetBaud(115_200)`.
    pub fn new(now: Instant) -> Link {
        let mut link = Link {
            state: State::Streaming,
            rate: BAUD_RATES[0],
            splitter: Splitter::new(),
            merger: Merger::new(),
            burst_open: false,
            last_byte: now,
            last_item: now,
            switched_from: None,
            no_data_reported: false,
            updated: false,
            streaming_bad_checksums: 0,
            frame: [0; ubx::MAX_FRAME],
            frame_len: 0,
            queue: [Queued::SetBaud(0); QUEUE],
            queued: 0,
        };
        link.search(0, now);
        link
    }

    pub fn received(&mut self, bytes: &[u8], now: Instant) {
        if bytes.is_empty() {
            return;
        }
        self.last_byte = now;
        let pausing = matches!(self.state, State::Pausing { .. });
        for &byte in bytes {
            let bad_checksums = self.splitter.counts().bad_checksums;
            let (update, answer) = match self.splitter.push(byte) {
                None => {
                    if self.splitter.counts().bad_checksums > bad_checksums && self.counting() {
                        self.streaming_bad_checksums = self.streaming_bad_checksums.saturating_add(1);
                    }
                    continue;
                }
                Some(_) if pausing => continue,
                Some(Item::Nmea(sentence)) => {
                    self.burst_open = true;
                    (self.merger.sentence(sentence), None)
                }
                Some(Item::Ubx(frame)) => (None, ubx::ack(&frame)),
            };
            self.item(update, answer, now);
        }
    }

    /// The last [`Output::Send`] has left the UART.
    pub fn sent(&mut self, now: Instant) {
        match self.state {
            State::SendingBaud => {
                self.state = State::Switching {
                    until: now.add_millis(SWITCH_PAUSE_MS),
                }
            }
            State::SendingSetup { sends } => {
                self.state = State::AwaitingAck {
                    sends,
                    until: now.add_millis(ACK_TIMEOUT_MS),
                }
            }
            _ => {}
        }
    }

    /// Called once [`Link::deadline`] has passed.
    pub fn tick(&mut self, now: Instant) {
        if self.burst_open && now >= self.last_byte.add_millis(BURST_GAP_MS) {
            self.burst_open = false;
            if let Some(update) = self.merger.end_of_burst() {
                self.update(update);
            }
        }
        match self.state {
            State::Listening { index, until } if now >= until => {
                if index + 1 < BAUD_RATES.len() {
                    self.search(index + 1, now);
                } else {
                    if !self.no_data_reported {
                        self.no_data_reported = true;
                        self.report(Report::NoData);
                    }
                    self.state = State::Pausing {
                        until: now.add_millis(NO_DATA_PAUSE_MS),
                    };
                }
            }
            // After a switch, the search starts at 115200 again; a module
            // that kept its rate is found further on.
            State::Pausing { until } | State::Switching { until } if now >= until => self.search(0, now),
            State::AwaitingAck { sends, until } if now >= until => {
                if sends <= SETUP_RETRIES {
                    self.send_setup(sends + 1);
                } else {
                    self.stream(Report::NoAnswer);
                }
            }
            State::Streaming if now >= self.last_item.add_millis(STREAM_SILENCE_MS) => {
                self.report(Report::Silent);
                // A second still open after 10 s without a valid item is
                // stale: it goes nowhere.
                self.burst_open = false;
                self.merger.end_of_burst();
                self.switched_from = None;
                self.search(0, now);
            }
            _ => {}
        }
    }

    /// The latest time for the next [`Link::tick`].
    pub fn deadline(&self) -> Instant {
        let state = match self.state {
            State::Listening { until, .. }
            | State::Pausing { until }
            | State::Switching { until }
            | State::AwaitingAck { until, .. } => until,
            State::Streaming => self.last_item.add_millis(STREAM_SILENCE_MS),
            State::SendingBaud | State::SendingSetup { .. } => NEVER,
        };
        if self.burst_open {
            state.min(self.last_byte.add_millis(BURST_GAP_MS))
        } else {
            state
        }
    }

    /// The next queued output, oldest first.
    pub fn poll_output(&mut self) -> Option<Output<'_>> {
        if self.queued == 0 {
            return None;
        }
        let next = self.queue[0];
        self.queue.copy_within(1..self.queued, 0);
        self.queued -= 1;
        Some(match next {
            Queued::SetBaud(rate) => Output::SetBaud(rate),
            Queued::Send => Output::Send(&self.frame[..self.frame_len]),
            Queued::Update(update) => Output::Update(update),
            Queued::Report(report) => Output::Report(report),
        })
    }

    pub fn counts(&self) -> LinkCounts {
        LinkCounts {
            stream: self.splitter.counts(),
            rejected_sentences: self.merger.rejected(),
            streaming_bad_checksums: self.streaming_bad_checksums,
        }
    }

    /// A valid NMEA sentence or UBX frame; `update` is the second that the
    /// sentence closed.
    fn item(&mut self, update: Option<GnssUpdate>, answer: Option<Ack>, now: Instant) {
        self.last_item = now;
        match (self.state, answer) {
            (State::Listening { .. }, _) => self.found(),
            (
                State::AwaitingAck { .. },
                Some(Ack::Ack {
                    class: ubx::CLASS_CFG,
                    id: ubx::ID_VALSET,
                }),
            ) => self.stream(Report::Configured),
            (
                State::AwaitingAck { .. },
                Some(Ack::Nak {
                    class: ubx::CLASS_CFG,
                    id: ubx::ID_VALSET,
                }),
            ) => self.stream(Report::Rejected),
            _ => {}
        }
        if let Some(update) = update {
            self.update(update);
        }
    }

    fn found(&mut self) {
        self.report(Report::DataAt(self.rate));
        self.no_data_reported = false;
        self.updated = false;
        if self.rate == ubx::BAUD_RATE || self.switched_from == Some(self.rate) {
            self.send_setup(1);
        } else {
            self.switched_from = Some(self.rate);
            self.send(&ubx::BAUD_KEYS);
            self.state = State::SendingBaud;
        }
    }

    fn search(&mut self, index: usize, now: Instant) {
        self.rate = BAUD_RATES[index];
        self.splitter.reset();
        self.push(Queued::SetBaud(self.rate));
        self.state = State::Listening {
            index,
            until: now.add_millis(LISTEN_MS),
        };
    }

    fn send_setup(&mut self, sends: u32) {
        self.send(&ubx::SETUP_KEYS);
        self.state = State::SendingSetup { sends };
    }

    fn send(&mut self, keys: &[(u32, u64)]) {
        // Cannot fail: fixed keys and a buffer of `MAX_FRAME` bytes. An empty
        // frame would only go unanswered.
        self.frame_len = ubx::valset(keys, &mut self.frame).unwrap_or(0);
        self.push(Queued::Send);
    }

    fn stream(&mut self, report: Report) {
        self.report(report);
        self.state = State::Streaming;
    }

    fn update(&mut self, update: GnssUpdate) {
        self.updated = true;
        self.push(Queued::Update(update));
    }

    fn report(&mut self, report: Report) {
        self.push(Queued::Report(report));
    }

    /// Bad checksums count as lost bytes once an update has gone out at the
    /// rate that the set-up uses. Garbage at a wrong rate never counts.
    fn counting(&self) -> bool {
        self.updated
            && matches!(
                self.state,
                State::SendingSetup { .. } | State::AwaitingAck { .. } | State::Streaming
            )
    }

    fn push(&mut self, next: Queued) {
        if self.queued == QUEUE {
            // Only a caller that falls behind fills the queue: the oldest
            // update gives way.
            let oldest = self
                .queue
                .iter()
                .position(|queued| matches!(queued, Queued::Update(_)))
                .unwrap_or(0);
            self.queue.copy_within(oldest + 1.., oldest);
            self.queued -= 1;
        }
        self.queue[self.queued] = next;
        self.queued += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::BAUD_RATES;
    use super::BURST_GAP_MS;
    use super::LISTEN_MS;
    use super::Link;
    use super::NO_DATA_PAUSE_MS;
    use super::Output;
    use super::Report;
    use super::STREAM_SILENCE_MS;
    use super::SWITCH_PAUSE_MS;
    use crate::time::Instant;

    const ACK: [u8; 10] = [0xB5, 0x62, 0x05, 0x01, 0x02, 0x00, 0x06, 0x8A, 0x98, 0xC1];

    fn gga(second: u32) -> Vec<u8> {
        let body = format!("GNGGA,0634{second:02}.00,3157.54342,N,03447.99238,E,1,09,1.10,69.4,M,17.6,M,,");
        let sum = body.bytes().fold(0, |sum, byte| sum ^ byte);
        format!("${body}*{sum:02X}\r\n").into_bytes()
    }

    /// A GGA whose checksum does not match.
    fn bad_gga() -> Vec<u8> {
        let mut sentence = gga(0);
        sentence[8] ^= 0x01;
        sentence
    }

    /// Takes all outputs; returns the reports and the number of updates.
    fn drain(link: &mut Link) -> (Vec<Report>, usize) {
        let mut reports = Vec::new();
        let mut updates = 0;
        while let Some(output) = link.poll_output() {
            match output {
                Output::Report(report) => reports.push(report),
                Output::Update(_) => updates += 1,
                Output::SetBaud(_) | Output::Send(_) => {}
            }
        }
        (reports, updates)
    }

    #[test]
    fn garbage_at_a_wrong_rate_never_counts() {
        let mut now = Instant::from_millis(0);
        let mut link = Link::new(now);
        now = now.add_millis(LISTEN_MS);
        link.tick(now);
        link.received(&[gga(0), gga(1)].concat(), now);
        assert_eq!(drain(&mut link), (vec![Report::DataAt(38_400)], 1));
        // The baud frame has left, and the module has switched.
        link.sent(now);
        link.received(&bad_gga(), now);
        assert_eq!(link.counts().stream.bad_checksums, 1);
        assert_eq!(link.counts().streaming_bad_checksums, 0);

        now = now.add_millis(SWITCH_PAUSE_MS);
        link.tick(now);
        // The end of the burst at 38400.
        assert_eq!(drain(&mut link), (vec![], 1));
        link.received(&gga(2), now);
        link.sent(now);
        link.received(&[&ACK[..], &gga(3)].concat(), now);
        assert_eq!(drain(&mut link), (vec![Report::DataAt(115_200), Report::Configured], 1));
        link.received(&bad_gga(), now);
        assert_eq!(link.counts().streaming_bad_checksums, 1);

        // Silent: the search hears garbage.
        now = now.add_millis(STREAM_SILENCE_MS);
        link.tick(now);
        assert_eq!(drain(&mut link), (vec![Report::Silent], 1));
        link.received(&bad_gga(), now);
        assert_eq!(link.counts().stream.bad_checksums, 3);
        assert_eq!(link.counts().streaming_bad_checksums, 1);
    }

    #[test]
    fn ack_before_the_set_up_has_left_is_not_its_answer() {
        let now = Instant::from_millis(0);
        let mut link = Link::new(now);
        // An ACK of the baud frame, late, in the read that finds 115200.
        link.received(&[&gga(0)[..], &ACK].concat(), now);
        assert_eq!(drain(&mut link), (vec![Report::DataAt(115_200)], 0));
        link.sent(now);
        link.received(&ACK, now);
        assert_eq!(drain(&mut link), (vec![Report::Configured], 0));
    }

    #[test]
    fn second_still_open_at_the_silence_is_dropped() {
        let mut now = Instant::from_millis(0);
        let mut link = Link::new(now);
        link.received(&gga(0), now);
        link.sent(now);
        link.received(&[&ACK[..], &gga(1)].concat(), now);
        assert_eq!(drain(&mut link), (vec![Report::DataAt(115_200), Report::Configured], 1));
        // Garbage without a pause of 50 ms keeps second 1 open.
        let mut updates = 0;
        loop {
            now = now.add_millis(BURST_GAP_MS - 10);
            link.received(&[0x00], now);
            if link.deadline() <= now {
                link.tick(now);
            }
            let (reports, n) = drain(&mut link);
            updates += n;
            if !reports.is_empty() {
                assert_eq!(reports, [Report::Silent]);
                break;
            }
        }
        now = now.add_millis(BURST_GAP_MS);
        link.tick(now);
        updates += drain(&mut link).1;
        // The module is back: its first sentence closes no stale second.
        link.received(&gga(5), now);
        assert_eq!(drain(&mut link), (vec![Report::DataAt(115_200)], 0));
        assert_eq!(updates, 0);
    }

    #[test]
    fn data_in_the_no_data_pause_waits_for_the_next_search() {
        let mut now = Instant::from_millis(0);
        let mut link = Link::new(now);
        for _ in BAUD_RATES {
            now = now.add_millis(LISTEN_MS);
            link.tick(now);
        }
        assert_eq!(drain(&mut link), (vec![Report::NoData], 0));
        link.received(&[gga(0), gga(1)].concat(), now);
        link.tick(now.add_millis(BURST_GAP_MS));
        assert_eq!(link.poll_output(), None);
        assert_eq!(link.deadline(), now.add_millis(NO_DATA_PAUSE_MS));
    }

    #[test]
    fn full_queue_drops_the_oldest_update() {
        let now = Instant::from_millis(0);
        let mut link = Link::new(now);
        assert_eq!(link.poll_output(), Some(Output::SetBaud(115_200)));
        // Eleven seconds in one read: each new time closes a second.
        let bytes: Vec<u8> = (0..11).flat_map(gga).collect();
        link.received(&bytes, now);
        assert_eq!(link.poll_output(), Some(Output::Report(Report::DataAt(115_200))));
        assert!(matches!(link.poll_output(), Some(Output::Send(_))));
        let mut seconds = Vec::new();
        while let Some(output) = link.poll_output() {
            let Output::Update(update) = output else {
                panic!("{output:?}");
            };
            seconds.push(update.time.expect("time").seconds());
        }
        assert_eq!(seconds, [4, 5, 6, 7, 8, 9]);
    }
}
