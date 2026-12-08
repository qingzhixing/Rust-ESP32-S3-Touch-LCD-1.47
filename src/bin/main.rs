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

    // M3 验收画面：每个图元只验证一件事
    let t = Instant::now();
    draw_acceptance_screen(&mut lcd).expect("acceptance screen");
    info!("验收画面绘制: {} ms", t.elapsed().as_millis());

    // 画面不动，只改 MADCTL：8 个方向每 3 秒轮一遍
    madctl_sweep(&mut lcd);

    // for inspiration have a look at the examples at https://github.com/esp-rs/esp-hal/tree/esp-hal-v1.2.2/examples
}

/// 每 3 秒换一个 MADCTL 值，找出哪个朝向是「正的」。
///
/// 只改读写方向、不改 GRAM 内容，所以同一张验收图会换个朝向重新出现。
/// 判据：青色原点标记在左上、红条在上、对角点从左上走到右下。
fn madctl_sweep(lcd: &mut Jd9853<'_>) -> ! {
    // 0x08 = BGR 基址；只有带 MV(0x20) 的值能把转置变成旋转
    const MODES: [u8; 8] = [0x08, 0x28, 0x48, 0x68, 0x88, 0xA8, 0xC8, 0xE8];

    let delay = Delay::new();

    loop {
        for mode in MODES {
            lcd.set_madctl(mode).expect("MADCTL");
            info!("MADCTL = 0x{mode:02X}");
            delay.delay_millis(3000);
        }
    }
}

/// 画 M3 的验收图：四组判据分别对应一类坐标或字节序 bug。
///
/// - 白色 1px 边框：贴死内缩区域且闭合 → `WIDTH` / `HEIGHT` / `set_window` 端点都对
/// - 三条 45px 色条：无缝相接 → `fill_rows` 的 `rows` 计数正确
/// - 2px 棋盘格：行列笔直 → 行内像素没有整体错位或字节序颠倒
/// - 对角虚线点：沿斜线均匀分布 → 扫描方向与窗口坐标一致
/// - 青色原点标记：落在哪一角，逻辑原点就在哪一角
fn draw_acceptance_screen(lcd: &mut Jd9853<'_>) -> Result<(), esp_hal::spi::Error> {
    use rgb565::{BLACK, BLUE, GREEN, RED, WHITE};

    let yellow = rgb565::Rgb565::new(0xFFE0);

    let cyan = rgb565::Rgb565::new(0x07FF);

    // 屏是圆角，最外圈十几像素会被遮罩吃掉，所以所有判据都内缩
    const M: u16 = 12;

    lcd.fill(BLACK)?;

    // 三条紧邻的色条：40+45=85，85+45=130，130+45=175，条间不允许出现黑缝
    lcd.fill_rect(22, 40, 128, 45, RED)?;
    lcd.fill_rect(22, 85, 128, 45, GREEN)?;
    lcd.fill_rect(22, 130, 128, 45, BLUE)?;

    // 走 fill_rows 而不是 fill_rect 的色带
    lcd.fill_rows(184, 10, yellow)?;

    // 2px 棋盘格：只画白格，黑格留给背景
    for band in 0..20u16 {
        let y = 200 + band * 2;
        for col in 0..64u16 {
            if (band + col) % 2 == 0 {
                lcd.fill_rect(22 + col * 2, y, 2, 2, WHITE)?;
            }
        }
    }

    // 对角虚线点：(22,250) 走到 (147,300)
    for i in 0..26u16 {
        lcd.fill_rect(22 + i * 5, 250 + i * 2, 3, 3, yellow)?;
    }

    // 边框最后画，保证整圈闭合不被色块压断
    lcd.draw_rect(M, M, WIDTH - 2 * M, HEIGHT - 2 * M, WHITE)?;

    // 原点标记：只有这一个角是青色，其余三个红，用来判断坐标系朝哪边
    lcd.fill_rect(M + 2, M + 2, 10, 10, cyan)?;
    lcd.fill_rect(WIDTH - M - 12, M + 2, 10, 10, RED)?;
    lcd.fill_rect(M + 2, HEIGHT - M - 12, 10, 10, RED)?;
    lcd.fill_rect(WIDTH - M - 12, HEIGHT - M - 12, 10, 10, RED)?;

    Ok(())
}
