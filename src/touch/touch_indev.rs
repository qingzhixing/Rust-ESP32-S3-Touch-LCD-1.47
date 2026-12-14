//! 把 AXS5106L 的读点结果喂给 LVGL 的指针输入（`lvgl_rust::Read`）。
//!
//! LVGL 每个 `lv_timer_handler` 周期（约 30 ms）调用一次 [`TouchReader::read`]：
//! 读到点就映射坐标并置按下，读不到就上报“松开 + 停在最后位置”。

use lvgl_rust::IndevCell;

use crate::touch::{Axs5106l, map_to_screen};

/// LVGL 指针输入的回调载体：包着触摸驱动，并记住最后一次的屏幕坐标。
///
/// 抬手时必须回填最后坐标，否则 LVGL 会把指针丢到 (0, 0)，下一次点击的起点就错了。
pub struct TouchReader {
    touch: Axs5106l<'static>,
    last: (i32, i32), // 抬手时要回填最后位置
}

impl TouchReader {
    /// 接管触摸驱动，初始“最后位置”为屏幕原点。
    ///
    /// 触摸驱动本身已经复位并探活过；这里只做所有权转移。
    pub fn new(touch: Axs5106l<'static>) -> Self {
        Self {
            touch,
            last: (0, 0),
        }
    }
}

impl lvgl_rust::Read for TouchReader {
    fn read(&mut self, data: &mut lvgl_rust::IndevData<'_>) {
        match self.touch.read_point() {
            Ok(Some((rx, ry))) => {
                let (x, y) = map_to_screen(rx, ry);
                self.last = (x, y);
                data.set_point(x, y);
                data.set_pressed(true);
            }
            _ => {
                // 抬手或 I2C 出错，都按“松开 + 停在原地”处理
                data.set_point(self.last.0, self.last.1);
                data.set_pressed(false);
            }
        }
    }
}

/// `Indev::create` 要求的静态槽位（`lvgl-rust` 用它保证同一设备只创建一次）。
///
/// 一个 `IndevCell` 只能对应一个 `Indev`，重复创建会得到 `Error::AlreadyOwned`。
pub static TOUCH_CELL: lvgl_rust::IndevCell<TouchReader> = IndevCell::new(); // 是 const fn
