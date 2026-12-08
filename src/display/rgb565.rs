//! RGB565 颜色类型与常用颜色常量。
//!
//! 屏接受 RGB565（每像素 2 字节、高字节先发），所以颜色在本项目里就是
//! 一个 `u16`。包成 newtype 是为了让签名自解释（`color: Rgb565` 而不是
//! `color: u16`），也方便以后加 `from_rgb` 之类的构造器。

/// RGB565 颜色，高字节先发。
///
/// 每像素 16 bit：`RRRRRGGG GGGBBBBB`（红 5、绿 6、蓝 5）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rgb565(u16);

impl Rgb565 {
    /// 从裸 `u16` 值构造，不做范围检查（任何 `u16` 都是合法颜色）。
    pub const fn new(raw: u16) -> Self {
        Self(raw)
    }

    /// 取出裸 `u16` 值。
    pub const fn raw(self) -> u16 {
        self.0
    }

    /// 转换成发往屏的两个字节：高字节在前。
    ///
    /// `0xF800`（红）→ `[0xF8, 0x00]`。手写移位很容易搞反字节序，所以统一走这里。
    pub const fn to_be_bytes(self) -> [u8; 2] {
        self.0.to_be_bytes()
    }
}

/// 黑色 `0x0000`。
pub const BLACK: Rgb565 = Rgb565::new(0x0000);
/// 白色 `0xFFFF`，三个通道全开；也是验屏时最不会骗人的颜色。
pub const WHITE: Rgb565 = Rgb565::new(0xFFFF);
/// 纯红 `0xF800`（R=31, G=0, B=0）。
pub const RED: Rgb565 = Rgb565::new(0xF800);
/// 纯绿 `0x07E0`（R=0, G=63, B=0）。
pub const GREEN: Rgb565 = Rgb565::new(0x07E0);
/// 纯蓝 `0x001F`（R=0, G=0, B=31）。
pub const BLUE: Rgb565 = Rgb565::new(0x001F);
