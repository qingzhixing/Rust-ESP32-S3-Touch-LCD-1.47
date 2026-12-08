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