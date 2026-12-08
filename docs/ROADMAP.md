# 路线图：从点屏走到 LVGL

> 给未来的自己 + 下一个接手的 AI。这份文档只回答三件事：**现在到哪了、下一步做什么、怎么算做完**。
> 上游文档：[PROJECT-NOTES.md](PROJECT-NOTES.md)（状态/命令/踩坑）、[HARDWARE-NOTES.md](HARDWARE-NOTES.md)（JD9853 与 AXS5106L 参数）、[LEARNING-LOG.md](LEARNING-LOG.md)（学习记录）。

最后更新：2026-12-08

---

## 0. 进度快照


| 里程碑 | 内容                               | 状态                         |
| -------- | ------------------------------------ | ------------------------------ |
| M0     | 工具链、Hello world、flash/monitor | 已完成                       |
| M1     | JD9853 复位与初始化（T2）          | 已完成，真板点亮（随机噪点） |
| M2     | 显示基础：set_window + fill（T3）  | 已完成，整屏四色上板         |
| M3     | 绘图原语：矩形、分块填充、颜色     | 已完成，验收画面上板（80 ms）|
| M4     | 文字渲染：字模、draw_char/draw_str | **下一步**                   |
| M5     | 触摸：I2C + AXS5106L 读点          | 未开始                       |
| M6     | 交互整合：旋转、按钮、坐标映射     | 未开始                       |
| M7     | 图形库 / LVGL 选型与接入           | 未开始                       |
| M8     | SD 卡与图片显示                    | 未开始                       |
| M9     | 性能与收尾：DMA、双缓冲、发布      | 未开始                       |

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
- `fill`：`set_window(整屏)` → `0x2C`（RAMWR，**整帧只发一次**）→ 循环 320 次，每次写一行 `[u8; 172*2]`（344 B，栈上即可）。整帧 110,080 B 不能放栈。
- `main` 里验证顺序：白 `0xFFFF` → 红 `0xF800` → 绿 `0x07E0` → 蓝 `0x001F`，各停 1 秒。这一步同时验字节序、反色、窗口偏移三件事。

**验收标准**

1. 四种颜色都正确（红不会变蓝、白不会变黑）。
2. 整屏无残留条、无错位。
3. 三道门禁全绿。

**坑**

- 高字节先发：用 `to_be_bytes()`，别手写 `as u8` 取低字节。
- 行循环里重发 `0x2C` 会让指针复位到窗口起点，画面变重复。
- 列偏移实测为 **34**（2026-12-08 真板）：面板内部**不**做映射，`set_window` 里对 x 加 34；用 0 会整体错位。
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

## M4 · 文字渲染

**目标**：屏幕上能打印字符串和数字。

**交付**：位图字模表（先用 8×16 或 5×7 英文/数字）+ `draw_char` / `draw_str`。

**验收**：打印 `Hello Rust`，再打印一个每秒 +1 的计数器。

**坑**：字模放 `const`/`static`（走 flash，别塞栈）；中文渲染不在本阶段（要另找字模或字体引擎）；注意字符串换行与裁剪。

---

## M5 · 触摸

**目标**：读出手指坐标并在串口打印。

**参数**（详见 HARDWARE-NOTES）

- I2C0：`SDA = GPIO42`、`SCL = GPIO41`；从机地址 **0x63**。
- 读法：写寄存器 `0x01` 一字节 → 读 **14 字节**；`points = data[1] & 0x0F`（最多 2 点）；第 i 点 6 字节：`y = ((data[4+6i] & 0x0F) << 8) | data[5+6i]`，`x = ((data[2+6i] & 0x0F) << 8) | data[3+6i]`。
- 复位 `RST = GPIO48`，中断 `INT = GPIO47`（第一版建议**轮询**，中断留到 M6）。

**验收**：手指移动时坐标连续变化；四角点一遍，确认方向与映射。

**坑**：轴方向可能与屏幕不一致（先打印原始值再定映射）；demo 把坐标钳到 `H_RES-2-1` / `V_RES-2-1` 是防越界，别照抄成逻辑错误；I2C 上拉在板上，不用外接。

---

## M6 · 交互整合

**目标**：屏幕 + 触摸联动，做一个能按的按钮。

**交付**：旋转支持（`0x36` MADCTL，**以 BGR 基址 `0x08` 为底**：0° `0x08`、90° `0x68`、180° `0xC8`、270° `0xA8`）+ 按钮命中测试 + 按下反色反馈。

**验收**：两个按钮，点哪个串口打印哪个。

**坑**：改旋转后，列偏移 34 的方向、`set_window` 的宽高、触摸的 swap/mirror 三处必须一起改，否则只剩半边屏或点不准。

**注意**：`0x08` 是 BGR 位（本板滤色片为 BGR，实测必须置 1）；四个旋转值都是在它之上加位，改旋转时丢了 BGR 就会红蓝互换。

---

## M7 · 图形库 / LVGL 选型

**先评估，别急着写**。三条路：


| 路线                | 优点                                            | 代价                                             |
| --------------------- | ------------------------------------------------- | -------------------------------------------------- |
| `embedded-graphics` | 纯 Rust、no_std、生态好，实现 `DrawTarget` 即可 | 无内置控件，UI 要自己搭                          |
| 手写 UI 层          | 完全可控，学习价值高                            | 控件、动画、布局全自己写                         |
| LVGL（C 库）        | 控件齐全，官方 demo 就是这套                    | 要 `alloc` + PSRAM + C 绑定/移植层，复杂度跳一档 |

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


| 问题                         | 现状     | 何时必须定 |
| ------------------------------ | ---------- | ------------ |
| 列偏移用 0 还是 34           | **34**（实测） | 已定（M2） |
| 是否引入 `embedded-graphics` | 倾向引入 | M7 之前    |
| 手写 UI 还是 LVGL            | 未定     | M7         |
| 是否上 DMA                   | 未用     | M9         |
| 旋转支持                     | 未做     | M6         |
| `alloc` / PSRAM              | 未启用   | M7 或 M8   |

## 本阶段不做

中文渲染、动画引擎、Wi-Fi/BLE、音频、多任务调度 —— 与“先把屏和触摸做扎实”无关，一律推迟。

## 参考资料

- esp-hal 文档：[https://docs.espressif.com/projects/rust/esp-hal/1.2.2/index.html](https://docs.espressif.com/projects/rust/esp-hal/1.2.2/index.html)
- JD9853 数据手册（本地）：`docs/JD_9853_DS_Preliminary_V0_00_20230424_161c1b3786.pdf`（CASET/PASET/RAMWR 在 P121–P125，MADCTL 在 P64）
- ESP32-S3 数据手册 / 技术参考手册（本地 `docs/`）
- 官方 C demo：已从仓库删除；需要对照 C 实现时，从 [https://docs.waveshare.net/ESP32-S3-Touch-LCD-1.47/Resources-And-Documents/](https://docs.waveshare.net/ESP32-S3-Touch-LCD-1.47/Resources-And-Documents/) 重新下载 Demo zip
