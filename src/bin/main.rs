#![no_std]
#![no_main]
#![deny(
    clippy::mem_forget,
    reason = "mem::forget is generally not safe to do with esp_hal types, especially those \
    holding buffers for the duration of a data transfer."
)]
#![deny(clippy::large_stack_frames)]

use core::sync::atomic::{AtomicU32, Ordering};

use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_hal::delay::Delay;
use esp_hal::gpio::{Level, Output, OutputConfig};
use esp_hal::i2c::master::{Config, I2c};
use esp_hal::main;
use esp_hal::spi::master::Spi;
use esp_hal::time::Rate;
use esp32_s3_touch_lcd::backlight::Backlight;
use esp32_s3_touch_lcd::display::lvgl_screen::{DRAW_BUF, SCREEN_CELL, Screen};
use esp32_s3_touch_lcd::display::rgb565::BLACK;
use esp32_s3_touch_lcd::display::{self, Jd9853};
use esp32_s3_touch_lcd::touch::touch_indev::TOUCH_CELL;
use esp32_s3_touch_lcd::touch::{TouchReader, axs5106l_chip};
use log::info;
use lvgl_rust::enums::{Align, EventCode};
use lvgl_rust::widgets::{Button, Label};
use lvgl_rust::{Handle, WidgetExt as _};

// This creates a default app-descriptor required by the esp-idf bootloader.
// For more information see: <https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/system/app_image_format.html#application-description>
esp_bootloader_esp_idf::esp_app_desc!();

struct Guard;
unsafe impl lvgl_rust::LvglAccess for Guard {}

static COUNTER: AtomicU32 = AtomicU32::new(0);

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

    let i2c = I2c::new(peripherals.I2C0, Config::default())
        .expect("I2C0 init")
        .with_sda(peripherals.GPIO42)
        .with_scl(peripherals.GPIO41);

    let touch_rst = Output::new(peripherals.GPIO48, Level::Low, OutputConfig::default());
    let mut touch = axs5106l_chip::Axs5106l::new(i2c, touch_rst);
    touch.reset();
    info!("Touch I2C ID = {:#04X}", touch.read_id().expect("touch id"));

    let mut guard = Guard;
    let mut lvgl = match lvgl_rust::init(&mut guard) {
        Ok(lvgl) => lvgl,
        Err(_) => panic!("LVGL init failed"),
    };
    info!("LVGL initialized.");

    let active_screen = Screen::new(lcd); // lcd 被移动进去，之后不能再碰 lcd
    let _display = lvgl_rust::Display::create(
        &mut lvgl,
        &SCREEN_CELL,
        active_screen,
        display::WIDTH as u32,  // 宽
        display::HEIGHT as u32, // 高
        lvgl_rust::DrawBuffers::single(&DRAW_BUF),
        lvgl_rust::RenderMode::Partial, // 40 行一块，必须 Partial
    )
    .expect("display");
    info!("LVGL Display created.");

    let _indev = lvgl_rust::Indev::create(
        &mut lvgl,
        &TOUCH_CELL,
        TouchReader::new(touch),
        lvgl_rust::IndevKind::Pointer,
    )
    .expect("indev");
    info!("LVGL Indev created.");

    let (label_handle, button_handle) = {
        let mut screen = lvgl.screen_active_mut().expect("screen");
        let label = Label::create(&mut screen).expect("label");
        label.set_text_u32(0);
        let label_handle = label.handle().expect("label handle");
        let button = Button::create(&mut screen).expect("button");
        let button_handle = button.handle().expect("button handle");
        (label_handle, button_handle)
    };

    label_handle.get_mut(&mut lvgl).expect("label").center();
    let mut button = button_handle.get_mut(&mut lvgl).expect("button");
    button.set_size(100, 60);
    button.align(Align::TOP_LEFT, 16, 16);

    button
        .view()
        .on_with(EventCode::CLICKED, label_handle, |e, lh: Handle<Label>| {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed) + 1;
            if let Ok(label) = lh.get(e.lv()) {
                label.set_text_u32(n);
            }
            info!("click {}", n);
        })
        .expect("on click");

    let delay = Delay::new();
    info!("LVGL loop start.");
    loop {
        lvgl_rust::tick_inc(1);
        lvgl.timer_handler();
        delay.delay_millis(1);
    }

    // for inspiration have a look at the examples at https://github.com/esp-rs/esp-hal/tree/esp-hal-v1.2.2/examples
}
