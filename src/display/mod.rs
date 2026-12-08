//! 显示驱动。
//!
//! - [`jd9853`]：JD9853 控制器（4-wire SPI，172×320，RGB565）
//! - [`rgb565`]：RGB565 颜色类型

pub mod jd9853;
pub mod rgb565;

pub use jd9853::Jd9853;
pub use rgb565::Rgb565;
