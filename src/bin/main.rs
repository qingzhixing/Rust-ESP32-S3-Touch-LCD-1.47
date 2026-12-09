#![no_std]
#![no_main]
#![deny(
    clippy::mem_forget,
    reason = "mem::forget is generally not safe to do with esp_hal types, especially those \
    holding buffers for the duration of a data transfer."
)]
#![deny(clippy::large_stack_frames)]

use embedded_graphics::mono_font::MonoTextStyleBuilder;
use embedded_graphics::mono_font::ascii::FONT_6X10;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Circle, PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_hal::gpio::{Level, Output, OutputConfig};
use esp_hal::main;
use esp_hal::spi::master::Spi;
use esp_hal::time::{Instant, Rate};
use esp32_s3_touch_lcd::backlight::Backlight;
use esp32_s3_touch_lcd::display::Jd9853;
use esp32_s3_touch_lcd::display::rgb565::{self, BLACK};
use log::info;

// This creates a default app-descriptor required by the esp-idf bootloader.
// For more information see: <https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/system/app_image_format.html#application-description>
esp_bootloader_esp_idf::esp_app_desc!();

#[allow(
    clippy::large_stack_frames,
    reason = "it's not unusual to allocate larger buffers etc. in main"
)]
#[main]
fn main() -> ! {
    // generator version: 2.0.0
    // generator parameters: -o esp32s3 -o esp32s3-wroom-1-octal-psram -o stack-smashing-protection -o esp-backtrace -o log -o ci -o agents -o vscode -o esp

    esp_println::logger::init_logger_from_env();

    let config = esp_hal::Config::default().with_cpu_clock(CpuClock::max());
    let peripherals = esp_hal::init(config);

    // The following pins are used to bootstrap the chip. They are available
    // for use, but check the datasheet of the module for more information on them.
    // - GPIO0
    // - GPIO3
    // - GPIO45
    // - GPIO46
    // These GPIO pins are in use by some feature of the module and should not be used.
    let _gpio27 = peripherals.GPIO27;
    let _gpio28 = peripherals.GPIO28;
    let _gpio29 = peripherals.GPIO29;
    let _gpio30 = peripherals.GPIO30;
    let _gpio31 = peripherals.GPIO31;
    let _gpio32 = peripherals.GPIO32;
    let _gpio33 = peripherals.GPIO33;
    let _gpio34 = peripherals.GPIO34;
    let _gpio35 = peripherals.GPIO35;
    let _gpio36 = peripherals.GPIO36;
    let _gpio37 = peripherals.GPIO37;

    // 点亮 LCD_BL (GPIO46)
    let lcd_bl_pin = Output::new(peripherals.GPIO46, Level::Low, OutputConfig::default());
    let mut backlight = Backlight::new(lcd_bl_pin);
    backlight.on();
    info!("Backlight on.");

    let spi_cfg = esp_hal::spi::master::Config::default().with_frequency(Rate::from_mhz(80));
    let spi = Spi::new(peripherals.SPI2, spi_cfg)
        .expect("SPI2 config")
        .with_sck(peripherals.GPIO38)
        .with_mosi(peripherals.GPIO39);

    let cs = Output::new(peripherals.GPIO21, Level::High, OutputConfig::default());
    let dc = Output::new(peripherals.GPIO45, Level::Low, OutputConfig::default());
    let rst = Output::new(peripherals.GPIO40, Level::High, OutputConfig::default());

    let mut lcd = Jd9853::new(spi, cs, dc, rst);
    lcd.init().expect("JD9853 init");
    lcd.fill(BLACK).expect("fill");
    info!("JD9853 initialized.");

    // ---- M4 收尾自测 ----
    // 一次走完适配层的所有绘制路径，串口打印耗时，肉眼确认几何：
    //   1. 描边圆         只走 draw_iter（逐像素），回归"越界像素必须丢弃"
    //   2. 实心矩形       只走 fill_solid（一次窗口写整块）
    //   3. 负坐标实心矩形 fill_solid 的交集裁剪，可见部分应是 x ∈ [0, 40)
    //   4. 1 px 黑白细条  直接调 fill_contiguous：每段只有 1 像素宽，专盯
    //                     fill_span 的闭区间判断，以及整块从 x=50 起画时的 x_offset
    //   5. 文字           Text 必须设 background_color 才会走 fill_contiguous 快路径
    lcd.fill(BLACK).expect("clear");

    let t = Instant::now();
    Circle::new(Point::new(20, 10), 80)
        .into_styled(PrimitiveStyle::with_stroke(rgb565::WHITE, 2))
        .draw(&mut lcd)
        .expect("circle");
    info!("1/5 draw_iter (circle): {} ms", t.elapsed().as_millis());

    let t = Instant::now();
    Rectangle::new(Point::new(130, 20), Size::new(80, 40))
        .into_styled(PrimitiveStyle::with_fill(rgb565::GREEN))
        .draw(&mut lcd)
        .expect("filled rect");
    info!("2/5 fill_solid (rect): {} ms", t.elapsed().as_millis());

    let t = Instant::now();
    Rectangle::new(Point::new(-20, 100), Size::new(60, 30))
        .into_styled(PrimitiveStyle::with_fill(rgb565::BLUE))
        .draw(&mut lcd)
        .expect("clipped rect");
    info!(
        "3/5 fill_solid (clipped rect): {} ms",
        t.elapsed().as_millis()
    );

    // 这条最能抓住 fill_contiguous 的脚伤：颜色流从 area 左端开始，而 area 左端在
    // 屏幕 x=50——漏加 x_offset 会整条画到最左边；单像素段若被漏画（end >= start 写反），
    // 看到的是一片全黑。正确结果是 y=165 那行从 x=50 到 x=177 的黑白相间细条。
    let t = Instant::now();
    lcd.fill_contiguous(
        &Rectangle::new(Point::new(50, 165), Size::new(128, 1)),
        (0..128).map(|i| if i & 1 == 0 { rgb565::WHITE } else { BLACK }),
    )
    .expect("1px runs");
    info!(
        "4/5 fill_contiguous (1px runs): {} ms",
        t.elapsed().as_millis()
    );

    // 字体固定 6×10；Text 的 Point 是基线（默认 Alphabetic），y=150 时字形占 140..150。
    let mono = || {
        MonoTextStyleBuilder::new()
            .font(&FONT_6X10)
            .text_color(rgb565::WHITE)
            .background_color(BLACK)
            .build()
    };

    let t = Instant::now();
    Text::new("Hello, e-g!", Point::new(10, 150), mono())
        .draw(&mut lcd)
        .expect("text");
    // 从 x=300 起画，后半截落在屏幕外：验证右边界裁剪，裁错会看到回卷或花屏。
    Text::new("clip", Point::new(300, 120), mono())
        .draw(&mut lcd)
        .expect("clipped text");
    info!("5/5 text: {} ms", t.elapsed().as_millis());

    loop {
        core::hint::spin_loop();
    }

    // for inspiration have a look at the examples at https://github.com/esp-rs/esp-hal/tree/esp-hal-v1.2.2/examples
}
