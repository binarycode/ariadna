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
    let mut sent = buttons.pressed();
    let mut dropping = false;
    loop {
        buttons.wait_for_edge().await;
        let at = now();
        // All three levels, not only the one that woke the task: an edge of
        // any button since the wake shows here. An edge between this read and
        // the next arming of the waits shows at the next wake.
        for ((button, pressed), (_, sent)) in buttons.pressed().into_iter().zip(&mut sent) {
            if pressed == *sent {
                continue;
            }
            if EDGES.try_send(ButtonEdge { button, pressed, at }).is_ok() {
                *sent = pressed;
                dropping = false;
            } else if !dropping {
                // `sent` keeps the old level, so the next wake sends the level
                // again if it still differs.
                log::warn!("buttons: dropped an edge");
                dropping = true;
            }
        }
    }
}
