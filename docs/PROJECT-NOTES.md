# 项目交接笔记

> 这份文档是给**下一个会话的 AI**（以及未来的自己）看的：项目当前状态、已定决策、踩过的坑、下一步计划。
> 新的对话开始时，先读这份和 `AGENTS.md`，再读 `docs/HARDWARE-NOTES.md`（驱动参数），基本就能接上。

最后更新：2026-12-14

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
# LIBCLANG_PATH 由 Windows 用户环境变量提供（指向 esp-clang 的 libclang.dll），
# 不要在这里覆盖它 —— 与编辑器里的 cargo 不一致会让 LVGL 全量重编（见 §6 第 14 条）。
```

| 目的 | 命令 |
| --- | --- |
| 编译 | `cargo build` |
| 编译+烧录+串口 | `cargo run`（runner 已配 `espflash flash --monitor --chip esp32s3 --flash-size 16mb`） |
| 只看串口 | `espflash monitor` |
| 格式化检查 | `cargo fmt --all -- --check` |
| lint | `cargo clippy --all-features --workspace -- -D warnings` |
| release 构建（手动，门禁不跑） | `cargo build --release` |
| 收尾门禁（唯一） | `bash scripts/check.sh`（fmt → clippy → build，末行 `all gates passed`） |

串口：`Ctrl+R` 复位，`Ctrl+C` 退出 monitor。

## 5. 环境与工具链事实

- 工具链：`rust-toolchain.toml` 指定 `channel = "esp"`（espup 安装的 Xtensa fork），**Xtensa 没有官方 rustup target**，`rustup target add` 一定失败，靠 build-std 现场编译 `core`。
- `espflash 4.7.0` 已安装；`espup`、`esp-generate` 也已装。
- 工程由 `esp-generate 2.0.0` 生成，参数见 `src/bin/main.rs` 顶部注释（`-o esp32s3 -o esp32s3-wroom-1-octal-psram -o stack-smashing-protection -o esp-backtrace -o log -o ci -o agents -o vscode -o esp`）。
- `alloc` **未启用**（没有 `esp-alloc`），不要用 `Vec`/`String`/`Box`。
- PSRAM **未启用**。要启用需三件套：esp-hal features 加 `unstable` + `psram`、`[env] ESP_HAL_CONFIG_PSRAM_MODE="octal"`、代码里 `esp_alloc::psram_allocator!`，且必须 release 构建。当前 110KB 帧缓冲放静态区够用，暂不需要。
- **LVGL 构建环境变量**（lvgl-rust 0.3.2 + LVGL 9.6，全部写在 `.cargo/config.toml` 的 `[env]`，2026-12-10）：`CC_xtensa_esp32s3_none_elf=xtensa-esp32s3-elf-gcc`（否则 LVGL 的 C 源码被 host gcc 编译，架构不匹配）；`CFLAGS_xtensa_esp32s3_none_elf=-mlongcalls`（防 `relocation truncated to fit: R_XTENSA_SLOT0_OP`）；`DEP_LV_CONFIG_PATH=lvgl_conf`（否则 `lvgl-rust-sys` 的 build 脚本在 build/main.rs:233 panic）；`TMP`/`TEMP` 指向 `target`（原因见 §6 第 10 条）。
- **`BINDGEN_EXTRA_CLANG_ARGS_xtensa_esp32s3_none_elf` 不进仓库**（2026-12-10 起）：它指向本机 Xtensa 工具链的 newlib 头目录 `<toolchain>/xtensa-esp-elf/xtensa-esp-elf/include`（必须套两层），bindgen 靠它找 `inttypes.h`。路径随机器/用户名变，写进仓库会让别的机器直接失败（见 §6 第 12 条）。本机写在用户级 `C:/Users/qingzhixing/.cargo/config.toml` 的 `[env]` 里。**换机器只改这一处**；漏设的症状见 §6 第 12 条。真要重建云端 CI 时，用 `xtensa-esp32s3-elf-gcc -E -Wp,-v -xc /dev/null` 读出编译器自己的头文件搜索列表，挑出含 `stdint.h` 的目录拼成 `-I...` 再 `export`（别用 `-print-sysroot` 猜目录名，见 §6 第 12 条）。
- **`LIBCLANG_PATH` 不要写进脚本**（2026-12-14）：本机 Windows 用户变量已指向 `<toolchain>/xtensa-esp32-elf-clang/esp-clang/bin/libclang.dll`，bindgen 直接用它即可。`scripts/check.sh` 曾把它覆盖成目录（正斜杠形式），构建脚本指纹随之变化 → 在门禁与编辑器之间切换就重编 484 个 `.c`（见 §6 第 14 条）。换机器只在新机器的用户环境变量里设一次，不要写进脚本或仓库。
- `lvgl_conf/lv_conf.h` 从 lvgl-rust 源码的 `conf/lv_conf.h` 原样拷贝（`LV_COLOR_DEPTH 16`、`LV_COLOR_FORMAT_DEFAULT=RGB565`、OBJ_ID 三行已启用），改 LVGL 配置只改这个文件。
- `.vscode/settings.json` 里 `rust-analyzer.cargo.allTargets=false` + `check.allTargets=false` + `check.overrideCommand=["cargo","check","--message-format=json"]`，这是为绕开 `--all-targets` 在 no_std 工程上编 test harness 的假报错（`can't find crate for test`）。改完要 `Rust Analyzer: Restart Server`。

## 6. 踩过的坑（别重犯）

1. **RWX 段链接警告**（`has a LOAD segment with RWX permissions`）：ESP32-S3 无 MMU 页权限，esp-hal 链接脚本就这样，无功能问题。已在 `.cargo/config.toml` 用 `-C link-arg=-Wl,--no-warn-rwx-segments` 静音。
2. **rust-analyzer 报 `can't find crate for test`**：属 flycheck 诊断，只影响编辑器。根因是 `--all-targets`，`Cargo.toml` 的 `[lib] test=false` 挡不住。修法在 RA 配置（见上）。
3. **`cargo fmt --check` 要求文件以换行结尾**：`src/lib.rs` 少一个 `\n` 就会失败。手写/脚本写入文件时注意。
4. **push 走 SSH**：remote 已设为 `git@github.com:qingzhixing/Rust-ESP32-S3-Touch-LCD-1.47.git`（HTTPS + gh token 曾因缺 `workflow` scope 被拒）。
5. **curl 访问 waveshare.net 要加 `--ssl-no-revoke`**（schannel `CRYPT_E_REVOCATION_OFFLINE`）。
6. **MSYS 没有 unzip**，用捆绑 Python：`C:/Users/qingzhixing/.dsh/dsh-runtimes/dsh-primary-runtime/dependencies/python/python.exe -m zipfile -e`。
7. **MSYS 下 curl `-o /dev/null` 会生成名为 `CON` 的实体文件**（Windows 保留设备名，删不掉，需 PowerShell `\\?\` 前缀删除）。
8. **PDF 解析不能用来断言电路连通性**（见 §2 背光）。判断硬件行为以官方 C 代码/原理图目视为准。
9. **`git push` 卡住不报错**（2026-12-10 实测）：直连 `github.com:22` 会 TCP 超时，Git 只挂着不输出（同一条 `ssh -T` 几分钟前还能成功，属线路抽风）。修法：`~/.ssh/config` 给 `github.com` 加一行 `ProxyCommand C:/PROGRA~1/Git/mingw64/bin/connect.exe -H 127.0.0.1:7890 %h %p` —— `connect.exe` 是 Git for Windows 自带的 HTTP CONNECT 小工具，8.3 短名用来避开路径空格，`-H` 表示走 HTTP 代理（Clash 默认 7890）。代理没开时 push 会立刻 `Connection refused` 而不是卡两分钟。已写入本机 `~/.ssh/config`。
10. **构建 LVGL 时报 `Cannot create temporary file in C:\Users\QINGZH~1\AppData\Local\Temp: Permission denied`**（2026-12-10 实测）：这是 **gcc 自己**打印的（退出码 3）—— gcc 编译 C 源码要往临时目录写中间文件，而本机上**由 cargo 构建脚本派生的进程写 `%TEMP%` 及工作区外目录都被拒**（实测 `CreateFileA` 返回 `ERROR_ACCESS_DENIED`=5，fopen 得 `errno=13`；同一个探测程序从 bash 直接跑却能写）。后果不止 build 失败：`lvgl-rust-sys` 的 build 脚本失败会让 `cargo check` 以 101 退出，rust-analyzer 随即报 `Cargo watcher failed, the command produced no valid metadata`，看起来像"r-a 坏了"。修法：`.cargo/config.toml` 的 `[env]` 里 `TMP = { value = "target", relative = true, force = true }`，`TEMP` 同理 —— `force = true` **必须加**，cargo 的 `[env]` 默认不覆盖 shell 里已有的同名变量（实测过）；C 编译器的临时文件因此落在 `target/`，`cargo clean` 一并清掉。
11. **`Inherited flag "-fstack-protector-all" is not supported by the currently used CC` 警告**：来自 `.cargo/config.toml` 的 `-Z stack-protector=all`，是 cc-rs 对 C 编译器家族探测时的提示，不影响编译结果，可忽略。
12. **Linux 上编 LVGL 报 `inttypes.h file not found` / `/usr/include/stdint.h:26: fatal error: 'bits/libc-header-start.h' file not found`**（2026-12-10 实测）：`lvgl-rust-sys` 的 `clang_args()`（`build/main.rs:190-215`）只给 bindgen 传 LVGL 自己的 `-I`，clang 的 libc 头全靠 `BINDGEN_EXTRA_CLANG_ARGS_xtensa_esp32s3_none_elf` 提供。这条曾把 Windows 绝对路径提交进 `.cargo/config.toml`，ubuntu runner 上没有该路径 → clang 退到宿主机 `/usr/include`（glibc 的 `stdint.h` 又要 `x86_64-linux-gnu/bits/`，clang 不搜）→ 报错并让 `build --release` 与 clippy 两个 job 同时红（fmt 仍绿）。修法见 §5：变量放用户级 cargo 配置（云端 CI 已移除，此坑仍适用于任何 Linux/他机构建环境）。附带结论：`-ffreestanding` 不能救 —— clang 自带的 `inttypes.h` 是 `include_next` 包装，没有 newlib 头照样找不到（实测 panic 在 `main.rs:281`）。
13. **云端 CI 已移除**（2026-12-10 决定）：Linux runner 与 Windows 本机工具链布局不同，适配成本高且维护体验差；`.github/workflows/rust_ci.yml` 已删，`bash scripts/check.sh` 是唯一门禁。需要历史版本时 `git log -- .github` 找回。
14. **LVGL 的 C 库“反复重编”、开发时像卡死**（2026-12-14 实测）：冷编译 LVGL 9.6 要编 **484 个 `.c`**，实测约 2.5–3 分钟（17:19→17:22）。热状态却极快 —— 同一 shell 连续实测：`cargo check` 2 s、`cargo clippy --all-features --workspace -- -D warnings` 4 s、`cargo build` 7 s，且 `.o` 与 `liblvgl.a` 的 mtime 全程不动（`13f97ec6c4f94e8d-lv_vg_lite_utils.o` 停在 17:28:31，`liblvgl.a` 停在 17:31:09）。`build` / `check` / `clippy` 三种命令**共用**同一个 `lvgl-rust-sys` 构建脚本指纹，互相切换不会重编。
    - 真正的坑是**冷编译被打断**：rust-analyzer 每次保存或切文件都会发起新的 `cargo check` 并**杀掉**上一个 cargo；cargo 被杀则构建脚本指纹不算成功，下一轮从头再编 484 个 `.c`。于是只要在 3 分钟内动一次文件，就永远在"从头再来"，观感就是"改一行就在编译"。
    - 次要加重因素：同时开着两个 rust-analyzer 进程（多开一个 VS Code 窗口）会互相抢 target 构建锁（日志里的 `Blocking waiting for file lock on build directory`）。
    - 对策：① 冷编译那两三分钟别保存文件，让它完整跑完一轮（之后每次保存只花 2 秒）；② 只留一个 VS Code 窗口，必要时 `Rust Analyzer: Restart Server`；③ 想彻底不受打断，在**用户设置**（不要写进仓库的 `.vscode/settings.json`）关掉 `"rust-analyzer.checkOnSave": false`，编辑器内改用手动 `cargo check`。
    - 真正会触发冷编译的只有：改 `.cargo/config.toml`、`lvgl_conf/lv_conf.h`、`Cargo.toml` 的依赖，或 `cargo clean` —— 都是一次性成本。想再缩短冷编译，就裁 `lv_conf.h`（关掉用不到的 widget/module，484 个 `.c` 能降到一两百个）。
    - **2026-12-14 补记：真正的元凶是 `LIBCLANG_PATH` 不一致。** 用 `CARGO_LOG=cargo::core::compiler::fingerprint=info cargo check` 抓到 `dirty: EnvVarChanged { name: "LIBCLANG_PATH", old_value: Some("C:/Users/.../esp-clang/bin"), new_value: Some("C:\\Users\\...\\esp-clang\\bin\\libclang.dll") }`：Windows 用户变量指向 **`libclang.dll` 文件本体**，而 `scripts/check.sh` 用目录（正斜杠）覆盖了它。构建脚本指纹把 `LIBCLANG_PATH` 算在内，于是「门禁 ↔ 编辑器/裸 cargo」每切换一次就白编 484 个 `.c`（17:47:24 那一批 `.o` 就是门禁那轮重编的）。修法：让两边看到同一个值 —— 已删掉 `check.sh` 里的 `export LIBCLANG_PATH`，改用用户环境变量。
    - 顺带记个数（同一轮门禁）：clippy 那步 4m11s、build 那步 8.9s。8.9 秒远小于 484 个 `.c` 所需的 2.5 分钟，说明 build 那步没有重编 C，一次完整门禁最多只编一轮。

## 7. 驱动知识摘要（详见 `docs/HARDWARE-NOTES.md`）

### JD9853

- 命令/数据靠 DC 区分；窗口命令 `0x2A` CASET（Column Address Set，列范围）、`0x2B` PASET（Page Address Set，页 = 行范围），`0x2C` 写像素；RGB565，高字节先发。
- 控制器 GRAM 240×320，面板只露 172 列 → 初始化里 `0x2A = 00 22 00 CD`（Start_X=34, End_X=205）；`0x2B = 00 00 01 3F`（CASET 与 PASET 的合法轴分别是 0..239 / 0..319；34 只是面板接线偏移，不进地址）。
- 完整初始化序列在 `docs/HARDWARE-NOTES.md` §3（含延时），源自官方 C 驱动 `esp_lcd_jd9853.c`。
- 关键时序：复位后 `SLPOUT(0x11)` 等 **120ms**；`0x3A` 写 `0x55`（16bpp）。官方 demo 末尾还发了一次 `0x3A = 0x05`，那是 RGB 接口字段填了无效值 `000`，属残留，**别抄**（手册 P143）。
- 数据量：172×320×2 = **110,080 字节/帧**；80MHz 理论 ~11ms/帧。

- **反色**：官方 demo 初始化末尾调 `esp_lcd_panel_invert_color(panel, true)`，即发 `0x21` INVON；**但实测本板不发 `0x21` 白色也正常**（T3 已验证），所以当前代码不需要它。
- **可视窗口（2026-12-08 已实测）**：面板内部**不**做 34 偏移，Rust 侧必须自己加 —— `X_OFFSET = 34`，在 `set_window` 内对 x0/x1 相加，调用方传逻辑坐标 0..171；用 0 会整体错位。四色整屏填满，验证通过。
- `0x2C` 之后地址自动自增；**整帧只发一次 `0x2C`**，中途重发会把地址复位到窗口起点，画面会重复。
- `fill_rect` 的越界按**裁剪**处理（私有 `clip_rect`）：只画屏内那部分，整块在屏外则一个像素不写。调用方不必自己 clamp，代价是贴边图形会被切掉一截。

### AXS5106L

- I2C 写寄存器 `0x01`（1 字节），随后读 **14 字节**。
- `points = data[1] & 0x0F`（最多 2 点）；第 i 点：`y = ((data[4+6i] & 0x0F) << 8) | data[5+6i]`，`x = ((data[2+6i] & 0x0F) << 8) | data[3+6i]`。
- 初始化函数为空（`return ESP_OK`），只需复位；INT 配置为输入。写侧没有配置命令，协议上的 2 个点槽不受软件控制。
- **实测（2026-12-10）**：本面板只上报 1 点（第 1 个点槽恒 `FF`）；抬手后坐标字节保留上一次的值，判“有没有按”只能看 `data[1] & 0x0F`；字节 6、7 恒 `40 10`，含义未定。
- 原生坐标是竖屏口径（宽 172、高 320），横屏（`MADCTL=0x28`）下映射为 `sx = raw_y`、`sy = raw_x`，两轴都不取反、不缩放。

## 8. 下一步计划（里程碑）

1. ~~背光点亮~~（已完成，`Backlight` 模块）。
2. ~~最小 init（T2）~~（已完成：reset → 0x11 → 120ms → 0x3A=0x55 → 0x29，真板点亮）。
3. ~~T3 整屏纯色~~（已完成：偏移 34 实测成立、`0x36` 修好 BGR、白/红/绿/蓝整屏验证通过）。方向已定横屏 `0x28`。**下一步 M4 文字渲染**，见 `docs/ROADMAP.md`。
4. 完整初始化表（照抄 `docs/HARDWARE-NOTES.md` §3），再做一帧刷新测速、DMA / 双缓冲。
5. ~~触摸读点~~（已完成台阶 1–3：复位探活 → 读 14 字节报文 → `read_point` + 轴映射 + 屏上十字，`sx = raw_y`、`sy = raw_x` 都不取反）。台阶 4（屏上读数条）已决定跳过（2026-12-10）；M6 的按钮不再手写，收编进 M7。
6. **M7 LVGL 接入**（台阶 0–1 已完成，2026-12-14；台阶 2 进行中）：选 `lvgl-rust` 0.3.2（LVGL 9.6，`no_std`、默认不需要堆）；台阶 0 已证明能在 Xtensa 上编过并上板（门槛与四个环境变量见 §5）；台阶 1 已把屏交给 LVGL——`src/display/lvgl_screen.rs` 里 `Screen` 实现 `Flush`，驱动侧加了 `draw_bitmap` / `draw_bytes`，验收为整屏纯色 `0xFF00FF`。台阶 2（触摸 indev）代码在 `src/touch/touch_indev.rs`。细则见 `docs/ROADMAP.md`。

待决问题：

- 是否把驱动拆成独立 crate（当前建议：先放 `src/` 模块，等 API 定型再拆）。
- PWM 亮度（LEDC 5kHz/10-bit，低速通道 0）——建议等有 UI 后再做，届时顺便把极性常量收敛成单一来源。
- 是否启用 PSRAM：LVGL 默认**不需要**（draw buffer 约 13.7 KB，走 SRAM 就够）；只有全屏双缓冲或大图才考虑。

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

## 10. rustdoc 注释约定

- 用 **rustdoc**（`///` 与 `/** */`），不是 Doxygen。`\param` / `\brief` / `\return` 不会被解析，别写。
- 结构固定：一句话摘要 → 空行 → 正文 →（可选）`# Arguments` / `# Errors` / `# Panics` / `# Examples`。
- **返回 `Result` 的 public 函数必须写 `# Errors`**：crate 根已开 `#![warn(clippy::missing_errors_doc)]`，门禁 `-D warnings` 会红。
- **`pub` 项必须有文档**：`src/lib.rs` 已开 `#![warn(missing_docs)]`。新加 `pub mod` 时模块本身要写 `//!`，否则同样红。不要用 `#[allow(missing_docs)]` 绕过 —— 该问的是"它真的需要 pub 吗"。
- 交叉引用写 `[`Jd9853::fill`]` 或 `[`spi::Error`]`，rustdoc 会校验目标存在（这条靠 `cargo doc` 生效，clippy 不管）。
- **文档里的示例代码块请标 `text` 而不是 `rust`**：这个 crate 只能在 Xtensa 目标上编译，标成 rust 会被 `cargo test` 当 doc-test 在宿主机编译，必然失败。
- 本地查看：`cargo doc --no-deps --document-private-items --open`（不加后两个参数看不到私有函数）。
- 私有辅助函数鼓励写 `///`（编辑器悬停可见），但不被 lint 强制。
## 11. 提交信息约定

格式：`{emoji} {TYPE}: 中文简述`。emoji 后一个空格，TYPE 全大写，冒号用半角，冒号后一个空格。正文可选，只写"为什么"，不重复 diff 能看出的内容。

| emoji | TYPE | 用途 |
| --- | --- | --- |
| 📦 | NEW | 新功能、新模块、新文件 |
| 👌 | IMPROVE | 改进已有实现、重构、补注释 |
| 📖 | DOC | 文档、笔记、README |
| 🐛 | FIX | 修 bug |
| 🎨 | STYLE | 只改格式或命名，行为不变 |
| ♻️ | REFACTOR | 不改外部行为的重构 |
| ✅ | TEST | 测试 |
| ⚡ | PERF | 性能 |
| 🔧 | CHORE | 构建、配置、工具链 |
| 🔥 | REMOVE | 删除代码或文件 |
| 🚧 | WIP | 半成品，别进 main |

- **一次提交只做一件事**：能用单个 TYPE 概括；跨类型就拆成多个提交。
- 简述写"做了什么"，不写"改了哪个文件"：`📦 NEW: 封装 Backlight`，不是 `📦 NEW: 修改 backlight.rs`。
- 中文提交必须用文件传参，避免 MSYS 编码问题：

  ```bash
  git commit -F .git/msg.txt
  ```

- 历史包袱：早期提交里有 `feat:` / `docs:` / `chore:` 小写英文（脚手架生成阶段），不改写已推送的历史；新提交统一用上表。

## 12. 屏的方向：横屏 320×172（M6 前置，实测）

- 最终取值：`MADCTL = 0x28` = `0x08` BGR + `0x20` MV（MX、MY 都为 0）。判方向只认画在逻辑左上角的**青色原点块**。
- 青色原点块落角实测表（2026-12-08 定稿）：

  | 值 | 位 | 青色块 | 结论 |
  | --- | --- | --- | --- |
  | `0x88` | BGR + MY | 左下 | 竖屏 172×320 正立 |
  | `0xE8` | BGR + MV + MX + MY | 右下 | 横屏但转 180° |
  | `0xA8` | BGR + MV + MY | 右上 | 横屏但左右反 |
  | `0x68` | BGR + MV + MX | 左下 | 横屏但上下反 |
  | `0x28` | BGR + MV | 左上 | **横屏正立，当前取值** |

- 规律：带 MV 时两轴交换，所以 **MX 管屏幕的上下、MY 管屏幕的左右**（与直觉相反）。
- 踩坑：我曾把 `0x08 | 0x20 | 0x80` 当成 `0x28` 写进常量，实际等于 `0xA8`（`0x80` 是 MY），板和文档各说一套，白烧两次板。**常量一律写最终十六进制值**，不要用位或表达式“解释位”。
- 逻辑坐标：`WIDTH = 320`（长边，走 PASET 页轴）、`HEIGHT = 172`（短边，走 CASET 列轴），原点左上，x 向右、y 向下。
- 偏移：`Y_OFFSET = 34`，切横屏后**加在 y 上**。`240 - 172 = 68` 两侧对称，所以翻方向时数值不变，变的只是挂在哪根轴 —— 这是最容易漏的一处。上板判据：整屏单色无黑缝。
- MADCTL 只影响**写入映射**，不会重排已写进 GRAM 的像素：改完必须重画一遍才看得见效果（扫描时踩过这个坑，八个值看起来完全一样）。
- 位含义：`0x20` MV（交换 column/page，横竖的唯一开关）、`0x40` MX、`0x80` MY、`0x08` BGR（必须置 1，否则红蓝互换）。MX 与 MY 同时翻 == 转 180°。
- 圆角：物理屏是圆角矩形，最外圈大约 10–14 px 被遮罩、不出光。判偏移别看四角，看边缘中段；验收图仍要内缩。
- 改方向要同步五处：`MADCTL`、`WIDTH`/`HEIGHT`、偏移挂哪根轴、整帧行缓冲（`WIDTH * 2`）、触摸的 swap/mirror（M5/M6）。

## 13. 绘制成本模型（M3 实测）

```text
耗时 ≈ 20–30 µs × SPI 事务数  +  字节数 / 10 MB/s
```

同一个整帧 110,080 字节、三种发法的实测：

| 发法 | `write` 调用数 | 实测 | 反推的每事务开销 |
| --- | --- | --- | --- |
| 1 个窗口 + 320 次行写（`fill`） | 3 + 320 = 323 | 20 ms | (20−11)/323 ≈ 28 µs |
| 16 个窗口 + 320 次行写 | 48 + 320 = 368 | 21 ms | (21−11)/368 ≈ 27 µs |
| 320 个窗口 + 320 次行写 | 960 + 320 = 1280 | 51 ms | (51−11)/1280 ≈ 31 µs |
| 验收画面（约 3000 次小事务） | ≈ 3000 | 80 ms | ≈ 20 µs |

- **80 MHz 是生效的**：若实际只跑 40 MHz，光传 110 KB 就要 22 ms，第一行不可能只有 20 ms。之前“效率 55%”的猜测作废。
- 瓶颈是**事务数**，不是字节数：开销与载荷有关（几个字节的小事务 ≈20 µs，344 B 的行 ≈28 µs），但都远大于传输本身。
- 推论：逐像素画点在这是 3.4 秒级（110,080 × 30 µs），所以只有“矩形窗口 + 整块写”这一条路。整屏 20 ms ≈ 50 fps；20 行色块 ≈ 1.5 ms，UI 局部重绘完全够用。
- 还能再压（M9）：`fill_rect` 现在每行一次事务，攒 4 行（1,376 B）可把整屏降到 ≈14 ms；DMA 才能真正逼近 11 ms。
- 横屏 320×172 的像素数与竖屏完全相同（55,040），切横屏后 `fill` 实测 **19 ms**，与上表一致 —— 换方向不改变成本。
- e-g 适配层（M4 实测，2026-12-09）：`draw_iter` 每像素 3 个 CS 窗口（80 px 圆环约 30 µs/px）；`fill_contiguous` 按行游程合并，每条同色段 3 个窗口（128 px 交替条纹 64 段 = 6 ms，约 94 µs/段，几乎全是开销）；`fill_solid` 一次窗口写整块（80×40 = 1 ms）。
- 文字 6×10 实测 **≈1.07 ms/字**（约 15 段/字），一行 40 字约 43 ms：UI 标签可以，整屏刷字不行。M9 想再压：整字块一次窗口发送，或把标签缓存成小位图。
