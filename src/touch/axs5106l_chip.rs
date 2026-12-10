//! AXS5106L 触摸控制器（I2C 地址 0x63）。
//!
//! 协议、寄存器与引脚见 docs/HARDWARE-NOTES.md 第 4 节；施工顺序见 docs/ROADMAP.md 的 M5。
//! 台阶 1（探活）：reset 打复位脉冲后读寄存器 0x08，能读到非 0xFF 的字节即说明芯片在线。

use esp_hal::Blocking;
use esp_hal::delay::Delay;
use esp_hal::gpio::Output;
use esp_hal::i2c::master::Error;
use esp_hal::i2c::master::I2c;

/// AXS5106L 电容触摸控制器。
///
/// 只持有总线与复位脚：中断脚（TP_INT / GPIO47）在 Stage 3 决定要不要走中断之前不占用。
pub struct Axs5106l<'d> {
    /// I2C0 主机，SDA = GPIO42 / SCL = GPIO41，默认 100 kHz。
    i2c: I2c<'d, Blocking>,
    /// 复位脚（GPIO48）。低电平复位；板上没有外部上拉，必须由 GPIO 驱动。
    rst: Output<'d>,
}

const ADDR: u8 = 0x63; // 7 位地址，右对齐
const REG_ID: u8 = 0x08;
const REG_TOUCH: u8 = 0x01;

impl<'d> Axs5106l<'d> {
    /// 用 I2C 主机与复位脚构造驱动。
    ///
    /// 构造过程不做任何总线通信；复位要显式调用 Axs5106l::reset。
    pub fn new(i2c: I2c<'d, Blocking>, rst: Output<'d>) -> Self {
        Self { i2c, rst }
    }

    /// 给触摸控制器打一次复位脉冲：RST 拉低 10 ms，再拉高 10 ms。
    ///
    /// 时序取自官方 ESP-IDF 驱动：它的 touch_axs5106_init() 是空函数，芯片初始化完全靠这条
    /// 复位脉冲。复位后建议再等 10~50 ms 才做第一次 I2C 读；若读到全 0xFF，把低电平时间加到
    /// 200 ms 再试。
    pub fn reset(&mut self) {
        let delay = Delay::new();
        self.rst.set_low();
        delay.delay_millis(10);
        self.rst.set_high();
        delay.delay_millis(80);
    }

    /// 先写寄存器地址 reg，再读 buf.len() 个字节填进 buf。
    ///
    /// 沿用官方驱动的两个独立事务写法：write 带 STOP，随后 read，而不是单事务的 repeated
    /// START。这样失败时能区分是地址没 ACK，还是读了但没数据。
    ///
    /// # Errors
    ///
    /// I2C 传输失败时返回 Error：从机不应答、总线错误或超时。
    pub fn read_reg(&mut self, reg: u8, buf: &mut [u8]) -> Result<(), Error> {
        self.i2c.write(ADDR, &[reg])?; // 写 1 字节寄存器地址，末尾 STOP
        self.i2c.read(ADDR, buf)?; // 重新 START + 地址 + 读
        Ok(())
    }

    /// 读芯片 ID：读寄存器 0x08 的一个字节。
    ///
    /// AXS5106L 没有公开手册给出该寄存器的固定值，所以这里只当探活用：能返回一个非 0xFF
    /// 的字节，就说明 0x63 这个从机在线并应答了。
    ///
    /// # Errors
    ///
    /// 同 Axs5106l::read_reg。
    pub fn read_id(&mut self) -> Result<u8, Error> {
        let mut buf = [0u8; 1];
        self.read_reg(REG_ID, &mut buf)?;
        Ok(buf[0])
    }

    /// 读 14 字节原始报文，不做解析。报文布局见 `docs/HARDWARE-NOTES.md` §4。
    ///
    /// # Errors
    ///
    /// I2C 传输失败时返回 [`Error`]。
    pub fn read_raw(&mut self, buf: &mut [u8; 14]) -> Result<(), Error> {
        self.read_reg(REG_TOUCH, buf)
    }

    /// 读一个触摸点；没按下时返回 `None`。
    ///
    /// 返回的是**面板原生坐标**（竖屏口径，宽 172、高 320），上屏前由应用层
    /// `map_to_screen` 交换两轴。判断“有没有按”只看点数位（`buf[1] & 0x0F`）：
    /// 抬手后坐标字节仍保留上一次的值，拿坐标判按下会把残留读数当成持续触摸。
    ///
    /// 本面板实测只上报 1 个点（第 1 个点槽恒为 `0xFF`），多一点时只用第 0 个。
    ///
    /// # Errors
    ///
    /// I2C 传输失败时返回 [`Error`]。
    pub fn read_point(&mut self) -> Result<Option<(u16, u16)>, Error> {
        let mut buf = [0u8; 14];
        self.read_raw(&mut buf)?;

        // 未按下
        if buf[1] & 0x0F == 0 {
            return Ok(None);
        }

        let x = (u16::from(buf[2] & 0x0F) << 8) | u16::from(buf[3]);
        let y = (u16::from(buf[4] & 0x0F) << 8) | u16::from(buf[5]);
        Ok(Some((x, y)))
    }
}
