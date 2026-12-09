//! `embedded-graphics` 适配层。
//!
//! 给 [`Jd9853`] 实现 `DrawTarget`，让 e-g 的图元和文字能直接画到屏上。
//! 驱动本身不依赖 e-g，删掉本文件即回到纯驱动。

use embedded_graphics::pixelcolor::raw::RawU16;
use embedded_graphics::prelude::*;
use embedded_graphics::{pixelcolor::PixelColor, primitives::Rectangle};
use esp_hal::spi;

use super::{Jd9853, Rgb565};

/// e-g 只知道颜色类型要能转成原始数据；`Rgb565` 内部就是 16 位，直接复用。
impl PixelColor for Rgb565 {
    type Raw = RawU16;
}

/// 报告逻辑尺寸（横屏 320×172）。`DrawTarget` 的裁剪都依赖它，
/// 所以 `fill_solid` / `fill_contiguous` 里才能用 `bounding_box()`。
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
        // e-g 不保证图元完全在屏内，越界像素必须丢掉，
        // 否则 fill_rect 会写到可视区外面（窗口坐标虽然被 GRAM 接受，但看到的是花屏）。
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

    /// 单色矩形填充：先取交集，再一次性开一个窗口写完整块。
    ///
    /// 默认实现是逐像素调 `draw_iter`，一个 200×100 的实心矩形要 20,000 次
    /// 0x2A/0x2B/0x2C 事务；这里同样面积只发一次窗口头，实测 976 ms → 7 ms。
    ///
    /// 交集为空必须提前返回：`fill_rect` 内部要算 `x + w - 1`，宽度为 0 会下溢。
    fn fill_solid(&mut self, area: &Rectangle, color: Self::Color) -> Result<(), Self::Error> {
        let clip = area.intersection(&self.bounding_box());
        if clip.size.width == 0 || clip.size.height == 0 {
            return Ok(());
        }
        self.fill_rect(
            clip.top_left.x as u16,
            clip.top_left.y as u16,
            clip.size.width as u16,
            clip.size.height as u16,
            color,
        )
    }
}
