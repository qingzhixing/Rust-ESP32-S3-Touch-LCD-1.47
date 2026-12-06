# 从零用 Rust 开发这块板子

面向"没写过 Rust / 没写过 ESP32"的情况，按顺序做即可。工程目录：仓库里的 `rust/`。

## 0. 先理解两件事

1. **ESP32-S3 是 Xtensa 内核**，官方 Rust 编译器不带这个目标，必须装 esp-rs 的工具链（`espup`）。
2. **官方没有 Rust 版 JD9853/AXS5106L 驱动**，屏和触摸要自己写（参数见 [HARDWARE-NOTES.md](HARDWARE-NOTES.md)），这是本项目的主要工作量。

## 1. 装工具链（Windows，一次性）

PowerShell：

```powershell
# Rust 本体已装（本机 rustc 1.100.0）
rustup --version

# Xtensa 工具链（esp 分支编译器 + GCC 链接器 + LLVM）
cargo install espup --locked
espup install          # Windows 不需要 source export-esp.sh

# 工程生成器（替代老的 cargo-generate 模板）
cargo install esp-generate --locked

# 烧录 + 串口监视
cargo install espflash --locked
```

验证：`rustup toolchain list` 出现 `esp`；`rustup target list | findstr xtensa` 能看到 `xtensa-esp32s3-none-elf`。

> 网络慢用国内镜像，写入 `%USERPROFILE%\.cargo\config.toml`：
>
> ```toml
> [source.crates-io]
> replace-with = "rsproxy-sparse"
> [source.rsproxy-sparse]
> registry = "sparse+https://rsproxy.cn/index/"
> [net]
> git-fetch-with-cli = true
> ```

## 2. 生成第一个工程

```powershell
cd rust
esp-generate            # TUI：项目名 esp32s3-hello，芯片选 esp32s3
# 纯命令行：esp-generate -o esp32s3 --headless esp32s3-hello
cd esp32s3-hello
cargo run --release     # 编译 → espflash 烧录 → 自动串口监视
```

模板已配好 `.cargo/config.toml`（target + 链接脚本 + espflash runner）、`rust-toolchain.toml`（用 `esp` 工具链）、`Cargo.toml`（`esp-hal`、`esp-println`、`esp-backtrace`）。

板载 USB Type-C 直连 ESP32-S3 的 USB-Serial/JTAG，一般免驱。找不到串口时：`cargo run --release -- --port COM5`，或先跑 `espflash board-info`。

## 3. 学习顺序

1. **点灯 + 打印**：生成的工程本身就是闪 LED + `esp_println!`，先跑通。
2. **I2C 触摸**：初始化 I2C（SDA=42，SCL=41），读 0x63 的 0x01 寄存器 14 字节，把 X/Y 打到串口——屏没亮也能验证触摸硬件。
3. **SPI 点亮屏幕**：SPI2 + DC/CS/RST，先发 `0x11 → 0x3A=0x55 → 0x29`，再把整屏刷成纯色（`0x2A`/`0x2B` 窗口 + `0x2C` 写 172×320 个 RGB565）。屏亮了剩下就是重复劳动。
4. **完整初始化表**：把 [HARDWARE-NOTES.md](HARDWARE-NOTES.md) 的 32 条命令搬进代码，检查颜色（偏色先查 INVON 和 RGB565 字节序）。
5. **图形库**：`embedded-graphics`（轻量）或 `lvgl`（LVGL 绑定，需要 flush 回调）。
6. **外设**：LEDC 背光、SD 卡、Wi-Fi/BLE。

## 4. 两条路线怎么选


|           | esp-hal（no_std，本指南默认） | esp-idf-svc（std）       |
| ----------- | ------------------------------- | -------------------------- |
| 产物      | 裸机二进制，启动快、体积小    | 链接 ESP-IDF，体积大     |
| 显示驱动  | 自己写（参数已有）            | 可复用官方 C 组件        |
| LVGL      | `lvgl` crate + 自己实现 flush | `lvgl` crate + `esp_lcd` |
| Rust 体验 | 纯 Rust；no_std 要处理分配器  | 有 std，更好上手         |
| 构建依赖  | 只要 espup                    | 还要装 ESP-IDF           |
| 建议      | 想认真用 Rust 选它            | 只想尽快跑 LVGL 选它     |

> 现实建议：先用 esp-hal 把屏幕点亮（验证硬件 + 熟悉 Rust），LVGL 需求复杂了再考虑切 esp-idf-svc。

## 5. 参考资料

- 官方 C 驱动：`demo/…/ESP-IDF/03_lvgl_example/components/esp_lcd_jd9853/esp_lcd_jd9853.c`（初始化表）、`esp_lcd_touch_axs5106/esp_lcd_touch_axs5106.c`（读点）、`esp_bsp/`（引脚与 SPI/I2C）。
- 最简 Arduino 例子：`demo/…/Arduino/examples/01_gfx_helloworld/`。
- esp-hal 文档：[https://docs.rs/esp-hal](https://docs.rs/esp-hal)（1.2.3）；示例：[https://github.com/esp-rs/esp-hal/tree/main/examples](https://github.com/esp-rs/esp-hal/tree/main/examples)。
- 外设寄存器：`docs/esp32-s3_technical_reference_manual_cn.pdf`。

## 6. 常见坑


| 现象                                        | 原因 / 处理                                                                                       |
| --------------------------------------------- | --------------------------------------------------------------------------------------------------- |
| 找不到 `xtensa-esp32s3-none-elf` 目标       | 没装 espup，或没用 `esp` 工具链（检查 `rust-toolchain.toml`）                                     |
| `curl: (35) ... CRYPT_E_REVOCATION_OFFLINE` | 本机 schannel 吊销检查失败，curl 加 `--ssl-no-revoke`；cargo 可设 `CARGO_HTTP_CHECK_REVOKE=false` |
| `no such command: espflash`                 | `cargo install espflash --locked`                                                                 |
| 屏幕全白/全黑                               | 确认 `0x11` 后等够 120ms、RST 时序 10ms、背光 PWM 已开                                            |
| 偏色/反色                                   | 试 `INVON(0x21)` / `INVOFF(0x20)`，再对调 RGB565 高低字节                                         |
| 触摸坐标错位                                | 原始范围 172×320，rotation=0 不 swap，别套 320×172 窗口                                         |
| 烧录失败                                    | 按住 BOOT 再点 RESET 进下载模式；换 USB 口或数据线                                                |

## 7. 里程碑清单

- [ ]  工具链装好，模板工程 `cargo run --release` 能看到串口输出
- [ ]  I2C 读到触摸坐标
- [ ]  SPI 点亮屏幕，整屏纯色
- [ ]  完整初始化表 + 画线/画矩形
- [ ]  背光 PWM 可调
- [ ]  LVGL 或 embedded-graphics 跑起来
- [ ]  SD 卡挂载、读图显示
- [ ]  Wi-Fi 连网 + 界面数据刷新
