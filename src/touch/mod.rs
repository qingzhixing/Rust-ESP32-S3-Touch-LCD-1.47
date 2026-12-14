//! 触摸输入。
//!
//! 目前只有 AXS5106L（I2C 0x63）；协议与引脚见 `docs/HARDWARE-NOTES.md` §4。

pub mod axs5106l_chip;
pub mod touch_indev;

pub use axs5106l_chip::Axs5106l;
pub use touch_indev::TouchReader;

/// 面板原生坐标（竖屏 172×320）→ 屏幕坐标（横屏 320×172）。
pub fn map_to_screen(raw_x: u16, raw_y: u16) -> (i32, i32) {
    (i32::from(raw_y), i32::from(raw_x))
}
