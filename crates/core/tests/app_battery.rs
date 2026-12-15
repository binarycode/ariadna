//! The `App` on battery readings and charger faults.

mod common;

use ariadna_core::app::App;
use ariadna_core::app::Effects;
use ariadna_core::app::Event;
use ariadna_core::app::Fault;
use ariadna_core::app::Menu;
use ariadna_core::battery::BatteryReading;
use ariadna_core::battery::BatteryState;
use ariadna_core::battery::ChargeState;
use ariadna_core::buttons::Button;
use ariadna_core::settings::SettingKey;
use ariadna_core::settings::Settings;
use common::edge;
use common::long;
use common::press;
use common::run;
use common::t;

fn on_battery(mv: u16) -> BatteryReading {
    BatteryReading {
        vbat_mv: Some(mv),
        usb: false,
        charge: ChargeState::NotCharging,
    }
}

fn on_usb(charge: ChargeState) -> BatteryReading {
    BatteryReading {
        vbat_mv: Some(4000),
        usb: true,
        charge,
    }
}

const RENDER: Effects = Effects {
    render: true,
    ..Effects::NONE
};

#[test]
fn first_reading_renders_the_level() {
    let mut app = App::new(Settings::DEFAULT, t(0));
    assert_eq!(app.snapshot().battery, BatteryState::Unknown);
    let effects = app.handle(Event::Battery(on_battery(3904)), t(5_000));
    assert_eq!(effects, RENDER);
    assert_eq!(app.snapshot().battery, BatteryState::Battery {
        percent: 63,
        millivolts: 3904
    });
}

#[test]
fn same_reading_does_not_render() {
    let mut app = App::new(Settings::DEFAULT, t(0));
    app.handle(Event::Battery(on_battery(3904)), t(5_000));
    let effects = app.handle(Event::Battery(on_battery(3904)), t(35_000));
    assert_eq!(effects, Effects::NONE);
}

#[test]
fn usb_shows_charging() {
    let mut app = App::new(Settings::DEFAULT, t(0));
    let effects = app.handle(Event::Battery(on_usb(ChargeState::FastCharge)), t(5_000));
    assert_eq!(effects, RENDER);
    assert_eq!(app.snapshot().battery, BatteryState::Usb {
        charge: ChargeState::FastCharge
    });
    let effects = app.handle(Event::Battery(on_usb(ChargeState::Done)), t(35_000));
    assert_eq!(effects, RENDER);
    assert_eq!(app.snapshot().battery, BatteryState::Usb {
        charge: ChargeState::Done
    });
}

#[test]
fn no_reading_does_not_render() {
    let mut app = App::new(Settings::DEFAULT, t(0));
    app.handle(Event::Battery(on_battery(3904)), t(5_000));
    let before = app.snapshot();
    let none = BatteryReading {
        vbat_mv: None,
        ..on_battery(0)
    };
    assert_eq!(app.handle(Event::Battery(none), t(35_000)), Effects::NONE);
    assert_eq!(app.snapshot(), before);
}

#[test]
fn fault_shows_and_the_next_reading_starts_fresh() {
    let mut app = App::new(Settings::DEFAULT, t(0));
    app.handle(Event::Battery(on_battery(3800)), t(1_000));
    assert!(app.handle(Event::Fault(Fault::Battery), t(31_000)).render);
    assert_eq!(app.snapshot().battery, BatteryState::Fault);
    app.handle(Event::Battery(on_battery(4100)), t(61_000));
    assert_eq!(app.snapshot().battery, BatteryState::Battery {
        percent: 91,
        millivolts: 4100
    });
}

#[test]
fn a_second_fault_does_not_render() {
    let mut app = App::new(Settings::DEFAULT, t(0));
    app.handle(Event::Fault(Fault::Battery), t(1_000));
    let effects = app.handle(Event::Fault(Fault::Battery), t(31_000));
    assert_eq!(effects, Effects::NONE);
    assert_eq!(app.snapshot().battery, BatteryState::Fault);
}

#[test]
fn battery_events_do_not_render_while_off() {
    let mut app = App::new(Settings::DEFAULT, t(0));
    long(&mut app, Button::Mode, 0);
    assert!(!app.snapshot().screen_on);
    let effects = app.handle(Event::Battery(on_battery(3904)), t(5_000));
    assert_eq!(effects, Effects::NONE);
    assert_eq!(app.snapshot().battery, BatteryState::Battery {
        percent: 63,
        millivolts: 3904
    });
    let effects = app.handle(Event::Fault(Fault::Battery), t(35_000));
    assert_eq!(effects, Effects::NONE);
    assert_eq!(app.snapshot().battery, BatteryState::Fault);
}

#[test]
fn battery_events_do_not_touch_the_timeout() {
    let mut app = App::new(Settings::DEFAULT, t(0));
    app.handle(Event::Button(edge(Button::Up, true, 0)), t(0));
    app.handle(Event::Button(edge(Button::Up, false, 100)), t(100));
    run(&mut app, 200);
    app.handle(Event::Battery(on_battery(3904)), t(60_000));
    assert_eq!(app.deadline(), Some(t(120_100)));
    app.handle(Event::Fault(Fault::Battery), t(90_000));
    assert_eq!(app.deadline(), Some(t(120_100)));
    let effects = app.handle(Event::Tick, t(120_100));
    assert!(!app.snapshot().screen_on);
    assert!(effects.screen.is_some());
}

#[test]
fn battery_events_keep_an_open_menu() {
    let mut app = App::new(Settings::DEFAULT, t(0));
    for i in 0..4 {
        press(&mut app, Button::Mode, 1_000 * i, 1_000 * i + 100);
    }
    app.handle(Event::Tick, t(5_000));
    for i in 0..3 {
        press(&mut app, Button::Down, 6_000 + 1_000 * i, 6_100 + 1_000 * i);
    }
    long(&mut app, Button::Up, 9_000);
    let menu = Some(Menu::Values {
        key: SettingKey::Brightness,
        highlight: 15,
    });
    assert_eq!(app.snapshot().menu, menu);
    let effects = app.handle(Event::Battery(on_battery(3904)), t(12_000));
    assert_eq!(effects, RENDER);
    assert_eq!(app.snapshot().menu, menu);
}
