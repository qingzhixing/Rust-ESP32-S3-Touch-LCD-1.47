//! 背光控制。
//!
//! 背光接在 `LCD_BL = GPIO46`，经 8050 低边开关驱动：**高电平点亮**。
//! GPIO46 同时是启动配置脚（bootstrap），但作为普通输出使用没有问题。

use esp_hal::gpio::{Level, Output};

/// 极性：`true` = 高电平点亮。换板子之前先看原理图再改这里。
const BACKLIGHT_ACTIVE_HIGH: bool = true;

/// 背光，是 LCD_BL 引脚的薄封装。
///
/// 创建后独占该引脚，用 [`Backlight::on`] / [`Backlight::off`] / [`Backlight::set`] 控制。
pub struct Backlight {
    pin: Output<'static>,
}

impl Backlight {
    /// 接管背光引脚。不改变引脚当前电平，要亮请调用 [`Backlight::on`]。
    pub fn new(pin: Output<'static>) -> Self {
        Self { pin }
    }

    /// 点亮背光。
    pub fn on(&mut self) {
        self.set(true);
    }

    /// 熄灭背光。
    pub fn off(&mut self) {
        self.set(false);
    }

    /// 返回**命令状态**（上次让它开还是关），不代表面板的实际亮度。
    pub fn is_enabled(&self) -> bool {
        self.pin.is_set_high() == BACKLIGHT_ACTIVE_HIGH
    }

    /// 翻转背光状态。
    ///
    /// 直接翻转引脚、不经过 [`Backlight::set`]；两种极性下结果都一致。
    pub fn toggle(&mut self) {
        self.pin.toggle();
    }

    /// 按逻辑开关设置背光，内部按极性常量换算成电平。
    pub fn set(&mut self, on: bool) {
        let level = if on == BACKLIGHT_ACTIVE_HIGH {
            Level::High
        } else {
            Level::Low
        };
        self.pin.set_level(level);
    }
}
