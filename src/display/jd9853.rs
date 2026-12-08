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

/// 面板逻辑宽度（像素）。
///
/// 只有 172 列可见，而控制器 GRAM 有 240 列，差值见 [`X_OFFSET`]。
pub const WIDTH: u16 = 172;

/// 面板逻辑高度（像素），与控制器 GRAM 的 320 页一致。
pub const HEIGHT: u16 = 320;

/// 面板在 240 列 GRAM 中的起始列。
///
/// 实测（2026-12-08，真板）：面板内部**不**做这段映射，绘图时必须自己加；
/// 用 0 会让整个画面错位。调用方一律使用逻辑坐标 `0..WIDTH`，换算由
/// 私有的 `set_window` 负责。
pub const X_OFFSET: u16 = 34;

/// MADCTL 的 BGR 位（B3）：`1` = BGR 滤色片面板。
///
/// 本板实测必须置 1，否则红蓝互换。它同时是旋转取值的基址：
/// 0° = `0x08`、90° = `0x68`、180° = `0xC8`、270° = `0xA8`。
const MADCTL_BGR: u8 = 0x08;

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
        self.write_cmd_data(0x36, &[MADCTL_BGR])?;
        // COLMOD (Interface Pixel Format)：RGB565(16bpp)
        self.write_cmd_data(0x3A, &[0x55])?;
        // Display On
        self.write_cmd(0x29)?;

        Ok(())
    }

    /// 设置绘制窗口，参数是逻辑坐标，内部按 `X_OFFSET` 换算成 GRAM 列地址。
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

        let x0 = x0 + X_OFFSET;
        let x1 = x1 + X_OFFSET;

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

    /// 用单色填满整屏（172×320 像素）。
    ///
    /// `color` 是 RGB565、高字节先发，例如红 `0xF800`、绿 `0x07E0`、蓝 `0x001F`、白 `0xFFFF`。
    ///
    /// 整帧 110,080 字节，内部按行（344 字节）分 320 批发送；全程只发一次
    /// RAMWR(0x2C)，靠控制器地址自增走完窗口 —— 中途重发 `0x2C` 会把地址复位，画面会重复。
    ///
    /// # Errors
    ///
    /// SPI 写失败时返回 [`spi::Error`]；此时屏幕只被填了一部分。
    pub fn fill(&mut self, color: u16) -> Result<(), spi::Error> {
        self.set_window(0, 0, WIDTH - 1, HEIGHT - 1)?;

        // RAMWR
        self.write_cmd(0x2C)?;

        // 准备一行像素
        let pair = color.to_be_bytes(); // [高字节, 低字节]
        let mut row = [0u8; WIDTH as usize * 2];
        for px in row.chunks_exact_mut(2) {
            px.copy_from_slice(&pair);
        }

        // 逐行写满
        for _ in 0..HEIGHT {
            self.write_data(&row)?;
        }

        Ok(())
    }
}
