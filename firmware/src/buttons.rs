//! The buttons task (design 4.2): sends each change of a button's level, with
//! its time, to the main task through [`EDGES`]. The decoder in the `App`
//! turns the edges into presses.

use ariadna_core::buttons::ButtonEdge;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Channel;

use crate::board::Buttons;
use crate::clock::now;

/// The edges for the main task. When it is full, the new edge is dropped.
pub static EDGES: Channel<CriticalSectionRawMutex, ButtonEdge, 32> = Channel::new();

#[embassy_executor::task]
pub async fn run(mut buttons: Buttons) {
    // The levels at the start give no edges: a button held during the start
    // sends only its release, which the decoder ignores.
    let mut recorded = buttons.pressed();
    let mut dropping = false;
    loop {
        buttons.wait_for_change(recorded.map(|(_, pressed)| pressed)).await;
        let at = now();
        // All three levels, not only the one that woke the task: a change of
        // any button since the wake shows here.
        for ((button, pressed), (_, recorded)) in buttons.pressed().into_iter().zip(&mut recorded) {
            if pressed == *recorded {
                continue;
            }
            // Recorded also when the edge is dropped: the next wait is then
            // for the other level, so a full channel cannot keep this task
            // waking at once and starve the main task that empties it.
            *recorded = pressed;
            if EDGES.try_send(ButtonEdge { button, pressed, at }).is_ok() {
                dropping = false;
            } else if !dropping {
                log::warn!("buttons: dropped an edge");
                dropping = true;
            }
        }
    }
}
