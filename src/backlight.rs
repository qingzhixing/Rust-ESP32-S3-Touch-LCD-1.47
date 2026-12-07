use esp_hal::gpio::{Level, Output};

const BACKLIGHT_ACTIVE_HIGH: bool = true;

pub struct Backlight {
    pin: Output<'static>,
}

impl Backlight {
    pub fn new(pin: Output<'static>) -> Self {
        Self { pin }
    }
    pub fn on(&mut self) {
        self.set(true);
    }

    pub fn off(&mut self) {
        self.set(false);
    }

    pub fn is_enabled(&self) -> bool {
        self.pin.is_set_high() == BACKLIGHT_ACTIVE_HIGH
    }

    pub fn toggle(&mut self) {
        self.pin.toggle();
    }

    pub fn set(&mut self, on: bool) {
        let level = if on == BACKLIGHT_ACTIVE_HIGH {
            Level::High
        } else {
            Level::Low
        };
        self.pin.set_level(level);
    }
}
