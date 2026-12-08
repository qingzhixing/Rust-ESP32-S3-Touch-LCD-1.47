# 学习记录

给自己看的：每完成一个阶段追加一条，只记「做了什么 / 学到什么 / 卡在哪 / 下次从哪继续」。API 细节不抄，见 [PROJECT-NOTES.md](PROJECT-NOTES.md)。

## 2026-12-06 · 搭环境 + 点亮背光
- 做了什么：espup 装 Xtensa 工具链；esp-generate 生成工程（esp32s3 + 8MB octal PSRAM）；GPIO46 拉高点亮背光。
- 学到：GPIO46 是 8050 低边开关的栅极，高电平 = 开；它同时是 bootstrap 脚，但做普通输出没问题。
- 卡住：链接器报 `xtensa-esp32s3-elf-gcc` not found —— cargo 的 PATH 里没有 espup 的 bin；`cargo run` 前要 export PATH 和 LIBCLANG_PATH。

## 2026-12-07 · 封装 Backlight
- 做了什么：GPIO 包成 Backlight，提供 on/off/toggle/set/is_enabled。
- 学到：极性收进一个常量 `BACKLIGHT_ACTIVE_HIGH`，驱动电平和回读都从它推出来，两处就不会说反。
- 踩坑：第一版 `is_on()` 直接读 `is_set_high()`，把「高电平」当「开着」，改极性后回读会说反。
- 待补：常量上方写一句来源（8050 低边开关，GPIO46 高电平导通）。

## 2026-12-07 · 里程碑 ② 准备：JD9853
- 计划：T1 建 display 模块 + 构造 SPI/GPIO → T2 reset + 0x11/0x29 → T3 填纯色。
- 新概念：`Spi<'d, Blocking>`、`Spi::new` 返回 `Result`、DC 必须在命令和参数之间翻转（所以不用 `SpiDevice`）、COLMOD 该写 0x05 还是 0x55 需要实测。
- 待验证：344 字节行缓冲循环 320 次，能否正好刷满 172×320。

## 2026-12-08 · T1：JD9853 总线骨架
- 做了什么：建 display 模块，Jd9853 持有 SPI2 + CS/DC/RST；main 里组装并打印 JD9853 bus ready。
- 学到：SPI2 是控制器、IO38/39 是板级接线，靠 with_sck/with_mosi 在代码里连；esp_hal::Config 只管启动配置（主频），与引脚无关；Blocking 在 crate 根。
- 卡住：字段未读 → clippy -D warnings 报 dead_code；用 #[expect(dead_code, reason=...)] 暂压，T2 读到字段时会强制删掉。
- 下一步：T2 写 reset() + write_cmd()，发 0x11 / 0x3A / 0x29。
## 2026-12-08 · T2：初始化序列跑通（屏点亮）
- 做了什么：`reset()`（RST 低 10ms → 高 10ms）、`write_cmd` / `write_data` / `write_cmd_data`、`init()`（0x11 → 120ms → 0x3A=0x55 → 0x29）；上板后屏幕点亮。
- 学到：CS 是「呼叫谁」、DC 是「命令还是数据」、SCL 是「何时采样」；一条命令的全部参数要留在同一个 CS 窗口内（手册只保证「数据与下一条命令之间」可以拉高）。
- 学到：手册给的是最小值（TRESETL ≥ 10us、复位释放后 ≥ 10ms、SLPOUT 后 120ms），demo 写的 10ms 是保守放大，不是魔法值。
- 踩坑：`write_cmd_data` 最初写成 `write_cmd` + `write_data` 串联，会在命令和参数之间抬 CS；虽然多半能跑，但依赖了手册没承诺的行为。
- 卡住：`write_data` 暂时没人调用 → dead_code；用 `#[expect(dead_code, reason=...)]` 标注，T3 用上后要删掉属性（否则 `unfulfilled_lint_expectation`）。
- 下一步：T3 用 0x2A/0x2B 设窗口、0x2C 连续发 172×320×2 字节纯色；注意官方 demo 最后调了 `invert_color(true)`（0x21），若发白色却显示黑，先查反色。

## 2026-12-08 · T3：set_window + fill（整屏四色）
- 做了什么：`set_window`（`0x2A` CASET / `0x2B` PASET，大端 4 字节）、`fill`（一次 `0x2C` + 320 次写 344 B 行缓冲）；main 里白/红/绿/蓝各停 1 秒。
- 学到：34 这个偏移不是面板自动做的 —— 实测用 0 会整体错位，必须 `+34`；把偏移收进 `set_window` 内部，调用方只传逻辑坐标 0..171，偏移就只有一处算了。
- 学到：`chunks_exact_mut(2)` 把 344 B 切成 172 个 2 字节可变窗口；`copy_from_slice` 要求两边等长，所以必须用 `_exact_` 版本（`chunks_mut` 的短尾块会 panic）。
- 踩坑：main 的循环里颜色名写反了 —— `0xF800` 是红、`0x001F` 是蓝，串口说 blue 屏幕却是红；日志和实际必须是同一份真相。
- 结论：本板不需要 `0x21` INVON，白色正常。
- 下一步：M3 —— `fill_rows`（一次 20 行）+ `draw_rect` + 颜色常量。

## 2026-12-08 · T3 补记：红蓝互换的根因（BGR 位）
- 现象：`0xF800` 显示成蓝色，`0x001F` 显示成红色，绿色正常。
- 排查：先怀疑字节序 —— 但若字节序反了，绿 `0x07E0` 会变成 `0xE007`（洋红），绿却是绿的，排除；再查 `0x3A`（COLMOD），16bpp 写 `0x55` 两个字段都对。
- 根因：MADCTL（`0x36`）的 B3 位是**滤色片顺序**（0 = RGB 面板，1 = BGR 面板），本板是 BGR，复位默认 0，所以红蓝互换。改成 `0x36 = 0x08` 后颜色正确。
- 教训：照抄 demo 时只抄了"发 `0x36`"，没抄"参数从哪来" —— 官方 C 驱动里的 `madctl_val` 是由 `rgb_ele_order` 推出来的，我把那层推导跳过了。**抄数值要抄推导，否则换块屏就错。**
- 顺带：旋转取值也要带 `0x08` 基址（0°/90°/180°/270° = `0x08` / `0x68` / `0xC8` / `0xA8`），已记进 ROADMAP M6。

## 2026-12-08 · M3：绘图原语与验收画面

- 做了什么：`Rgb565` 新类型 + 颜色常量；`fill_rect`（唯一绘制原语，固定 344 B 栈缓冲按宽度切片，整块只发一次 `0x2C`）；`fill` / `fill_rows` / `draw_rect` 由它派生；验收画面（内缩边框 + 三色条 + 2px 棋盘格 + 对角点 + 青色原点标记）；三组成本实验。
- 学到：
  - **定长缓冲 + 切片**是 no_std 里唯一的写法（`[0u8; w as usize * 2]` 编译不过，Rust 没有 VLA）；`chunks_exact_mut(2)` 填一次，循环里反复发同一段，栈占用固定 344 B。
  - **幂等重复比条件分支便宜**：`draw_rect` 四条边画满、四个角各写两遍，就省掉了 `h - 2` 的退化和越界判断。
  - 实测成本模型 `≈ 20–30 µs × 事务数 + 字节数 / 10 MB/s`：逐像素画点要 3.4 秒，20 行色块只要 1.5 ms。
  - 屏的方向是**转置**的、而且最外圈被圆角吃掉 —— 验收判据必须内缩，方向要靠 MADCTL 而不是靠“怎么拿板子”。
- 卡住：一开始以为“哪面朝上是确定的”，把转置当成画错了；四角红标被圆角吃掉，又误判成边界算错。教训是**验收图要留内缩，并且要先能判断坐标系方向**。
- 下一步：M6 之前先把方向定下来（`set_madctl` 扫描，看哪个值让青色标记落在左上）。
