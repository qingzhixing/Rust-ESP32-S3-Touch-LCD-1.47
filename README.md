# ESP32-S3-Touch-LCD-1.47 · Rust 开发工作区

Waveshare ESP32-S3-Touch-LCD-1.47（SKU 31202）的开发资料汇总，目标是用 **Rust** 在这块板子上跑图形界面。

- 官方文档：[https://docs.waveshare.net/ESP32-S3-Touch-LCD-1.47/](https://docs.waveshare.net/ESP32-S3-Touch-LCD-1.47/)
- 产品页：[https://www.waveshare.net/shop/ESP32-S3-Touch-LCD-1.47.htm](https://www.waveshare.net/shop/ESP32-S3-Touch-LCD-1.47.htm)

## 硬件规格

| 项目        | 参数                                                    |
| ------------- | --------------------------------------------------------- |
| 主控        | ESP32-S3R8（Xtensa LX7 双核 @240MHz）                   |
| 存储        | 512KB SRAM + 384KB ROM，叠封 8MB PSRAM，板载 16MB Flash |
| 无线        | 2.4GHz Wi-Fi 802.11 b/g/n + BLE 5，板载天线             |
| 屏幕        | 1.47" IPS 电容触摸，172×320，262K 色                   |
| 显示驱动 IC | JD9853（SPI）                                           |
| 触摸 IC     | AXS5106L（I2C，地址 0x63）                              |
| 扩展        | Micro SD 卡座（SDMMC 4-bit）、引出 GPIO、USB Type-C     |

## 引脚速查

| 功能     | GPIO              | 说明                           |
| ---------- | ------------------- | -------------------------------- |
| LCD_SCLK | 38                | SPI2 时钟                      |
| LCD_MOSI | 39                | SPI2 数据（MISO 未接）         |
| LCD_CS   | 21                | 片选                           |
| LCD_DC   | 45                | 命令/数据选择                  |
| LCD_RST  | 40                | 复位                           |
| LCD_BL   | 46                | 背光 PWM（LEDC，5kHz，10-bit） |
| I2C_SDA  | 42                | 触摸总线                       |
| I2C_SCL  | 41                | 触摸总线                       |
| TP_INT   | 47                | 触摸中断（输入）               |
| TP_RST   | 48                | 触摸复位                       |
| SD_CLK   | 16                | SDMMC                          |
| SD_CMD   | 15                | SDMMC                          |
| SD_D0~D3 | 17 / 18 / 13 / 14 | SDMMC 4-bit                    |

> 细节（SPI 80MHz、初始化命令表、触摸读点时序）见 [docs/HARDWARE-NOTES.md](docs/HARDWARE-NOTES.md)。

## 资料索引

| 文件                                                                                               | 用途                                                       |
| ---------------------------------------------------------------------------------------------------- | ------------------------------------------------------------ |
| [docs/HARDWARE-NOTES.md](docs/HARDWARE-NOTES.md)                                                   | 自己写驱动需要的全部参数（含可直接抄的 JD9853 初始化序列） |
| [docs/RUST-GETTING-STARTED.md](docs/RUST-GETTING-STARTED.md)                                       | 装工具链、生成工程、烧录、踩坑记录                         |
| [docs/ESP32-S3-Touch-LCD-1.47-Schematic.pdf](docs/ESP32-S3-Touch-LCD-1.47-Schematic.pdf)           | 原理图，查上拉/电源/GPIO 复用                              |
| [docs/esp32-s3_datasheet_cn.pdf](docs/esp32-s3_datasheet_cn.pdf)                                   | 芯片手册（引脚复用、时序、功耗）                           |
| [docs/esp32-s3_technical_reference_manual_cn.pdf](docs/esp32-s3_technical_reference_manual_cn.pdf) | 外设寄存器级细节（SPI/I2C/LEDC/USB）                       |

## 开发方式选择

| 路线                       | 特点                                                                                     | 适合                                   |
| ---------------------------- | ------------------------------------------------------------------------------------------ | ---------------------------------------- |
| **esp-hal**（no_std 裸机） | 纯 Rust，生态新，不依赖 ESP-IDF，启动快、二进制小；显示/触摸驱动要自己写（参数已整理好） | 想真正用 Rust 写嵌入式、做轻量产品固件 |

详细步骤见 [docs/RUST-GETTING-STARTED.md](docs/RUST-GETTING-STARTED.md)。
