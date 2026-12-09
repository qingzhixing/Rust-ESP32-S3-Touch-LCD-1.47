//! `embedded-graphics` 适配层。
//!
//! 给 [`Jd9853`] 实现 `DrawTarget`，让 e-g 的图元和文字能直接画到屏上。
//! 驱动本身不依赖 e-g，删掉本文件即回到纯驱动。

use embedded_graphics::pixelcolor::PixelColor;
use embedded_graphics::pixelcolor::raw::RawU16;
use embedded_graphics::prelude::*;
use esp_hal::spi;

use super::{Jd9853, Rgb565};

impl PixelColor for Rgb565 {
    type Raw = RawU16;
}

impl OriginDimensions for Jd9853<'_> {
    fn size(&self) -> Size {
        Size::new(super::WIDTH as u32, super::HEIGHT as u32)
    }
}

impl DrawTarget for Jd9853<'_> {
    type Color = Rgb565;

    type Error = spi::Error;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        for Pixel(point, color) in pixels.into_iter() {
            if !(0..super::WIDTH as i32).contains(&point.x)
                || !(0..super::HEIGHT as i32).contains(&point.y)
            {
                continue;
            }
            let x = point.x as u16;
            let y = point.y as u16;
            self.fill_rect(x, y, 1, 1, color)?
        }
        Ok(())
    }
}
