//! JD9853 显示控制器驱动（4-wire SPI，172×320，RGB565）。
//!
//! 典型用法：
//!
//! 1. [`Jd9853::new`] —— 交出 SPI2 与 CS/DC/RST 三条引脚的所有权；
//! 2. [`Jd9853::init`] —— 复位并发初始化序列，之后屏才接受像素；
//! 3. [`Jd9853::fill`] —— 用单色刷满整屏。
//!
//! 关键约束：这条屏的 MISO 没接，SPI 只能写，**读不回 GRAM**，所以没有
//! “读-改-写”式画点；一切绘制都是“设矩形窗口 + 整块写”。

use esp_hal::delay::Delay;
use esp_hal::gpio::Output;
use esp_hal::spi::master::Spi;
use esp_hal::{Blocking, spi};
use log::warn;

use super::Rgb565;

/// 面板逻辑宽度（像素）。
///
/// 横屏：320 是面板长边，落在 GRAM 的 320 个 page 上（PASET 轴）。
pub const WIDTH: u16 = 320;

/// 面板逻辑高度（像素）。
///
/// 横屏：172 是面板短边，落在 GRAM 的 240 个 column 里，差值见 [`Y_OFFSET`]。
pub const HEIGHT: u16 = 172;

/// 面板在 GRAM 240 个 column 中的起始地址（横屏下作用在 y 轴上）。
///
/// 实测（2026-12-08，真板）：面板内部**不**做这段映射，绘图时必须自己加；
/// 用 0 会让整个画面错位。`240 - 172 = 68` 两侧对称，所以翻方向后这个数不变。
/// 调用方一律使用逻辑坐标 `0..HEIGHT`，换算由私有的 `set_window` 负责。
pub const Y_OFFSET: u16 = 34;

/// 横屏用的 MADCTL 值：BGR(B3) + MV(B5)，即 `0x28`。
///
/// 实测记录（2026-12-08，青色原点块的落角）：
///
/// | 值 | 位 | 青色块 |
/// | --- | --- | --- |
/// | `0x88` | BGR + MY | 左下（但它是竖屏 172×320 正立） |
/// | `0xE8` | BGR + MV + MX + MY | 右下 |
/// | `0xA8` | BGR + MV + MY | 右上 |
/// | `0x68` | BGR + MV + MX | 左下 |
/// | `0x28` | BGR + MV | 左上 ← 本值 |
///
/// 规律（带 MV 时轴是交换的，很容易记反）：**MX 管屏幕上下，MY 管屏幕左右**。
///
/// - BGR(B3) 必须置 1，否则红蓝互换；
/// - MV(B5) 交换 column/page 两轴，是把 320 变成长边的唯一开关；
/// - `0x80` 是 MY、`0x40` 是 MX，写常量时别像本轮那样把 `0x80` 当成 `0x28` 的一部分。
pub const MADCTL_LANDSCAPE: u8 = 0x08 | 0x20;

/// JD9853 屏驱动，持有 SPI 总线与三条控制线。
///
/// 总线与引脚的所有权都在这里，所以同一时刻只可能存在一个实例；
/// `'d` 是 esp-hal 的 peripheral 生命周期。
pub struct Jd9853<'d> {
    /// SPI 总线（只写；MISO 未接）。
    spi: Spi<'d, Blocking>,
    /// 片选，低电平选中。
    cs: Output<'d>,
    /// 命令/数据选择：低 = 命令，高 = 数据。
    dc: Output<'d>,
    /// 硬件复位，低电平有效。
    rst: Output<'d>,
}

impl<'d> Jd9853<'d> {
    /// 组装驱动。
    ///
    /// 三条控制线的初始电平由调用方在创建 [`Output`] 时决定：CS 应为高（未选中）、
    /// DC 为低（命令）、RST 为高（不复位）。
    pub fn new(spi: Spi<'d, Blocking>, cs: Output<'d>, dc: Output<'d>, rst: Output<'d>) -> Self {
        Self { spi, cs, dc, rst }
    }

    /// 硬件复位：RST 拉低 10 ms、再拉高并等 10 ms，让控制器就绪。
    ///
    /// 手册下限是低电平 ≥ 10 µs、释放后 ≥ 10 ms 才能发命令；这里统一取 10 ms。
    pub fn reset(&mut self) {
        let delay = Delay::new();

        self.rst.set_low();
        delay.delay_millis(10); // >= 10us
        self.rst.set_high();
        delay.delay_millis(10); // >= 10ms 才能发命令
    }

    /// 发送一条无参数命令。
    fn write_cmd(&mut self, cmd: u8) -> Result<(), spi::Error> {
        self.write_cmd_data(cmd, &[])
    }

    /// 在已拉低的 CS 窗口内发送数据字节（DC 由本函数置高）。
    fn write_data(&mut self, data: &[u8]) -> Result<(), spi::Error> {
        self.cs.set_low();
        self.dc.set_high(); // Data
        let result = self.spi.write(data);
        self.cs.set_high();
        result
    }

    /// 发送一条命令及其参数。
    ///
    /// 命令与参数必须在**同一个 CS 窗口**内完成：手册只承诺“数据与下一条命令之间”
    /// 可以拉高 CS，没承诺命令与其参数之间可以。
    fn write_cmd_data(&mut self, cmd: u8, data: &[u8]) -> Result<(), spi::Error> {
        self.cs.set_low();
        self.dc.set_low();

        let mut result = self.spi.write(&[cmd]);
        if result.is_ok() && !data.is_empty() {
            self.dc.set_high(); // 同一个 CS 窗口内翻转 DC
            result = self.spi.write(data);
        }

        self.cs.set_high();
        result
    }

    /// 完整初始化：复位 → SLPOUT(0x11) → 120 ms → MADCTL → COLMOD → DISPON(0x29)。
    ///
    /// 必须在 [`Jd9853::fill`] 之前调用一次；重复调用会重新复位控制器。
    ///
    /// # Errors
    ///
    /// 任一条 SPI 写失败时返回 [`spi::Error`]，控制器可能停在半初始化状态，
    /// 调用方通常应重新调用本函数。
    pub fn init(&mut self) -> Result<(), spi::Error> {
        self.reset();

        let delay = Delay::new();

        // Sleep Out
        self.write_cmd(0x11)?;
        // 手册：SLPOUT 后 120ms 才能 DISP ON
        delay.delay_millis(120);
        //  Memory Access Control
        self.write_cmd_data(0x36, &[MADCTL_LANDSCAPE])?;
        // COLMOD (Interface Pixel Format)：RGB565(16bpp)
        self.write_cmd_data(0x3A, &[0x55])?;
        // Display On
        self.write_cmd(0x29)?;

        Ok(())
    }

    /// 设置绘制窗口，参数是逻辑坐标，内部按 [`Y_OFFSET`] 换算成 GRAM 地址。
    ///
    /// 端点都是**闭区间**（`x1`、`y1` 指向的像素会被写入）。
    ///
    /// # Arguments
    ///
    /// * `x0`, `x1` — 逻辑列坐标，范围 `0..WIDTH`
    /// * `y0`, `y1` — 逻辑行坐标，范围 `0..HEIGHT`
    ///
    /// # Errors
    ///
    /// SPI 传输失败时返回 [`spi::Error`]；此时窗口可能只写了一半。
    fn set_window(&mut self, x0: u16, y0: u16, x1: u16, y1: u16) -> Result<(), spi::Error> {
        debug_assert!(x0 <= x1 && x1 < WIDTH, "window x out of range");
        debug_assert!(y0 <= y1 && y1 < HEIGHT, "window y out of range");

        let y0 = y0 + Y_OFFSET;
        let y1 = y1 + Y_OFFSET;

        let [start_col_hi, start_col_lo] = x0.to_be_bytes();
        let [end_col_hi, end_col_lo] = x1.to_be_bytes();
        let [start_row_hi, start_row_lo] = y0.to_be_bytes();
        let [end_row_hi, end_row_lo] = y1.to_be_bytes();
        // CASET (Column Address Set)
        self.write_cmd_data(0x2A, &[start_col_hi, start_col_lo, end_col_hi, end_col_lo])?;
        // PASET (Page Address Set)
        self.write_cmd_data(0x2B, &[start_row_hi, start_row_lo, end_row_hi, end_row_lo])?;
        Ok(())
    }

    /// 把矩形裁到屏幕内；面积为零或完全在屏外返回 `None`。
    fn clip_rect(x: u16, y: u16, w: u16, h: u16) -> Option<(u16, u16, u16, u16)> {
        if w == 0 || h == 0 || x >= WIDTH || y >= HEIGHT {
            return None;
        }
        Some((x, y, w.min(WIDTH - x), h.min(HEIGHT - y)))
    }

    /// 用单色填充一个矩形区域。
    ///
    /// 这是整个驱动唯一的绘制原语：先 `set_window` 圈定范围，再发一次
    /// RAMWR(`0x2C`)，然后把 `h` 行像素连续灌进去。其它方法（[`Self::fill`]、
    /// [`Self::fill_rows`]、[`Self::draw_rect`]）都是它的组合。
    ///
    /// 坐标是逻辑坐标（左上角为原点），[`Y_OFFSET`] 由 `set_window` 内部补上。
    ///
    /// **越界按裁剪处理**：只画落在屏幕内的那部分；`w`/`h` 为 0 或整块都在屏外时
    /// 直接成功返回，一个像素都不写（见 [`Self::clip_rect`]）。所以调用方不必自己
    /// clamp，代价是贴边的图形会被切掉一截。
    ///
    /// 内存：固定用 `WIDTH * 2` = 640 B（一整行宽）的栈缓冲，再按 `w` 切片复用；不分配堆，
    /// 所以宽度不同也不会改变栈占用。
    ///
    /// # Arguments
    ///
    /// * `x`, `y` — 矩形左上角，逻辑坐标
    /// * `w`, `h` — 宽高（像素），可以超出屏幕，超出部分被裁掉
    /// * `color` — 填充色
    ///
    /// # Errors
    ///
    /// SPI 传输失败时返回 [`spi::Error`]；此时矩形只被填了一部分。
    pub fn fill_rect(
        &mut self,
        x: u16,
        y: u16,
        w: u16,
        h: u16,
        color: Rgb565,
    ) -> Result<(), spi::Error> {
        let Some((x, y, w, h)) = Self::clip_rect(x, y, w, h) else {
            return Ok(());
        };

        self.set_window(x, y, x + w - 1, y + h - 1)?;
        // RAMWR
        self.write_cmd(0x2C)?;

        // 宽度上界 Buffer
        let mut buf = [0u8; WIDTH as usize * 2];
        // 截取对应长度
        let row = &mut buf[..w as usize * 2];
        for px in row.as_chunks_mut::<2>().0 {
            *px = color.to_be_bytes();
        }
        for _ in 0..h {
            self.write_data(row)?;
        }

        Ok(())
    }

    /// 用单色刷满整屏（`WIDTH × HEIGHT`）。
    ///
    /// 等价于 `fill_rect(0, 0, WIDTH, HEIGHT, color)`。
    ///
    /// # Errors
    ///
    /// SPI 传输失败时返回 [`spi::Error`]，屏幕会停在半帧状态。
    pub fn fill(&mut self, color: Rgb565) -> Result<(), spi::Error> {
        self.fill_rect(0, 0, WIDTH, HEIGHT, color)
    }

    /// 从第 `y` 行开始，连续填充 `rows` 行整行宽的色块。
    ///
    /// 适合画进度条、分区背景：一次窗口调用刷多行，比逐行 `fill_rect` 少几个
    /// 命令窗口。
    ///
    /// # Errors
    ///
    /// SPI 传输失败时返回 [`spi::Error`]；`y + rows > HEIGHT` 时超出部分被裁掉。
    pub fn fill_rows(&mut self, y: u16, rows: u16, color: Rgb565) -> Result<(), spi::Error> {
        self.fill_rect(0, y, WIDTH, rows, color)
    }

    /// 画一个空心矩形的四条边框，边框厚度 1 像素。
    ///
    /// 四条边各自是一个窗口，都按整长绘制：上下是 `w × 1`，左右是 `1 × h`。
    /// 四个角因此被写两次——无害，换来的是不用为 `h - 2` 写任何退化判断。
    ///
    /// 宽或高为 0 时什么都不画（否则 `y + h - 1` 会下溢）。贴边时四条边各自
    /// 由 `fill_rect` 裁剪，所以边框可能只画出屏内那一段。
    ///
    /// # Errors
    ///
    /// SPI 传输失败时返回 [`spi::Error`]；`w` 或 `h` 为 0 时直接成功返回。
    pub fn draw_rect(
        &mut self,
        x: u16,
        y: u16,
        w: u16,
        h: u16,
        color: Rgb565,
    ) -> Result<(), spi::Error> {
        // 空矩形不画（否则 y + h - 1 会下溢）
        if w == 0 || h == 0 {
            return Ok(());
        }

        self.fill_rect(x, y, w, 1, color)?; // 上
        self.fill_rect(x, y + h - 1, w, 1, color)?; // 下
        self.fill_rect(x, y, 1, h, color)?; // 左
        self.fill_rect(x + w - 1, y, 1, h, color) // 右
    }

    /// 写 MADCTL（`0x36`），切换扫描方向或滤色片顺序。
    ///
    /// 本板是 BGR 滤色片面板，所以任何旋转值都要带 `0x08` 基址，
    /// 只发 `value` 本身会红蓝互换。改完方向后 `WIDTH`/`HEIGHT`、
    /// 列偏移 34 的轴向和触摸坐标映射都要一起改。
    ///
    /// # Errors
    ///
    /// SPI 传输失败时返回 [`spi::Error`]。
    pub fn set_madctl(&mut self, value: u8) -> Result<(), spi::Error> {
        self.write_cmd_data(0x36, &[value])
    }

    /// 把一块 RGB565 位图贴到以 `(x, y)` 为左上角的 `w × h` 矩形里。
    ///
    /// `colors` 按行优先排列，长度应为 `w * h`。坐标同样走 [`Self::clip_rect`]；
    /// 若 `colors` 不足 `h` 个完整行，只画能凑满的整行并打一条 warning
    /// （`draw_bitmap: short pixel buffer`）——这是调用方算错面积或 stride 的征兆，
    /// LVGL 正常刷新路径不该出现；行尾凑不满一行的剩余像素会被丢弃。
    ///
    /// 颜色按 RGB565 **大端两字节**写出（面板要 [高, 低]）；LVGL 内存里是小端，
    /// 接入时要交换两个字节，别把色值直接当 `u16` 传进来。
    ///
    /// # Arguments
    ///
    /// * `x`, `y` — 矩形左上角，逻辑坐标
    /// * `w`, `h` — 宽高（像素），可以超出屏幕，超出部分被裁掉
    /// * `colors` — 行优先的 RGB565 像素
    ///
    /// # Errors
    ///
    /// SPI 传输失败时返回 [`spi::Error`]；此时矩形只被写了一部分。
    pub fn draw_bitmap(
        &mut self,
        x: u16,
        y: u16,
        w: u16,
        h: u16,
        colors: &[u16],
    ) -> Result<(), spi::Error> {
        let Some((x, y, w, h)) = Self::clip_rect(x, y, w, h) else {
            return Ok(());
        };
        // 源数据可能不足 h 行（调用方算错面积或 stride）：按实际完整行数画，
        // 并报一次 warning。LVGL 正常刷新路径不应触发。
        let w_usize = w as usize;
        let rows = colors.len() / w_usize;
        if rows < h as usize {
            warn!(
                "draw_bitmap: short pixel buffer, area {}x{}, got {} pixels ({} complete rows), drawing {} rows",
                w,
                h,
                colors.len(),
                rows,
                rows
            );
        }

        let h = h.min(rows as u16);
        if h == 0 {
            return Ok(());
        }

        self.set_window(x, y, x + w - 1, y + h - 1)?;
        self.write_cmd(0x2C)?;

        let mut buf = [0u8; WIDTH as usize * 2]; // WIDTH = 320 → 640 字节
        for row in colors.chunks_exact(w_usize).take(h as usize) {
            let out = &mut buf[..w_usize * 2];
            for (px, &c) in out.as_chunks_mut::<2>().0.iter_mut().zip(row) {
                *px = c.to_be_bytes();
            }
            self.write_data(out)?;
        }
        Ok(())
    }

    /// 把一块 LVGL 字节缓冲画到以 `(x, y)` 为左上角的 `w × h` 区域。
    ///
    /// `data` 是 RGB565 小端字节流（LVGL 的内存布局），每行 `stride` 字节，
    /// 只有前 `w * 2` 字节是有效像素；本方法负责逐行裁剪并交换成面板要的
    /// 高字节在前顺序。坐标同样走 [`Self::clip_rect`]；若 `data` 不足以
    /// 凑满 `h` 个完整行，只画能凑满的整行并打一条 warning
    /// （`draw_bytes: short pixel buffer`）。
    ///
    /// # Errors
    ///
    /// 设置显示窗口或 SPI 传输失败时返回 [`spi::Error`]。
    pub fn draw_bytes(
        &mut self,
        x: u16,
        y: u16,
        w: u16,
        h: u16,
        data: &[u8],
        stride: usize,
    ) -> Result<(), spi::Error> {
        let Some((x, y, w, h)) = Self::clip_rect(x, y, w, h) else {
            return Ok(());
        };

        // 源数据可能不足 h 行（调用方算错面积或 stride）：按实际完整行数画，
        // 并报一次 warning。LVGL 正常刷新路径不应触发。
        let w_usize = w as usize;

        // stride 是一整行的字节数，必须能容下裁剪后的 w
        if stride < w_usize * 2 {
            warn!("draw_bytes: stride {stride} < row bytes {}", w_usize * 2);
            return Ok(());
        }

        if stride == 0 {
            return Ok(());
        }

        // 内存里凑得出几整行
        let rows = data.len() / stride;
        if rows < h as usize {
            warn!(
                "draw_bytes: short pixel buffer, area {}x{}, got {} bytes (stride {}, {} complete rows), drawing {} rows",
                w,
                h,
                data.len(),
                stride,
                rows,
                rows
            );
        }

        let h = h.min(rows as u16);
        if h == 0 {
            return Ok(());
        }

        self.set_window(x, y, x + w - 1, y + h - 1)?;
        self.write_cmd(0x2C)?;

        let mut buf: [u8; _] = [0u8; WIDTH as usize * 2];
        for row in data.chunks_exact(stride).take(h as usize) {
            let src = &row[..w_usize * 2];
            let out = &mut buf[..w_usize * 2];
            for (dst, pair) in out
                .as_chunks_mut::<2>()
                .0
                .iter_mut()
                .zip(src.as_chunks::<2>().0)
            {
                *dst = [pair[1], pair[0]]; // 小端 → 大端
            }
            self.write_data(out)?;
        }
        Ok(())
    }
}
