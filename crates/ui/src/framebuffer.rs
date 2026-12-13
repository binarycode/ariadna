use core::convert::Infallible;

use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::pixelcolor::raw::RawU16;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

pub const SCREEN_WIDTH: u16 = 222;
pub const SCREEN_HEIGHT: u16 = 480;

const BYTES_PER_PIXEL: usize = 2;

pub const fn buffer_len(width: u16, height: u16) -> usize {
    width as usize * height as usize * BYTES_PER_PIXEL
}

#[derive(Debug)]
#[derive(PartialEq)]
pub enum Error {
    WrongLength { expected: usize, actual: usize },
}

/// An RGB565 framebuffer over a caller-owned byte slice, stored in the panel
/// byte order (high byte first).
pub struct Framebuffer<'a> {
    bytes: &'a mut [u8],
    width: u16,
    height: u16,
}

impl<'a> Framebuffer<'a> {
    pub fn new(bytes: &'a mut [u8], width: u16, height: u16) -> Result<Self, Error> {
        let expected = buffer_len(width, height);
        if bytes.len() != expected {
            return Err(Error::WrongLength {
                expected,
                actual: bytes.len(),
            });
        }
        Ok(Self { bytes, width, height })
    }

    pub fn width(&self) -> u16 {
        self.width
    }

    pub fn height(&self) -> u16 {
        self.height
    }

    pub fn as_bytes(&self) -> &[u8] {
        self.bytes
    }

    pub fn pixel(&self, x: u16, y: u16) -> Option<Rgb565> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let index = self.index(x, y);
        let raw = u16::from_be_bytes([self.bytes[index], self.bytes[index + 1]]);
        Some(RawU16::new(raw).into())
    }

    fn index(&self, x: u16, y: u16) -> usize {
        (y as usize * self.width as usize + x as usize) * BYTES_PER_PIXEL
    }
}

fn encode(color: Rgb565) -> [u8; 2] {
    RawU16::from(color).into_inner().to_be_bytes()
}

impl OriginDimensions for Framebuffer<'_> {
    fn size(&self) -> Size {
        Size::new(self.width.into(), self.height.into())
    }
}

impl DrawTarget for Framebuffer<'_> {
    type Color = Rgb565;
    type Error = Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        for Pixel(point, color) in pixels {
            let (Ok(x), Ok(y)) = (u16::try_from(point.x), u16::try_from(point.y)) else {
                continue;
            };
            if x >= self.width || y >= self.height {
                continue;
            }
            let index = self.index(x, y);
            self.bytes[index..index + BYTES_PER_PIXEL].copy_from_slice(&encode(color));
        }
        Ok(())
    }

    fn fill_solid(&mut self, area: &Rectangle, color: Self::Color) -> Result<(), Self::Error> {
        let area = area.intersection(&self.bounding_box());
        let Some(bottom_right) = area.bottom_right() else {
            return Ok(());
        };
        let pixel = encode(color);
        let (left, right) = (area.top_left.x as usize, bottom_right.x as usize);
        for y in area.top_left.y as usize..=bottom_right.y as usize {
            let start = (y * self.width as usize + left) * BYTES_PER_PIXEL;
            let end = (y * self.width as usize + right + 1) * BYTES_PER_PIXEL;
            for chunk in self.bytes[start..end].as_chunks_mut::<BYTES_PER_PIXEL>().0 {
                *chunk = pixel;
            }
        }
        Ok(())
    }

    fn clear(&mut self, color: Self::Color) -> Result<(), Self::Error> {
        let pixel = encode(color);
        for chunk in self.bytes.as_chunks_mut::<BYTES_PER_PIXEL>().0 {
            *chunk = pixel;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_rejects_wrong_length() {
        let mut bytes = [0u8; 10];
        let result = Framebuffer::new(&mut bytes, 2, 2);
        assert_eq!(
            result.err(),
            Some(Error::WrongLength {
                expected: 8,
                actual: 10
            })
        );
    }

    #[test]
    fn pixel_bytes_are_big_endian() {
        let mut bytes = [0u8; 8];
        let mut frame = Framebuffer::new(&mut bytes, 2, 2).unwrap();
        Pixel(Point::new(1, 0), Rgb565::new(0b11111, 0, 0b00001))
            .draw(&mut frame)
            .unwrap();
        assert_eq!(&frame.as_bytes()[2..4], &[0xF8, 0x01]);
        assert_eq!(frame.pixel(1, 0), Some(Rgb565::new(0b11111, 0, 0b00001)));
    }

    #[test]
    fn drawing_outside_is_clipped() {
        let mut bytes = [0u8; 8];
        let mut frame = Framebuffer::new(&mut bytes, 2, 2).unwrap();
        for point in [Point::new(-1, 0), Point::new(2, 0), Point::new(0, 2), Point::new(0, -1)] {
            Pixel(point, Rgb565::WHITE).draw(&mut frame).unwrap();
        }
        assert_eq!(frame.as_bytes(), &[0u8; 8]);
    }

    #[test]
    fn fill_solid_clips_to_bounds() {
        let mut bytes = [0u8; 8];
        let mut frame = Framebuffer::new(&mut bytes, 2, 2).unwrap();
        frame
            .fill_solid(&Rectangle::new(Point::new(-1, -1), Size::new(2, 2)), Rgb565::WHITE)
            .unwrap();
        assert_eq!(frame.pixel(0, 0), Some(Rgb565::WHITE));
        assert_eq!(frame.pixel(1, 0), Some(Rgb565::BLACK));
        assert_eq!(frame.pixel(0, 1), Some(Rgb565::BLACK));
    }

    #[test]
    fn clear_sets_every_pixel() {
        let mut bytes = [0u8; 8];
        let mut frame = Framebuffer::new(&mut bytes, 2, 2).unwrap();
        frame.clear(Rgb565::WHITE).unwrap();
        assert_eq!(frame.as_bytes(), &[0xFF; 8]);
    }
}
