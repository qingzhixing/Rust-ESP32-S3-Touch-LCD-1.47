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