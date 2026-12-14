//! The `App` on button edges: screens, screen off and on, the screen timeout,
//! and edges that are handled late.

use ariadna_core::app::App;
use ariadna_core::app::Effects;
use ariadna_core::app::Event;
use ariadna_core::app::GnssState;
use ariadna_core::app::Screen;
use ariadna_core::app::ScreenPower;
use ariadna_core::app::Snapshot;
use ariadna_core::buttons::Button;
use ariadna_core::buttons::ButtonEdge;
use ariadna_core::buttons::ButtonEvent;
use ariadna_core::gnss::GnssUpdate;
use ariadna_core::settings::Brightness;
use ariadna_core::settings::ScreenTimeout;
use ariadna_core::settings::Settings;
use ariadna_core::time::Instant;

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

/// Calls `handle(Tick)` at each deadline up to `until_ms`, and returns the
/// effects of every call.
fn run(app: &mut App, until_ms: u64) -> Vec<Effects> {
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
fn press(app: &mut App, button: Button, from_ms: u64, to_ms: u64) -> Effects {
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
fn long(app: &mut App, button: Button, from_ms: u64) -> Effects {
    press(app, button, from_ms, from_ms + 1_500)
}

fn off(effects: &[Effects]) -> bool {
    effects.iter().any(|effects| effects.screen == Some(ScreenPower::Off))
}

#[test]
fn starts_on_map_with_the_screen_on() {
    let app = App::new(Settings::DEFAULT, t(0));
    let snapshot = app.snapshot();
    assert_eq!(snapshot, Snapshot::START);
    assert_eq!(snapshot.screen, Screen::Map);
    assert_eq!(snapshot.menu, None);
    assert_eq!(snapshot.settings_row, 0);
    assert!(snapshot.screen_on);
    assert_eq!(app.settings(), Settings::DEFAULT);
}

#[test]
fn short_mode_goes_through_the_five_screens() {
    let mut app = App::new(Settings::DEFAULT, t(0));
    assert_eq!(app.snapshot().screen, Screen::Map);
    for (i, screen) in [
        Screen::Position,
        Screen::Trip,
        Screen::Navigate,
        Screen::Settings,
        Screen::Map,
    ]
    .into_iter()
    .enumerate()
    {
        let effects = press(&mut app, Button::Mode, 1_000 * i as u64, 1_000 * i as u64 + 100);
        assert!(effects.render);
        assert_eq!(effects.press, Some(ButtonEvent::Short(Button::Mode)));
        assert_eq!(app.snapshot().screen, screen);
    }
}

#[test]
fn long_press_fires_without_another_event() {
    let mut app = App::new(Settings::DEFAULT, t(0));
    app.handle(Event::Button(edge(Button::Mode, true, 0)), t(0));
    assert_eq!(app.deadline(), Some(t(20)));
    app.handle(Event::Tick, t(20));
    assert_eq!(app.deadline(), Some(t(1_000)));
    let effects = app.handle(Event::Tick, t(1_000));
    assert_eq!(effects.screen, Some(ScreenPower::Off));
    assert_eq!(effects.press, Some(ButtonEvent::Long(Button::Mode)));
    assert!(!app.snapshot().screen_on);
}

#[test]
fn long_mode_turns_the_screen_off_without_a_render() {
    let mut app = App::new(Settings::DEFAULT, t(0));
    let effects = long(&mut app, Button::Mode, 0);
    assert_eq!(effects, Effects {
        screen: Some(ScreenPower::Off),
        press: Some(ButtonEvent::Long(Button::Mode)),
        ..Effects::NONE
    });
    assert!(!app.snapshot().screen_on);
    assert_eq!(app.snapshot().screen, Screen::Map);
}

#[test]
fn up_and_down_do_nothing_on_the_four_screens() {
    let mut app = App::new(Settings::DEFAULT, t(0));
    // Silent from here on, so the ticks below have no GNSS render.
    app.handle(Event::Tick, t(5_000));
    for (i, screen) in [Screen::Map, Screen::Position, Screen::Trip, Screen::Navigate]
        .into_iter()
        .enumerate()
    {
        let base = 10_000 + 10_000 * i as u64;
        assert_eq!(app.snapshot().screen, screen);
        for (j, button) in [Button::Up, Button::Down].into_iter().enumerate() {
            let at = base + 4_000 * j as u64;
            let short = press(&mut app, button, at, at + 100);
            assert_eq!(short, Effects {
                press: Some(ButtonEvent::Short(button)),
                ..Effects::NONE
            });
            let long = long(&mut app, button, at + 1_000);
            assert_eq!(long, Effects {
                press: Some(ButtonEvent::Long(button)),
                ..Effects::NONE
            });
            assert_eq!(app.snapshot().screen, screen);
            assert!(app.snapshot().screen_on);
        }
        press(&mut app, Button::Mode, base + 9_000, base + 9_100);
    }
}

#[test]
fn any_press_turns_the_screen_on_and_does_nothing_else() {
    let mut app = App::new(Settings::DEFAULT, t(0));
    long(&mut app, Button::Mode, 0);
    assert!(!app.snapshot().screen_on);

    app.handle(Event::Button(edge(Button::Up, true, 3_000)), t(3_000));
    let down = run(&mut app, 3_099);
    assert_eq!(down, [Effects {
        render: true,
        screen: Some(ScreenPower::On { level: 16 }),
        ..Effects::NONE
    }]);
    assert!(app.snapshot().screen_on);

    app.handle(Event::Button(edge(Button::Up, false, 3_100)), t(3_100));
    let short = run(&mut app, 3_120);
    assert_eq!(short, [Effects {
        press: Some(ButtonEvent::Short(Button::Up)),
        ..Effects::NONE
    }]);
    assert!(app.snapshot().screen_on);
    assert_eq!(app.snapshot().screen, Screen::Map);
}

#[test]
fn mode_short_that_wakes_does_not_change_the_screen() {
    let mut app = App::new(Settings::DEFAULT, t(0));
    long(&mut app, Button::Mode, 0);
    let effects = press(&mut app, Button::Mode, 3_000, 3_100);
    assert_eq!(effects, Effects {
        press: Some(ButtonEvent::Short(Button::Mode)),
        ..Effects::NONE
    });
    assert!(app.snapshot().screen_on);
    assert_eq!(app.snapshot().screen, Screen::Map);
    let effects = press(&mut app, Button::Mode, 4_000, 4_100);
    assert!(effects.render);
    assert_eq!(app.snapshot().screen, Screen::Position);
}

#[test]
fn screen_comes_back_on_the_same_screen_with_the_saved_brightness() {
    let settings = Settings {
        brightness: Brightness::from_level(5).unwrap(),
        ..Settings::DEFAULT
    };
    let mut app = App::new(settings, t(0));
    press(&mut app, Button::Mode, 0, 100);
    press(&mut app, Button::Mode, 1_000, 1_100);
    long(&mut app, Button::Mode, 2_000);
    assert!(!app.snapshot().screen_on);
    app.handle(Event::Button(edge(Button::Down, true, 5_000)), t(5_000));
    let down = run(&mut app, 5_020);
    assert_eq!(down[0].screen, Some(ScreenPower::On { level: 5 }));
    assert_eq!(app.snapshot().screen, Screen::Trip);
}

#[test]
fn long_mode_that_wakes_does_not_turn_off_again() {
    let mut app = App::new(Settings::DEFAULT, t(0));
    long(&mut app, Button::Mode, 0);
    assert!(!app.snapshot().screen_on);

    app.handle(Event::Button(edge(Button::Mode, true, 3_000)), t(3_000));
    let down = run(&mut app, 3_020);
    assert_eq!(down, [Effects {
        render: true,
        screen: Some(ScreenPower::On { level: 16 }),
        ..Effects::NONE
    }]);
    let held = run(&mut app, 4_499);
    assert_eq!(held, [Effects {
        press: Some(ButtonEvent::Long(Button::Mode)),
        ..Effects::NONE
    }]);
    app.handle(Event::Button(edge(Button::Mode, false, 4_500)), t(4_500));
    let released = run(&mut app, 4_520);
    assert!(released.iter().all(|effects| *effects == Effects::NONE));
    assert!(app.snapshot().screen_on);
}

#[test]
fn gnss_updates_do_not_render_while_off() {
    let mut app = App::new(Settings::DEFAULT, t(0));
    long(&mut app, Button::Mode, 0);
    let effects = app.handle(Event::Gnss(GnssUpdate::EMPTY), t(3_000));
    assert_eq!(effects, Effects::NONE);
    assert_eq!(app.snapshot().gnss, GnssState::Receiving);
    assert_eq!(app.snapshot().last, Some(GnssUpdate::EMPTY));
    assert!(!app.handle(Event::Tick, t(7_999)).render);
    let effects = app.handle(Event::Tick, t(8_000));
    assert_eq!(effects, Effects::NONE);
    assert_eq!(app.snapshot().gnss, GnssState::Silent);
}

#[test]
fn screen_timeout_turns_the_screen_off() {
    let mut app = App::new(Settings::DEFAULT, t(0));
    press(&mut app, Button::Up, 0, 100);
    assert_eq!(app.deadline(), Some(t(120_100)));
    let effects = app.handle(Event::Tick, t(120_099));
    assert_eq!(effects.screen, None);
    assert!(app.snapshot().screen_on);
    let effects = app.handle(Event::Tick, t(120_100));
    assert_eq!(effects.screen, Some(ScreenPower::Off));
    assert!(!effects.render);
    assert!(!app.snapshot().screen_on);
    assert_eq!(app.deadline(), None);
}

#[test]
fn screen_timeout_counts_from_the_start_without_a_press() {
    let mut app = App::new(Settings::DEFAULT, t(1_000));
    assert_eq!(app.deadline(), Some(t(121_000)));
    let effects = app.handle(Event::Tick, t(121_000));
    assert_eq!(effects.screen, Some(ScreenPower::Off));
}

#[test]
fn gnss_updates_do_not_keep_the_screen_on() {
    let mut app = App::new(Settings::DEFAULT, t(0));
    press(&mut app, Button::Up, 0, 100);
    app.handle(Event::Gnss(GnssUpdate::EMPTY), t(120_000));
    assert_eq!(app.deadline(), Some(t(120_100)));
    assert_eq!(app.handle(Event::Tick, t(120_100)).screen, Some(ScreenPower::Off));
}

#[test]
fn held_button_keeps_the_screen_on() {
    let mut app = App::new(Settings::DEFAULT, t(0));
    app.handle(Event::Button(edge(Button::Up, true, 0)), t(0));
    let mut all = run(&mut app, 200_000);
    assert_eq!(app.deadline(), None);
    for s in 1..=200 {
        all.push(app.handle(Event::Tick, t(s * 1_000)));
    }
    all.push(app.handle(Event::Button(edge(Button::Up, false, 200_000)), t(200_000)));
    all.extend(run(&mut app, 200_020));
    assert!(!off(&all));
    assert!(app.snapshot().screen_on);
    assert_eq!(app.deadline(), Some(t(320_000)));
}

#[test]
fn never_timeout_has_no_deadline() {
    let settings = Settings {
        screen_timeout: ScreenTimeout::Never,
        ..Settings::DEFAULT
    };
    let mut app = App::new(settings, t(0));
    assert_eq!(app.deadline(), None);
    press(&mut app, Button::Up, 1_000, 1_100);
    assert_eq!(app.deadline(), None);
    assert_eq!(app.handle(Event::Tick, t(10_000_000)).screen, None);
    assert!(app.snapshot().screen_on);
}

#[test]
fn edges_handled_late_give_a_short_press() {
    let mut app = App::new(Settings::DEFAULT, t(0));
    let mut all = vec![
        app.handle(Event::Button(edge(Button::Mode, true, 0)), t(2_000)),
        app.handle(Event::Button(edge(Button::Mode, false, 300)), t(2_000)),
    ];
    while app.deadline().is_some_and(|deadline| deadline <= t(2_000)) {
        assert!(all.len() < 100, "the deadline does not move on");
        all.push(app.handle(Event::Tick, t(2_000)));
    }
    let presses: Vec<ButtonEvent> = all.iter().filter_map(|effects| effects.press).collect();
    assert_eq!(presses, [ButtonEvent::Short(Button::Mode)]);
    assert!(all.iter().any(|effects| effects.render));
    assert!(!off(&all));
    assert!(app.snapshot().screen_on);
    assert_eq!(app.snapshot().screen, Screen::Position);
}

#[test]
fn bounced_press_handled_late_is_one_press() {
    let mut app = App::new(Settings::DEFAULT, t(0));
    let edges = [
        (true, 0),
        (false, 3),
        (true, 5),
        (false, 8),
        (true, 12),
        (false, 300),
        (true, 304),
        (false, 309),
    ];
    let mut all = Vec::new();
    let mut screens = vec![app.snapshot().screen];
    for (pressed, ms) in edges {
        all.push(app.handle(Event::Button(edge(Button::Mode, pressed, ms)), t(2_000)));
        screens.push(app.snapshot().screen);
    }
    while app.deadline().is_some_and(|deadline| deadline <= t(2_000)) {
        assert!(all.len() < 100, "the deadline does not move on");
        all.push(app.handle(Event::Tick, t(2_000)));
        screens.push(app.snapshot().screen);
    }
    let presses: Vec<ButtonEvent> = all.iter().filter_map(|effects| effects.press).collect();
    assert_eq!(presses, [ButtonEvent::Short(Button::Mode)]);
    screens.dedup();
    assert_eq!(screens, [Screen::Map, Screen::Position]);
    assert!(!off(&all));
}
