use esp_hal::gpio::Output;

pub struct Backlight {
    pin: Output<'static>,
}

impl Backlight {
    pub fn new(pin: Output<'static>) -> Self {
        Self { pin }
    }
    pub fn on(&mut self) {
        self.pin.set_high();
    }

    pub fn off(&mut self) {
        self.pin.set_low();
    }

    pub fn is_on(&self) -> bool {
        self.pin.is_set_high()
    }

    pub fn toggle(&mut self) {
        if self.is_on() {
            self.off();
        } else {
            self.on();
        }
    }

    pub fn set(&mut self, on: bool) {
        if on {
            self.on();
        } else {
            self.off();
        }
    }
}
