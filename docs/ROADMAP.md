# 路线图：从点屏走到 LVGL

> 给未来的自己 + 下一个接手的 AI。这份文档只回答三件事：**现在到哪了、下一步做什么、怎么算做完**。
> 上游文档：[PROJECT-NOTES.md](PROJECT-NOTES.md)（状态/命令/踩坑）、[HARDWARE-NOTES.md](HARDWARE-NOTES.md)（JD9853 与 AXS5106L 参数）、[LEARNING-LOG.md](LEARNING-LOG.md)（学习记录）。

最后更新：2026-12-10

---

## 0. 进度快照


| 里程碑 | 内容                               | 状态                                       |
| -------- | ------------------------------------ | -------------------------------------------- |
| M0     | 工具链、Hello world、flash/monitor | 已完成                                     |
| M1     | JD9853 复位与初始化（T2）          | 已完成，真板点亮（随机噪点）               |
| M2     | 显示基础：set_window + fill（T3）  | 已完成，整屏四色上板                       |
| M3     | 绘图原语：矩形、分块填充、颜色     | 已完成，验收画面上板；屏已切横屏 320×172  |
| M4     | 文字渲染：embedded-graphics 适配层 | 已完成，5 项自测上板（2026-12-09）         |
| M5     | 触摸：I2C + AXS5106L 读点          | 计划已定（2026-12-10），三台阶未开始       |
| M6     | 交互整合：旋转、按钮、坐标映射     | 旋转已完成（`0x28` 横屏），触摸/按钮未开始 |
| M7     | 图形库 / LVGL 选型与接入           | 未开始                                     |
| M8     | SD 卡与图片显示                    | 未开始                                     |
| M9     | 性能与收尾：DMA、双缓冲、发布      | 未开始                                     |

## 每个里程碑都走同一套流程

1. **先读材料**：手册章节 / 参考实现，用一句话写下“要发什么命令、要读什么寄存器”。
2. **自己写代码**：AI 只讲原理、给签名、做 review（这是项目约定）。
3. **小步上板**：一次只验证一个变量（一种颜色、一个点、一行），别一口气写完整屏。
4. **过三道门禁**：
   - `cargo fmt --all -- --check`
   - `cargo clippy --all-features --workspace -- -D warnings`
   - `cargo build`
     注意别把命令接管道给 `tail`，退出码会被吃掉，看起来“绿”其实失败。
5. **补一条学习日志**：做完什么 / 学到什么 / 卡在哪。
6. **提交**：一个里程碑一个提交，先本地 commit，推送按自己节奏。

---

## M2 · 显示基础（已完成）

**目标**：把 172×320 整屏刷成指定颜色。

**交付 API**

```rust
pub fn set_window(&mut self, x0: u16, y0: u16, x1: u16, y1: u16) -> Result<(), spi::Error>
pub fn fill(&mut self, color: u16) -> Result<(), spi::Error>
```

**做法要点**

- `set_window`：`0x2A`（CASET）+ 4 字节 `SC_H SC_L EC_H EC_L`，`0x2B`（PASET）+ 4 字节 `SP_H SP_L EP_H EP_L`，全部大端，端点闭区间。
- `fill`：`set_window(整屏)` → `0x2C`（RAMWR，**整帧只发一次**）→ 逐行写。竖屏时 320 行 × 172 px（344 B/行）；现已切横屏，是 172 行 × 320 px（640 B/行）。整帧 110,080 B 不能放栈。
- `main` 里验证顺序：白 `0xFFFF` → 红 `0xF800` → 绿 `0x07E0` → 蓝 `0x001F`，各停 1 秒。这一步同时验字节序、反色、窗口偏移三件事。

**验收标准**

1. 四种颜色都正确（红不会变蓝、白不会变黑）。
2. 整屏无残留条、无错位。
3. 三道门禁全绿。

**坑**

- 高字节先发：用 `to_be_bytes()`，别手写 `as u8` 取低字节。
- 行循环里重发 `0x2C` 会让指针复位到窗口起点，画面变重复。
- 偏移实测为 **34**（2026-12-08 真板）：面板内部**不**做映射。竖屏时加在 x 上，切横屏后加在 **y** 上（`Y_OFFSET`）；用 0 会整体错位。
- `write_data` 用上之后，删掉 [jd9853.rs](../src/display/jd9853.rs#L35) 的 `#[expect(dead_code)]`，否则报 `unfulfilled_lint_expectation`。

---

## M3 · 绘图原语

**目标**：在 M2 之上能画矩形、分块填充，形成可复用的绘图层。

**交付**

- `fill_rows(&mut self, y: u16, rows: u16, color: u16)`：一次刷 20 行（约 6.9 KB），减少 CS 翻转。
- `draw_rect(&mut self, x: u16, y: u16, w: u16, h: u16, color: u16)`：内部复用 `set_window`。
- 颜色常量或 `Rgb565(u16)` 新类型，消掉 magic number。

**验收**：屏幕画出边框 + 进度条 + 棋盘格，形状正确不越界。

**实测结论（已完成，2026-12-08）**

- 三组成本实验 + 验收画面都在真板跑过：`fill` 20 ms、16×`fill_rows(20)` 21 ms、320×`fill_rows(1)` 51 ms、验收画面 80 ms。
- 成本模型和推论见 [PROJECT-NOTES.md](PROJECT-NOTES.md) §13：瓶颈是**事务数**（20–30 µs/次），不是字节数。
- 验收图必须内缩 12 px（屏是圆角），四角不能放判据；屏当前是**转置**的，方向待 M6 用 MADCTL 定（见 §12）。

**关键认知（重要）**：这条屏的 **MISO 没接**，SPI 是单向的，**读不回 GRAM**。所以没有“读-改-写”式画点；所有绘制都以“矩形窗口 + 整块写”实现。

---

## M4 · 文字渲染（方案：embedded-graphics，已完成）

**状态**：已完成（2026-12-09，5 项自测上板）。

**目标**：屏幕上能打印字符串和数字。

**路线决策（2026-12-09）**：不手写点阵，引入 `embedded-graphics` 做适配层。

- 选它的理由：`mono_font` 是静态字模表，`no_std`、无 `alloc` 也能用；换行、字号、以后的图标和控件都省事。
- 代价：要给 `Jd9853` 实现 e-g 的 `DrawTarget`，多一层 trait 适配。
- 退路：e-g 只活在 `src/display/embedded_graphics.rs` 里，驱动本身不依赖它；删掉这个文件就回到纯驱动。

**交付**

- `Cargo.toml` 加 `embedded-graphics = "0.8"`（当前 0.8.2，无 feature 开关，默认即可）。
- 新文件 `src/display/embedded_graphics.rs` + `pub mod embedded_graphics;`，三个 impl：
  - `impl PixelColor for Rgb565 { type Raw = RawU16; }` —— `Rgb565` 已满足 `Copy + PartialEq`，不用改类型定义。
  - `impl OriginDimensions for Jd9853<'_>` → `Size::new(WIDTH as u32, HEIGHT as u32)`，自动获得 `Dimensions`。
  - `impl DrawTarget for Jd9853<'_>`：`type Color = Rgb565; type Error = spi::Error;`，`draw_iter` 是唯一必需方法，再覆盖 `fill_solid` / `fill_contiguous` 提性能。
- `main`：`Text::new("Hello Rust", Point::new(x, y), MonoTextStyle::new(&FONT_6X10, WHITE)).draw(&mut lcd)`。

**为什么必须覆盖默认实现（成本账）**

e-g 默认的 `fill_solid` / `fill_contiguous` 都用 `draw_iter` 逐像素画。这条屏一个像素要付 `0x2A`+4、`0x2B`+4、`0x2C`、2 字节 = **3 个 CS 窗口**；整屏 55,040 像素 ≈ 16.5 万次事务，而整块写只要 1 个窗口 + 110 KB。所以：

- `fill_solid` → 交集裁剪后一次 `fill_rect`；
- `fill_contiguous` → 按行做**游程合并**：同一行相邻的同色像素并成一条 `fill_span`，纯色块一行只发一个窗口头；文字（6×10、带背景色）实测 ≈1.07 ms/字。

**`fill_contiguous` 的三个要点（最终实现）**

1. 颜色流是**整个 `area` 的 row-major**，屏外部分也占位。先裁剪再迭代必然错位；必须按行消费 `area.width` 个颜色（`by_ref().take(w)`），只写落在屏内的列。
2. 颜色流的下标**相对 `area.top_left`**，而 `fill_span` 收绝对屏幕坐标：列要加 `x_offset = area.top_left.x`，行要加 `area.top_left.y`。漏掉列偏移时文字会全部叠到 x=0。
3. 行内用 `prev` + `run_start` 做游程合并：颜色一变关掉上一段，**行尾必须再补一次 flush**（最后一段不会自己结束）；收尾用实际读到的 `last_x`，颜色流提前耗尽时不会多画。

**验收（2026-12-09 上板通过）**


| 项                                     | 走的路径                    | 实测                |
| ---------------------------------------- | ----------------------------- | --------------------- |
| 直径 80、2 px 描边圆                   | `draw_iter`                 | 9 ms                |
| 80×40 实心矩形                        | `fill_solid`                | 1 ms                |
| 从 x=−20 起的 60×30 矩形（交集裁剪） | `fill_solid`                | 0 ms                |
| 128 px 黑白交替细条（64 条单像素段）   | `fill_contiguous`           | 6 ms                |
| `"Hello, e-g!"` + `"clip"`（共 15 字） | `fill_contiguous`（`Both`） | 16 ms ≈ 1.07 ms/字 |

1. `draw_iter` 单独可用（描边圆位置/颜色正确）。
2. `fill_solid` / `fill_contiguous` 覆盖后计时明显下降（同面积实心矩形 976 ms → 1 ms）。
3. `Text` 能打印 ASCII 并正确裁剪（中文字模不在本阶段，计数器留到 M6）。
4. 三道门禁全绿。

**坑**

- `draw_iter` 必须静默丢弃越界像素（画圆、画线会给出屏外坐标）；`Pixel` 坐标是 `i32`，自己判 `0..WIDTH` / `0..HEIGHT`。
- `Text` 的 `Point` 是**基线**起点，不是包围盒左上角；第一版先把 y 放中间，看到字再换算。
- `mono_font` 没有 feature 开关（0.8.2 的 features 只有 `defmt`/`fixed_point`/`nalgebra_support`，default 为空），`embedded_graphics::mono_font::ascii::FONT_6X10` 直接可用。
- 别把 e-g 自带的 `Rgb565` 导进来，和我们的同名类型冲突。
- 只覆盖 ASCII；中文渲染不在本阶段。
- **文字走快路径的前提**：`MonoTextStyle` 必须设 `background_color`。e-g 0.8.2 里带背景色走 `Both` → `parent.fill_contiguous`；只设 `text_color` 走 `Foreground` → `parent.draw_iter` 逐像素，慢一个数量级。
- 闭区间语义要在函数名、注释、比较符三处一致：判断写成 `end > start` 会静默丢掉所有 1 px 宽的段（字里所有竖笔变细），既不 panic 也不报错。

---

## M5 · 触摸（AXS5106L）

**目标**：手指按下位置能读出来，串口打印连续变化；再在屏幕上画个跟手的十字。

**协议依据（2026-12-10 查证）**：这颗芯片**没有公开的寄存器手册**（厂商只给客户；`docs/AXS5106L.pdf` 是无文本层的数据表，解析不出内容）。可用的“指令说明”是驱动源码，且两个独立来源与本地 HARDWARE-NOTES §4 完全一致：

- [Waveshare 官方仓库](https://github.com/waveshareteam/ESP32-S3-Touch-LCD-1.47) 的 `examples/esp-idf/01_factory/components/esp_lcd_touch_axs5106/driver.c`
- [toto04/axs5106l](https://github.com/toto04/axs5106l)（Rust `no_std` 版，结构可参考，逻辑有 bug，见下）

由此确认三条事实（报文布局表在 HARDWARE-NOTES §4，不在这里重复）：

1. **写侧没有任何配置命令**。官方 `touch_axs5106_init()` 是空函数，芯片只靠 RST 引脚复位 → 不需要“初始化寄存器表”。
2. **读法是两个事务，不是 repeated START**。官方 C 里 `i2c_master_transmit(reg)` 之后接 `i2c_master_receive(buf)`，中间有 STOP。esp-hal 对应连续调 `write` + `read`；`write_read`（单事务）留作后续优化，第一版照官方。
3. **点数必须 `& 0x0F`**。官方 C 是 `points = data[1] & 0x0F`；Rust 那版写成 `data[1] as usize`，寄存器高 4 位非零时点数会误判成 16——这是不要抄的地方。

另外 `0x08` 是芯片 ID 寄存器（读 3 字节，首字节非零即正常），第三方驱动拿它当初始化成功的判据。

**分三个台阶，每台阶单独上板**


| 台阶       | 做什么                                                  | 上板看到什么                                               |
| ------------ | --------------------------------------------------------- | ------------------------------------------------------------ |
| 1 探活     | `src/touch.rs` 骨架：`new` + `reset` + `read_id`        | 日志打出 3 字节 ID，非全 `FF`、非全 `00`                   |
| 2 原始字节 | `read_raw(&mut [u8; 14])`，整包 `info!("{:02X?}", buf)` | 按下/抬起时 `data[1] & 0x0F` 在 0/1 跳变，坐标字节随手指变 |
| 3 坐标上屏 | 解析 `(x, y)` + 轴映射 + 画十字                         | 屏幕上的十字跟手，四角都点得到                             |

**判据要写清楚**：空闲时读 `0x01` 一定是全 `0x00`（点数 0、坐标 0），这**不代表芯片坏了**。所以“探活”只能靠 `0x08` 的 ID 或“不是全 `FF`”来判断，不能看 `0x01` 的数据内容。

**交付 API**（建议形状，实现自己写）

```rust
pub struct Axs5106l<'d> {
    i2c: I2c<'d, Blocking>,
    rst: Output<'d>,
}

impl<'d> Axs5106l<'d> {
    pub fn new(i2c: I2c<'d, Blocking>, rst: Output<'d>) -> Self
    pub fn reset(&mut self, delay: &mut Delay) -> Result<(), i2c::Error>      // 低 10ms → 高 → 等 50ms
    pub fn read_id(&mut self) -> Result<[u8; 3], i2c::Error>                  // 寄存器 0x08
    pub fn read_raw(&mut self, buf: &mut [u8; 14]) -> Result<(), i2c::Error>  // 寄存器 0x01
    pub fn read_point(&mut self) -> Result<Option<(u16, u16)>, i2c::Error>    // 台阶 3
}
```

**I2C 参数**：`SDA = 42`、`SCL = 41`、`RST = 48`、`INT = 47`（第一版轮询，INT 留到 M6）；7 位地址 **0x63**；`Config::default()` 的 100 kHz 起步，通了再升 400 kHz。

**时间账**：400 kHz 下读 14 字节 ≈ 15 字节 × 9 bit ÷ 400 kHz ≈ 0.34 ms，加事务开销也在 1 ms 内；轮询间隔 `delay_millis(10)` 足够，不会拖慢屏刷新。

**坑**

- 地址填 7 位值 `0x63`，别左移成 `0xC6`。
- 必须一次读满 14 字节；拆成两段读，寄存器指针可能被下一段覆盖。
- `0x08` 和 `0x01` 都是“先写寄存器地址、再读”，别只发读。
- 全 `FF` = 从机没应答（地址/接线/没复位）；全 `00` = 有应答但暂无数据。
- 触摸报的是**面板原生坐标**（竖屏 172×320），屏现在是横屏 320×172，需要 swap + mirror；具体哪一组**先打印四角原始值再定**，别照抄官方 bsp 的 flag（它的旋转定义和我们的 `MADCTL = 0x28` 不是同一套）。
- 复位后要等芯片起来再读：官方只等 10 ms，我们按 50 ms 留余量。
- I2C 上拉在板上（R8/R9，10K），不用外接。

**验收（5 项，逐项上板）**

1. `read_id` 打出的 3 字节非全 `FF`、非全 `00`。
2. 空闲时 `read_raw` 成功返回且 `points == 0`，不 panic。
3. 按下时 `data[1] & 0x0F == 1`，抬起回到 0。
4. 手指在屏上划一条直线，`(x, y)` 单调变化且无跳变。
5. 四角标定后，屏上十字与手指位置一致（±5 px 内可接受）。

---

## M6 · 交互整合

**目标**：屏幕 + 触摸联动，做一个能按的按钮。

**交付**：旋转支持 + 按钮命中测试 + 按下反色反馈。

**旋转已实测（2026-12-08 定稿）**：横屏正立 = `0x28`（`0x08` BGR + `0x20` MV）。青色原点块落角：`0x88`(BGR+MY) 左下 = 竖屏 172×320 正立；`0xE8`(BGR+MV+MX+MY) 右下 = 横屏但转 180°；`0xA8`(BGR+MV+MY) 右上 = 横屏但左右反；`0x68`(BGR+MV+MX) 左下 = 横屏但上下反；`0x28`(BGR+MV) 左上 = **横屏 320×172 正立（当前取值）**。位含义：`0x20` MV 交换轴、`0x40` MX、`0x80` MY、`0x08` BGR（必须置 1，否则红蓝互换）。带 MV 时轴被交换，所以 MX 管上下、MY 管左右。改完寄存器**必须重画**，GRAM 里的旧像素不会跟着转。

**验收**：两个按钮，点哪个串口打印哪个。

**坑**：改旋转后，偏移挂哪根轴、`WIDTH`/`HEIGHT`、整帧行缓冲长度、触摸的 swap/mirror 必须一起改，否则只剩半边屏或点不准。

**注意**：`0x08` 是 BGR 位（本板滤色片为 BGR，实测必须置 1）；四个旋转值都是在它之上加位，改旋转时丢了 BGR 就会红蓝互换。

---

## M7 · 图形库 / LVGL 选型

**先评估，别急着写**。三条路：


| 路线                | 优点                                            | 代价                                             |
| --------------------- | ------------------------------------------------- | -------------------------------------------------- |
| `embedded-graphics` | 纯 Rust、no_std、生态好，实现 `DrawTarget` 即可 | 无内置控件，UI 要自己搭                          |
| 手写 UI 层          | 完全可控，学习价值高                            | 控件、动画、布局全自己写                         |
| LVGL（C 库）        | 控件齐全，官方 demo 就是这套                    | 要 `alloc` + PSRAM + C 绑定/移植层，复杂度跳一档 |

**注**：`embedded-graphics` 已在 M4 提前引入（只作 `DrawTarget` 适配层），M7 只需决定「在它上面自建 UI」还是「上 LVGL」。

**前置条件**：M2–M6 完成；启用 `alloc`；PSRAM 三件套（`esp-hal` features `unstable`+`psram`、`ESP_HAL_CONFIG_PSRAM_MODE=octal`、`psram_allocator!`、**release 构建**）。

**验收**：跑起一个对方库的示例界面，帧率可接受。

---

## M8 · SD 卡与图片

**目标**：从 Micro SD 读一张图显示出来。

**参数**：SDMMC 4-bit —— `CLK 16`、`CMD 15`、`D0 17`、`D1 18`、`D2 13`、`D3 14`。

**做法**：`embedded-sdmmc` 挂 FAT → 读 172×320 的 BMP 或裸 RGB565 文件 → 直接 `fill_rows` 推屏。

**验收**：卡里的图正确显示，颜色不偏。

---

## M9 · 性能与收尾

- SPI DMA 发送（当前是阻塞写，80 MHz 理论整帧约 11 ms）。
- 先做便宜的：`fill_rect` 攒 4 行再发（1,376 B 栈缓冲），事务数从 323 降到约 103，整屏 20 ms → 约 14 ms。
- 测量口径固定成“事务数 × 开销 + 字节数带宽”，别再用“效率百分比”描述（见 PROJECT-NOTES §13）。
- 双缓冲：2 × 110 KB 放 PSRAM，先画后刷，消除撕裂。
- 目标：简单动画 30–60 fps。
- 固件发布、README 补全、CI 保持 `build --release` 绿。

---

## 决策记录（待定，别提前拍死）


| 问题                         | 现状                                                              | 何时必须定         |
| ------------------------------ | ------------------------------------------------------------------- | -------------------- |
| 列偏移用 0 还是 34           | **34**（实测）                                                    | 已定（M2）         |
| 是否引入 `embedded-graphics` | **已定：M4 引入**（只当 `DrawTarget` 适配层）                     | 已定（2026-12-09） |
| 触摸读法                     | **已定：照官方 `write` + `read` 两事务**（`write_read` 留作优化） | 已定（2026-12-10） |
| 手写 UI 还是 LVGL            | 未定                                                              | M7                 |
| 是否上 DMA                   | 未用                                                              | M9                 |
| 旋转支持                     | 未做                                                              | M6                 |
| `alloc` / PSRAM              | 未启用                                                            | M7 或 M8           |

## 本阶段不做

中文渲染、动画引擎、Wi-Fi/BLE、音频、多任务调度 —— 与“先把屏和触摸做扎实”无关，一律推迟。

## 参考资料

- esp-hal 文档：[https://docs.espressif.com/projects/rust/esp-hal/1.2.2/index.html](https://docs.espressif.com/projects/rust/esp-hal/1.2.2/index.html)
- JD9853 数据手册（本地）：`docs/JD_9853_DS_Preliminary_V0_00_20230424_161c1b3786.pdf`（CASET/PASET/RAMWR 在 P121–P125，MADCTL 在 P64）
- ESP32-S3 数据手册 / 技术参考手册（本地 `docs/`）
- 官方 C demo：已从仓库删除；需要对照 C 实现时，从 [https://docs.waveshare.net/ESP32-S3-Touch-LCD-1.47/Resources-And-Documents/](https://docs.waveshare.net/ESP32-S3-Touch-LCD-1.47/Resources-And-Documents/) 重新下载 Demo zip
