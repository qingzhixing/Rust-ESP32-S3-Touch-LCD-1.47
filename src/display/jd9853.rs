use esp_hal::Blocking;
use esp_hal::gpio::Output;
use esp_hal::spi::master::Spi;

#[expect(dead_code, reason = "之后的 write_cmd / reset 会使用这些字段")]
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
}
