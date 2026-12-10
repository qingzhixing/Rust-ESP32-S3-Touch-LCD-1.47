# 硬件与驱动参数（Rust 移植参考）

所有数值取自官方 ESP-IDF 示例，以本地代码为准。

## 1. 总线拓扑


| 总线 | ESP-IDF 配置                                        | Rust（esp-hal）对应               |
| ------ | ----------------------------------------------------- | ----------------------------------- |
| LCD  | SPI2_HOST，Mode 0，80 MHz，DMA 自动通道             | `esp_hal::spi::master::Spi` + DMA |
| 触摸 | I2C port 0，主机模式，7-bit 地址 0x63               | `esp_hal::i2c::master::I2c`       |
| 背光 | LEDC timer0 / low-speed / channel0 / 10-bit / 5 kHz | `esp_hal::ledc`                   |

LCD 引脚：SCLK=38，MOSI=39，CS=21，DC=45，RST=40，BL=46（MISO 不接）。
触摸：SDA=42，SCL=41，INT=47，RST=48。
SD（SDMMC 4-bit）：CLK=16，CMD=15，D0=17，D1=18，D2=13，D3=14。

## 2. SPI 时序要点

- `spi_mode = 0`，`lcd_cmd_bits = 8`，`lcd_param_bits = 8`，`trans_queue_depth = 10`。
- 写命令：DC=0，发 1 字节命令；带参命令则 DC=1 紧接着发参数（一次连续发完）。
- 写像素：命令 `0x2C`（RAMWR），DC=1 连续发 RGB565 数据。
- 整屏 172×320×2 ≈ 110KB，必须 DMA 分批发；示例缓冲区为 `EXAMPLE_LCD_DRAW_BUFF_HEIGHT = 50`（172×50×2 = 17.2KB/批）。
- 16bpp RGB565，`rgb_ele_order = RGB`（不是 BGR）；若颜色发紫/发绿，先查 COLMOD 与字节序。

## 3. JD9853 初始化序列

上电/复位后的流程（`panel_jd9853_init` + `bsp_display_init`）：

1. 硬件复位：RST 拉低 → 10ms → 拉高 → 10ms。
2. 发 `0x11`（SLPOUT），等 100ms。
3. 发 `0x36`（MADCTL）= `0x00`；发 `0x3A`（COLMOD）= `0x55`（16bpp）。
4. 依次发送下表，每条后按 delay 延时。
5. `esp_lcd_panel_invert_color(true)` → 发 `0x21`（INVON）。
6. `mirror(false, false)` → 不改 MADCTL；`disp_on_off(true)` → `0x29`（DISPON）。

> 初始化表里 `0x2A`（CASET，列地址）已设为 **34..205**（172 像素），`0x2B`（PASET，页地址/行）为 **0..319**，所以 C 代码里 `set_gap` 是注释掉的。但**实测（2026-12-08）面板内部不做该偏移**：Rust 侧必须自己加 34，即窗口按逻辑坐标 0..171 传入、`set_window` 内换算成 34..205。
>
> 命名对照：手册把水平方向叫 **column**（CASET，轴 0..239），垂直方向叫 **page**（PASET，轴 0..319）；这里的 page 就是“行/line”，与内存分页无关。`0x2C` 被接受时列/页指针会复位到窗口起点，所以一帧只发一次 `0x2C`。

可直接抄的表：


| cmd  | data                                                                    | delay(ms) |
| ------ | ------------------------------------------------------------------------- | ----------- |
| 0x11 | —                                                                      | 120       |
| 0xDF | 98 53                                                                   | 0         |
| 0xDF | 98 53（发两次）                                                         | 0         |
| 0xB2 | 23                                                                      | 0         |
| 0xB7 | 00 47 00 6F                                                             | 0         |
| 0xBB | 1C 1A 55 73 63 F0                                                       | 0         |
| 0xC0 | 44 A4                                                                   | 0         |
| 0xC1 | 16                                                                      | 0         |
| 0xC3 | 7D 07 14 06 CF 71 72 77                                                 | 0         |
| 0xC4 | 00 00 A0 79 0B 0A 16 79 0B 0A 16 82                                     | 0         |
| 0xC8 | 3F 32 29 29 27 2B 27 28 28 26 25 17 12 0D 04 00（重复两遍，共 32 字节） | 0         |
| 0xD0 | 04 06 6B 0F 00                                                          | 0         |
| 0xD7 | 00 30                                                                   | 0         |
| 0xE6 | 14                                                                      | 0         |
| 0xDE | 01                                                                      | 0         |
| 0xB7 | 03 13 EF 35 35                                                          | 0         |
| 0xC1 | 14 15 C0                                                                | 0         |
| 0xC2 | 06 3A                                                                   | 0         |
| 0xC4 | 72 12                                                                   | 0         |
| 0xBE | 00                                                                      | 0         |
| 0xDE | 02                                                                      | 0         |
| 0xE5 | 00 02 00                                                                | 0         |
| 0xE5 | 01 02 00                                                                | 0         |
| 0xDE | 00                                                                      | 0         |
| 0x35 | 00（TEON）                                                              | 0         |
| 0x3A | 05（RGB565）                                                            | 0         |
| 0x2A | 00 22 00 CD（CASET 列 34..205）                                               | 0         |
| 0x2B | 00 00 01 3F（PASET 页 0..319）                                                | 0         |
| 0xDE | 02                                                                      | 0         |
| 0xE5 | 00 02 00                                                                | 0         |
| 0xDE | 00                                                                      | 0         |
| 0x29 | —（DISPON）                                                            | 0         |

Rust 侧建议结构：

```rust
pub struct InitCmd { pub cmd: u8, pub data: &'static [u8], pub delay_ms: u16 }

pub const JD9853_INIT: &[InitCmd] = &[
    InitCmd { cmd: 0x11, data: &[], delay_ms: 120 },
    InitCmd { cmd: 0xDF, data: &[0x98, 0x53], delay_ms: 0 },
    // … 其余同上表
];
```

驱动最小接口：

```rust
fn send_cmd(&mut self, cmd: u8);                                  // DC=0
fn send_data(&mut self, data: &[u8]);                             // DC=1
fn set_window(&mut self, x0: u16, y0: u16, x1: u16, y1: u16);     // 0x2A CASET / 0x2B PASET
fn write_pixels(&mut self, buf: &[u16]);                          // 0x2C + DC=1 批量
```

## 4. AXS5106L 触摸

- I2C 地址 **0x63**；复位：RST 低 → 10ms → 高 → 10ms。
- 读点：先写 1 字节寄存器 **0x01**，随后连续读 **14 字节**。整包排布是「1 字节预留 + 1 字节点数 + 2 个 6 字节点槽」：

| 字节 | 内容 |
| --- | --- |
| `0` | 预留（实测恒 `00`） |
| `1` | 点数，低 4 位有效（`& 0x0F`），高 4 位是别的字段 |
| `2..8` | 第 0 个点：X 高 4 位、X 低 8 位、Y 高 4 位、Y 低 8 位、2 字节未定 |
| `8..14` | 第 1 个点，布局同上（本面板恒 `FF`，见下） |

所以 `2 + 6i` 里的 `i` 是**点的序号**（0 或 1），`6` 是每个点占的字节数：`i = 0` 取字节 2～7，`i = 1` 取 8～13。字段明细：


| 偏移           | 含义                        |
| ---------------- | ----------------------------- |
| data[1] & 0x0F | 触摸点数（协议 2 槽，本面板实测恒 ≤ 1） |
| data[2 + 6i]   | 第 i 点 X 高 4 位（& 0x0F） |
| data[3 + 6i]   | 第 i 点 X 低 8 位           |
| data[4 + 6i]   | 第 i 点 Y 高 4 位（& 0x0F） |
| data[5 + 6i]   | 第 i 点 Y 低 8 位           |

即 `x = ((data[2+6i] & 0x0F) << 8) | data[3+6i]`，`y = ((data[4+6i] & 0x0F) << 8) | data[5+6i]`。
触摸区 172×320（rotation=0，不 swap）；驱动本身不做裁剪，示例在应用层钳制越界。

补充（2026-12-10，据官方 C 驱动与 toto04/axs5106l 源码核对）：

- **写侧没有配置命令**：官方 `touch_axs5106_init()` 函数体为空，芯片只靠 RST 引脚复位。
- **读法是两个独立事务**：官方先 `i2c_master_transmit(reg, 1)` 再 `i2c_master_receive(buf, len)`，中间有 STOP，不是 repeated START。
- **`0x08` 是芯片 ID 寄存器**，读 3 字节，首字节非零即视为正常（第三方驱动用作初始化判据）。
- **点数务必 `& 0x0F`**：第三方 Rust 驱动写成 `data[1] as usize`，高位非零时会误判成 16 点。

实测（2026-12-10，台阶 2 上板，100 ms 轮询）：

- **空闲不是全 `00`**：`data[1]` 的点数位为 0，但第 2～5 字节保留**上一次**的坐标（抬手后停在最后位置；上电初值也非零，如 `40 3A 01 17`）。判“有没有按”只能看 `data[1] & 0x0F`，不能看整包是否为 0。
- **只上报 1 个点**：第 2 个点槽（`data[8..14]`）恒为 `FF FF FF FF FF FF`，双指同时按也只有 `pts=1`。官方 C 驱动确实按 `points = data[1] & 0x0F`、上限 2 点循环解析，但本面板实际只填 slot 0；写侧又没有配置命令，没有“打开多点”的开关，按单点用。
- `data[6..8]` 恒为 `40 10`，含义未定（疑似压力/权重字段），解析坐标时不用管。
- 坐标实测范围：X ≈ 39…163（面板宽 172）、Y ≈ 70…286（面板高 320），原生就是竖屏口径，上屏前要按 M6 定的方向做 swap/mirror。

## 5. 背光

- 引脚 46，LEDC 10-bit，`duty = brightness * (1024 - 1) / 100`，5 kHz。
- 官方 `05_lvgl_brightness` 示例演示调光。

## 6. 与 Rust 相关的额外注意

- **8MB PSRAM**：LVGL 双缓冲时把帧缓冲放 PSRAM 可省内部 RAM；esp-hal 需启用 PSRAM 分配器（`esp-alloc`）。
- **16MB Flash**：足够放字体/图片；`04_lvgl_image`、`05_lvgl_sd_image` 演示了从 Flash/SD 加载图片。
- **SD 卡**：esp-hal 用 `esp_hal::sdmmc` + `embedded-sdmmc` 或 `fatfs` 挂载 FAT。
