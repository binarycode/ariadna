//! The buttons task (design 4.2): sends each change of a button's level, with
//! its time, to the main task through [`EDGES`]. The decoder in the `App`
//! turns the edges into presses.
//!
//! When the channel is full, the changes wait in the task, and each button
//! sends only its last level once there is room again. So the changes inside
//! the full window merge, and a press that starts and ends inside it can be
//! lost. But the last level of each button always reaches the main task: a
//! button never looks held after its release.

use core::future::poll_fn;

use ariadna_core::buttons::ButtonEdge;
use ariadna_core::time::Instant;
use embassy_futures::select::select;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Channel;

use crate::board::Buttons;
use crate::board::buttons::BUTTONS;
use crate::clock::now;

/// The edges for the main task. A press with bounce gives a handful of edges,
/// and the main task takes them between frames.
pub static EDGES: Channel<CriticalSectionRawMutex, ButtonEdge, 128> = Channel::new();

#[embassy_executor::task]
pub async fn run(mut buttons: Buttons) {
    let mut levels = Levels::new(buttons.pressed(), now());
    loop {
        if levels.pending() {
            // The first of a change and room in the channel.
            select(
                buttons.wait_for_change(levels.observed),
                poll_fn(|cx| EDGES.poll_ready_to_send(cx)),
            )
            .await;
        } else {
            buttons.wait_for_change(levels.observed).await;
        }
        let at = now();
        // All three levels, not only the one that woke the task: a change of
        // any button since the wake shows here.
        levels.observe(buttons.pressed(), at);
        levels.send();
    }
}

/// The levels of the buttons of [`BUTTONS`], by index.
struct Levels {
    /// The last level read. The level waits wait for its opposite.
    observed: [bool; 3],
    /// When `observed` last changed.
    changed_at: [Instant; 3],
    /// The last level put in the channel.
    sent: [bool; 3],
    /// The time of the last edge put in the channel, so that the edges go out
    /// in time order.
    sent_at: Instant,
    /// The channel was full, and no edge has gone through since.
    full: bool,
}

impl Levels {
    /// The levels at the start give no edges: a button held during the start
    /// sends only its release, which the decoder ignores.
    fn new(pressed: [bool; 3], now: Instant) -> Levels {
        Levels {
            observed: pressed,
            changed_at: [now; 3],
            sent: pressed,
            sent_at: now,
            full: false,
        }
    }

    /// Whether a level waits for room in the channel.
    fn pending(&self) -> bool {
        self.observed != self.sent
    }

    fn observe(&mut self, pressed: [bool; 3], at: Instant) {
        for ((observed, changed_at), pressed) in self.observed.iter_mut().zip(&mut self.changed_at).zip(pressed) {
            if *observed != pressed {
                *observed = pressed;
                *changed_at = at;
            }
        }
    }

    /// Puts each level that differs from the one sent in the channel, the
    /// oldest change first. A full channel ends the round: the rest waits
    /// for room.
    fn send(&mut self) {
        let mut order = [0, 1, 2];
        order.sort_unstable_by_key(|&index| (self.changed_at[index], index));
        for index in order {
            if self.observed[index] == self.sent[index] {
                continue;
            }
            let edge = ButtonEdge {
                button: BUTTONS[index],
                pressed: self.observed[index],
                at: self.changed_at[index].max(self.sent_at),
            };
            if EDGES.try_send(edge).is_err() {
                if !self.full {
                    log::warn!("buttons: channel full, edges merged");
                    self.full = true;
                }
                return;
            }
            self.sent[index] = edge.pressed;
            self.sent_at = edge.at;
            self.full = false;
        }
    }
}
