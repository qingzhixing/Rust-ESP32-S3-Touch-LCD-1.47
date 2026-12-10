#![no_std]
#![no_main]
#![deny(
    clippy::mem_forget,
    reason = "mem::forget is generally not safe to do with esp_hal types, especially those \
    holding buffers for the duration of a data transfer."
)]
#![deny(clippy::large_stack_frames)]

use embedded_graphics::mono_font::MonoTextStyleBuilder;
use embedded_graphics::mono_font::ascii::FONT_10X20;
use embedded_graphics::prelude::*;
use embedded_graphics::text::Text;
use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_hal::delay::Delay;
use esp_hal::gpio::{Level, Output, OutputConfig};
use esp_hal::i2c::master::{Config, I2c};
use esp_hal::spi::master::Spi;
use esp_hal::time::Rate;
use esp_hal::{main, spi};
use esp32_s3_touch_lcd::backlight::Backlight;
use esp32_s3_touch_lcd::display::rgb565::{self, BLACK};
use esp32_s3_touch_lcd::display::{self, Jd9853, Rgb565};
use esp32_s3_touch_lcd::touch::axs5106l_chip;
use log::{info, warn};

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

    let mono = || {
        MonoTextStyleBuilder::new()
            .font(&FONT_10X20)
            .text_color(rgb565::WHITE)
            .background_color(BLACK)
            .build()
    };

    Text::new("Hello, Embedded Graphics!", Point::new(10, 30), mono())
        .draw(&mut lcd)
        .expect("text");
    info!("Embedded Graphics Text drawn.");

    let i2c = I2c::new(peripherals.I2C0, Config::default())
        .expect("I2C0 init")
        .with_sda(peripherals.GPIO42)
        .with_scl(peripherals.GPIO41);

    let touch_rst = Output::new(peripherals.GPIO48, Level::Low, OutputConfig::default());
    let mut touch = axs5106l_chip::Axs5106l::new(i2c, touch_rst);
    touch.reset();
    info!("Touch ID = {:#04X}", touch.read_id().expect("touch id"));

    let delay = Delay::new();
    let mut last_touch: Option<(u16, u16)> = None;

    loop {
        match touch.read_point() {
            Ok(Some((rx, ry))) => {
                let (sx, sy) = map_to_screen(rx, ry);
                if let Some((px, py)) = last_touch {
                    draw_cross(&mut lcd, px, py, BLACK).expect("erase");
                }
                draw_cross(&mut lcd, sx, sy, rgb565::WHITE).expect("cross");
                last_touch = Some((sx, sy));
            }
            Ok(None) => {
                // if let Some((px, py)) = last_touch.take() {
                //     draw_cross(&mut lcd, px, py, BLACK).expect("erase");
                // }
            }
            Err(e) => warn!("touch read failed: {:?}", e),
        }
        delay.delay_millis(20);
    }

    // for inspiration have a look at the examples at https://github.com/esp-rs/esp-hal/tree/esp-hal-v1.2.2/examples
}

fn draw_cross(lcd: &mut Jd9853<'_>, x: u16, y: u16, color: Rgb565) -> Result<(), spi::Error> {
    lcd.fill_rect(x.saturating_sub(6), y, 13, 1, color)?;
    lcd.fill_rect(x, y.saturating_sub(6), 1, 13, color)?;
    Ok(())
}

fn map_to_screen(raw_x: u16, raw_y: u16) -> (u16, u16) {
    let sx = raw_y; // 屏横轴 ← 触摸竖轴
    let sy = raw_x; // 屏纵轴 ← 触摸横轴
    (sx.min(display::WIDTH - 1), sy.min(display::HEIGHT - 1))
}
