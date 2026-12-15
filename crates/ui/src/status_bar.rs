use alloc::format;
use alloc::string::String;

use ariadna_core::app::GnssState;
use ariadna_core::app::Snapshot;
use ariadna_core::battery::BatteryState;
use ariadna_core::gnss::Fix as GnssFix;
use ariadna_core::gnss::TimeOfDay;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Circle;
use embedded_graphics::primitives::PrimitiveStyle;
use embedded_graphics::primitives::Rectangle;
use u8g2_fonts::types::FontColor;
use u8g2_fonts::types::VerticalPosition;

use crate::DrawError;
use crate::colors;
use crate::fonts;

pub const STATUS_BAR_HEIGHT: u16 = 18;

const MARGIN: i32 = 4;
const DOT_DIAMETER: u32 = 8;
const DOT_GAP: i32 = 4;
const CENTER_ROW: i32 = STATUS_BAR_HEIGHT as i32 / 2;

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub enum Fix {
    None,
    NoGnss,
    TwoD,
    ThreeD,
}

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub struct Clock {
    hours: u8,
    minutes: u8,
}

impl Clock {
    pub fn new(hours: u8, minutes: u8) -> Option<Clock> {
        if hours < 24 && minutes < 60 {
            Some(Clock { hours, minutes })
        } else {
            None
        }
    }

    pub fn hours(&self) -> u8 {
        self.hours
    }

    pub fn minutes(&self) -> u8 {
        self.minutes
    }
}

impl From<TimeOfDay> for Clock {
    fn from(time: TimeOfDay) -> Clock {
        Clock {
            hours: time.hours(),
            minutes: time.minutes(),
        }
    }
}

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub enum Battery {
    Unknown,
    Charging,
    Fault,
    Level(u8),
}

#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub struct StatusBar {
    pub fix: Fix,
    pub satellites: u8,
    pub recording: bool,
    pub clock: Option<Clock>,
    pub battery: Battery,
}

/// The bounding rectangles of the three groups of the bar.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
pub struct StatusBarLayout {
    pub left: Rectangle,
    pub middle: Rectangle,
    pub right: Rectangle,
}

impl StatusBar {
    pub const START: StatusBar = StatusBar {
        fix: Fix::None,
        satellites: 0,
        recording: false,
        clock: None,
        battery: Battery::Unknown,
    };

    pub fn from_snapshot(snapshot: &Snapshot) -> StatusBar {
        let (fix, satellites) = if snapshot.gnss == GnssState::Silent {
            (Fix::NoGnss, 0)
        } else {
            match snapshot.last {
                Some(update) => match update.fix {
                    GnssFix::ThreeD => (Fix::ThreeD, update.satellites_used.unwrap_or(0)),
                    GnssFix::TwoD => (Fix::TwoD, update.satellites_used.unwrap_or(0)),
                    GnssFix::NoFix => (Fix::None, update.satellites_in_view.unwrap_or(0)),
                },
                None => (Fix::None, 0),
            }
        };
        let clock = match snapshot.gnss {
            GnssState::Silent => None,
            _ => snapshot
                .last
                .and_then(|update| update.time)
                .map(|time| Clock::from(snapshot.settings.time_offset.apply(time))),
        };

        StatusBar {
            fix,
            satellites,
            recording: false,
            clock,
            battery: match snapshot.battery {
                BatteryState::Unknown => Battery::Unknown,
                BatteryState::Fault => Battery::Fault,
                BatteryState::Usb { .. } => Battery::Charging,
                BatteryState::Battery { percent, .. } => Battery::Level(percent),
            },
        }
    }

    pub fn layout(&self, width: u32) -> StatusBarLayout {
        let width = width as i32;
        let height = u32::from(STATUS_BAR_HEIGHT);
        let rectangle =
            |x: i32, group_width: i32| Rectangle::new(Point::new(x, 0), Size::new(group_width as u32, height));

        let left_width = text_width(&fix_text(self.fix, self.satellites));
        let right_width = text_width(&battery_text(self.battery));
        let middle_width = DOT_DIAMETER as i32 + DOT_GAP + text_width(&clock_text(self.clock));

        StatusBarLayout {
            left: rectangle(MARGIN, left_width),
            middle: rectangle(width / 2 - middle_width / 2, middle_width),
            right: rectangle(width - MARGIN - right_width, right_width),
        }
    }

    pub fn draw<D: DrawTarget<Color = Rgb565>>(&self, target: &mut D) -> Result<(), DrawError<D::Error>> {
        let layout = self.layout(target.bounding_box().size.width);

        Rectangle::new(
            Point::zero(),
            Size::new(target.bounding_box().size.width, u32::from(STATUS_BAR_HEIGHT)),
        )
        .into_styled(PrimitiveStyle::with_fill(colors::BAR_BACKGROUND))
        .draw(target)
        .map_err(DrawError::Target)?;

        draw_text(
            target,
            &fix_text(self.fix, self.satellites),
            layout.left.top_left.x,
            fix_color(self.fix),
        )?;

        let dot_x = layout.middle.top_left.x;
        if self.recording {
            Circle::new(Point::new(dot_x, CENTER_ROW - DOT_DIAMETER as i32 / 2), DOT_DIAMETER)
                .into_styled(PrimitiveStyle::with_fill(colors::RECORDING))
                .draw(target)
                .map_err(DrawError::Target)?;
        }
        draw_text(
            target,
            &clock_text(self.clock),
            dot_x + DOT_DIAMETER as i32 + DOT_GAP,
            colors::TEXT,
        )?;

        draw_text(
            target,
            &battery_text(self.battery),
            layout.right.top_left.x,
            battery_color(self.battery),
        )
    }
}

fn text_width(text: &str) -> i32 {
    fonts::TEXT
        .get_rendered_dimensions(text, Point::zero(), VerticalPosition::Center)
        .map(|dimensions| dimensions.advance.x)
        .unwrap_or(0)
}

fn draw_text<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    text: &str,
    x: i32,
    color: Rgb565,
) -> Result<(), DrawError<D::Error>> {
    fonts::TEXT.render(
        text,
        Point::new(x, CENTER_ROW),
        VerticalPosition::Center,
        FontColor::Transparent(color),
        target,
    )?;
    Ok(())
}

fn fix_text(fix: Fix, satellites: u8) -> String {
    let satellites = satellites.min(99);
    match fix {
        Fix::NoGnss => String::from("NO GNSS"),
        Fix::ThreeD => format!("3D {satellites}"),
        Fix::TwoD => format!("2D {satellites}"),
        Fix::None => format!("NO FIX {satellites}"),
    }
}

fn fix_color(fix: Fix) -> Rgb565 {
    match fix {
        Fix::ThreeD => colors::FIX_3D,
        Fix::TwoD => colors::FIX_2D,
        Fix::None | Fix::NoGnss => colors::FIX_NONE,
    }
}

fn battery_text(battery: Battery) -> String {
    match battery {
        Battery::Level(percent) => format!("{}%", percent.min(100)),
        Battery::Charging => String::from("CHG"),
        Battery::Unknown | Battery::Fault => String::from("--%"),
    }
}

fn battery_color(battery: Battery) -> Rgb565 {
    match battery {
        Battery::Level(percent) if percent <= 20 => colors::BATTERY_LOW,
        Battery::Fault => colors::BATTERY_LOW,
        _ => colors::TEXT,
    }
}

fn clock_text(clock: Option<Clock>) -> String {
    match clock {
        Some(clock) => format!("{:02}:{:02}", clock.hours, clock.minutes),
        None => String::from("--:--"),
    }
}

#[cfg(test)]
mod tests {
    use ariadna_core::battery::ChargeState;
    use ariadna_core::gnss::GnssUpdate;
    use ariadna_core::settings::Settings;
    use ariadna_core::settings::TimeOffset;

    use super::*;

    #[test]
    fn fix_text_names_the_fix_and_the_count() {
        assert_eq!(fix_text(Fix::ThreeD, 9), "3D 9");
        assert_eq!(fix_text(Fix::TwoD, 5), "2D 5");
        assert_eq!(fix_text(Fix::None, 4), "NO FIX 4");
    }

    #[test]
    fn satellites_clamp_to_99() {
        assert_eq!(fix_text(Fix::ThreeD, 120), "3D 99");
    }

    #[test]
    fn battery_text_shows_level_charging_or_unknown() {
        assert_eq!(battery_text(Battery::Level(87)), "87%");
        assert_eq!(battery_text(Battery::Charging), "CHG");
        assert_eq!(battery_text(Battery::Unknown), "--%");
        assert_eq!(battery_text(Battery::Fault), "--%");
    }

    #[test]
    fn battery_text_clamps_to_100() {
        assert_eq!(battery_text(Battery::Level(250)), "100%");
    }

    #[test]
    fn battery_is_red_at_20_and_below() {
        assert_eq!(battery_color(Battery::Level(20)), colors::BATTERY_LOW);
        assert_eq!(battery_color(Battery::Level(21)), colors::TEXT);
        assert_eq!(battery_color(Battery::Charging), colors::TEXT);
        assert_eq!(battery_color(Battery::Fault), colors::BATTERY_LOW);
        assert_eq!(battery_color(Battery::Unknown), colors::TEXT);
    }

    #[test]
    fn clock_text_pads_or_shows_dashes() {
        assert_eq!(clock_text(Clock::new(9, 5)), "09:05");
        assert_eq!(clock_text(None), "--:--");
    }

    #[test]
    fn clock_rejects_out_of_range() {
        assert_eq!(Clock::new(24, 0), None);
        assert_eq!(Clock::new(0, 60), None);
        assert!(Clock::new(23, 59).is_some());
    }

    #[test]
    fn no_gnss_text() {
        assert_eq!(fix_text(Fix::NoGnss, 9), "NO GNSS");
    }

    fn update(fix: GnssFix, time: Option<TimeOfDay>) -> GnssUpdate {
        GnssUpdate {
            date: None,
            time,
            fix,
            position: None,
            altitude_m: None,
            speed_mps: None,
            course_deg: None,
            accuracy_m: None,
            satellites_used: Some(7),
            satellites_in_view: Some(11),
        }
    }

    #[test]
    fn status_bar_follows_the_snapshot() {
        let time = TimeOfDay::new(12, 34, 56);
        let bar = |gnss, last| {
            StatusBar::from_snapshot(&Snapshot {
                gnss,
                last,
                ..Snapshot::START
            })
        };

        let silent = bar(GnssState::Silent, Some(update(GnssFix::ThreeD, time)));
        assert_eq!((silent.fix, silent.clock), (Fix::NoGnss, None));

        let fixed = bar(GnssState::Receiving, Some(update(GnssFix::ThreeD, time)));
        assert_eq!((fixed.fix, fixed.satellites), (Fix::ThreeD, 7));
        assert_eq!(fixed.clock, Clock::new(12, 34));
        let two_d = bar(GnssState::Receiving, Some(update(GnssFix::TwoD, None)));
        assert_eq!((two_d.fix, two_d.satellites, two_d.clock), (Fix::TwoD, 7, None));

        let searching = bar(GnssState::Receiving, Some(update(GnssFix::NoFix, time)));
        assert_eq!((searching.fix, searching.satellites), (Fix::None, 11));

        let waiting = bar(GnssState::Waiting, None);
        assert_eq!((waiting.fix, waiting.satellites, waiting.clock), (Fix::None, 0, None));
        assert!(!waiting.recording);
        assert_eq!(waiting.battery, Battery::Unknown);
    }

    #[test]
    fn status_bar_shows_the_battery_state() {
        let battery = |battery| {
            StatusBar::from_snapshot(&Snapshot {
                battery,
                ..Snapshot::START
            })
            .battery
        };
        assert_eq!(battery(BatteryState::Unknown), Battery::Unknown);
        assert_eq!(battery(BatteryState::Fault), Battery::Fault);
        assert_eq!(
            battery(BatteryState::Usb {
                charge: ChargeState::FastCharge
            }),
            Battery::Charging
        );
        assert_eq!(
            battery(BatteryState::Battery {
                percent: 63,
                millivolts: 3904
            }),
            Battery::Level(63)
        );
    }

    #[test]
    fn status_bar_clock_applies_the_offset() {
        let bar = StatusBar::from_snapshot(&Snapshot {
            gnss: GnssState::Receiving,
            last: Some(update(GnssFix::ThreeD, TimeOfDay::new(23, 30, 10))),
            settings: Settings {
                time_offset: TimeOffset::from_minutes(60).unwrap(),
                ..Settings::DEFAULT
            },
            ..Snapshot::START
        });
        assert_eq!(bar.clock, Clock::new(0, 30));
    }

    #[test]
    fn widest_groups_do_not_overlap() {
        let bar = StatusBar {
            fix: Fix::None,
            satellites: 99,
            recording: true,
            clock: Clock::new(23, 59),
            battery: Battery::Level(100),
        };
        let layout = bar.layout(222);
        assert!(layout.left.top_left.x >= 4);
        assert!(layout.left.top_left.x + layout.left.size.width as i32 + 4 <= layout.middle.top_left.x);
        assert!(layout.middle.top_left.x + layout.middle.size.width as i32 + 4 <= layout.right.top_left.x);
        assert!(layout.right.top_left.x + layout.right.size.width as i32 <= 222 - 4);
    }
}
