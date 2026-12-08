use esp_hal::delay::Delay;
use esp_hal::gpio::Output;
use esp_hal::spi::master::Spi;
use esp_hal::{Blocking, spi};

pub struct Jd9853<'d> {
    // SPI
    spi: Spi<'d, Blocking>,
    // Chip Select
    cs: Output<'d>,
    // Data / Command
    dc: Output<'d>,
    // Reset
    rst: Output<'d>,
}

impl<'d> Jd9853<'d> {
    pub fn new(spi: Spi<'d, Blocking>, cs: Output<'d>, dc: Output<'d>, rst: Output<'d>) -> Self {
        Self { spi, cs, dc, rst }
    }

    pub fn reset(&mut self) {
        let delay = Delay::new();

        self.rst.set_low();
        delay.delay_millis(10); // >= 10us
        self.rst.set_high();
        delay.delay_millis(10); // >= 10ms 才能发命令
    }

    fn write_cmd(&mut self, cmd: u8) -> Result<(), spi::Error> {
        self.write_cmd_data(cmd, &[])
    }

    #[expect(dead_code, reason = "之后写像素数据时会用到")]
    fn write_data(&mut self, data: &[u8]) -> Result<(), spi::Error> {
        self.cs.set_low();
        self.dc.set_high(); // Data
        let result = self.spi.write(data);
        self.cs.set_high();
        result
    }

    /// 带参数的命令
    pub fn write_cmd_data(&mut self, cmd: u8, data: &[u8]) -> Result<(), spi::Error> {
        self.cs.set_low();
        self.dc.set_low();

        let mut result = self.spi.write(&[cmd]);
        if result.is_ok() && !data.is_empty() {
            self.dc.set_high(); // 同一个 CS 窗口内翻转 DC
            result = self.spi.write(data);
        }

        self.cs.set_high();
        result
    }

    pub fn init(&mut self) -> Result<(), spi::Error> {
        self.reset();

        let delay = Delay::new();

        // Sleep Out
        self.write_cmd(0x11)?;
        // 手册：SLPOUT 后 120ms 才能 DISP ON
        delay.delay_millis(120);
        //  Memory Access Control
        self.write_cmd_data(0x36, &[0x00])?;
        // COLMOD (Interface Pixel Format)：RGB565(16bpp)
        self.write_cmd_data(0x3A, &[0x55])?;
        // Display On
        self.write_cmd(0x29)?;
        Ok(())
    }
}
