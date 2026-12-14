//! Helpers for the `App` tests: times, edges, and presses fed with the ticks
//! that the main loop makes at each deadline.

use ariadna_core::app::App;
use ariadna_core::app::Effects;
use ariadna_core::app::Event;
use ariadna_core::buttons::Button;
use ariadna_core::buttons::ButtonEdge;
use ariadna_core::buttons::ButtonEvent;
use ariadna_core::time::Instant;

pub fn t(ms: u64) -> Instant {
    Instant::from_millis(ms)
}

pub fn edge(button: Button, pressed: bool, ms: u64) -> ButtonEdge {
    ButtonEdge {
        button,
        pressed,
        at: t(ms),
    }
}

/// Calls `handle(Tick)` at each deadline up to `until_ms`, and returns the
/// effects of every call.
pub fn run(app: &mut App, until_ms: u64) -> Vec<Effects> {
    let mut all = Vec::new();
    while let Some(deadline) = app.deadline()
        && deadline <= t(until_ms)
    {
        assert!(all.len() < 100, "the deadline does not move on");
        all.push(app.handle(Event::Tick, deadline));
    }
    all
}

/// Feeds a clean press from `from_ms` to `to_ms`, with the ticks at the
/// deadlines while it is held and up to `to_ms + 20`. Returns the effects of
/// the call that gave the `Short` or `Long` of `button`, or `Effects::NONE`.
pub fn press(app: &mut App, button: Button, from_ms: u64, to_ms: u64) -> Effects {
    let mut all = vec![app.handle(Event::Button(edge(button, true, from_ms)), t(from_ms))];
    all.extend(run(app, to_ms - 1));
    all.push(app.handle(Event::Button(edge(button, false, to_ms)), t(to_ms)));
    all.extend(run(app, to_ms + 20));
    let ends = [ButtonEvent::Short(button), ButtonEvent::Long(button)];
    all.into_iter()
        .find(|effects| effects.press.is_some_and(|press| ends.contains(&press)))
        .unwrap_or(Effects::NONE)
}

/// A press held for 1 500 ms.
pub fn long(app: &mut App, button: Button, from_ms: u64) -> Effects {
    press(app, button, from_ms, from_ms + 1_500)
}
