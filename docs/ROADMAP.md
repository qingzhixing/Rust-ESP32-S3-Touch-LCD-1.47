# 路线图：从点屏走到 LVGL

> 给未来的自己 + 下一个接手的 AI。这份文档只回答三件事：**现在到哪了、下一步做什么、怎么算做完**。
> 上游文档：[PROJECT-NOTES.md](PROJECT-NOTES.md)（状态/命令/踩坑）、[HARDWARE-NOTES.md](HARDWARE-NOTES.md)（JD9853 与 AXS5106L 参数）、[LEARNING-LOG.md](LEARNING-LOG.md)（学习记录）。

最后更新：2026-12-15

---

## 0. 进度快照


| 里程碑 | 内容                               | 状态                                                                               |
| -------- | ------------------------------------ | ------------------------------------------------------------------------------------ |
| M0     | 工具链、Hello world、flash/monitor | 已完成                                                                             |
| M1     | JD9853 复位与初始化（T2）          | 已完成，真板点亮（随机噪点）                                                       |
| M2     | 显示基础：set_window + fill（T3）  | 已完成，整屏四色上板                                                               |
| M3     | 绘图原语：矩形、分块填充、颜色     | 已完成，验收画面上板；屏已切横屏 320×172                                          |
| M4     | 文字渲染：embedded-graphics 适配层 | 已完成，5 项自测上板（2026-12-09）                                                 |
| M5     | 触摸：I2C + AXS5106L 读点          | 已完成台阶 1–3（2026-12-10），台阶 4 跳过                                         |
| M6     | 交互整合：旋转、按钮、坐标映射     | 旋转已完成；按钮收进 M7（LVGL 控件提供）                                           |
| M7     | 图形库 / LVGL 选型与接入           | 台阶 0–1 已完成（2026-12-14），台阶 2 已提交待上板验收，台阶 3 教学已定（待实现） |
| M8     | SD 卡与图片显示                    | 未开始                                                                             |
| M9     | 性能与收尾：DMA、双缓冲、发布      | 未开始                                                                             |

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

**判据要写清楚**：空闲时 `data[1] & 0x0F` 为 0，但**坐标字节不清零**（保留上次位置，上电初值也非零）——整包并不是全 `00`，这不代表芯片坏了。探活只能靠 `0x08` 的 ID 或“不是全 `FF`”；判断“有没有按”只看点数位，**别用“整包是否为 0”当判据**，否则台阶 3 会把残留坐标当成按住（2026-12-10 上板实测修正）。

### 台阶 2 施工细则（教学版，2026-12-10 补）

台阶 2 只做一件事：把寄存器 `0x01` 的 14 字节整包读出来，**原样打日志，不解析坐标**。下面是没碰过 I2C 也能照着走的版本。

**1. 总线上到底发生了什么**

I2C 只有两根线：SCL（主机出时钟）和 SDA（双方共用的数据线，空闲靠上拉拉高）。每条报文以 START 开始、STOP 结束；每 8 bit 数据后跟 1 bit ACK，从机把 SDA 拉低表示“收到了”。

**器件地址和“寄存器”是两件事**：`0x63` 回答“总线上叫谁”，寄存器号回答“问它哪个内部指针”。真实线路上地址要左移一位再拼读写位：写 = `0x63 << 1` = `0xC6`，读 = `0xC7`；但 esp-hal 的 `I2c::write/read` 收的是**7 位地址**，移位由外设硬件做，所以代码里始终写 `0x63`，**不要自己左移**。

读一次触摸报文 = 两个独立事务（中间有 STOP，不是 repeated START，与官方 C 驱动一致）：


| # | 方向 | 线路上（省略 ACK 位）   | 作用                                 |
| --- | ------ | ------------------------- | -------------------------------------- |
| 1 | 写   | `C6` `01` `STOP`        | 告诉芯片：下一个要读的指针是 `0x01`  |
| 2 | 读   | `C7` + 14 字节 + `STOP` | 从 `0x01` 起连续吐 14 字节，指针自增 |

`read_reg(0x01, buf)` 里那两行 `write` / `read` 在线上干的就是这张表。

**2. 驱动侧（`src/touch/axs5106l_chip.rs`，约 4 行）**

```rust
const REG_TOUCH: u8 = 0x01;

/// 读 14 字节原始报文，不做解析。布局见 `docs/HARDWARE-NOTES.md` §4。
///
/// # Errors
///
/// I2C 传输失败时返回 [`Error`]。
pub fn read_raw(&mut self, buf: &mut [u8; 14]) -> Result<(), Error> {
    self.read_reg(REG_TOUCH, buf) // 定长数组自动退化成 &mut [u8]
}
```

用 `&mut [u8; 14]` 而不是 `&mut [u8]`：长度写死在签名里，传 13 字节会直接编译不过。

**3. 应用侧（`src/bin/main.rs`，约 8 行）**

新增两个 import：`use esp_hal::delay::Delay;`；若用 `warn!` 则 `use log::{info, warn};`。

```rust
let delay = Delay::new(); // 循环外构造一次，别每轮 new
let mut raw = [0u8; 14]; // 循环外分配一次

loop {
    match touch.read_raw(&mut raw) {
        Ok(()) => info!("raw={:02X?} pts={}", raw, raw[1] & 0x0F),
        Err(e) => warn!("touch read failed: {:?}", e), // 循环里绝不 panic
    }
    delay.delay_millis(100);
}
```

`&mut raw` 是可变借用、`info!` 里是只读借用，两次借用先后发生、不重叠，借用检查器不会拦。

**4. 上板判读**


| 动作     | 期望                                                                                  |
| ---------- | --------------------------------------------------------------------------------------- |
| 不碰屏   | `pts=0`；坐标字节残留上次值，整包**不是**全 `00`                                      |
| 单指按住 | `pts=1`，第 2～7 字节随手指位置变化                                                   |
| 抬起     | 回到 `pts=0`                                                                          |
| 双指     | 实测仍 `pts=1`：第 2 点槽恒 `FF`，本面板只上报单点（见 `docs/HARDWARE-NOTES.md` §4） |


| 异常现象                            | 含义 / 先查什么                                        |
| ------------------------------------- | -------------------------------------------------------- |
| 全 `FF` 或 `AcknowledgeCheckFailed` | 从机没应答：地址左移了？接线？没复位？上拉？           |
| 一直全 `00`（按下也不变）           | 有应答但没数据：复位后等待太短，或指针写到了别的寄存器 |
| `pts` 出现 16 之类的大数            | 忘了 `& 0x0F`                                          |

> 与上面「交付 API」的建议签名相比，当前实现是 `reset(&mut self)`（无 `delay` 参数）、`read_id -> u8`；**以 `src/` 为准**，台阶 2 不要去改这两个签名。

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
- 全 `FF` = 从机没应答（地址/接线/没复位）；全 `00` = 有应答但暂无数据。注意空闲常态**不是**全 `00`：点数位为 0、坐标字节残留上次值，别拿整包是否为 0 当判据。
- 触摸报的是**面板原生坐标**（竖屏 172×320），屏现在是横屏 320×172，需要 swap + mirror；具体哪一组**先打印四角原始值再定**，别照抄官方 bsp 的 flag（它的旋转定义和我们的 `MADCTL = 0x28` 不是同一套）。
- 复位后要等芯片起来再读：官方只等 10 ms，我们按 50 ms 留余量。
- I2C 上拉在板上（R8/R9，10K），不用外接。

**验收（5 项，逐项上板）**

1. `read_id` 打出的 3 字节非全 `FF`、非全 `00`。
2. 空闲时 `read_raw` 成功返回且 `points == 0`，不 panic。
3. 按下时 `data[1] & 0x0F == 1`，抬起回到 0。
4. 手指在屏上划一条直线，`(x, y)` 单调变化且无跳变。
5. 四角标定后，屏上十字与手指位置一致（±5 px 内可接受）。

### 台阶 3 施工细则（教学版，2026-12-10 补）

台阶 3 只做一件事：把 14 字节解析成一个点，映射到 320×172 横屏坐标，屏幕上一个十字跟手。

`main.rs` 里已经 `use` 了 `Jd9853` 和 `rgb565::{self, BLACK}`，再补 `WIDTH`、`HEIGHT` 两个常量就够；`read_point` 写在 `axs5106l_chip.rs` 里，和 `read_raw` 并排。

**1. 驱动侧：`read_point` 返回 `Option`**

```rust
pub fn read_point(&mut self) -> Result<Option<(u16, u16)>, Error> {
    let mut buf = [0u8; 14];
    self.read_reg(REG_TOUCH, &mut buf)?;

    if buf[1] & 0x0F == 0 {
        return Ok(None); // 没按：buf[2..6] 这时仍是上次的坐标，必须靠点数位判
    }

    let x = (u16::from(buf[2] & 0x0F) << 8) | u16::from(buf[3]);
    let y = (u16::from(buf[4] & 0x0F) << 8) | u16::from(buf[5]);
    Ok(Some((x, y)))
}
```

为什么用 `Option` 而不是返回 `(0, 0)`：没按、和“按在左上角”是两回事。类型上分开，调用方就不可能把“没按”当成一次点击；`None` 还顺带告诉你该擦掉上一帧的十字。

**2. 轴映射：先量，再定符号**

面板原生坐标是竖屏口径（宽 172、高 320），横屏时轴被交换。屏现在用 `MADCTL = 0x28`（带 MV），所以屏上 `sx` 只能来自 `raw_y`、`sy` 只能来自 `raw_x` —— **但取不取反要先测**。四个角各按一次，把读数填进这张表：


| 手指落点（期望屏坐标） | 实测 `(raw_x, raw_y)` |
| ------------------------ | ----------------------- |
| 正中 `(160, 86)`       | x=86 y=161            |
| 左上 `(10, 10)`        | x=21 y=5              |
| 右上 `(310, 10)`       | x=14 y=300            |
| 左下 `(10, 162)`       | x=136 y=18            |
| 右下 `(310, 162)`      | x=151 y=299           |

**标定结论（2026-12-10 实测）**：`sx = raw_y`、`sy = raw_x`，**两轴都不取反、也不需要缩放**——按屏幕正中 `(160, 86)` 读到 `x=86 / y=161`，正合恒等映射（`y` 差 1 是手指没压准）。左下/右下的 `raw_x` 只到 136/151，是手指往内缩了 20 多像素（圆角 + 边框），不是比例问题；越往边缘按越接近 0 / 171。

轴交换来自 `MADCTL = 0x28` 的 MV 位；以后换显示方向，这套映射要跟着改（与 §12 的旋转表联动）。写成一个纯函数，方便日后改：

```rust
fn map_to_screen(raw_x: u16, raw_y: u16) -> (u16, u16) {
    let sx = raw_y; // 屏横轴 ← 触摸竖轴
    let sy = raw_x; // 屏纵轴 ← 触摸横轴
    (sx.min(WIDTH - 1), sy.min(HEIGHT - 1)) // 驱动不裁剪，应用层兜底
}
```

**3. 画十字**

驱动只有 `fill_rect`，没有画点。十字 = 两条 1 px 线，13 px 长：

```rust
fn draw_cross(lcd: &mut Jd9853<'_>, x: u16, y: u16, color: Rgb565) -> Result<(), spi::Error> {
    lcd.fill_rect(x.saturating_sub(6), y, 13, 1, color)?;
    lcd.fill_rect(x, y.saturating_sub(6), 1, 13, color)?;
    Ok(())
}
```

> 坑（2026-12-10 实机踩到）：最初驱动里只有 `debug_assert!(x + w <= WIDTH …)`，按到右边缘 `x > WIDTH - 7` 或下边缘 `y > HEIGHT - 7` 会直接 panic；release 下断言被编译掉，窗口写到 GRAM 不可见区，表现为花屏/残影。现在改为**驱动内部裁剪**（见下方「设计问答」），应用层不再需要为越界写任何 `min`；代价是贴边时十字会被切掉一部分。

擦上一帧：用 `BLACK` 在同一位置再画一次即可（两次小窗口，比整屏 `fill` 快，也不闪）。整屏刷会闪，留到 M6 再说。

**4. 主循环**

```rust
let mut last: Option<(u16, u16)> = None;

loop {
    match touch.read_point() {
        Ok(Some((rx, ry))) => {
            let (sx, sy) = map_to_screen(rx, ry);
            if let Some((px, py)) = last {
                draw_cross(&mut lcd, px, py, BLACK).expect("erase");
            }
            draw_cross(&mut lcd, sx, sy, rgb565::WHITE).expect("cross");
            last = Some((sx, sy));
        }
        Ok(None) => {
            if let Some((px, py)) = last.take() {
                draw_cross(&mut lcd, px, py, BLACK).expect("erase");
            }
        }
        Err(e) => warn!("touch read failed: {:?}", e),
    }
    delay.delay_millis(20);
}
```

`read_raw` 建议留着当排障口（两者并存不冲突）；`pts` 恒为 0 时打一包原始字节，比盯着空屏猜快。

**5. 上板判读**


| 现象                   | 先查什么                                          |
| ------------------------ | --------------------------------------------------- |
| 日志有坐标，屏上没十字 | 坐标算错、矩形被驱动裁光；或 `draw` 结果被丢掉了  |
| 十字左右/上下反        | 四角表里 `sx`/`sy` 的取反选错，改 `map_to_screen` |
| 抬起后十字不消失       | `last.take()` 之后没擦，或擦除颜色不是 `BLACK`    |
| 十字比手指慢半拍       | 轮询 20 ms 还嫌慢就降到 10 ms；M6 再上 INT 引脚   |
| 偶尔坐标 172 / 320     | 边界值，`min` 兜住即可                            |

### 设计问答：越界裁剪放在驱动还是应用？（2026-12-10 定稿）

**结论：裁剪放驱动内部，超出部分不画；应用层不为越界写任何 `min`。**

- 理由：`fill_rect` 是写 GRAM 的唯一出口，越界窗口必须在这里挡掉——`debug_assert` 在 release 下不存在，越界会写进不可见区，表现为花屏/残影。
- 语义：**部分越界 → 只画屏内那一段**，超出的部分直接丢掉，不报错。
- 代价（已知并接受）：贴边时图形会被切。手指按到最右时，13 px 的十字臂只画出 8 px。要“形状完整”得在应用层把起点往回收，本版不做。
- 裁剪是静默的：想保留可查性，加一条 `#[cfg(debug_assertions)] debug_assert!(x < WIDTH && y < HEIGHT, "rect fully off screen")`，让“整块都在屏外”这种明显写错的调用在调试期仍然喊出来。

驱动侧私有辅助（`jd9853.rs`）：

```rust
/// 把矩形裁到屏幕内；面积为零或完全在屏外返回 `None`。
fn clip_rect(x: u16, y: u16, w: u16, h: u16) -> Option<(u16, u16, u16, u16)> {
    if w == 0 || h == 0 || x >= WIDTH || y >= HEIGHT {
        return None;
    }
    Some((x, y, w.min(WIDTH - x), h.min(HEIGHT - y)))
}
```

`fill_rect` 开头 `let Some((x, y, w, h)) = Self::clip_rect(x, y, w, h) else { return Ok(()) };`，尾部那条 `debug_assert` 就可以删掉（前置条件已由裁剪保证）。

同一条边界也能消掉 `draw_rect`、`fill_span` 里的手工 `max(0)/min`；但 `fill_contiguous` 里「每行必须消费 w 个颜色」的不变量不能动——那是颜色流对齐问题，与裁剪无关。

### 台阶 4（选做）：已跳过（2026-12-10）

**决定**：不做屏上读数条，直接转 M7 的 LVGL 接入。

**理由**：读数条的价值只是“确认读到的值在变”，而 LVGL 起来之后一个 `label` 就能显示坐标；现在手写的定长缓冲 + `Text` 当天就要作废。把时间投给 M7 的可行性验证更划算。

**保留**：屏上的十字不删 —— 在 LVGL 画出第一个控件之前，它是唯一的手感反馈。

---

## M6 · 交互整合（已收编进 M7，2026-12-10）

**状态**：旋转已完成（`0x28`）；按钮的命中测试与按下反馈不再手写 —— 用户决定直奔 LVGL，`button` 控件自带点击事件与状态样式。本节只保留旋转的实测结论，供 M7 的显示移植参考。

**原目标**：屏幕 + 触摸联动，做一个能按的按钮（旋转 + 命中测试 + 按下反色）。

**旋转已实测（2026-12-08 定稿）**：横屏正立 = `0x28`（`0x08` BGR + `0x20` MV）。青色原点块落角：`0x88`(BGR+MY) 左下 = 竖屏 172×320 正立；`0xE8`(BGR+MV+MX+MY) 右下 = 横屏但转 180°；`0xA8`(BGR+MV+MY) 右上 = 横屏但左右反；`0x68`(BGR+MV+MX) 左下 = 横屏但上下反；`0x28`(BGR+MV) 左上 = **横屏 320×172 正立（当前取值）**。位含义：`0x20` MV 交换轴、`0x40` MX、`0x80` MY、`0x08` BGR（必须置 1，否则红蓝互换）。带 MV 时轴被交换，所以 MX 管上下、MY 管左右。改完寄存器**必须重画**，GRAM 里的旧像素不会跟着转。

**原验收**（已被 M7 台阶 3 取代）：两个按钮，点哪个串口打印哪个。

**坑**：改旋转后，偏移挂哪根轴、`WIDTH`/`HEIGHT`、整帧行缓冲长度、触摸的 swap/mirror 必须一起改，否则只剩半边屏或点不准。

**注意**：`0x08` 是 BGR 位（本板滤色片为 BGR，实测必须置 1）；四个旋转值都是在它之上加位，改旋转时丢了 BGR 就会红蓝互换。

---

## M7 · LVGL 接入（2026-12-10 定稿：直奔 LVGL）

**决策**：选路 A —— 不手写 UI，直接接 LVGL。`embedded-graphics` 只保留成驱动层的 `DrawTarget` 适配（M4 已做），不再往上搭界面。

**选型（2026-12-10 查证，不是凭印象）**：


| 候选                                                                             | 结论                                                                                                                                            |
| ---------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------- |
| `lvgl-rust` 0.3.2（LVGL 9.6，[repo](https://github.com/AlixANNERAUD/lvgl_rust)） | **选它**：真 `no_std`，默认**不需要堆**（对象放 `static`，用 `LvglAccess`/`Session` 保证独占访问）；底层 `lvgl-rust-sys` 用 `cc` 编译 LVGL 源码 |
| `lvgl` 0.6.2（lvgl-rs）                                                          | 不选：绑的是 LVGL 8.x，`lvgl-sys` 依赖 `bindgen 0.64` + `cc`，安全性设计弱一档                                                                  |

**两条共同门槛（躲不开，先认下来）**：

1. **要 C 编译器**：`lvgl-rust-sys` 默认开 `build-lvgl`，用 `cc` 交叉编译 LVGL 源码。Xtensa 目标要设 `CC_xtensa_esp32s3_none_elf=xtensa-esp32s3-elf-gcc`（`cc` 用 `CC_<target 下划线>` 读环境变量）。
2. **要 libclang**：绑定由 `bindgen` 现场生成，构建脚本不传 `--target`（clang triple 由 Cargo target 推导）；clang 找不到目标头文件时用 `BINDGEN_EXTRA_CLANG_ARGS_xtensa_esp32s3_none_elf` 补。本机不用另装 LLVM —— espup 工具链自带 `esp-clang`（`PATH` 与 `LIBCLANG_PATH` 见 `scripts/check.sh`，细节见 `docs/PROJECT-NOTES.md` §5）。

**风险（先写在最前面）**：`lvgl-rust` 的 README 第 198 行明说 **Xtensa（ESP32 / ESP32-S3）不在 CI 里构建**，这条路没人替我们验证过。所以台阶 0 只做一件事：**证明能编译过去**，不写任何功能。

**前置条件**：M2–M5 已完成（是的）。`alloc` **默认不需要**；PSRAM 也**不必**（draw buffer 172×40×2 ≈ 13.7 KB，ESP32-S3 的 512 KB SRAM 够）。只有全屏双缓冲或大图才考虑 PSRAM。

### 台阶 0：可行性验证（已完成，2026-12-14）

**结论**：`lvgl-rust-sys` 0.3.2（LVGL 9.6）在 `xtensa-esp32s3-none-elf` 上**编译通过、上板不 panic**。不需要另装 LLVM，用 espup 工具链自带的 `esp-clang` 即可。

**落地的四件事**（细节见 `docs/PROJECT-NOTES.md` §5、§6 第 10/12/14 条）：

1. `Cargo.toml`：`lvgl-rust = { version = "0.3", features = ["color_depth_16"] }` —— 真 `no_std`，不需要 alloc，也不需要 PSRAM。
2. `lvgl_conf/lv_conf.h`：从 lvgl-rust 源码的 `conf/lv_conf.h` 原样拷贝；用 `.cargo/config.toml` 的 `[env] DEP_LV_CONFIG_PATH = { value = "lvgl_conf", relative = true }` 指过去（漏了会在 `build/main.rs:233` panic）。
3. `.cargo/config.toml` 的 `[env]`：`CC_xtensa_esp32s3_none_elf=xtensa-esp32s3-elf-gcc`、`CFLAGS_xtensa_esp32s3_none_elf=-mlongcalls`、`TMP`/`TEMP` 用 `force = true` 指到 `target`。
4. `BINDGEN_EXTRA_CLANG_ARGS_xtensa_esp32s3_none_elf` **不进仓库**，写在本机用户级 `~/.cargo/config.toml`。


| 现象                                                                | 原因 / 处理                                                                          |
| --------------------------------------------------------------------- | -------------------------------------------------------------------------------------- |
| `DEP_LV_CONFIG_PATH must point to a directory containing lv_conf.h` | `[env]` 没生效或目录名写错（§5）                                                    |
| `Cannot create temporary file ... Permission denied`                | gcc 写不进 `%TEMP%`，用 `force = true` 把 `TMP`/`TEMP` 指到 `target`（§6 第 10 条） |
| bindgen 报 `inttypes.h file not found`                              | 缺 newlib 头路径（§6 第 12 条）                                                     |
| 冷编译要 2–3 分钟（484 个 `.c`）                                   | 正常；之后 `check`/`clippy`/`build` 都是秒级（§6 第 14 条）                         |

### 台阶 1：把屏交给 LVGL（已完成，2026-12-14）

**交付**（`src/display/lvgl_screen.rs` + `src/display/jd9853.rs`，用户自己写）：

- `Jd9853::draw_bitmap(x, y, w, h, colors: &[u16])` 与 `draw_bytes(x, y, w, h, data: &[u8], stride)`：同一条 `set_window` + `0x2C` 路。`draw_bytes` 逐行把 LVGL 的小端 `[低,高]` 交换成面板要的 `[高,低]`，按 `stride` 走行、按 `data.len() / stride` 裁行数（不足时 `warn!`）。
- `Screen` 实现 `lvgl_rust::display::Flush`：`req.area()` 的 `x2`/`y2` 是**闭区间**，宽高要 `+1`；取 `req.stride()` 与 `req.pixels()` 交给 `draw_bytes`；阻塞 SPI 不调 `defer()`（drop 掉 `FlushRequest` 即表示缓冲可复用）。
- 静态资源：`const BUF_ROWS: usize = 40;` `const BUF_BYTES: usize = 320 * BUF_ROWS * 2;`（25,600 B）、`static DRAW_BUF: DrawBuf<BUF_BYTES> = DrawBuf::new();`、`static SCREEN_CELL: DisplayCell<Screen> = DisplayCell::new();`。
- 装配：`lvgl_rust::init(&mut guard)` → `Display::create(&mut lvgl, &SCREEN_CELL, Screen::new(lcd), 320, 172, DrawBuffers::single(&DRAW_BUF), RenderMode::Partial)`；`_display` 必须活到循环结束。

**验收（上板通过）**：给默认屏加一条 `bg_color = hex(0xFF00FF)` 的样式，整屏纯品红，颜色通道正确、无撕裂。

**判读**：斜条纹 = 字节序或 stride 错；整屏黑 = display 没建成；红蓝互换 = 字节序反。

### 台阶 2：心跳 + 触摸输入（进行中）

- tick：主循环 `lvgl_rust::tick_inc(1)` 之后紧跟 `lv.timer_handler()`，再 `delay_millis(1)` —— 手写 tick 而不是注册回调。
- indev：给 `TouchReader` 实现 `lvgl_rust::Read::read(&mut self, data: &mut IndevData)`：读到点就 `map_to_screen(raw_x, raw_y)` → `set_point` + `set_pressed(true)`；读不到（或 I2C 出错）就回填**上一次坐标** + `set_pressed(false)`。
- 静态资源：`static TOUCH_CELL: IndevCell<TouchReader> = IndevCell::new();`，`Indev::create(&mut lvgl, &TOUCH_CELL, TouchReader::new(touch), IndevKind::Pointer)`；一个 `IndevCell` 只能创建一次。
- 回调里只做一次 I2C 读（约 1.5 ms），不要 `delay`、不要每帧 `info!`；只在按下/抬起变化时打日志。
- **验收**：按下/抬起日志与手指一致；四角原始坐标接近 (0,0)/(319,0)/(0,171)/(319,171)，镜像不对就改 `map_to_screen`。台阶 3 用 LVGL 的 `button` 真正验证点击。

### 台阶 3：第一个控件（教学已定，待用户实现）

**目标**：屏幕左上角一个 100×60 的 `button`，屏幕中间一个计数 `label`；点一下按钮，label 的整数 +1。

**插入点**：`src/bin/main.rs` 中 `info!("LVGL Indev created.")` 之后、`let delay = Delay::new();` 之前（提交 `dac2999` 时为第 123 行）。

**参考实现（用户自己写，AI 不落盘业务代码）**：

1. 导入 + 计数器：

```rust
use core::sync::atomic::{AtomicU32, Ordering};
use lvgl_rust::enums::{Align, EventCode};
use lvgl_rust::widgets::{Button, Label};
use lvgl_rust::{Handle, WidgetExt};

static COUNTER: AtomicU32 = AtomicU32::new(0);
```

2. 在一段独占借用里建对象并取 `Handle`：

```rust
let (label_handle, button_handle) = {
    let mut screen = lvgl.edit(|lv| lv.screen_active()).expect("screen");
    let label = Label::create(&mut screen).expect("label");
    label.set_text_u32(0);
    let lh = label.handle().expect("label handle");
    let button = Button::create(&mut screen).expect("button");
    let bh = button.handle().expect("button handle");
    (lh, bh)
};
```

3. 布局（每个对象单独借 `&mut lvgl`，拿到的是 `ObjMut`）：`label_handle.get_mut(&mut lvgl)` → `center()`；`button_handle.get_mut(&mut lvgl)` → `set_size(100, 60)` → `align(Align::TOP_LEFT, 16, 16)`（对齐到父对象、无返回值；要对齐到别的对象才用 `align_to(base, align, x, y)`，它返回 `Result`）。
4. 事件（零捕获闭包 + `data = Handle<Label>`）：

```rust
button_handle
    .get(&lvgl)
    .expect("button")
    .on_with(EventCode::CLICKED, label_handle, |e, lh: Handle<Label>| {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed) + 1;
        if let Ok(label) = lh.get(e.lv()) {
            label.set_text_u32(n);
        }
        info!("click {}", n);
    })
    .expect("on click");
```

**逐行解读：这段代码为什么长这样**（2026-12-15 补）

- **`Handle` 是什么**：4 字节的注册表槽位号（`NonZeroU32` + 类型标记），`Copy`，不拥有对象。对象本身归 LVGL 管，`Handle` 只是"凭票取用"，所以能存进 `static`、跨作用域、跨回调。
- **`WidgetExt` 为什么写 `as _`**：它只给三个方法（`handle()` / `find_handle()` / `own()`），起名字没用，匿名导入只是为了能写 `.handle()`。
- **`static COUNTER` 为什么必须存在**：`on_with` 的闭包要求零捕获（内部存成 `fn` 指针 + `'static` 数据），捕获任何局部变量都编译失败。状态只能放 `static`；`static` 又要求 `Sync`，所以不能 `Cell`/不能原地改，要用原子类型。
- **那段花括号 `{ ... }` 在干嘛**：`lvgl.edit(...)` 与 `Label::create(&mut screen)` 都要**独占借用** `&mut Lvgl`（会让 LVGL 结构变化）。块里建对象、取 `Handle`，块结束即归还借用；出了块才能 `get_mut(&mut lvgl)` 改布局。少了这层括号，下一句就撞 `cannot borrow ... as mutable more than once`。
- **`get` 和 `get_mut` 的分工**：`get(&lvgl)` 给共享视图 `&W`，只能调不改变结构的 API（改文字、绑事件、读属性）；`get_mut(&mut lvgl)` 给 `ObjMut<W>`，几何、布局、父子关系这类"改结构"的方法都挂在它上面。
- **`on_with(事件, data, 闭包)` 三个参数**：事件码、随闭包一起交给回调的 `data`（必须实现 `UserData`，≤4 字节）、闭包本身。`Handle` 正好 4 字节，所以"零捕获闭包还想改 label"就靠把 label 的 handle 当 data 传进去。
- **回调里为什么只能改文字**：回调只拿到共享 `&Lvgl`（`e.lv()`），`lh.get(e.lv())` 只能拿视图。建对象、改几何要独占访问，得 `e.lv().post(...)` 丢回主循环做。
- **`COUNTER.fetch_add(1, ..) + 1`**：`fetch_add` 返回**加之前**的旧值，`+1` 才是"这是第几次点击"。

**自己动手的顺序**（每一步都先 `cargo build` 通过了再往下）

1. 只加 `use` 那几行和 `static COUNTER`，别的先不写 —— 应当干净编译、无警告。
2. 花括号里只建 `label`：`set_text_u32(0)` → `handle()` → `info!` 打一行。此时还没布局，位置先不管。
3. 花括号里再加 `button` → `handle()`。**这一步你上板会看到"控件没出来"**：两个对象都停在父对象的 (0,0)，后建的 button 把先建的 label 盖住了。
4. 补布局（仍在 `let delay = Delay::new();` 之前，只做一次）：
   ```rust
   label_handle.get_mut(&mut lvgl).expect("label").center();
   let mut button = button_handle.get_mut(&mut lvgl).expect("button");
   button.set_size(100, 60);
   button.align(Align::TOP_LEFT, 16, 16);
   ```

   `center()` 内部就是 `lv_obj_center`，等价于 `align(Align::CENTER, 0, 0)`。
5. 最后加 `on_with` 事件：点按钮 → 数字 +1、串口打 `click 1`。

**编译报错对照**（都是这条路上真会撞上的）


| 报错                                            | 原因 / 改法                                                    |
| ------------------------------------------------- | ---------------------------------------------------------------- |
| `unresolved import lvgl_rust::enums::Align`     | `Align` 确实在 `lvgl_rust::enums` 下（0.3.2 已核对），别换路径 |
| `cannot borrow lvgl as mutable more than once`  | 把建对象那段包进 `{ }`，出块再 `get_mut`                       |
| `use on_static for larger state`（const panic） | 闭包捕获了局部变量，改成零捕获 + `static`                      |
| `RegistryFull`                                  | 槽位耗尽（默认 32）；别在 loop 里反复 `handle()`               |

**验收**：浅灰白底（默认主题 `LIGHT_COLOR_SCR` = `lv_palette_lighten(GREY, 4)`，肉眼看接近白）+ 灰色圆角按钮（默认主题自带；LVGL 9.6 的按钮是灰色，不是蓝色）+ 屏幕中间 `0`；点一下数字 +1；拖动不误触；贴边不崩（裁剪已在驱动层）。

**顺带验证触摸映射**：按钮在左上，点它就该响应。若要点对角/镜像角才响应，按落角改 `src/touch/mod.rs` 的 `map_to_screen`：


| 现象           | 改法                         |
| ---------------- | ------------------------------ |
| 点右下角才响应 | `(319 - raw_y, 171 - raw_x)` |
| 点右上角才响应 | `(319 - raw_y, raw_x)`       |
| 点左下角才响应 | `(raw_y, 171 - raw_x)`       |
| 四角都正常     | 保持 `(raw_y, raw_x)`        |

也可临时把 `Align::TOP_LEFT` 换成四个角逐次烧录验证。

**坑**：

- 不布局 → 两个对象都叠在父对象 (0,0)，后建的盖住先建的，看起来像"控件没创建"（这次踩的就是它）。
- 这段不要放进 `loop`：对象只建一次。
- `on_with` 的闭包必须零大小（捕获任何值都会 const panic `use on_static for larger state`）；要带状态就走 `data` 参数（`UserData` ≤ 4 字节，元组不行）。
- 回调里只有共享 `&Lvgl`：改文字可以，建对象/改几何不行；要建东西用 `e.lv().post(f, data)`（队列默认 4 槽，满返回 `Error::Busy`）。
- `Handle` 不拥有对象、占注册槽（`LVGL_RUST_HANDLE_SLOTS` 默认 32）。
- 默认字体 Montserrat 14 没有中文字形；主题按下会压暗约 35% 并放大（`LV_THEME_DEFAULT_GROW 1`、`TRANSITION_TIME 80`），属正常现象。
- 默认主题在 `Display::create` 内自动装上（`lv_display.c:132-139`），不用自己初始化主题。

### 台阶 4（可选）：样式与字体

- 主题、圆角、渐变；中文字体 `lv_font_*`（flash 大头，按需裁剪）。
- **验收**：界面观感可接受，刷新 ≥ 20 fps。

**移植资料**：这五篇 how-to-guides 在 `lvgl_rust`（Rust 绑定 crate）仓库的 [documentation/how-to-guides](https://github.com/AlixANNERAUD/lvgl_rust/tree/main/documentation/how-to-guides)：`write-a-display-driver.md`、`write-an-input-driver.md`、`configure-lvgl.md`、`build-for-embedded-targets.md`、`reduce-the-footprint.md`。注意：这是 Rust 绑定的使用文档，**不是** LVGL 官方手册（官方手册在 `lvgl/lvgl` 仓库的 `docs/src/`）；crates.io 发布包不含 `documentation/`，本机 registry 里也没有这几篇。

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
- 固件发布、README 补全、`bash scripts/check.sh` 保持绿。

---

## 决策记录（待定，别提前拍死）


| 问题                         | 现状                                                              | 何时必须定         |
| ------------------------------ | ------------------------------------------------------------------- | -------------------- |
| 列偏移用 0 还是 34           | **34**（实测）                                                    | 已定（M2）         |
| 是否引入 `embedded-graphics` | **已定：M4 引入**（只当 `DrawTarget` 适配层）                     | 已定（2026-12-09） |
| 触摸读法                     | **已定：照官方 `write` + `read` 两事务**（`write_read` 留作优化） | 已定（2026-12-10） |
| 手写 UI 还是 LVGL            | **已定：LVGL 9.6（`lvgl-rust`）**                                 | 已定（2026-12-10） |
| 屏上读数条（台阶 4）         | **已定：跳过**，交给 LVGL 的 `label`                              | 已定（2026-12-10） |
| 是否上 DMA                   | 未用                                                              | M9                 |
| 旋转支持                     | **已定：`0x28`，横屏 320×172**                                   | 已定（2026-12-08） |
| `alloc` / PSRAM              | **LVGL 默认都不需要**（draw buffer 13.7 KB 走 SRAM）              | M7 / M8 按需       |

## 本阶段不做

中文渲染、动画引擎、Wi-Fi/BLE、音频、多任务调度 —— 与“先把屏和触摸做扎实”无关，一律推迟。

## 参考资料

- esp-hal 文档：[https://docs.espressif.com/projects/rust/esp-hal/1.2.2/index.html](https://docs.espressif.com/projects/rust/esp-hal/1.2.2/index.html)
- JD9853 数据手册（本地）：`docs/JD_9853_DS_Preliminary_V0_00_20230424_161c1b3786.pdf`（CASET/PASET/RAMWR 在 P121–P125，MADCTL 在 P64）
- ESP32-S3 数据手册 / 技术参考手册（本地 `docs/`）
- 官方 C demo：已从仓库删除；需要对照 C 实现时，从 [https://docs.waveshare.net/ESP32-S3-Touch-LCD-1.47/Resources-And-Documents/](https://docs.waveshare.net/ESP32-S3-Touch-LCD-1.47/Resources-And-Documents/) 重新下载 Demo zip
