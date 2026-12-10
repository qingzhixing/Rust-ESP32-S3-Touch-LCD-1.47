//! 显示驱动。
//!
//! - [`jd9853`]：JD9853 控制器（4-wire SPI，172×320，RGB565）
//! - [`rgb565`]：RGB565 颜色类型
//! - [`lvgl_screen`]：LVGL 显示后端（flush 桥接）

pub mod embedded_graphics;
pub mod jd9853;
pub mod lvgl_screen;
pub mod rgb565;

pub use jd9853::{HEIGHT, Jd9853, WIDTH};
pub use rgb565::Rgb565;
