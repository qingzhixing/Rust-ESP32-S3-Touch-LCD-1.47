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

impl Jd9853<'_> {
    /// 在第 `y` 行沿 x 方向画 `[start, end]` 的同色线段（闭区间，越界自动裁剪）。
    fn fill_span(&mut self, y: i32, start: i32, end: i32, color: Rgb565) -> Result<(), spi::Error> {
        let start = start.max(0);
        let end = end.min(super::WIDTH as i32 - 1);
        if !(0..super::HEIGHT as i32).contains(&y) {
            return Ok(());
        }
        if end >= start {
            self.fill_rect(start as u16, y as u16, (end - start + 1) as u16, 1, color)?;
        }
        Ok(())
    }
}

impl DrawTarget for Jd9853<'_> {
    type Color = Rgb565;

    type Error = spi::Error;

    /// 逐像素写入，是 e-g 的兜底路径（默认的 `fill_solid` / `fill_contiguous` 都落到这里）。
    ///
    /// 成本：每像素 3 个 CS 窗口（0x2A 列、0x2B 行、0x2C 数据），实测约 51 µs/px，
    /// 整屏 55,040 px 要 2.8 s。所以能走另外两条路径的图元绝不要退化成这条路。
    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        // e-g 不保证图元完全在屏内（贴边的 Circle、从负坐标开始的 Text 都是合法调用），
        // 越界像素必须丢掉：fill_rect 只收 u16，负坐标强转会变成 65531 这类大值，
        // 结果写进 GRAM 的不可见区域，表现是花屏而不是 panic。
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

    /// 连续色块：`colors` 是 `area` 的**行优先**颜色流，长度 `w * h`。
    ///
    /// 默认实现逐像素调 `draw_iter`（每像素 3 个 CS 窗口）；这里把同一行相邻的同色
    /// 像素合并成一条 `fill_span`，纯色块一行只发一次窗口头。代价是要自己守住三条
    /// 不变量：
    ///
    /// 1. 每行恰好消费 `w` 个颜色，即使这一行整体在屏幕外——颜色流按 area 排列，
    ///    少消费一颗会让后面所有行整体向左错位。
    /// 2. 下标是相对 `area.top_left` 的，而 `fill_span` 收绝对屏幕坐标：列要加
    ///    `x_offset`、行要加 `area.top_left.y`。
    /// 3. 段只在两处关闭：颜色变化时、以及行尾补一刀（最后一段不会自己结束）。
    fn fill_contiguous<I>(&mut self, area: &Rectangle, colors: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Self::Color>,
    {
        let w = area.size.width as i32;
        let h = area.size.height as i32;
        // 行/列下标都相对 area 左上角，这里记下它在屏幕上的 x，下面喂给 fill_span 前要加回。
        let x_offset = area.top_left.x;
        if w == 0 || h == 0 {
            return Ok(());
        }

        let mut colors_iter = colors.into_iter();
        for row in 0..h {
            let y = area.top_left.y + row;

            if y >= super::HEIGHT as i32 {
                break;
            }

            // 整行在屏幕上方：颜色必须吃掉，但一个像素都不能画。
            // 这里既不能 break（下面还有行要消费），也不能 continue 而不消费
            // （颜色流会错位，后面每一行都向左偏）。
            if y < 0 {
                for _ in 0..w {
                    let _ = colors_iter.next();
                }
                continue;
            }

            // 行内游程（run-length）：prev 记住上一个像素的颜色，颜色一变就关掉
            // [section_start, i-1] 这段。by_ref() 让 take 只借用迭代器，下一行还能接着读；
            // take(w) 同时保证每行恰好消费 w 个颜色。
            let mut section_start = 0;
            let mut prev: Option<Rgb565> = None;
            let mut last_x = 0;

            for (i, color) in colors_iter.by_ref().take(w as usize).enumerate() {
                let i = i as i32;
                if let Some(p) = prev
                    && p != color
                {
                    // 上一段结束
                    self.fill_span(y, x_offset + section_start, x_offset + i - 1, p)?;
                    section_start = i;
                }
                prev = Some(color);
                last_x = i;
            }

            // 行尾的最后一段不会触发上面的换色分支，必须显式关掉。
            // 用 last_x 而不是 w - 1：颜色流提前耗尽时只画实际收到的部分。
            if let Some(p) = prev {
                self.fill_span(y, x_offset + section_start, x_offset + last_x, p)?;
            }
        }
        Ok(())
    }
}
