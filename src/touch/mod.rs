//! 触摸输入。
//!
//! 目前只有 AXS5106L（I2C 0x63）；协议与引脚见 `docs/HARDWARE-NOTES.md` §4。

pub mod axs5106l_chip;

pub use axs5106l_chip::Axs5106l;
