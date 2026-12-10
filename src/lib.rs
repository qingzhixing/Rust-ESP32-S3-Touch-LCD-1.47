//! Waveshare ESP32-S3-Touch-LCD-1.47 的板级驱动 crate。
//!
//! 目标芯片 ESP32-S3R8（8 MB Octal PSRAM、16 MB Flash），`no_std`、**不启用 `alloc`**：
//! 所有缓冲由调用方提供，本 crate 不分配内存。
//!
//! # 模块
//!
//! - [`backlight`]：GPIO46 背光（8050 低边开关，高电平点亮）
//! - [`display`]：JD9853 SPI 屏驱动（172×320，RGB565）
//! - [`touch`]：AXS5106L 触摸（I2C 0x63，SDA 42 / SCL 41 / RST 48）
//!
//! # 硬件事实
//!
//! 引脚表、初始化序列、时序与踩坑记录见仓库文档 `docs/PROJECT-NOTES.md`、
//! `docs/HARDWARE-NOTES.md`；里程碑与下一步见 `docs/ROADMAP.md`。

#![no_std]
#![warn(missing_docs)]
#![warn(clippy::missing_errors_doc)]

pub mod backlight;
pub mod display;
pub mod touch;
