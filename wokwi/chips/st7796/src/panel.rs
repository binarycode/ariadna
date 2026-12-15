use embedded_graphics_core::pixelcolor::Rgb565;
use embedded_graphics_core::pixelcolor::Rgb888;
use embedded_graphics_core::pixelcolor::RgbColor;

use crate::COLUMN_OFFSET;
use crate::HEIGHT;
use crate::Screen;
use crate::WIDTH;

const RAM_COLUMNS: usize = 320;
const RAM_ROWS: usize = 480;
const LAST_COLUMN: u16 = RAM_COLUMNS as u16 - 1;
const LAST_ROW: u16 = RAM_ROWS as u16 - 1;

const SWRESET: u8 = 0x01;
const SLPIN: u8 = 0x10;
const SLPOUT: u8 = 0x11;
const INVOFF: u8 = 0x20;
const INVON: u8 = 0x21;
const DISPOFF: u8 = 0x28;
const DISPON: u8 = 0x29;
const CASET: u8 = 0x2A;
const RASET: u8 = 0x2B;
const RAMWR: u8 = 0x2C;
const MADCTL: u8 = 0x36;
const COLMOD: u8 = 0x3A;

const MADCTL_BGR: u8 = 1 << 3;
const MADCTL_MX: u8 = 1 << 6;
const MADCTL_MY: u8 = 1 << 7;
const COLMOD_RGB565: u8 = 0x55;

/// The flags that change the shown colour or position of every pixel.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
struct Flags {
    asleep: bool,
    display_on: bool,
    inverted: bool,
    madctl: u8,
    colmod: u8,
    dimmed: bool,
}

impl Flags {
    const RESET: Self = Self {
        asleep: true,
        display_on: false,
        inverted: false,
        madctl: 0,
        colmod: COLMOD_RGB565,
        dimmed: false,
    };
}

/// Model of the controller RAM, window and state flags.
#[derive(Debug)]
pub struct Panel {
    ram: Vec<u16>,
    flags: Flags,
    command: u8,
    params: [u8; 4],
    param_count: usize,
    high_byte: Option<u8>,
    column_window: (u16, u16),
    row_window: (u16, u16),
    column: u16,
    row: u16,
}

impl Panel {
    pub fn new() -> Self {
        Self {
            ram: vec![0; RAM_COLUMNS * RAM_ROWS],
            flags: Flags::RESET,
            command: 0,
            params: [0; 4],
            param_count: 0,
            high_byte: None,
            column_window: (0, LAST_COLUMN),
            row_window: (0, LAST_ROW),
            column: 0,
            row: 0,
        }
    }

    /// Hardware or software reset. The RAM keeps its contents, the screen turns
    /// black.
    pub fn reset(&mut self, screen: &mut impl Screen) {
        self.flags = Flags {
            dimmed: self.flags.dimmed,
            ..Flags::RESET
        };
        self.command = 0;
        self.param_count = 0;
        self.high_byte = None;
        self.column_window = (0, LAST_COLUMN);
        self.row_window = (0, LAST_ROW);
        self.column = 0;
        self.row = 0;
        self.redraw(screen);
    }

    /// A byte with DC low.
    pub fn command(&mut self, command: u8, screen: &mut impl Screen) {
        self.command = command;
        self.param_count = 0;
        self.high_byte = None;
        match command {
            SWRESET => self.reset(screen),
            SLPIN => self.update(screen, |f| f.asleep = true),
            SLPOUT => self.update(screen, |f| f.asleep = false),
            INVOFF => self.update(screen, |f| f.inverted = false),
            INVON => self.update(screen, |f| f.inverted = true),
            DISPOFF => self.update(screen, |f| f.display_on = false),
            DISPON => self.update(screen, |f| f.display_on = true),
            RAMWR => {
                self.column = self.column_window.0;
                self.row = self.row_window.0;
            }
            _ => {}
        }
    }

    /// Bytes with DC high.
    pub fn data(&mut self, bytes: &[u8], screen: &mut impl Screen) {
        for &byte in bytes {
            match self.command {
                CASET | RASET => self.window_byte(byte),
                MADCTL => self.update(screen, |f| f.madctl = byte),
                COLMOD => self.update(screen, |f| f.colmod = byte),
                RAMWR => self.pixel_byte(byte, screen),
                _ => {}
            }
        }
    }

    pub fn set_dimmed(&mut self, dimmed: bool, screen: &mut impl Screen) {
        self.update(screen, |f| f.dimmed = dimmed);
    }

    fn update(&mut self, screen: &mut impl Screen, change: impl FnOnce(&mut Flags)) {
        let before = self.flags;
        change(&mut self.flags);
        if self.flags != before {
            self.redraw(screen);
        }
    }

    fn window_byte(&mut self, byte: u8) {
        if self.param_count < self.params.len() {
            self.params[self.param_count] = byte;
            self.param_count += 1;
        }
        if self.param_count == self.params.len() {
            self.param_count = 0;
            let last = if self.command == CASET { LAST_COLUMN } else { LAST_ROW };
            let start = u16::from_be_bytes([self.params[0], self.params[1]]).min(last);
            let end = u16::from_be_bytes([self.params[2], self.params[3]])
                .min(last)
                .max(start);
            if self.command == CASET {
                self.column_window = (start, end);
            } else {
                self.row_window = (start, end);
            }
        }
    }

    fn pixel_byte(&mut self, byte: u8, screen: &mut impl Screen) {
        let Some(high) = self.high_byte.take() else {
            self.high_byte = Some(byte);
            return;
        };
        if self.flags.colmod != COLMOD_RGB565 {
            return;
        }
        let value = u16::from_be_bytes([high, byte]);
        self.ram[usize::from(self.row) * RAM_COLUMNS + usize::from(self.column)] = value;
        self.draw(self.column, self.row, screen);
        if self.column < self.column_window.1 {
            self.column += 1;
        } else {
            self.column = self.column_window.0;
            self.row = if self.row < self.row_window.1 {
                self.row + 1
            } else {
                self.row_window.0
            };
        }
    }

    fn redraw(&self, screen: &mut impl Screen) {
        for column in COLUMN_OFFSET..COLUMN_OFFSET + WIDTH {
            for row in 0..HEIGHT {
                self.draw(column, row, screen);
            }
        }
    }

    /// Sends one RAM pixel to the screen if its column is visible.
    fn draw(&self, column: u16, row: u16, screen: &mut impl Screen) {
        if !(COLUMN_OFFSET..COLUMN_OFFSET + WIDTH).contains(&column) {
            return;
        }
        let x = if self.flags.madctl & MADCTL_MX != 0 {
            column - COLUMN_OFFSET
        } else {
            COLUMN_OFFSET + WIDTH - 1 - column
        };
        let y = if self.flags.madctl & MADCTL_MY == 0 {
            row
        } else {
            LAST_ROW - row
        };
        let value = self.ram[usize::from(row) * RAM_COLUMNS + usize::from(column)];
        screen.set_pixel(x, y, self.shown(value));
    }

    fn shown(&self, value: u16) -> [u8; 4] {
        let flags = self.flags;
        if flags.asleep || !flags.display_on {
            return [0, 0, 0, 255];
        }
        let mut value = if flags.inverted { value } else { !value };
        if flags.madctl & MADCTL_BGR == 0 {
            value = (value & 0x07E0) | (value >> 11) | (value << 11);
        }
        let colour = Rgb888::from(Rgb565::new(
            (value >> 11) as u8 & 0x1F,
            (value >> 5) as u8 & 0x3F,
            value as u8 & 0x1F,
        ));
        let shift = if flags.dimmed { 2 } else { 0 };
        [colour.r() >> shift, colour.g() >> shift, colour.b() >> shift, 255]
    }
}

impl Default for Panel {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    const RED: [u8; 2] = [0xF8, 0x00];
    const BLUE: [u8; 2] = [0x00, 0x1F];
    const WHITE: [u8; 2] = [0xFF, 0xFF];

    #[derive(Default)]
    struct FakeScreen {
        pixels: HashMap<(u16, u16), [u8; 4]>,
    }

    impl Screen for FakeScreen {
        fn set_pixel(&mut self, x: u16, y: u16, rgba: [u8; 4]) {
            self.pixels.insert((x, y), rgba);
        }
    }

    fn ready(panel: &mut Panel, screen: &mut FakeScreen) {
        panel.command(0x11, screen);
        panel.command(0x36, screen);
        panel.data(&[0x48], screen);
        panel.command(0x3A, screen);
        panel.data(&[0x55], screen);
        panel.command(0x21, screen);
        panel.command(0x29, screen);
    }

    fn set_window(panel: &mut Panel, screen: &mut FakeScreen, columns: (u16, u16), rows: (u16, u16)) {
        for (command, (start, end)) in [(0x2A, columns), (0x2B, rows)] {
            panel.command(command, screen);
            let [s1, s0] = start.to_be_bytes();
            let [e1, e0] = end.to_be_bytes();
            panel.data(&[s1, s0, e1, e0], screen);
        }
    }

    fn write_at(panel: &mut Panel, screen: &mut FakeScreen, column: u16, row: u16, bytes: &[u8]) {
        set_window(panel, screen, (column, column), (row, row));
        panel.command(0x2C, screen);
        panel.data(bytes, screen);
    }

    fn pixel(screen: &FakeScreen, x: u16, y: u16) -> [u8; 4] {
        screen.pixels[&(x, y)]
    }

    #[test]
    fn shows_black_until_awake_and_on() {
        let (mut panel, mut screen) = (Panel::new(), FakeScreen::default());
        write_at(&mut panel, &mut screen, 49, 0, &RED);
        assert!(screen.pixels.values().all(|&p| p == [0, 0, 0, 255]));
        ready(&mut panel, &mut screen);
        assert_eq!(pixel(&screen, 0, 0), [255, 0, 0, 255]);
    }

    #[test]
    fn window_maps_column_49_to_x_0() {
        let (mut panel, mut screen) = (Panel::new(), FakeScreen::default());
        ready(&mut panel, &mut screen);
        write_at(&mut panel, &mut screen, 49, 0, &RED);
        write_at(&mut panel, &mut screen, 270, 0, &RED);
        write_at(&mut panel, &mut screen, 49, 479, &RED);
        assert_eq!(pixel(&screen, 0, 0), [255, 0, 0, 255]);
        assert_eq!(pixel(&screen, 221, 0), [255, 0, 0, 255]);
        assert_eq!(pixel(&screen, 0, 479), [255, 0, 0, 255]);
    }

    #[test]
    fn columns_outside_the_panel_are_not_shown() {
        let (mut panel, mut screen) = (Panel::new(), FakeScreen::default());
        write_at(&mut panel, &mut screen, 48, 0, &RED);
        write_at(&mut panel, &mut screen, 271, 0, &RED);
        assert!(screen.pixels.is_empty());
    }

    #[test]
    fn pixel_split_across_chunks() {
        let (mut panel, mut screen) = (Panel::new(), FakeScreen::default());
        ready(&mut panel, &mut screen);
        set_window(&mut panel, &mut screen, (49, 49), (0, 0));
        panel.command(0x2C, &mut screen);
        panel.data(&[0xF8], &mut screen);
        panel.data(&[0x00], &mut screen);
        assert_eq!(pixel(&screen, 0, 0), [255, 0, 0, 255]);
    }

    #[test]
    fn command_and_data_in_one_burst() {
        let (mut panel, mut screen) = (Panel::new(), FakeScreen::default());
        ready(&mut panel, &mut screen);
        panel.command(0x2A, &mut screen);
        panel.data(&[0, 49, 0, 49], &mut screen);
        panel.command(0x2B, &mut screen);
        panel.data(&[0, 0, 0, 0], &mut screen);
        panel.command(0x2C, &mut screen);
        panel.data(&RED, &mut screen);
        assert_eq!(pixel(&screen, 0, 0), [255, 0, 0, 255]);
    }

    #[test]
    fn ramwr_wraps_inside_window() {
        let (mut panel, mut screen) = (Panel::new(), FakeScreen::default());
        ready(&mut panel, &mut screen);
        set_window(&mut panel, &mut screen, (49, 50), (0, 1));
        panel.command(0x2C, &mut screen);
        for colour in [RED, RED, RED, RED, BLUE] {
            panel.data(&colour, &mut screen);
        }
        assert_eq!(pixel(&screen, 0, 0), [0, 0, 255, 255]);
    }

    #[test]
    fn ramwr_without_window_uses_full_ram() {
        let (mut panel, mut screen) = (Panel::new(), FakeScreen::default());
        ready(&mut panel, &mut screen);
        panel.command(0x2C, &mut screen);
        for _ in 0..49 {
            panel.data(&BLUE, &mut screen);
        }
        panel.data(&RED, &mut screen);
        assert_eq!(pixel(&screen, 0, 0), [255, 0, 0, 255]);
    }

    #[test]
    fn out_of_range_window_does_not_panic() {
        let (mut panel, mut screen) = (Panel::new(), FakeScreen::default());
        ready(&mut panel, &mut screen);
        set_window(&mut panel, &mut screen, (300, 400), (470, 600));
        panel.command(0x2C, &mut screen);
        for _ in 0..100 {
            panel.data(&RED, &mut screen);
        }
        set_window(&mut panel, &mut screen, (60, 50), (0, 0));
    }

    #[test]
    fn without_invon_colours_are_inverted() {
        let (mut panel, mut screen) = (Panel::new(), FakeScreen::default());
        ready(&mut panel, &mut screen);
        write_at(&mut panel, &mut screen, 49, 0, &RED);
        panel.command(0x20, &mut screen);
        assert_eq!(pixel(&screen, 0, 0), [0, 255, 255, 255]);
    }

    #[test]
    fn bgr_bit_clear_swaps_red_and_blue() {
        let (mut panel, mut screen) = (Panel::new(), FakeScreen::default());
        ready(&mut panel, &mut screen);
        write_at(&mut panel, &mut screen, 49, 0, &RED);
        panel.command(0x36, &mut screen);
        panel.data(&[0x40], &mut screen);
        assert_eq!(pixel(&screen, 0, 0), [0, 0, 255, 255]);
    }

    #[test]
    fn mx_clear_mirrors_columns() {
        let (mut panel, mut screen) = (Panel::new(), FakeScreen::default());
        ready(&mut panel, &mut screen);
        write_at(&mut panel, &mut screen, 49, 0, &RED);
        panel.command(0x36, &mut screen);
        panel.data(&[0x08], &mut screen);
        assert_eq!(pixel(&screen, 221, 0), [255, 0, 0, 255]);
    }

    #[test]
    fn vendor_commands_are_ignored() {
        let (mut panel, mut screen) = (Panel::new(), FakeScreen::default());
        let init: [(u8, &[u8]); 12] = [
            (0x01, &[]),
            (0x11, &[]),
            (0xF0, &[0xC3]),
            (0xF0, &[0x96]),
            (0xB4, &[0x01]),
            (0xB6, &[0x80, 0x02, 0x3B]),
            (0xE8, &[0x40, 0x8A, 0x00, 0x00, 0x29, 0x19, 0xA5, 0x33]),
            (0xC1, &[0x06]),
            (0xC2, &[0xA7]),
            (0xC5, &[0x18]),
            (0xE0, &[
                0xF0, 0x09, 0x0B, 0x06, 0x04, 0x15, 0x2F, 0x54, 0x42, 0x3C, 0x17, 0x14, 0x18, 0x1B,
            ]),
            (0xE1, &[
                0xE0, 0x09, 0x0B, 0x06, 0x04, 0x03, 0x2B, 0x43, 0x42, 0x3B, 0x16, 0x14, 0x17, 0x1B,
            ]),
        ];
        for (command, data) in init {
            panel.command(command, &mut screen);
            panel.data(data, &mut screen);
        }
        for (command, data) in [(0xF0, 0x3C), (0xF0, 0x69)] {
            panel.command(command, &mut screen);
            panel.data(&[data], &mut screen);
        }
        panel.command(0x13, &mut screen);
        ready(&mut panel, &mut screen);
        write_at(&mut panel, &mut screen, 49, 0, &RED);
        write_at(&mut panel, &mut screen, 270, 0, &RED);
        write_at(&mut panel, &mut screen, 49, 479, &RED);
        assert_eq!(pixel(&screen, 0, 0), [255, 0, 0, 255]);
        assert_eq!(pixel(&screen, 221, 0), [255, 0, 0, 255]);
        assert_eq!(pixel(&screen, 0, 479), [255, 0, 0, 255]);
    }

    #[test]
    fn reset_blanks_the_screen() {
        let (mut panel, mut screen) = (Panel::new(), FakeScreen::default());
        ready(&mut panel, &mut screen);
        write_at(&mut panel, &mut screen, 49, 0, &RED);
        assert_eq!(pixel(&screen, 0, 0), [255, 0, 0, 255]);
        panel.command(0x01, &mut screen);
        assert_eq!(pixel(&screen, 0, 0), [0, 0, 0, 255]);

        ready(&mut panel, &mut screen);
        assert_eq!(pixel(&screen, 0, 0), [255, 0, 0, 255]);
        panel.reset(&mut screen);
        assert_eq!(pixel(&screen, 0, 0), [0, 0, 0, 255]);
    }

    #[test]
    fn dimmed_shows_a_quarter() {
        let (mut panel, mut screen) = (Panel::new(), FakeScreen::default());
        ready(&mut panel, &mut screen);
        write_at(&mut panel, &mut screen, 49, 0, &WHITE);
        panel.set_dimmed(true, &mut screen);
        assert_eq!(pixel(&screen, 0, 0), [63, 63, 63, 255]);
        panel.set_dimmed(false, &mut screen);
        assert_eq!(pixel(&screen, 0, 0), [255, 255, 255, 255]);
    }
}
