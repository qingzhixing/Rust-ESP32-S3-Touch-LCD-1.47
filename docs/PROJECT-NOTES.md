# 项目交接笔记

> 这份文档是给**下一个会话的 AI**（以及未来的自己）看的：项目当前状态、已定决策、踩过的坑、下一步计划。
> 新的对话开始时，先读这份和 `AGENTS.md`，再读 `docs/HARDWARE-NOTES.md`（驱动参数），基本就能接上。

最后更新：2026-12-08

## 1. 项目目标与协作约定

- 目标：用 **Rust** 在 Waveshare ESP32-S3-Touch-LCD-1.47（SKU 31202）上从零实现显示 + 触摸，最终跑 LVGL。
- **协作方式（重要）**：项目代码和 README 由用户自己写，用户是来学 Rust 的。
  - AI 的职责：讲解原理、给设计建议与签名、review 代码、调试、查资料、改配置文件。
  - **不要主动写项目业务代码**（用户明确要求过多次）。用户说"教我写，不要直接写代码"时应只给结构与要点。
  - 用户用中文交流，偏好先讲原理和取舍，再给结论。
- 工具链路线：**esp-hal（no_std）**，不是 esp-idf-svc。

## 2. 硬件事实（已从官方 C 代码与原理图确认）

| 项目 | 值 |
| --- | --- |
| 主控 | ESP32-S3R8，Xtensa LX7 双核 240MHz |
| 内存 | 512KB SRAM，叠封 8MB **Octal** PSRAM，板载 16MB Flash |
| 屏 | 1.47" IPS 172×320，驱动 IC **JD9853**（SPI） |
| 触摸 | **AXS5106L**，I2C 地址 **0x63** |
| 存储 | Micro SD，SDMMC 4-bit |

### 引脚表

| 功能 | GPIO | 说明 |
| --- | --- | --- |
| LCD_SCLK | 38 | SPI2（SPI2_HOST） |
| LCD_MOSI | 39 | 单向，MISO 未接 |
| LCD_CS | 21 | 片选 |
| LCD_DC | 45 | 命令/数据 |
| LCD_RST | 40 | 复位，低有效 |
| LCD_BL | 46 | 背光，高电平点亮 |
| I2C_SDA / SCL | 42 / 41 | 触摸，板上已有 10K 上拉（R8/R9） |
| TP_INT | 47 | 触摸中断，图上无外部上拉 |
| TP_RST | 48 | 触摸复位 |
| SD_CLK/CMD/D0-D3 | 16 / 15 / 17,18,13,14 | SDMMC 4-bit |

SPI 参数：模式 0、实际 pclk **80MHz**、命令与参数均 8 bit、`trans_queue_depth=10`。

### 背光电路（原理图确认，2026-12-07 用户提供截图）

```
VCC3V3 ── LEDA (J3-9)
             │
         背光 LED 串
             │
          LEDK (J3-8)
             │
          R12 10Ω
             │
GPIO46 ─ R13 1K ─ B  T1 8050 (NPN)  C
                   E ── GND
```

- **高电平点亮**（低边开关）。
- 注意：曾因只解析 PDF 文本、按坐标邻近猜连接，错误地断言"LED_K 接 Q1(AO3400A) 漏极"。**教训：不能靠文本坐标推断连通性。**
- GPIO46 是 strapping 脚，上电参与启动判定，之后可正常输出。

## 3. 当前代码状态

```
src/lib.rs                # no_std 库：pub mod backlight; pub mod display;
src/backlight.rs          # Backlight 抽象（真板验证过）
src/display/mod.rs        # pub mod jd9853; pub use jd9853::Jd9853;
src/display/jd9853.rs     # Jd9853：reset / write_cmd / write_data / write_cmd_data / init
src/bin/main.rs           # 入口：背光 + SPI/GPIO + Jd9853::init
```

Backlight（已完成，真板验证）：

- 单个 `Output<'static>`，`new(pin)` 不吞 Peripherals；方法 `on/off/toggle/set/is_enabled`，返回 `()`。
- 极性收敛为单一常量 `BACKLIGHT_ACTIVE_HIGH: bool`，`set()` 与 `is_enabled()` 都从它推导，不会两处说反。
- `toggle()` 直接 `pin.toggle()`，绕过 `set()`，两种极性下都安全；`is_enabled()` 只是命令状态，不代表屏真的亮。

Jd9853（T1 + T2 完成，真板点亮）：

- 持有 `Spi<'d, Blocking>` + `cs/dc/rst: Output<'d>`；`new()` 只组装，不动电平（初始 CS=High、DC=Low、RST=High）。
- `pub fn reset()`：RST 低 10ms → 高 10ms（手册下限：TRESETL ≥ 10us、释放后 ≥ 10ms）。
- `fn write_cmd(cmd)`：委托 `write_cmd_data(cmd, &[])`。
- `fn write_data(data)`：CS 低 → DC 高 → 发 → CS 高。当前无人调用，用 `#[expect(dead_code, reason=...)]` 暂压；T3 用上后必须删属性，否则 `unfulfilled_lint_expectation` 会让 clippy 红。
- `pub fn write_cmd_data(cmd, data)`：同一个 CS 窗口内发 cmd + 参数，失败也保证 `cs.set_high()`。目前是 `pub` 而 `write_cmd` 是私有，风格不一致；T3 定型时建议降为私有，只对外暴露语义方法（`set_window` / `fill`）。
- `pub fn init()`：`reset()` → `0x11` → 120ms → `0x3A=0x55`(RGB565) → `0x29`。尚未发 `0x21` INVON，见 §7 反色坑。

main.rs 现状：先 `backlight.on()`，再配 SPI2（80MHz，SCK=38 / MOSI=39）、CS=21 / DC=45 / RST=40，`lcd.init().expect(...)`，之后 `loop { spin_loop() }`。

门禁（2026-12-08 实测全绿）：`cargo fmt --all -- --check`、`cargo clippy --all-features --workspace -- -D warnings`、`cargo build`。真板现象：背光亮 + 屏上出现随机噪点。

## 4. 命令速查（Windows / MSYS Bash）

ops/bash 的干净环境**不带 Xtensa 工具链 PATH**，构建前必须加前缀：

```bash
export PATH="/c/Users/qingzhixing/.rustup/toolchains/esp/xtensa-esp-elf/bin:/c/Users/qingzhixing/.rustup/toolchains/esp/xtensa-esp32-elf-clang/esp-clang/bin:$PATH"
export LIBCLANG_PATH="C:/Users/qingzhixing/.rustup/toolchains/esp/xtensa-esp32-elf-clang/esp-clang/bin"
```

| 目的 | 命令 |
| --- | --- |
| 编译 | `cargo build` |
| 编译+烧录+串口 | `cargo run`（runner 已配 `espflash flash --monitor --chip esp32s3 --flash-size 16mb`） |
| 只看串口 | `espflash monitor` |
| 格式化检查（与 CI 一致） | `cargo fmt --all -- --check` |
| lint（与 CI 一致） | `cargo clippy --all-features --workspace -- -D warnings` |
| CI 还会跑 | `cargo build --release` |

串口：`Ctrl+R` 复位，`Ctrl+C` 退出 monitor。

## 5. 环境与工具链事实

- 工具链：`rust-toolchain.toml` 指定 `channel = "esp"`（espup 安装的 Xtensa fork），**Xtensa 没有官方 rustup target**，`rustup target add` 一定失败，靠 build-std 现场编译 `core`。
- `espflash 4.7.0` 已安装；`espup`、`esp-generate` 也已装。
- 工程由 `esp-generate 2.0.0` 生成，参数见 `src/bin/main.rs` 顶部注释（`-o esp32s3 -o esp32s3-wroom-1-octal-psram -o stack-smashing-protection -o esp-backtrace -o log -o ci -o agents -o vscode -o esp`）。
- `alloc` **未启用**（没有 `esp-alloc`），不要用 `Vec`/`String`/`Box`。
- PSRAM **未启用**。要启用需三件套：esp-hal features 加 `unstable` + `psram`、`[env] ESP_HAL_CONFIG_PSRAM_MODE="octal"`、代码里 `esp_alloc::psram_allocator!`，且必须 release 构建。当前 110KB 帧缓冲放静态区够用，暂不需要。
- `.vscode/settings.json` 里 `rust-analyzer.cargo.allTargets=false` + `check.allTargets=false` + `check.overrideCommand=["cargo","check","--message-format=json"]`，这是为绕开 `--all-targets` 在 no_std 工程上编 test harness 的假报错（`can't find crate for test`）。改完要 `Rust Analyzer: Restart Server`。

## 6. 踩过的坑（别重犯）

1. **RWX 段链接警告**（`has a LOAD segment with RWX permissions`）：ESP32-S3 无 MMU 页权限，esp-hal 链接脚本就这样，无功能问题。已在 `.cargo/config.toml` 用 `-C link-arg=-Wl,--no-warn-rwx-segments` 静音。
2. **rust-analyzer 报 `can't find crate for test`**：属 flycheck 诊断，只影响编辑器。根因是 `--all-targets`，`Cargo.toml` 的 `[lib] test=false` 挡不住。修法在 RA 配置（见上）。
3. **CI 的 `cargo fmt --check` 要求文件以换行结尾**：`src/lib.rs` 少一个 `\n` 就会红。手写/脚本写入文件时注意。
4. **push 走 SSH**：HTTPS + gh token 缺 `workflow` scope，会因 `.github/workflows/rust_ci.yml` 被服务端拒。remote 已设为 `git@github.com:qingzhixing/Rust-ESP32-S3-Touch-LCD-1.47.git`。
5. **curl 访问 waveshare.net 要加 `--ssl-no-revoke`**（schannel `CRYPT_E_REVOCATION_OFFLINE`）。
6. **MSYS 没有 unzip**，用捆绑 Python：`C:/Users/qingzhixing/.dsh/dsh-runtimes/dsh-primary-runtime/dependencies/python/python.exe -m zipfile -e`。
7. **MSYS 下 curl `-o /dev/null` 会生成名为 `CON` 的实体文件**（Windows 保留设备名，删不掉，需 PowerShell `\\?\` 前缀删除）。
8. **PDF 解析不能用来断言电路连通性**（见 §2 背光）。判断硬件行为以官方 C 代码/原理图目视为准。

## 7. 驱动知识摘要（详见 `docs/HARDWARE-NOTES.md`）

### JD9853

- 命令/数据靠 DC 区分；窗口命令 `0x2A` CASET（Column Address Set，列范围）、`0x2B` PASET（Page Address Set，页 = 行范围），`0x2C` 写像素；RGB565，高字节先发。
- 控制器 GRAM 240×320，面板只露 172 列 → 初始化里 `0x2A = 00 22 00 CD`（Start_X=34, End_X=205）；`0x2B = 00 00 01 3F`（CASET 与 PASET 的合法轴分别是 0..239 / 0..319；34 只是面板接线偏移，不进地址）。
- 完整初始化序列在 `docs/HARDWARE-NOTES.md` §3（含延时），源自官方 C 驱动 `esp_lcd_jd9853.c`。
- 关键时序：复位后 `SLPOUT(0x11)` 等 **120ms**；`0x3A` 出现两次（先 `0x55`，最后 `0x05`），照抄别"优化"。
- 数据量：172×320×2 = **110,080 字节/帧**；80MHz 理论 ~11ms/帧。

- **反色**：官方 demo 初始化末尾调 `esp_lcd_panel_invert_color(panel, true)`，即发 `0x21` INVON；不发的话，T3 填 `0xFFFF` 可能出现黑白互换。
- **可视窗口的坑**：init 表把 `0x2A` 设为 `34..205`（240 宽 GRAM 中取 172 列），但 demo 里 `set_gap(0,34)` 被注释掉、`draw_bitmap` 又按 0..171 下窗口。**到底用 0..171 还是 34..205 必须上板实测**，这是 T3 第一步。
- `0x2C` 之后地址自动自增；**整帧只发一次 `0x2C`**，中途重发会把地址复位到窗口起点，画面会重复。

### AXS5106L

- I2C 写寄存器 `0x01`（1 字节），随后读 **14 字节**。
- `points = data[1] & 0x0F`（最多 2 点）；第 i 点：`y = ((data[4+6i] & 0x0F) << 8) | data[5+6i]`，`x = ((data[2+6i] & 0x0F) << 8) | data[3+6i]`。
- 初始化函数为空（`return ESP_OK`），只需复位；INT 配置为输入。

## 8. 下一步计划（里程碑）

1. ~~背光点亮~~（已完成，`Backlight` 模块）。
2. ~~最小 init（T2）~~（已完成：reset → 0x11 → 120ms → 0x3A=0x55 → 0x29，真板点亮）。
3. **T3 整屏纯色**：`set_window` + 一次 `0x2C` + 分块发 172x320x2 字节；先定窗口偏移（0..171 还是 34..205）与字节序，再看是否补 `0x21`。
4. 完整初始化表（照抄 `docs/HARDWARE-NOTES.md` §3），再做一帧刷新测速、DMA / 双缓冲。
5. 触摸读点 → LVGL。

待决问题：

- 是否把驱动拆成独立 crate（当前建议：先放 `src/` 模块，等 API 定型再拆）。
- PWM 亮度（LEDC 5kHz/10-bit，低速通道 0）——建议等有 UI 后再做，届时顺便把极性常量收敛成单一来源。
- 是否启用 PSRAM（取决于是否要 LVGL 大缓冲）。

## 9. 资料索引

| 文件 | 用途 |
| --- | --- |
| `docs/HARDWARE-NOTES.md` | 驱动参数大全（SPI 时序、JD9853 初始化表、触摸协议） |
| `docs/RUST-GETTING-STARTED.md` | 工具链安装、工程生成、烧录、常见坑 |
| `docs/ESP32-S3-Touch-LCD-1.47-Schematic.pdf` | 原理图 |
| `docs/JD_9853_DS_Preliminary_V0_00_20230424_161c1b3786.pdf` | JD9853 数据手册（用户自行下载） |
| `docs/esp32-s3_datasheet_cn.pdf` / `..._technical_reference_manual_cn.pdf` | 芯片手册 / TRM |
| `docs/ESP32-S3-Touch-LCD-1.47-details-inter.jpg` / `-size.jpg` | 接口说明、尺寸图 |

外部参考：

- 官方文档：https://docs.waveshare.net/ESP32-S3-Touch-LCD-1.47/
- 官方 demo（C，含 Arduino 与 ESP-IDF 两份实现）：从官方 Resources 页下载；项目里曾解压过，后被用户清掉。需要时重新下载对照。
- 第三方 ESP-IDF 驱动参考：https://github.com/mydazy/esp_lcd_jd9853
- esp-hal 文档：https://docs.espressif.com/projects/rust/esp-hal/1.2.2/index.html
