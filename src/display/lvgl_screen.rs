//! LVGL 显示后端：把 LVGL 的 flush 请求转给 [`Jd9853`]。

use crate::display::Jd9853;
use lvgl_rust::{DisplayCell, DrawBuf, Flush, FlushRequest};

// 缓冲区行数
const BUF_ROWS: usize = 40;
const BUF_BYTES: usize = 320 * BUF_ROWS * 2;

/// LVGL 的绘制缓冲（40 行）。
pub static DRAW_BUF: DrawBuf<BUF_BYTES> = DrawBuf::new();
/// 显示器的驱动槽。
pub static SCREEN_CELL: DisplayCell<Screen> = DisplayCell::new();

/// LVGL 的显示器后端，持有一块面板驱动。
///
/// 由 [`Display::create`](lvgl_rust::Display::create) 接管；LVGL 每次刷新时
/// 调用 [`Flush::flush`]，转成 [`Jd9853::draw_bytes`] 的一次窗口写入。
pub struct Screen {
    lcd: Jd9853<'static>,
}

impl Screen {
    /// 用已初始化的面板驱动创建 LVGL 显示器后端。
    pub fn new(lcd: Jd9853<'static>) -> Self {
        Self { lcd }
    }
}

impl Flush for Screen {
    fn flush(&mut self, mut req: FlushRequest<'_>) {
        // lv_area_t { x1, y1, x2, y2 }, i32
        let area = req.area();
        let x = area.x1 as u16;
        let y = area.y1 as u16;
        let w = (area.x2 - area.x1 + 1) as u16;
        let h = (area.y2 - area.y1 + 1) as u16;
        let stride = req.stride(); // 相邻两行起始字节的距离
        let pixels = req.pixels(); // &mut [u8], len = stride × h
        if let Err(e) = self.lcd.draw_bytes(x, y, w, h, pixels, stride) {
            log::warn!("flush failed: {e:?}");
        }
        // req 在这里被 drop 之后 LVGL 会自动收到 Buffer 可复用信号
    }
}
