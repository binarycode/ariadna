//! Debounce and press decoding for the three buttons.
//!
//! The decoder works on the times of the edges, never on the time it is
//! called, so edges read late give the same presses.

use crate::time::Instant;

/// A burst of edges ends this long after its last edge.
pub const DEBOUNCE_MS: u64 = 20;
/// A press held this long from its first edge is a long press.
pub const LONG_PRESS_MS: u64 = 1_000;

/// Undelivered events kept for each button: two whole presses.
const QUEUE: usize = 4;

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
pub enum Button {
    Up,
    Down,
    Mode,
}

impl Button {
    pub fn name(self) -> &'static str {
        match self {
            Button::Up => "up",
            Button::Down => "down",
            Button::Mode => "mode",
        }
    }

    fn index(self) -> usize {
        match self {
            Button::Up => 0,
            Button::Down => 1,
            Button::Mode => 2,
        }
    }
}

/// An edge on a button pin, with the level read right after it.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
pub struct ButtonEdge {
    pub button: Button,
    pub pressed: bool,
    pub at: Instant,
}

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
pub enum ButtonEvent {
    Down(Button),
    Short(Button),
    Long(Button),
}

/// Edges of one button that are less than the debounce time apart.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
struct Burst {
    first: Instant,
    last: Instant,
    pressed: bool,
}

impl Burst {
    fn end(self) -> Instant {
        self.last.add_millis(DEBOUNCE_MS)
    }
}

/// The debounced level of one button.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
enum Level {
    Released,
    /// `long` is when the long press is due, `None` once it came.
    Pressed {
        long: Option<Instant>,
    },
}

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
struct Pending {
    event: ButtonEvent,
    due: Instant,
}

/// Decided events of one button, oldest first.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
struct Queue {
    items: [Option<Pending>; QUEUE],
}

impl Queue {
    const EMPTY: Queue = Queue { items: [None; QUEUE] };

    fn front(&self) -> Option<Pending> {
        self.items[0]
    }

    fn pop(&mut self) -> Option<Pending> {
        let front = self.items[0].take();
        self.items.rotate_left(1);
        front
    }

    /// Adds `event`. A full queue first drops its oldest press: the oldest
    /// event, and the `Short` or `Long` that ends it when that was a `Down`.
    fn push(&mut self, event: ButtonEvent, due: Instant) {
        if self.items[QUEUE - 1].is_some() {
            let dropped = self.pop().map(|pending| pending.event);
            let next = self.front().map(|pending| pending.event);
            if let (Some(ButtonEvent::Down(_)), Some(ButtonEvent::Short(_) | ButtonEvent::Long(_))) = (dropped, next) {
                self.pop();
            }
        }
        if let Some(slot) = self.items.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some(Pending { event, due });
        }
    }
}

/// The decoder state of one button.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
struct Track {
    button: Button,
    level: Level,
    burst: Option<Burst>,
    queue: Queue,
}

impl Track {
    const fn new(button: Button) -> Track {
        Track {
            button,
            level: Level::Released,
            burst: None,
            queue: Queue::EMPTY,
        }
    }

    /// When the long press is due, if no burst that began before it can still
    /// turn it into a short press.
    fn long_due(&self) -> Option<Instant> {
        let Level::Pressed { long: Some(long) } = self.level else {
            return None;
        };
        match self.burst {
            Some(burst) if burst.first < long => None,
            _ => Some(long),
        }
    }

    /// Takes the earliest decision due at or before `until`, and queues its
    /// event if it has one. `false` when there is no such decision.
    fn step(&mut self, until: Instant) -> bool {
        if let Some(long) = self.long_due()
            && long <= until
        {
            self.queue.push(ButtonEvent::Long(self.button), long);
            self.level = Level::Pressed { long: None };
            return true;
        }
        match self.burst {
            Some(burst) if burst.end() <= until => {
                self.burst = None;
                self.end_burst(burst);
                true
            }
            _ => false,
        }
    }

    /// Takes every decision due at or before `until`.
    fn settle(&mut self, until: Instant) {
        while self.step(until) {}
    }

    /// Takes the next event due at or before `now`, and no decision after it,
    /// so that edges fed later can still decide the rest.
    fn next(&mut self, now: Instant) -> Option<Pending> {
        while self.queue.front().is_none() && self.step(now) {}
        self.queue.front().filter(|pending| pending.due <= now)?;
        self.queue.pop()
    }

    /// Applies a burst that has ended. If a long press is still to come, the
    /// burst began before it was due: otherwise `step` queued it first.
    fn end_burst(&mut self, burst: Burst) {
        let end = burst.end();
        match (self.level, burst.pressed) {
            (Level::Released, true) => {
                self.queue.push(ButtonEvent::Down(self.button), end);
                let long = burst.first.add_millis(LONG_PRESS_MS).max(end);
                self.level = Level::Pressed { long: Some(long) };
            }
            (Level::Pressed { long: Some(_) }, false) => {
                self.queue.push(ButtonEvent::Short(self.button), end);
                self.level = Level::Released;
            }
            (Level::Pressed { long: Some(long) }, true) => {
                self.level = Level::Pressed {
                    long: Some(long.max(end)),
                };
            }
            (Level::Pressed { long: None }, false) => self.level = Level::Released,
            (Level::Released, false) | (Level::Pressed { long: None }, true) => {}
        }
    }

    fn edge(&mut self, pressed: bool, at: Instant) {
        self.settle(at);
        self.burst = Some(match self.burst {
            Some(burst) => Burst {
                last: at,
                pressed,
                ..burst
            },
            None => Burst {
                first: at,
                last: at,
                pressed,
            },
        });
    }

    fn deadline(&self) -> Option<Instant> {
        let queued = self.queue.front().map(|pending| pending.due);
        let burst_end = self.burst.map(Burst::end);
        [queued, burst_end, self.long_due()].into_iter().flatten().min()
    }
}

/// Turns the edges of the three buttons into presses.
///
/// Each button is decoded on its own. A burst of edges ends
/// [`DEBOUNCE_MS`] after its last edge, and the button then takes the level
/// of that edge. A burst that ends pressed gives `Down` at its end, and the
/// press counts from its first edge. `Long` comes [`LONG_PRESS_MS`] after
/// the press, unless a burst began before then: that burst gives `Short` if
/// it ends released, and moves `Long` to its end if that is later. The
/// release of a long press gives nothing.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
pub struct Decoder {
    tracks: [Track; 3],
}

impl Decoder {
    /// A decoder with all buttons released.
    pub const fn new() -> Decoder {
        Decoder {
            tracks: [
                Track::new(Button::Up),
                Track::new(Button::Down),
                Track::new(Button::Mode),
            ],
        }
    }

    /// Takes the next edge. Edges come in time order.
    pub fn edge(&mut self, edge: ButtonEdge) {
        self.tracks[edge.button.index()].edge(edge.pressed, edge.at);
    }

    /// The earliest event due at or before `now`. Call again until `None`.
    /// Ties go to Up, then Down, then Mode.
    ///
    /// The events come from the edges fed so far. Only the returned event is
    /// decided: a `Short` or `Long` that is due but not yet returned still
    /// takes edges fed after this call, but a returned event stays. With no
    /// event due, the decisions that give no event are taken up to `now`.
    pub fn poll(&mut self, now: Instant) -> Option<ButtonEvent> {
        let mut earliest: Option<(usize, Track, Pending)> = None;
        for (index, track) in self.tracks.iter().enumerate() {
            let mut after = *track;
            if let Some(pending) = after.next(now)
                && earliest.is_none_or(|(_, _, best)| pending.due < best.due)
            {
                earliest = Some((index, after, pending));
            }
        }
        match earliest {
            Some((index, after, pending)) => {
                self.tracks[index] = after;
                Some(pending.event)
            }
            None => {
                for track in &mut self.tracks {
                    track.settle(now);
                }
                None
            }
        }
    }

    /// When the next event can be due, or `None` with nothing to wait for.
    pub fn deadline(&self) -> Option<Instant> {
        self.tracks.iter().filter_map(Track::deadline).min()
    }

    /// Whether a button is debounced down, as decided by `edge` and `poll` so
    /// far. A burst that has ended keeps its level until a `poll` at or after
    /// its end, which `deadline` asks for.
    pub fn any_down(&self) -> bool {
        self.tracks
            .iter()
            .any(|track| matches!(track.level, Level::Pressed { .. }))
    }
}

impl Default for Decoder {
    fn default() -> Decoder {
        Decoder::new()
    }
}

#[cfg(test)]
mod tests {
    use super::Button;
    use super::ButtonEdge;
    use super::ButtonEvent;
    use super::Decoder;
    use crate::time::Instant;

    fn t(ms: u64) -> Instant {
        Instant::from_millis(ms)
    }

    fn edge(button: Button, pressed: bool, ms: u64) -> ButtonEdge {
        ButtonEdge {
            button,
            pressed,
            at: t(ms),
        }
    }

    fn drain(decoder: &mut Decoder, ms: u64) -> Vec<ButtonEvent> {
        let mut events = Vec::new();
        while let Some(event) = decoder.poll(t(ms)) {
            events.push(event);
        }
        events
    }

    #[test]
    fn clean_short_press() {
        let mut d = Decoder::new();
        d.edge(edge(Button::Up, true, 0));
        d.edge(edge(Button::Up, false, 200));
        assert_eq!(drain(&mut d, 220), [
            ButtonEvent::Down(Button::Up),
            ButtonEvent::Short(Button::Up)
        ]);
    }

    #[test]
    fn long_press_fires_at_one_second_while_held() {
        let mut d = Decoder::new();
        d.edge(edge(Button::Mode, true, 0));
        assert_eq!(drain(&mut d, 999), [ButtonEvent::Down(Button::Mode)]);
        assert_eq!(d.deadline(), Some(t(1_000)));
        assert_eq!(drain(&mut d, 1_000), [ButtonEvent::Long(Button::Mode)]);
        d.edge(edge(Button::Mode, false, 1_500));
        assert!(drain(&mut d, 1_600).is_empty());
    }

    #[test]
    fn bounce_gives_one_press() {
        let mut d = Decoder::new();
        for (pressed, ms) in [(true, 0), (false, 3), (true, 5), (false, 8), (true, 12)] {
            d.edge(edge(Button::Up, pressed, ms));
        }
        for (pressed, ms) in [(false, 300), (true, 304), (false, 309)] {
            d.edge(edge(Button::Up, pressed, ms));
        }
        assert_eq!(drain(&mut d, 400), [
            ButtonEvent::Down(Button::Up),
            ButtonEvent::Short(Button::Up)
        ]);
    }

    #[test]
    fn long_press_counts_from_the_first_edge() {
        let mut d = Decoder::new();
        d.edge(edge(Button::Up, true, 0));
        d.edge(edge(Button::Up, false, 4));
        d.edge(edge(Button::Up, true, 15));
        assert_eq!(drain(&mut d, 999), [ButtonEvent::Down(Button::Up)]);
        assert_eq!(drain(&mut d, 1_000), [ButtonEvent::Long(Button::Up)]);
    }

    #[test]
    fn glitch_shorter_than_the_debounce_gives_nothing() {
        let mut d = Decoder::new();
        d.edge(edge(Button::Down, true, 0));
        d.edge(edge(Button::Down, false, 10));
        assert!(drain(&mut d, 100).is_empty());
    }

    #[test]
    fn late_processing_keeps_edge_times() {
        let mut d = Decoder::new();
        d.edge(edge(Button::Mode, true, 0));
        d.edge(edge(Button::Mode, false, 300));
        assert_eq!(drain(&mut d, 2_000), [
            ButtonEvent::Down(Button::Mode),
            ButtonEvent::Short(Button::Mode)
        ]);
    }

    #[test]
    fn a_poll_between_late_edges_decides_only_what_it_returns() {
        let mut d = Decoder::new();
        d.edge(edge(Button::Mode, true, 0));
        assert_eq!(d.poll(t(2_000)), Some(ButtonEvent::Down(Button::Mode)));
        d.edge(edge(Button::Mode, false, 300));
        assert_eq!(drain(&mut d, 2_000), [ButtonEvent::Short(Button::Mode)]);
    }

    #[test]
    fn release_without_a_press_is_ignored() {
        let mut d = Decoder::new();
        d.edge(edge(Button::Mode, false, 50));
        assert!(drain(&mut d, 100).is_empty());
    }

    #[test]
    fn two_buttons_in_time_order() {
        let mut d = Decoder::new();
        d.edge(edge(Button::Up, true, 0));
        d.edge(edge(Button::Mode, true, 10));
        d.edge(edge(Button::Up, false, 100));
        d.edge(edge(Button::Mode, false, 1_500));
        assert_eq!(drain(&mut d, 2_000), [
            ButtonEvent::Down(Button::Up),
            ButtonEvent::Down(Button::Mode),
            ButtonEvent::Short(Button::Up),
            ButtonEvent::Long(Button::Mode),
        ]);
    }

    #[test]
    fn ties_go_up_then_down_then_mode() {
        let mut d = Decoder::new();
        d.edge(edge(Button::Mode, true, 0));
        d.edge(edge(Button::Down, true, 0));
        d.edge(edge(Button::Up, true, 0));
        assert_eq!(drain(&mut d, 20), [
            ButtonEvent::Down(Button::Up),
            ButtonEvent::Down(Button::Down),
            ButtonEvent::Down(Button::Mode)
        ]);
    }

    #[test]
    fn deadline_follows_the_next_event() {
        let mut d = Decoder::new();
        assert_eq!(d.deadline(), None);
        d.edge(edge(Button::Up, true, 0));
        assert_eq!(d.deadline(), Some(t(20)));
        assert_eq!(drain(&mut d, 20), [ButtonEvent::Down(Button::Up)]);
        assert_eq!(d.deadline(), Some(t(1_000)));
        assert_eq!(drain(&mut d, 1_000), [ButtonEvent::Long(Button::Up)]);
        assert_eq!(d.deadline(), None);
    }

    #[test]
    fn any_down_follows_the_debounced_level() {
        let mut d = Decoder::new();
        assert!(!d.any_down());
        d.edge(edge(Button::Down, true, 0));
        assert!(!d.any_down());
        assert!(drain(&mut d, 19).is_empty());
        assert!(!d.any_down());
        assert_eq!(drain(&mut d, 20), [ButtonEvent::Down(Button::Down)]);
        assert!(d.any_down());
        d.edge(edge(Button::Down, false, 200));
        assert!(d.any_down());
        assert_eq!(d.deadline(), Some(t(220)));
        assert_eq!(drain(&mut d, 220), [ButtonEvent::Short(Button::Down)]);
        assert!(!d.any_down());
    }

    #[test]
    fn release_burst_before_one_second_gives_a_short_press() {
        let mut d = Decoder::new();
        d.edge(edge(Button::Up, true, 0));
        d.edge(edge(Button::Up, false, 990));
        d.edge(edge(Button::Up, true, 995));
        d.edge(edge(Button::Up, false, 1_010));
        assert_eq!(d.deadline(), Some(t(20)));
        assert_eq!(drain(&mut d, 1_029), [ButtonEvent::Down(Button::Up)]);
        assert_eq!(d.deadline(), Some(t(1_030)));
        assert_eq!(drain(&mut d, 2_000), [ButtonEvent::Short(Button::Up)]);
    }

    #[test]
    fn glitch_across_one_second_delays_the_long_press() {
        let mut d = Decoder::new();
        d.edge(edge(Button::Up, true, 0));
        d.edge(edge(Button::Up, false, 995));
        d.edge(edge(Button::Up, true, 1_005));
        assert_eq!(drain(&mut d, 1_024), [ButtonEvent::Down(Button::Up)]);
        assert_eq!(d.deadline(), Some(t(1_025)));
        assert_eq!(drain(&mut d, 1_025), [ButtonEvent::Long(Button::Up)]);
        assert!(d.any_down());
    }

    #[test]
    fn release_at_one_second_is_a_long_press() {
        let mut d = Decoder::new();
        d.edge(edge(Button::Down, true, 0));
        d.edge(edge(Button::Down, false, 1_000));
        assert_eq!(drain(&mut d, 2_000), [
            ButtonEvent::Down(Button::Down),
            ButtonEvent::Long(Button::Down)
        ]);
        assert!(!d.any_down());
    }

    #[test]
    fn deadline_covers_the_release_after_a_long_press() {
        let mut d = Decoder::new();
        d.edge(edge(Button::Mode, true, 0));
        assert_eq!(drain(&mut d, 1_000), [
            ButtonEvent::Down(Button::Mode),
            ButtonEvent::Long(Button::Mode)
        ]);
        d.edge(edge(Button::Mode, false, 1_500));
        assert_eq!(d.deadline(), Some(t(1_520)));
        assert!(drain(&mut d, 1_520).is_empty());
        assert!(!d.any_down());
        assert_eq!(d.deadline(), None);
    }

    #[test]
    fn a_full_queue_drops_the_oldest_press() {
        let mut d = Decoder::new();
        let edges = [
            (true, 0),
            (false, 1_500),
            (true, 1_600),
            (false, 1_700),
            (true, 1_800),
            (false, 1_900),
        ];
        for (pressed, ms) in edges {
            d.edge(edge(Button::Up, pressed, ms));
        }
        assert_eq!(drain(&mut d, 3_000), [
            ButtonEvent::Down(Button::Up),
            ButtonEvent::Short(Button::Up),
            ButtonEvent::Down(Button::Up),
            ButtonEvent::Short(Button::Up),
        ]);
    }

    #[test]
    fn names() {
        assert_eq!(Button::Up.name(), "up");
        assert_eq!(Button::Down.name(), "down");
        assert_eq!(Button::Mode.name(), "mode");
    }
}
