//! The `App` on event sequences: first update, silence, data after silence.

use ariadna_core::app::App;
use ariadna_core::app::Event;
use ariadna_core::app::GnssState;
use ariadna_core::app::Snapshot;
use ariadna_core::gnss::Fix;
use ariadna_core::gnss::GnssUpdate;
use ariadna_core::settings::Settings;
use ariadna_core::time::Instant;

fn t(seconds: f64) -> Instant {
    Instant::from_millis((seconds * 1000.0).round() as u64)
}

fn update(fix: Fix) -> GnssUpdate {
    GnssUpdate {
        fix,
        ..GnssUpdate::EMPTY
    }
}

#[test]
fn starts_waiting() {
    let app = App::new(Settings::DEFAULT, t(0.0));
    assert_eq!(app.snapshot(), Snapshot {
        gnss: GnssState::Waiting,
        last: None,
        ..Snapshot::START
    });
}

#[test]
fn ticks_before_5_s_keep_waiting() {
    let mut app = App::new(Settings::DEFAULT, t(0.0));
    for s in [1.0, 2.0, 3.0, 4.999] {
        assert!(!app.handle(Event::Tick, t(s)).render);
        assert_eq!(app.snapshot().gnss, GnssState::Waiting);
    }
}

#[test]
fn no_data_for_5_s_is_silent() {
    let mut app = App::new(Settings::DEFAULT, t(0.0));
    assert!(app.handle(Event::Tick, t(5.0)).render);
    assert_eq!(app.snapshot().gnss, GnssState::Silent);
    assert!(!app.handle(Event::Tick, t(6.0)).render);
    assert_eq!(app.snapshot().gnss, GnssState::Silent);
}

#[test]
fn first_update_renders_and_receives() {
    let mut app = App::new(Settings::DEFAULT, t(0.0));
    let u = update(Fix::ThreeD);
    assert!(app.handle(Event::Gnss(u), t(2.0)).render);
    assert_eq!(app.snapshot(), Snapshot {
        gnss: GnssState::Receiving,
        last: Some(u),
        ..Snapshot::START
    });
}

#[test]
fn silence_counts_from_the_last_update() {
    let mut app = App::new(Settings::DEFAULT, t(0.0));
    let u = update(Fix::ThreeD);
    app.handle(Event::Gnss(u), t(10.0));
    assert!(!app.handle(Event::Tick, t(14.999)).render);
    assert_eq!(app.snapshot().gnss, GnssState::Receiving);
    assert!(app.handle(Event::Tick, t(15.0)).render);
    assert_eq!(app.snapshot(), Snapshot {
        gnss: GnssState::Silent,
        last: Some(u),
        ..Snapshot::START
    });
}

#[test]
fn data_after_silence_renders_and_receives() {
    let mut app = App::new(Settings::DEFAULT, t(0.0));
    app.handle(Event::Tick, t(5.0));
    let u = update(Fix::TwoD);
    assert!(app.handle(Event::Gnss(u), t(8.0)).render);
    assert_eq!(app.snapshot(), Snapshot {
        gnss: GnssState::Receiving,
        last: Some(u),
        ..Snapshot::START
    });
}

#[test]
fn fix_lost_and_found() {
    let mut app = App::new(Settings::DEFAULT, t(0.0));
    for (i, fix) in [Fix::ThreeD, Fix::NoFix, Fix::ThreeD].into_iter().enumerate() {
        assert!(app.handle(Event::Gnss(update(fix)), t(1.0 + i as f64)).render);
        assert_eq!(app.snapshot().last.unwrap().fix, fix);
    }
}
