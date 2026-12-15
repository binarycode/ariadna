//! The `App` on the Settings screen: the list, the value menus with the
//! brightness preview, About, and when the settings are saved.

mod common;

use ariadna_core::app::App;
use ariadna_core::app::Effects;
use ariadna_core::app::Event;
use ariadna_core::app::Menu;
use ariadna_core::app::Screen;
use ariadna_core::app::ScreenPower;
use ariadna_core::buttons::Button;
use ariadna_core::buttons::ButtonEvent;
use ariadna_core::gnss::GnssUpdate;
use ariadna_core::settings::Brightness;
use ariadna_core::settings::CoordinateFormat;
use ariadna_core::settings::ScreenTimeout;
use ariadna_core::settings::SettingKey;
use ariadna_core::settings::Settings;
use ariadna_core::settings::TimeOffset;
use ariadna_core::settings::Units;
use common::edge;
use common::long;
use common::press;
use common::run;
use common::t;

/// An `App` with `settings` on the Settings screen at row 0, reached with
/// four short Mode presses before 5 000 ms. GNSS is silent from 5 000 ms on,
/// so the later ticks give no GNSS render.
fn at_settings_with(settings: Settings) -> App {
    let mut app = App::new(settings, t(0));
    for i in 0..4 {
        press(&mut app, Button::Mode, 1_000 * i, 1_000 * i + 100);
    }
    app.handle(Event::Tick, t(5_000));
    assert_eq!(app.snapshot().screen, Screen::Settings);
    assert_eq!(app.snapshot().settings_row, 0);
    app
}

fn at_settings() -> App {
    at_settings_with(Settings::DEFAULT)
}

/// From row 0, moves down to `row` with short Down presses a second apart
/// from `from_ms`, then opens it with a long Up press. Returns a time after
/// that, with all buttons up.
fn open(app: &mut App, row: usize, from_ms: u64) -> u64 {
    let mut at = from_ms;
    for _ in 0..row {
        press(app, Button::Down, at, at + 100);
        at += 1_000;
    }
    long(app, Button::Up, at);
    at + 2_000
}

/// Only the report of `event`, nothing else.
fn nothing(event: ButtonEvent) -> Effects {
    Effects {
        press: Some(event),
        ..Effects::NONE
    }
}

/// A render and the report of `event`.
fn render(event: ButtonEvent) -> Effects {
    Effects {
        render: true,
        press: Some(event),
        ..Effects::NONE
    }
}

fn values(key: SettingKey, highlight: usize) -> Option<Menu> {
    Some(Menu::Values { key, highlight })
}

/// Picks UTC+00:15 at `at + 1_120` and turns the screen off with a long Mode
/// press from `at + 1_200`, so `at + 2_720` is after it, with all buttons up.
/// Returns the time of the pick.
fn pick_then_off(app: &mut App, at: u64) -> u64 {
    press(app, Button::Down, at, at + 100);
    press(app, Button::Mode, at + 1_000, at + 1_100);
    assert_eq!(app.settings().time_offset.minutes(), 15);
    let off = long(app, Button::Mode, at + 1_200);
    assert_eq!(off.screen, Some(ScreenPower::Off));
    at + 1_120
}

#[test]
fn menu_pick_saves_after_the_next_gnss_update() {
    let mut app = at_settings();
    let now = 10_000;
    press(&mut app, Button::Down, now, now + 100);
    press(&mut app, Button::Down, now + 1_000, now + 1_100);
    long(&mut app, Button::Up, now + 2_000);
    assert_eq!(
        app.snapshot().menu,
        Some(Menu::Values {
            key: SettingKey::TimeOffset,
            highlight: 48
        })
    );
    press(&mut app, Button::Down, now + 4_000, now + 4_100);
    let effects = press(&mut app, Button::Mode, now + 5_000, now + 5_100);
    assert!(effects.render && !effects.save_settings);
    assert_eq!(app.settings().time_offset.minutes(), 15);
    assert_eq!(app.snapshot().menu, None);
    let effects = app.handle(Event::Gnss(GnssUpdate::EMPTY), t(now + 5_600));
    assert!(effects.save_settings);
}

#[test]
fn the_gnss_save_is_the_only_one() {
    let mut app = at_settings();
    let at = open(&mut app, 2, 10_000);
    press(&mut app, Button::Down, at, at + 100);
    press(&mut app, Button::Mode, at + 1_000, at + 1_100);
    assert!(app.handle(Event::Gnss(GnssUpdate::EMPTY), t(at + 1_500)).save_settings);
    assert_eq!(app.deadline(), Some(t(at + 1_100 + 120_000)));
    let all = run(&mut app, at + 10_000);
    assert!(all.iter().all(|effects| !effects.save_settings));
    assert!(!app.handle(Event::Gnss(GnssUpdate::EMPTY), t(at + 10_500)).save_settings);
}

#[test]
fn without_gnss_the_save_comes_after_2_s() {
    let mut app = at_settings();
    let at = open(&mut app, 0, 10_000);
    press(&mut app, Button::Down, at, at + 100);
    let pick = press(&mut app, Button::Mode, at + 1_000, at + 1_100);
    let picked = at + 1_120;
    assert_eq!(pick, render(ButtonEvent::Short(Button::Mode)));
    assert_eq!(app.settings().coordinates, CoordinateFormat::Dms);
    assert_eq!(app.deadline(), Some(t(picked + 2_000)));
    assert!(!app.handle(Event::Tick, t(picked + 1_999)).save_settings);
    let effects = app.handle(Event::Tick, t(picked + 2_000));
    assert_eq!(effects, Effects {
        save_settings: true,
        ..Effects::NONE
    });
    assert_eq!(app.deadline(), Some(t(at + 1_100 + 120_000)));
    let effects = app.handle(Event::Gnss(GnssUpdate::EMPTY), t(picked + 2_500));
    assert!(effects.render && !effects.save_settings);
}

#[test]
fn picking_the_saved_value_saves_nothing() {
    let mut app = at_settings();
    let at = open(&mut app, 1, 10_000);
    assert_eq!(app.snapshot().menu, values(SettingKey::Units, 0));
    press(&mut app, Button::Down, at, at + 100);
    press(&mut app, Button::Up, at + 1_000, at + 1_100);
    let pick = press(&mut app, Button::Mode, at + 2_000, at + 2_100);
    assert_eq!(pick, render(ButtonEvent::Short(Button::Mode)));
    assert_eq!(app.snapshot().menu, None);
    assert_eq!(app.settings(), Settings::DEFAULT);
    assert_eq!(app.deadline(), Some(t(at + 2_100 + 120_000)));
    let all = run(&mut app, at + 10_000);
    assert!(all.iter().all(|effects| !effects.save_settings));
    assert!(!app.handle(Event::Gnss(GnssUpdate::EMPTY), t(at + 10_500)).save_settings);
}

#[test]
fn several_changes_give_one_save() {
    let mut app = at_settings();
    // Two picks 1 300 ms apart, with quick presses: the second comes before
    // the save of the first.
    for (at, format) in [(10_000, CoordinateFormat::Dms), (11_300, CoordinateFormat::Utm)] {
        let open = press(&mut app, Button::Up, at, at + 1_050);
        assert_eq!(open.press, Some(ButtonEvent::Long(Button::Up)));
        press(&mut app, Button::Down, at + 1_100, at + 1_150);
        let pick = press(&mut app, Button::Mode, at + 1_200, at + 1_250);
        assert!(pick.render && !pick.save_settings);
        assert_eq!(app.settings().coordinates, format);
    }
    // The first pick was at 11 270; its fallback stays.
    assert_eq!(app.deadline(), Some(t(13_270)));
    let all = run(&mut app, 20_000);
    let saves = all.iter().filter(|effects| effects.save_settings).count();
    assert_eq!(saves, 1);
    assert!(!app.handle(Event::Gnss(GnssUpdate::EMPTY), t(20_500)).save_settings);
}

#[test]
fn long_mode_closes_the_menu_without_a_change() {
    let mut app = at_settings();
    let at = open(&mut app, 2, 10_000);
    let down = press(&mut app, Button::Down, at, at + 100);
    assert_eq!(down, render(ButtonEvent::Short(Button::Down)));
    assert_eq!(app.snapshot().menu, values(SettingKey::TimeOffset, 49));
    let close = long(&mut app, Button::Mode, at + 1_000);
    assert_eq!(close, render(ButtonEvent::Long(Button::Mode)));
    let snapshot = app.snapshot();
    assert_eq!(snapshot.menu, None);
    assert_eq!(snapshot.screen, Screen::Settings);
    assert_eq!(snapshot.settings_row, 2);
    assert!(snapshot.screen_on);
    assert_eq!(app.settings(), Settings::DEFAULT);
    assert_eq!(app.deadline(), Some(t(at + 2_500 + 120_000)));
    assert!(!app.handle(Event::Gnss(GnssUpdate::EMPTY), t(at + 3_000)).save_settings);
}

#[test]
fn brightness_previews_and_restores() {
    let mut app = at_settings();
    let at = open(&mut app, 3, 10_000);
    assert_eq!(app.snapshot().menu, values(SettingKey::Brightness, 15));
    // Down at the last choice moves nothing, so nothing to preview.
    let down = press(&mut app, Button::Down, at, at + 100);
    assert_eq!(down, nothing(ButtonEvent::Short(Button::Down)));
    for (i, level) in [15, 14].into_iter().enumerate() {
        let from = at + 1_000 + 1_000 * i as u64;
        let up = press(&mut app, Button::Up, from, from + 100);
        assert_eq!(up, Effects {
            render: true,
            screen: Some(ScreenPower::On { level }),
            press: Some(ButtonEvent::Short(Button::Up)),
            ..Effects::NONE
        });
    }
    assert_eq!(app.snapshot().menu, values(SettingKey::Brightness, 13));
    let close = long(&mut app, Button::Mode, at + 3_000);
    assert_eq!(close, Effects {
        render: true,
        screen: Some(ScreenPower::On { level: 16 }),
        press: Some(ButtonEvent::Long(Button::Mode)),
        ..Effects::NONE
    });
    assert_eq!(app.snapshot().menu, None);
    assert_eq!(app.settings().brightness.level(), 16);
    assert_eq!(app.settings(), Settings::DEFAULT);
}

#[test]
fn brightness_pick_keeps_the_level() {
    let settings = Settings {
        brightness: Brightness::from_level(10).unwrap(),
        ..Settings::DEFAULT
    };
    let mut app = at_settings_with(settings);
    let at = open(&mut app, 3, 10_000);
    assert_eq!(app.snapshot().menu, values(SettingKey::Brightness, 9));
    let down = press(&mut app, Button::Down, at, at + 100);
    assert_eq!(down.screen, Some(ScreenPower::On { level: 11 }));
    let pick = press(&mut app, Button::Mode, at + 1_000, at + 1_100);
    assert_eq!(pick, render(ButtonEvent::Short(Button::Mode)));
    assert_eq!(app.snapshot().menu, None);
    assert_eq!(app.settings().brightness.level(), 11);

    // The screen comes back on at the picked level.
    long(&mut app, Button::Mode, at + 2_000);
    assert!(!app.snapshot().screen_on);
    app.handle(Event::Button(edge(Button::Up, true, at + 5_000)), t(at + 5_000));
    let wake = run(&mut app, at + 5_020);
    assert_eq!(wake, [Effects {
        render: true,
        screen: Some(ScreenPower::On { level: 11 }),
        ..Effects::NONE
    }]);
}

#[test]
fn about_opens_on_its_row_and_closes_with_mode() {
    let mut app = at_settings();
    for i in 0..5 {
        press(&mut app, Button::Down, 10_000 + 1_000 * i, 10_000 + 1_000 * i + 100);
    }
    assert_eq!(app.snapshot().settings_row, 5);
    let open = long(&mut app, Button::Up, 15_000);
    assert_eq!(open, render(ButtonEvent::Long(Button::Up)));
    assert_eq!(app.snapshot().menu, Some(Menu::About));
    for (i, button) in [Button::Up, Button::Down].into_iter().enumerate() {
        let at = 17_000 + 4_000 * i as u64;
        let short = press(&mut app, button, at, at + 100);
        assert_eq!(short, nothing(ButtonEvent::Short(button)));
        let long = long(&mut app, button, at + 1_000);
        assert_eq!(long, nothing(ButtonEvent::Long(button)));
        assert_eq!(app.snapshot().menu, Some(Menu::About));
    }

    let close = press(&mut app, Button::Mode, 25_000, 25_100);
    assert_eq!(close, render(ButtonEvent::Short(Button::Mode)));
    assert_eq!(app.snapshot().menu, None);
    assert_eq!(app.snapshot().screen, Screen::Settings);
    assert_eq!(app.snapshot().settings_row, 5);

    long(&mut app, Button::Up, 26_000);
    assert_eq!(app.snapshot().menu, Some(Menu::About));
    let close = long(&mut app, Button::Mode, 28_000);
    assert_eq!(close, render(ButtonEvent::Long(Button::Mode)));
    assert_eq!(app.snapshot().menu, None);
    assert_eq!(app.snapshot().screen, Screen::Settings);
    assert!(app.snapshot().screen_on);
}

#[test]
fn long_down_on_the_settings_list_does_nothing() {
    let mut app = at_settings();
    press(&mut app, Button::Down, 10_000, 10_100);
    let long = long(&mut app, Button::Down, 11_000);
    assert_eq!(long, nothing(ButtonEvent::Long(Button::Down)));
    assert_eq!(app.snapshot().settings_row, 1);
    assert_eq!(app.snapshot().menu, None);
}

#[test]
fn lists_do_not_wrap() {
    let mut app = at_settings();
    let up = press(&mut app, Button::Up, 10_000, 10_100);
    assert_eq!(up, nothing(ButtonEvent::Short(Button::Up)));
    assert_eq!(app.snapshot().settings_row, 0);
    for i in 0..5 {
        let down = press(&mut app, Button::Down, 11_000 + 1_000 * i, 11_000 + 1_000 * i + 100);
        assert_eq!(down, render(ButtonEvent::Short(Button::Down)));
        assert_eq!(app.snapshot().settings_row, i as usize + 1);
    }
    let down = press(&mut app, Button::Down, 16_000, 16_100);
    assert_eq!(down, nothing(ButtonEvent::Short(Button::Down)));
    assert_eq!(app.snapshot().settings_row, 5);

    for i in 0..5 {
        let up = press(&mut app, Button::Up, 17_000 + 1_000 * i, 17_000 + 1_000 * i + 100);
        assert_eq!(up, render(ButtonEvent::Short(Button::Up)));
    }
    assert_eq!(app.snapshot().settings_row, 0);
    long(&mut app, Button::Up, 22_000);
    assert_eq!(app.snapshot().menu, values(SettingKey::Coordinates, 0));
    let up = press(&mut app, Button::Up, 24_000, 24_100);
    assert_eq!(up, nothing(ButtonEvent::Short(Button::Up)));
    assert_eq!(app.snapshot().menu, values(SettingKey::Coordinates, 0));
    press(&mut app, Button::Down, 25_000, 25_100);
    press(&mut app, Button::Down, 26_000, 26_100);
    assert_eq!(app.snapshot().menu, values(SettingKey::Coordinates, 2));
    let down = press(&mut app, Button::Down, 27_000, 27_100);
    assert_eq!(down, nothing(ButtonEvent::Short(Button::Down)));
    assert_eq!(app.snapshot().menu, values(SettingKey::Coordinates, 2));
}

#[test]
fn settings_row_is_kept_when_leaving() {
    let mut app = at_settings();
    press(&mut app, Button::Down, 10_000, 10_100);
    press(&mut app, Button::Down, 11_000, 11_100);
    assert_eq!(app.snapshot().settings_row, 2);
    let mode = press(&mut app, Button::Mode, 12_000, 12_100);
    assert_eq!(mode, render(ButtonEvent::Short(Button::Mode)));
    assert_eq!(app.snapshot().screen, Screen::Map);
    assert_eq!(app.snapshot().settings_row, 2);
    for i in 0..4 {
        press(&mut app, Button::Mode, 13_000 + 1_000 * i, 13_000 + 1_000 * i + 100);
    }
    assert_eq!(app.snapshot().screen, Screen::Settings);
    assert_eq!(app.snapshot().settings_row, 2);

    // Also across the screen off and on.
    let off = long(&mut app, Button::Mode, 17_000);
    assert_eq!(off.screen, Some(ScreenPower::Off));
    press(&mut app, Button::Mode, 20_000, 20_100);
    assert!(app.snapshot().screen_on);
    assert_eq!(app.snapshot().screen, Screen::Settings);
    assert_eq!(app.snapshot().settings_row, 2);
}

#[test]
fn screen_off_closes_the_menu() {
    let mut app = at_settings();
    let at = open(&mut app, 3, 10_000);
    let up = press(&mut app, Button::Up, at, at + 100);
    assert_eq!(up.screen, Some(ScreenPower::On { level: 15 }));
    // The screen timeout, 2 min after the last edge.
    let off = run(&mut app, at + 100 + 120_000);
    assert_eq!(off, [Effects {
        screen: Some(ScreenPower::Off),
        ..Effects::NONE
    }]);
    assert!(!app.snapshot().screen_on);
    assert_eq!(app.snapshot().menu, None);
    assert_eq!(app.settings(), Settings::DEFAULT);

    // Back on the same screen, with the saved brightness.
    let at = at + 200_000;
    app.handle(Event::Button(edge(Button::Down, true, at)), t(at));
    let wake = run(&mut app, at + 20);
    assert_eq!(wake, [Effects {
        render: true,
        screen: Some(ScreenPower::On { level: 16 }),
        ..Effects::NONE
    }]);
    app.handle(Event::Button(edge(Button::Down, false, at + 100)), t(at + 100));
    run(&mut app, at + 120);
    let snapshot = app.snapshot();
    assert_eq!(snapshot.screen, Screen::Settings);
    assert_eq!(snapshot.menu, None);
    assert_eq!(snapshot.settings_row, 3);

    // About closes too.
    press(&mut app, Button::Down, at + 1_000, at + 1_100);
    press(&mut app, Button::Down, at + 2_000, at + 2_100);
    long(&mut app, Button::Up, at + 3_000);
    assert_eq!(app.snapshot().menu, Some(Menu::About));
    let off = run(&mut app, at + 4_500 + 120_000);
    assert_eq!(off, [Effects {
        screen: Some(ScreenPower::Off),
        ..Effects::NONE
    }]);
    assert_eq!(app.snapshot().menu, None);
}

#[test]
fn value_menu_opens_on_the_saved_value() {
    let settings = Settings {
        coordinates: CoordinateFormat::Utm,
        units: Units::Imperial,
        time_offset: TimeOffset::from_minutes(120).unwrap(),
        brightness: Brightness::from_level(5).unwrap(),
        screen_timeout: ScreenTimeout::Minutes10,
    };
    let mut app = at_settings_with(settings);
    let expected = [
        (SettingKey::Coordinates, 2),
        (SettingKey::Units, 1),
        (SettingKey::TimeOffset, 56),
        (SettingKey::Brightness, 4),
        (SettingKey::ScreenTimeout, 5),
    ];
    for (row, (key, highlight)) in expected.into_iter().enumerate() {
        let at = 10_000 + 5_000 * row as u64;
        assert_eq!(app.snapshot().settings_row, row);
        let open = long(&mut app, Button::Up, at);
        assert_eq!(open, render(ButtonEvent::Long(Button::Up)));
        assert_eq!(app.snapshot().menu, values(key, highlight));
        long(&mut app, Button::Mode, at + 2_000);
        press(&mut app, Button::Down, at + 4_000, at + 4_100);
    }
    assert_eq!(app.settings(), settings);
}

#[test]
fn long_up_and_down_in_a_menu_do_nothing() {
    let mut app = at_settings();
    let at = open(&mut app, 2, 10_000);
    for (i, button) in [Button::Up, Button::Down].into_iter().enumerate() {
        let long = long(&mut app, button, at + 2_000 * i as u64);
        assert_eq!(long, nothing(ButtonEvent::Long(button)));
        assert_eq!(app.snapshot().menu, values(SettingKey::TimeOffset, 48));
    }

    // In the Brightness menu, no preview either.
    long(&mut app, Button::Mode, at + 4_000);
    press(&mut app, Button::Down, at + 6_000, at + 6_100);
    long(&mut app, Button::Up, at + 7_000);
    assert_eq!(app.snapshot().menu, values(SettingKey::Brightness, 15));
    for (i, button) in [Button::Up, Button::Down].into_iter().enumerate() {
        let long = long(&mut app, button, at + 9_000 + 2_000 * i as u64);
        assert_eq!(long, nothing(ButtonEvent::Long(button)));
        assert_eq!(app.snapshot().menu, values(SettingKey::Brightness, 15));
    }
    assert_eq!(app.settings(), Settings::DEFAULT);
}

#[test]
fn long_mode_in_a_menu_does_not_turn_the_screen_off() {
    let mut app = at_settings();
    let at = open(&mut app, 0, 10_000);
    let close = long(&mut app, Button::Mode, at);
    assert_eq!(close, render(ButtonEvent::Long(Button::Mode)));
    assert!(app.snapshot().screen_on);
    assert_eq!(app.snapshot().menu, None);

    for i in 0..5 {
        press(
            &mut app,
            Button::Down,
            at + 2_000 + 1_000 * i,
            at + 2_000 + 1_000 * i + 100,
        );
    }
    long(&mut app, Button::Up, at + 7_000);
    assert_eq!(app.snapshot().menu, Some(Menu::About));
    let close = long(&mut app, Button::Mode, at + 9_000);
    assert_eq!(close, render(ButtonEvent::Long(Button::Mode)));
    assert!(app.snapshot().screen_on);
    assert_eq!(app.snapshot().screen, Screen::Settings);

    // With no menu open, a long Mode turns it off.
    let off = long(&mut app, Button::Mode, at + 11_000);
    assert_eq!(off.screen, Some(ScreenPower::Off));
}

#[test]
fn pending_save_survives_the_screen_off() {
    let mut app = at_settings();
    let at = open(&mut app, 2, 10_000);
    let picked = pick_then_off(&mut app, at);
    assert_eq!(app.deadline(), Some(t(picked + 2_000)));
    let effects = app.handle(Event::Tick, t(picked + 2_000));
    assert_eq!(effects, Effects {
        save_settings: true,
        ..Effects::NONE
    });
    assert_eq!(app.deadline(), None);
}

#[test]
fn gnss_update_saves_while_the_screen_is_off() {
    let mut app = at_settings();
    let at = open(&mut app, 2, 10_000);
    let picked = pick_then_off(&mut app, at);
    let effects = app.handle(Event::Gnss(GnssUpdate::EMPTY), t(picked + 1_700));
    assert_eq!(effects, Effects {
        save_settings: true,
        ..Effects::NONE
    });
    assert_eq!(app.deadline(), None);
}
