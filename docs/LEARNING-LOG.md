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

## 2026-12-08 · 把屏切成横屏 320×172
- 做了什么：扫 8 个 MADCTL 值 → 确认 `0x88` 竖屏正立；横屏逐步逼近：`0xE8` 整幅转了 180° → `0x68` 上下反 → `0x28` 正立定稿。`WIDTH`/`HEIGHT` 换成 320×172，偏移从 x 挪到 y（`Y_OFFSET`），`fill` 复测 19 ms。
- 学到：
  - **MADCTL 改的是“写进来的数据放哪”，不是“屏幕怎么扫”**：不重画，八个值看起来完全一样 —— 第一次扫描白跑就是漏了这一步。
  - 一个朝向要三样东西同时对：MV 决定横竖（320 能不能变成长边），MX/MY 决定镜像；带 MV 时轴被交换，所以 MX 管上下、MY 管左右。每次只改一位、上板认青色块，比背旋转表快：`0xE8` → `0x68` → `0x28` 三步收敛。
  - 栽在这里：把 `0x08 | 0x20 | 0x80` 当成 `0x28` 写进常量，实际是 `0xA8`（`0x80` 是 MY），板子和文档各说一套，白烧两次板。**常量一律写最终十六进制值，别用位或表达式“解释位”**。
  - 判朝向要认**唯一定位物**（这次是青色块＝逻辑原点），不要靠“看着差不多正”。少一个角标就会多烧两次板。
  - 偏移 34 的来源是 `(240 − 172) / 2`，两侧对称，所以翻方向时数值不变 —— 但**挂在哪根轴会变**（竖屏挂 x，横屏挂 y）。
- 卡住：以为“改了寄存器画面就会转”，盯着屏等了 24 秒没反应，其实是 GRAM 里的像素不会自己搬家。
- 下一步：横屏定稿后进 M4 文字渲染。

## 2026-12-09 · M4：embedded-graphics 适配层 + 文字上板

- 做了什么：`Cargo.toml` 加 `embedded-graphics = "0.8"`；新文件 `src/display/embedded_graphics.rs`，给 `Jd9853` 实现 `PixelColor for Rgb565`、`OriginDimensions`、`DrawTarget`（`draw_iter` 必需，覆盖 `fill_solid` / `fill_contiguous` 提性能）；main 换成 5 步自测（描边圆 / 实心矩形 / 负坐标裁剪 / 1 px 黑白细条 / 文字含右边界裁剪），每步 `Instant` 计时。
- 实测：圆 9 ms、实心矩形 1 ms、裁剪矩形 0 ms、128 px 单像素条纹 6 ms、15 个字符 16 ms（≈1.07 ms/字）。
- 学到：
  - **相对下标 vs 绝对坐标**：`fill_contiguous` 的颜色流按 area 排列，下标从 area 左上角算，而 `fill_span` 收的是屏幕坐标，必须加 `x_offset`。漏了不报错，只是所有文字叠到 x=0。
  - **闭区间要三处对齐**：注释写 `[start, end]`、宽度算 `end - start + 1`，判断却写 `end > start`，1 px 宽的段就全丢了——字里的竖笔变细甚至消失，屏幕不报错也不 panic。
  - **行内游程**（`prev` + `run_start`）比"前瞻下一个颜色"少一次 carry，但最后一段不会自己结束，必须在行尾补一次 flush；收尾用实际读到的 `last_x` 而不是 `w - 1`。
  - **e-g 的文字路径由样式决定**：设了 `background_color` 走 `Both` → 我们的 `fill_contiguous`；只设 `text_color` 走 `Foreground` → `parent.draw_iter` 逐像素（每像素 3 个 CS 窗口）。
  - 成本：文字约 1 ms/字（6×10、约 15 条单像素段/字），UI 标签够用，整屏刷字不可行。
- 卡住：`draw_iter` 里"界内就 continue"写反，圆画不出来还以为是数据问题；`fill_contiguous` 被 clippy 的 `collapsible_if` 卡过一次门禁。
- 下一步：M5 触摸（I2C0，0x63，读 14 字节）。

## 2026-12-10 · M5：AXS5106L 触摸读点

- 做了什么：I2C0 100 kHz 接 `0x63`；台阶 1 复位脉冲（RST 低 10 ms、高 80 ms）后读 `0x08` 得 chip id `0x51`；台阶 2 先写寄存器地址（带 STOP）再连读 14 字节，只看 `data[1] & 0x0F` 判有没有按；台阶 3 从报文里拆 12 位 x/y，映射上屏画十字；最后把驱动 `fill_rect` 的越界处理改成裁剪。
- 学到：
  - **“空闲”不等于全零**：抬手后点数位归零，但坐标字节保留上一次的值。判按下只能看点数位，否则旧坐标会被当成一直按着。
  - 12 位坐标是**高字节低 4 位 + 低字节**：`x = ((b2 & 0x0F) << 8) | b3`；掩码漏了就会串字段。
  - 本面板只上报 **1 点**（第 2 个点槽恒 `FF`），协议虽有 2 槽但写侧没有开关——别为多指改代码。
  - 原生坐标是竖屏口径，横屏（MV 位）下就是 `sx = raw_y`、`sy = raw_x`，两轴都不取反；中心点读数一次就把映射定死了，四角偏差是手指内缩。
  - **越界该在驱动裁，不在应用 clamp**：`debug_assert` 在 release 被编译掉，越界写进 GRAM 不可见区会花屏；裁剪是唯一安全网，代价是贴边图形被切。
- 卡住：一开始把“点数”和“坐标”混着看，看到抬手后还有坐标就以为驱动读错了。另外公开方法漏了 `///` 和 `# Errors`，门禁直接红在 `deny(missing_docs)` 与 `missing_errors_doc`——库代码里文档就是编译的一部分。
- 下一步：台阶 4（屏上读数条）已决定跳过，转 M7 的 LVGL 接入；先做“能不能编译过”的可行性验证。

## 2026-12-14 · M7 台阶 0–1：LVGL 接进来，屏先变纯色

- 做了什么：`Cargo.toml` 加 `lvgl-rust 0.3`（LVGL 9.6）+ `color_depth_16`；拷 `lv_conf.h` 到 `lvgl_conf/`，用 `.cargo/config.toml` 的 `[env]` 喂齐 `CC_`/`CFLAGS_`/`DEP_LV_CONFIG_PATH`/`TMP`；台阶 1 给 `Jd9853` 加 `draw_bitmap` 与 `draw_bytes`，`Screen` 实现 `Flush`，`Display::create(320, 172, DrawBuffers::single(&DRAW_BUF), RenderMode::Partial)`，上板整屏 `0xFF00FF`。
- 学到：
  - **`lv_init` 不是直接调的**：`lvgl-rust` 把初始化包成 `init(&mut guard) -> Session`，`guard` 必须是 `unsafe impl LvglAccess` 的独占令牌（单核 ZST 就够）；`main -> !` 里用 `match ... { Ok(x) => x, Err(_) => panic!() }`，`?` 用不了。
  - **C 依赖的构建门槛是一条链**：`cc` 要目标编译器、`bindgen` 要 libclang 加目标 libc 头、LVGL 要 `lv_conf.h`；缺一个的报错都在 build script 里，看着像“编译器坏了”。
  - **`FlushRequest::area()` 是闭区间**，宽高得 `x2 - x1 + 1`；`stride` 是内存里下一行的距离，不等于 `w * 2`，两者别混。
  - **字节序**：LVGL 内存里 RGB565 是小端 `[低,高]`，面板要 `[高,低]` —— 不交换就是斜条纹，交换错就是红蓝反。
  - **构建缓存靠“指纹跑完一次”**：冷编译 LVGL 要 2–3 分钟（484 个 `.c`），被打断就从头再来；跑完一次之后 `check`/`clippy`/`build` 全是秒级（PROJECT-NOTES §6 第 14 条）。
- 卡住：`lvgl_rust::base::LvglAccess` 报 module private（正确路径是 crate 根 `lvgl_rust::LvglAccess`）；`#[panic_handler] function required`（bin 里缺 `use esp_backtrace as _;`）；`draw_bitmap` 的 `chunks_exact(w)` 只产完整行、源数据不足时窗口已按 h 行开，会留 GRAM 旧内容 —— 必须先用 `colors.len() / w` 裁 h 再 `set_window`。
- 下一步：台阶 2 触摸 indev（`Read::read` + `IndevCell` + `Indev::create`），把 `map_to_screen` 接进 LVGL 的指针输入。

## 2026-12-15 · M7 台阶 2–3：触摸接入与按钮点击计数

- 做了什么：触摸作为 LVGL 指针输入接入（`Indev::create` + `TouchReader` + `TOUCH_CELL`）；建 `Label` + `Button`，label `center()`，button `align(Align::TOP_LEFT, 16, 16)` + `on_with(EventCode::CLICKED, ...)` 点一下加一，上板验收通过。
- 学到：
  - `Handle::get(&lvgl)` 返回共享视图 `&W`，`get_mut(&mut lvgl)` 返回独占句柄 `ObjMut<'_, W>`；`on_with` 只挂在共享视图上，`ObjMut` 上要 `button.view().on_with(...)`。
  - `screen_active_mut()` 是 LVGL 活动屏幕对象（控件树根），和把 LCD 交给 LVGL 的硬件 `Screen` 不是一回事，变量名分开成 `root` / `hw_screen`。
  - 默认主题自带浅灰白屏底（`LIGHT_COLOR_SCR`）和灰色圆角按钮；没设颜色也会变白，不是自己代码的问题。
  - 创建控件那段包进 `{ }`，出块归还 `&mut Lvgl`，后面才能 `get_mut`。
- 卡住：`on_with` 调在 `ObjMut` 上编译报 method not found；两个 `screen` 变量重名混淆。
- 下一步：M7 台阶 4（可选）样式与字体，或进 M8 SD 卡与图片。
