#![no_std]
#![no_main]
#![deny(
    clippy::mem_forget,
    reason = "mem::forget is generally not safe to do with esp_hal types, especially those \
    holding buffers for the duration of a data transfer."
)]
#![deny(clippy::large_stack_frames)]

use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_hal::delay::Delay;
use esp_hal::gpio::{Level, Output, OutputConfig};
use esp_hal::main;
use esp_hal::spi::master::Spi;
use esp_hal::time::{Instant, Rate};
use esp32_s3_touch_lcd::backlight::Backlight;
use esp32_s3_touch_lcd::display::Jd9853;
use esp32_s3_touch_lcd::display::jd9853::{HEIGHT, WIDTH};
use esp32_s3_touch_lcd::display::rgb565;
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
    info!("JD9853 initialized.");

    // 横屏验收：先整屏单色（查黑边与偏移），再画四边 + 原点（查方向）
    let delay = Delay::new();

    let t = Instant::now();
    lcd.fill(rgb565::WHITE).expect("fill white");
    info!("整屏白色: {} ms", t.elapsed().as_millis());
    delay.delay_millis(800);

    let t = Instant::now();
    lcd.fill(rgb565::RED).expect("fill red");
    info!("整屏红色: {} ms", t.elapsed().as_millis());
    delay.delay_millis(500);

    draw_landscape_check(&mut lcd).expect("landscape check");

    loop {
        core::hint::spin_loop();
    }

    // for inspiration have a look at the examples at https://github.com/esp-rs/esp-hal/tree/esp-hal-v1.2.2/examples
}

/// 横屏验收图：四条边各一个颜色 + 左上角青色块，用来判断方向和偏移。
///
/// - 边缘没有黑缝、白框四边都贴住出光区 → `WIDTH` / `HEIGHT` / `Y_OFFSET` 都对
/// - 红条在上、蓝条在下 → 没有上下颠倒（颠倒就把 `MADCTL_LANDSCAPE` 换成 `0x28`）
/// - 青色块在左上 → 逻辑原点在左上
/// - 中间的白线是水平线 → 横屏成功；若变成竖线，说明 MV 没生效、还是竖屏被裁
fn draw_landscape_check(lcd: &mut Jd9853<'_>) -> Result<(), esp_hal::spi::Error> {
    use rgb565::{BLACK, BLUE, RED, WHITE};

    let yellow = rgb565::Rgb565::new(0xFFE0);
    let cyan = rgb565::Rgb565::new(0x07FF);

    lcd.fill(BLACK)?;

    // 三条粗边，剩下的右边留空，方便看出有没有整体偏移
    lcd.fill_rect(0, 0, WIDTH, 6, RED)?;
    lcd.fill_rect(0, HEIGHT - 6, WIDTH, 6, BLUE)?;
    lcd.fill_rect(0, 0, 6, HEIGHT, yellow)?;

    // 青色原点块
    lcd.fill_rect(12, 12, 48, 20, cyan)?;

    // 水平中线：横屏时是横的，竖屏被裁时会变竖
    lcd.fill_rows(HEIGHT / 2, 2, WHITE)?;

    // 边框最后画，保证四边闭合
    lcd.draw_rect(0, 0, WIDTH, HEIGHT, WHITE)?;

    Ok(())
}
