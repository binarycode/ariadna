//! What the screen shows: one of the five screens, and an open menu.

use crate::settings::SettingKey;

/// The five screens, in the order of short Mode presses.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
pub enum Screen {
    Map,
    Position,
    Trip,
    Navigate,
    Settings,
}

impl Screen {
    /// The screen after a short Mode press: Map → Position → Trip → Navigate
    /// → Settings → Map.
    pub fn next(self) -> Screen {
        match self {
            Screen::Map => Screen::Position,
            Screen::Position => Screen::Trip,
            Screen::Trip => Screen::Navigate,
            Screen::Navigate => Screen::Settings,
            Screen::Settings => Screen::Map,
        }
    }

    /// The name in the `screen <name>` log line.
    pub fn name(self) -> &'static str {
        match self {
            Screen::Map => "map",
            Screen::Position => "position",
            Screen::Trip => "trip",
            Screen::Navigate => "navigate",
            Screen::Settings => "settings",
        }
    }
}

/// A menu open over the Settings screen.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
pub enum Menu {
    /// The choices of `key`, with `highlight` the index of the marked one.
    Values {
        key: SettingKey,
        highlight: usize,
    },
    About,
}

#[cfg(test)]
mod tests {
    use super::Screen;

    const ALL: [Screen; 5] = [
        Screen::Map,
        Screen::Position,
        Screen::Trip,
        Screen::Navigate,
        Screen::Settings,
    ];

    #[test]
    fn next_goes_round_the_five_screens() {
        let next = ALL.map(Screen::next);
        assert_eq!(next, [
            Screen::Position,
            Screen::Trip,
            Screen::Navigate,
            Screen::Settings,
            Screen::Map
        ]);
    }

    #[test]
    fn names_are_the_log_names() {
        let names = ALL.map(Screen::name);
        assert_eq!(names, ["map", "position", "trip", "navigate", "settings"]);
    }
}
