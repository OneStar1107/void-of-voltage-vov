<div align="center">

# Void Of Voltage

**任务栏上直接看见每一台外设的电量。只读、免管理员、无服务、零遥测。**

[演示](#演示) · [核心能力](#核心能力) · [项目特色](#项目特色) · [项目细节](#项目细节) · [快速开始](#快速开始) · [从源码构建](#从源码构建) · [文档](#文档地图) · [隐私与安全](#隐私与安全) · [许可](#许可) · [English](README.en.md)

![release](https://img.shields.io/github/v/release/Ysto1oarX/VOV?label=release&color=FF002C)
![platform](https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-2563EB)
![stack](https://img.shields.io/badge/Tauri%202-Rust-4F46E5)
![license](https://img.shields.io/badge/license-GPL--3.0--only-007EC6)
![readonly](https://img.shields.io/badge/read--only-no%20device%20writes-37D67A)
![telemetry](https://img.shields.io/badge/telemetry-zero-37D67A)

<img src="assets/readme/hero.png" width="100%" alt="VOV 三套皮肤：VOID、AURORA、PORCELAIN 的我的设备页">

<sub>VOID / AURORA / PORCELAIN：同一份设备事实，三套结构，不是三套换色。150%，真实窗口。</sub>

</div>

---

## 这是什么

Void Of Voltage（VOV）把鼠标、键盘、耳机、手柄的电量放到你已经在看的地方：任务栏、通知区、桌面小组件，还有一个点开即用的面板。

它只发查询报文，不写灯效、DPI、回报率或宏；不装服务、不装驱动、不要管理员；没有遥测。联网只发生在可关闭的版本检查和手动「检查更新」。

| 表面 | 你看到什么 | 三套皮肤怎么不同 |
| --- | --- | --- |
| **任务栏电量区** | 最多 4 台可见设备的真实电量，四种形态；默认停靠左侧，也可切到右侧（右侧固定右对齐），只展示、不抢焦点 | 槽位、字形、品牌标、分隔线、环与刻度全部按皮肤原生重画 |
| **通知区托盘** | 一个应用图标；可逐台开启的设备图标，tooltip 是「名字 · 电量 · 状态」 | 设备图标三套外框：无框 / 细环 / 双线方框 |
| **面板** | 搜索、置顶、拖拽重排；改名、隐藏与逐台表面开关都在设置里 | 单列仪表 / 两列卡片 / 纸面收据 |
| **桌面小组件** | 六种形态、三种尺寸、四种落点、四种内置角色，也可换自己的图 | 同一形态在三套皮肤里有三套材质与排印 |

四条约束贯穿全部界面：**读不到电量显示 —，永远不是 0%**；**只发查询，不写设备**；**静止零帧**；**不抢焦点，不进 Alt+Tab**。

## 演示

<img src="assets/readme/demo.gif" width="100%" alt="三套皮肤：我的设备、外观（任务栏形态）、小组件">

<sub>三套皮肤 × 我的设备 / 外观 / 小组件，全部来自 0.9.6 真实窗口，没有合成界面。</sub>

## 核心能力

| 能力 | 做到什么 |
| --- | --- |
| **四种任务栏形态** | 图标 + 数字、胶囊条、数字环、刻度表盘；每套皮肤一套尺寸与画法，按可用宽度自动减台，不裁切 |
| **避让与全屏让路** | 按真实任务栏按钮组定位，空间不足按 4 → 3 → 2 → 1 减画；全屏、自动隐藏、第三方 dock 各有明确落点 |
| **三套托盘设备图标** | 品牌标记当进度条、三档电量色、充电闪电；默认不注册，在设置 01 页逐台打开 |
| **三套面板结构** | 单列仪表 / 两列卡片 / 纸面收据；同一套搜索、置顶、拖拽与键盘重排 |
| **六种小组件形态** | 多设备、环形刻度、柔角方块、横向胶囊、经典电池、轻盈数字；S / M / L 三尺寸，四种落点 |
| **真实只读读取** | ASUS Omni、ASUS 蓝牙厂商 GATT、西伯利亚 T7 / T7 GT、罗技 HID++ 2.0、Windows 蓝牙电池、标准 HID Battery Strength、Compx 17 字节、EVision power_info、Airoha RACE、MCHOSE/XIBERIA 耳机 55 65/55 AA 帧、Flydigi V1 0xEC 遥测、Sinowealth 65 字节特征，Dareu Jm 17 字节、TickType EVO，以及「AI 适配助手」导入的只读适配规则 |
| **状态与供电分开** | 正常 / 偏低 / 充电中 / 满电 / 已休眠 / 正在连接 / 读不到，通道不可达时显示未连接；供电另有六种状态 |
| **统一采样与一致性** | 每轮区分真实结论、心跳、无应答与跳过；厂商电量与系统缓存相差不超过 1 个百分点才采信，冲突时保留上次实测电量 |
| **设置 8 页** | 我的设备 / 外观 / 小组件 / 提醒 / 读取 / 通用 / 统计 / 关于；改动即写，没有保存按钮 |
| **中英双语与可访问性** | 同一套 i18n；Esc 关窗、焦点回卷、减少动效双通道、aria / title 水合；任务栏带与托盘图标跟随 Windows 明暗 |

实现分层、启动与性能数据见 [ARCHITECTURE.md](ARCHITECTURE.md)，逐项证据与验收见 [VERIFICATION.md](VERIFICATION.md)。

## 项目特色

<img src="assets/readme/panels.png" width="100%" alt="VOID、AURORA、PORCELAIN 三套面板">

<sub>同一批设备、同一时刻、同样的 150% 缩放。三套面板的宽高、分组、数字字体与分隔方式都不同。</sub>

- **VOID · 深色工作台**：设置左侧 01–08 索引栏加右侧实时预览；面板是单列仪表列表，等宽数字、2px 红色标线，置顶行左侧亮白线，悬停出现红色游标。
- **AURORA · 浅色玻璃**：浅色卡片与细环；面板是两列白卡、轻投影、蓝色星标置顶；小组件与任务栏预览保留玻璃质感，蓝色只出现在环、星标与充电位。
- **PORCELAIN · 纸白收据**：设置像目录页；面板是纸白小票，衬线数字、点线分隔、撕裂边，底部给出合计与平均值。

> 三套皮肤共享同一份设备事实与表面规则。**设置窗口**换肤只换文档：同一窗口、同一尺寸、原位替换，保留当前分区；面板、小组件与托盘菜单各自按当前皮肤重绘。

<details>
<summary><b>任务栏电量区：三套皮肤 × 四种形态</b></summary>

<img src="assets/readme/band-forms.png" width="100%" alt="三套皮肤 × 四种任务栏形态的原生带区实拍：图标+数字、胶囊条、数字环、刻度表盘">

<sub>真实任务栏的 1:1 截取，同一时刻、同一批设备；每行从上到下：图标 + 数字、胶囊条、数字环、刻度表盘。</sub>

任务栏带由 `vov-band` 原生 GDI+ 绘制，挂在由任务栏拥有的透明分层窗口上，不常驻 WebView2。盒高 32 DIP，芯片 26–30 DIP；默认停靠左侧，可在托盘菜单切到右侧，右侧固定右对齐。左右两端都按真实应用按钮组与通知区边界定位，可用宽度不足 88 DIP 时整条收起；最多 4 台（右侧 AURORA 胶囊四枚超宽时实画 3 台）。

芯片只展示，不响应点击，也不弹出面板；悬停时出现原生 GDI 小窗标签「名字 · 电量 · 状态」。深浅模式跟随 Windows 任务栏，设置页的预览固定为深色。

</details>

## 项目细节

<details>
<summary><b>图标 + 数字：类型水印与状态</b></summary>

<img src="assets/readme/chips.png" width="100%" alt="三套皮肤的任务栏芯片：类型轮廓水印、读数、问号、满电勾与品牌标">

<sub>150% 真实任务栏的 1:1 裁切；放大图为 NEAREST 3×。实测状态：ROG 战刃 3 AP 100% 未连接、ROG 夜魔 X 87% 未连接、西伯利亚 T7 GT 100% 满电。</sub>

芯片不是「一个图标加一个百分数」。品牌标在左，数字在中间，数字右端背后压着一枚设备类型轮廓——鼠标、键盘、耳机、手柄各一副外轮廓，17% 墨。它只存在于图标 + 数字形态：VOID 与 PORCELAIN 是 21px，AURORA 是 20px；胶囊、数字环与表盘没有水印。

状态是一等公民：已休眠保留最后一次真实读数，修饰（品牌标、弧、直尺、墨线、闪电、勾）降到 38%，左上角亮起空心环；充满画勾，充电画闪电；未连接与连接超时归入中性暗色并画问号，正在连接显示三点且数字不再高亮。没有可信电量时显示 —，永远不写 0%。水印、空心环、闪电与勾都是不占槽位宽度的定位层，状态变化不会让芯片变宽。

</details>

<details>
<summary><b>通知区托盘</b></summary>

<img src="assets/readme/tray-icons.png" width="72%" alt="三套皮肤的 24px 托盘设备图标">

<img src="assets/readme/brand-marks.png" width="100%" alt="品牌标在深色与浅色任务栏下的墨色与四档电量色">

<sub>真实的 24px 设备图标，由 <code>--dump-icons</code> 从运行中的 VOV 导出；放大为 NEAREST 5×。</sub>

- 应用图标是 24px 的幽灵 + 闪电；tooltip 是「Void Of Voltage · 外设电量」。左键开合面板，右键打开皮肤化菜单。
- **设备图标默认关闭**。在设置 01 页逐台打开「托盘」开关后，Windows 才显示该设备的图标，位置由系统的「其他系统托盘图标」管理。设备图标把品牌标记当进度条，三档电量色：≤20% 红、21–50% 黄、51–100% 绿；充电时在右上角叠加闪电，tooltip 是「名字 · 电量 · 状态」。
- 三套外框：VOID 无框、AURORA 细环、PORCELAIN 双线方框；没有品牌标记的设备用统一的圆角方框 + 横杠。
- 右键菜单是五组动作：立即刷新 / 开机自启 / 任务栏位置（侧边左·右，对齐左·中·右）/ 设置 / 退出 VOV。右侧带只保留右对齐。

</details>

<details>
<summary><b>品牌标</b></summary>

<img src="assets/readme/brand-marks-list.png" width="100%" alt="VOV 品牌标一览：76 个品牌在深色与浅色任务栏下的墨色">

<sub>76 个品牌，深色与浅色任务栏各一套墨色；每个标记都来自产品实际绘制的那份 24×24 路径。</sub>

- 9 个品牌用 Simple Icons 的官方简化标（CC0 图形数据）：ROG、罗技、雷蛇、赛睿、Xbox、PlayStation、微软、森海塞尔、Poly。
- 24 个按用户提供的官方参考图重画成 24×24 单色剪影：任天堂双 Joy-Con、飞智、西伯利亚、樱桃、海盗船、卓威、金士顿、达尔优、雷柏、双飞燕、机械师、达摩鲨、Wooting、HHKB、Realforce、IQUNIX、狼蛛、黑峡谷、HyperX、乌龟海岸、漫步者、iKF、8BitDo、Alienware。
- 其余品牌使用 VOV 自己的单线几何字标补位，由 `tools/make-brand-monograms.mjs` 生成。三者都是各厂商商标，只用于标明设备属于哪个品牌；见 [TRADEMARK.md](TRADEMARK.md)。
- 每个标是一条 24×24 路径，没有背景、渐变与嵌入位图；`assets/brand-svg/` 给出三套导出：`<id>.svg`（`fill="currentColor"`）、`light/`（深墨）、`dark/`（浅墨）。
- 芯片、面板、设置、小组件与托盘共用同一条路径：`app/ui/brand-marks.js` 是唯一来源；`tools/build-band-marks.mjs` 与 `tools/build-tray-marks.mjs` 分别生成带区与托盘位图。

</details>

<details>
<summary><b>面板</b></summary>

- 三套面板都支持 Ctrl+K 搜索、点击行或卡片切换置顶、拖拽重排、Alt+↑/↓ 键盘重排。置顶没有数量上限，最新置顶的排最上面，再点一次取消并回到设备表原位置；顺序写进状态文件。
- 面板是可见设备的总览：不按表面开关筛选，也不显示隐藏设备。改名（最多 32 字符）、隐藏 / 恢复显示、移除设备、逐台开关托盘 / 任务栏 / 小组件，都在**设置 01 我的设备**。
- 点击面板外、Esc、面板自己的关闭按钮；PORCELAIN 的 ⋯ 菜单提供「刷新快照 / 关闭面板」，Esc 先收菜单再关面板。
- 置顶会改变面板顺序，也会影响小组件「只看精选」的筛选和首选设备；任务栏带仍按设备表顺序绘制，两个表面不会互相挪位。

</details>

<details>
<summary><b>桌面小组件</b></summary>

<img src="assets/readme/widget-forms.png" width="100%" alt="VOID 的六种小组件形态真实预览">

<img src="assets/readme/widget-void.png" width="40%" align="right" alt="VOID 多设备小组件窗口">

六种形态：多设备、环形刻度、柔角方块、横向胶囊、经典电池、轻盈数字；三种尺寸 S / M / L（0.8 / 1 / 1.25），最多 4 台。

- 四种落点已接线：卡片窗（自由拖动）/ 任务栏上方居中 / 屏幕右侧 / 右上角悬浮图标。图标模式是固定 80px 窗口、64px 徽章，忽略形态与尺寸并隐藏角色；只有卡片窗可拖。
- 自由拖动按 8px 网格吸附，工作区钳制，越界 8 帧 ease-out 回弹；位置跨重启记住。
- 内置 4 个角色（史莱姆 / 小幽灵 / 电量猫 / 小机器人）：VOID 用像素排字、AURORA 用光带 SVG、PORCELAIN 用墨线稿；也可导入自己的 PNG / GIF / WebP / JPEG（≤4 MiB）。
- 开关：锁定位置、鼠标点穿（点穿时右上角 24px 抓手仍可拖）、充电样式。透明、无边框、不抢焦点、不进 Alt+Tab；静止零帧。

</details>

<details>
<summary><b>设置、向导与通知</b></summary>

| 表面 | 细节 |
| --- | --- |
| **01 我的设备** | 按在线 / 休眠 / 隐藏分组；点击设备名就地改名（≤32 字符）；逐台开关托盘、任务栏、小组件；置顶、隐藏 / 恢复、移除；拖拽或 Alt+↑/↓ 排序 |
| **02 外观** | 四种任务栏形态、显示表面（任务栏 + 托盘 / 只看任务栏 / 只看托盘）、托盘类型角标、三张皮肤卡、连续弧 / 三段弧、已配对主机、每块显示器都显示；实时任务栏预览固定深色 |
| **03 小组件** | 桌面显示开关、六形态真实缩略图、S/M/L、全部 / 只看精选、四种显示方式、四种角色与自定义图、锁定、回到默认位置、点穿、充电样式 |
| **04 提醒** | 低电量提醒（默认开）、阈值 15 / 20 / 30（默认 20）、充满也提醒（默认关）、开始充电时提醒（默认开）、免打扰时段、全屏游戏 / 演示时延后 |
| **05 读取** | 刷新间隔 1 / 5 / 15 / 30 分钟（默认 5）、充电时加快到 1 分钟、休眠设备自动降频、只读模式（锁定）、立即读取一次、读取器列表与错误提示 |
| **06 通用** | 中文 / English、开机自启（默认开）、启动后最小化到托盘、单实例（锁定）、启动时检查更新（默认开）、Ctrl+K 快速搜索、减少动效、恢复默认 |
| **07 统计** | 7 天 / 14 天、按设备查看；电量曲线与阈值线；使用耗电、待机耗电、剩余时间、已记录天数；空白日不补点 |
| **08 关于** | 版本、程序体积、主进程 / 整树内存、空闲 CPU；只读承诺；检查更新与下载安装状态 |
| **适配向导** | 选设备 → 选方式（估算 / 抓包 / AI）→ 验证；估算值标为估算，真实读数之后覆盖 |
| **AI 适配助手** | 设置 01 页打开：选设备 → 生成只读诊断与提示词 → 交给任意 Agent → 粘贴返回的 JSON 规则 → 校验并实测 → 保存；立即刷新后生效。窗口按当前皮肤分为 VOID 深色仪表盘 / AURORA 浅色胶囊 / PORCELAIN 纸面版式三套 |
| **通知** | 低电量与充满按 6 小时去重、跨重启记忆；充电提醒每次充电会话一次。三类开关各自独立；静默时段只静音提示，全屏时的告警排队并在退出后合并补发 |
| **悬停标签** | 原生 GDI 小窗，不在后台常驻浏览器；文案「名字 · 电量 · 状态」，每 500 ms 复核指针是否仍在同一枚芯片上，单次最长显示 30 秒 |
| **窗口** | 设置统一 1120×780，三套皮肤各自布局；换肤原地换文档并保留分区。面板、设置、小组件、菜单用 WebView2；任务栏带与悬停标签是原生窗口 |

</details>

<details>
<summary><b>识别与读取</b></summary>

所有读取路径都在 Rust 侧，协议解析可以无硬件单测；只发查询报文，不写设备设置。

| 路径 | 传输 | 查询与解析 |
| --- | --- | --- |
| **ASUS Omni** | ROG 夜魔 X / 战刃 3 AP 等，2.4G `0xFF00` 键盘、`0xFF01` 鼠标；也支持有线 `0x1C24` / `0x1A70` | 64 字节厂商报告（有线 65 字节）；配对设备 PID `0x1C25` / `0x1A72`、接收器 `0x1ACE`；必须用 `FILE_FLAG_OVERLAPPED` 读 |
| **ASUS 蓝牙厂商 GATT** | 蓝牙私有服务 `FFF0` / 特征 `FFF2`；必须 `OpenAsync` 并用非缓存模式读 | 键盘：`12 01` 与 `AA 55` 交替帧，`byte[5]` / `byte[10]` 电量、`byte[8]` 充电位；鼠标：`12 07` 帧，`byte[4]` 电量、`byte[9]` 充电位（仅 0/1 时算结论）；已知心跳只作在线证据 |
| **西伯利亚 T7** | 36F9:F008，`0xFF00` | `55 65 00`，300 ms 超时，`byte[3]` 电量 |
| **西伯利亚 T7 GT** | 36F9:F009，`0xFF90` | `55 10 01 00`，900 ms 超时，`byte[7]` 电量；链路断开的空包判为在供电；充电投影按底座实测曲线校准，最高显示 ≈99% |
| **罗技 HID++ 2.0** | `0x1000` / `0x1001` / `0x1004`，另有 HID++ 1.0 `0x07` 兜底 | 字节级解析与单测；`0x1001` 电压按 13 点曲线换算并标为估算 |
| **Windows 蓝牙电池** | 标准蓝牙电池属性 `{104EA319-6EE2-4701-BD47-8DDBF425BBE5}` | 只接收有 HID / 音频 profile、活动 HID collection 或名字像外设的设备，手机不进列表 |
| **标准 HID Battery Strength** | 任意声明 Generic Device Controls `0x0006` / `0x0020` 输入字段的 HID collection | 查询 value caps 后读最近一条输入报告，按描述符 logical maximum 换算成百分比；零写入 |
| **Compx 17 字节** | 精确 VID:PID 表（`app/data/compx.json`），含达尔优 A950 Air `260D:1175` / `1174`、VXE/ATK 等 39 条 | 17 字节输出查询 `08 04`，回包 `08/09 04`，电量 byte 6、充电 byte 7（0/1/2），校验和验证 |
| **EVision 键盘** | `320F:5088` / `5055`（ATK/VGN/KZZI），以及按产品名 `IQUNIX` 保护的 IQUNIX MQ80 候选通道 `0xFF60:0x0061` | 32 字节输出 `04 seq 00 1A 06`，只读 power_info；电量 payload byte 7、充电 byte 8 |
| **Airoha RACE** | 怒喵 Infinity .100R2：`0E8D:0704` 接收器 / `0E8D:0881` 有线，`0xFF13:0x0001` | 62 字节输出 `06 06 80 05 5A 02 00 CF 30`；在输入报告里找 `5D` 应答帧与命令 `0x30CF`，`present=0` 丢弃 |
| **适配规则（AI 适配助手）** | `%APPDATA%\VOV\adapters.json` 用户规则 + `app/data/adapters.json` 内置规则（MCHOSE K87、MCHOSE M7 Ultra） | 每条规则一次只读 HID 查询（output / feature / get_feature / get_input / input），回包签名、掩码取电量、可选充电/满电标志与取反，结果必须 0..=100 |
| **耳机 55-65 / 55-AA 帧** | MCHOSE V9 PRO `291D:385D`，MCHOSE V9 Pro 2 `3837:6011` / R9 `3837:6013`，MCHOSE X9 `3837:6045` / V9 Turbo+ `3837:600A`，西伯利亚 K03S `36F9:F016` / `10D6:4801` / `36F9:C001` | 64 字节输出查询 `55 65 01`、`55 AA 01 00 01 00 01 0B 00` 或 `55 10 01`；回包按帧型取电量与状态（2 放电 / 3 充电 / 4 满电 / 26 休眠） |
| **Flydigi V1 手柄** | 飞智黑武士 4 Pro `04B4:2412` 等 `04B4` / `04B5` 下 PID `2410..2415`、厂商 usage page `≥0xFF00` 的 DInput 接口 | 12 字节输出 `05 EC`，回包第 16 字节为 `0xEC`；第 12 字节高半字节为状态、低半字节为 20% 档位 |
| **Sinowealth 65 字节** | Glorious Model O Wireless `258A:2022`、ThundeRobot X7s Pro/Ultra `3973:0210/0211/0214/0215` | 一次 feature 写入 `00 00 02 02 00 83` + 读回；兼容 `03 00 电量 充电` 短格式与 `A1/A2 … 02 00 83` 标记格式 |
| **西伯利亚 K02BS** | `10D6:4801`（产品名 `K02BS`） | 2.4G 下显示品牌、型号与类型，不虚构电量；蓝牙模式走 Windows 蓝牙电池属性 |
| **TickType EVO80 / EVO75** | `36B0:3002` 接收器（`EVO80 2.4G` / `EVO75 2.4G`），`0xFF60:0x0061` 33 字节 | EVO80 先发 `08 00 07`（VIA custom 7），失败再走 PMO 会话 `AA 10 / 30 / 11`；EVO75 只识别为键盘，不虚构电量（蓝牙走系统电池） |
| **AULA HFD / Sonix** | 狼蛛 F87 Pro V2D/MINI 60/NOVA98/F87 Pro V2C（AA10 33B）；F108Pro / KB98 / F98 Pro V3（Sonix `20 01` 33B） | 33 字节输出查询 `00 AA 10 18…` 或 `00 20 01…21`；回包分别取 byte25 / byte3 电量，充电未知 |
| **SKN 青龙 / ATK A9 Plus** | SKN 青龙 362D:D028（Sonix 20 01）；ATK A9 Plus 2.0/3.0、ATK 8K NANO、VXE R1 SE+（373B 0xFF05 V2，0x07 电量/0x0F 充电/0x4A 型号）；SKN Ultra-Link 8K / 京造 JZ M5 / VGN 蜻蜓 3 系列（362D/391D 0xFFC1，B3 06） | 2.4G 接收器或 64 字节厂商查询；读到真实电量与可用充电位 |
| **HyperX 飓风** | Cloud II `03F0:0696/018B`、Cloud III `03F0:05B7/0C9D`、Cloud II Core `03F0:0995/0795`、Cloud Alpha 2 `03F0:08BE`、Pulsefire Haste 2 `03F0:0D97/0F98` | `06 FF BB 02`、`66 89`、`50 02` 单次只读查询；按型号取电量与可用的充电位 |
| **山湾手柄** | ShanWan `2563:0523` 等、`20BC`（须产品名含 ShanWan/山湾）、`25F0:C131` | 仅识别为 gamepad；无公开电量协议，电量显示 — |
| **Dareu Jm 17 字节** | 达尔优 `260D` 的 `1114 / 1117 / 1175 / 1185 / 1193 / 1261`（A950 AIR 电擎版候选 `1185` / `1193`）及产品名含 A950 的 `0xFF02:0x0002` 集合 | 先 `08 03` 确认唤醒，再 `08 04` 读电量（byte 6 电量、byte 7 充电枚举）；不依赖 Compx 08 04 单发 |

**读取节奏。** 常规 1 / 5 / 15 / 30 分钟，默认 5 分钟；充电设备且开启加速时最多 1 分钟一轮；全部休眠或读不到时退避一倍，封顶 1 小时；全屏游戏 / 演示时暂停周期扫描。统一唤醒线程只在有充电、休眠、过渡或 T7 行时运行：充电行活跃时 250 ms，有键鼠活动 500 ms，空闲 2 s；休眠行不轮询，只在本设备有输入、设备通知或系统唤醒时重读；全部休眠时条件变量等待，不产生设备 I/O。

**事件与一致性。** HID 设备到达后 40 ms 防抖，完整读一次并按 0 / 150 / 400 / 900 / 1800 ms 追读五级；T7 过渡另按 0 / 80 / 160 / 320 / 640 / 1200 / 2000 ms 探测。Raw Input 只读取设备句柄与类型来识别「哪台设备在动」，不读取坐标、按键或内容。每轮采样区分真实结论、已知心跳、无应答与本轮跳过；厂商电量与 Windows 缓存相差不超过 1 个百分点才采信，冲突时丢弃本次电量、保留上次实测值，充电位以设备自报为准。

<img src="assets/readme/status.png" width="100%" alt="VOV 状态词汇：正常、电量偏低、充电中、满电、已休眠、正在连接、读不到、未连接，以及六种供电状态">

<sub>设备主状态 7 个（含正在连接）加上「未连接」展示覆盖；供电状态另为 6 值，两条轴不混用。</sub>

**充电与供电。** 设备自报「不在充电」时当次采样就退出充电；没有充电位的设备靠上升证据推断（跨重启：6 小时内上升 ≥1 个百分点、当前 <100%；运行中 30 分钟窗口内至少 3 个样本、首尾跨度 ≥2 分钟且差 ≥2 个百分点），推断出的充电状态还要过两次采样与 60 秒门槛。下降永远不会产生「正在充电」。T7 GT 由链路断开应答直接判为在供电，其余 T7 充电数字只是充电曲线投影（带 ≈）。正在连接是过渡态，只能由新的真实结论结束；未连接保留上次真实电量并标明「N 分钟前读数」。

</details>

<details>
<summary><b>启动与常驻</b></summary>

<img src="assets/readme/startup.png" width="100%" alt="0.9.6 单次启动时间线：进程 18ms、托盘 30ms、任务栏带首帧 74ms、面板页 1049ms、首次全量扫描 4228ms">

<sub>一项有代表性的 0.9.6 发布版单次启动，150%，6 台设备；数字来自 boot.log。</sub>

托盘与任务栏带先起：原生 GDI+ 带区窗口在 43 ms 建出、74 ms 画出首帧；WebView2 面板在之后按需预建并裁剪内存，7 秒后做一次工作集修剪。悬停标签同样是原生 GDI 小窗。Explorer 重启、DPI 变化或换边后，带区会重建并优先使用上一帧缓存。

<img src="assets/readme/about.png" width="80%" alt="VOV 设置 08 关于页：版本、体积、内存、空闲 CPU 与只读承诺">

<sub>关于页的实测数字：主进程内存与整树内存分开报告，CPU 为 1 秒采样折算到逻辑核。</sub>

</details>

## 快速开始

| 下载 | 说明 |
| --- | --- |
| [最新 Release](https://github.com/Ysto1oarX/VOV/releases/latest) | 同时提供 `VOV-<版本>-win64.zip` 免安装包与 `VOV<版本>.exe` NSIS 安装包；免安装包解压后双击 `vov.exe` 即可 |

Windows 10 / 11 x64，需要系统自带的 **WebView2**（Windows 11 自带；Windows 10 一般也已随 Edge 安装）。

1. 解压 zip，或运行安装包后打开 `vov.exe`。
2. 第一次启动自动扫描已连接的外设，任务栏带与托盘随即出现。
3. 左键托盘开合面板，右键托盘打开菜单；菜单里的「设置」或面板齿轮进入设置。
4. 在 01 页逐台决定托盘 / 任务栏 / 小组件，02 页选任务栏形态与皮肤，03 页选小组件形态、尺寸与显示方式。

- 只允许一个实例：再次启动会直接退出，不会出现两套任务栏带。
- 开机自启默认开启，可在托盘菜单或设置 06 页关闭；卸载入口在安装版的「设置 → 应用 → Void Of Voltage」。
- 删除 `%APPDATA%\VOV` 与 `%LOCALAPPDATA%\VOV` 可清除偏好、通知记忆、日志、带区位置与更新暂存；快捷安装包不会自动删除这些数据。
- 程序没有代码签名，其他电脑首次运行可能出现 SmartScreen「未知发布者」，点「仍要运行」即可。

## 从源码构建

~~~powershell
# 工作目录：app/src-tauri
cargo build --release
# 产物：target/release/vov.exe（安装脚本同时打包 target/release/deskband11lib.dll 这一遗留依赖）

# 仓库根目录：生成 NSIS 安装包（输出到 dist/）
powershell -File tools/build-installer.ps1
~~~

- 需要 Rust MSVC 工具链、Visual Studio 2022 C++ 生成工具、Windows 10/11 SDK、Node.js（生成与门禁脚本）与 WebView2 Runtime。
- `cargo test --workspace` 覆盖外壳与 `vov-core`、`vov-hid`、`vov-hidprobe`、`vov-band`；`node tools/linkage-check.mjs` 校验三套皮肤、三套菜单、偏好与 i18n 联动；`node tools/verify-band-matrix.mjs` 校验带区几何。
- `app/data/*.json` 是由 `design/prototypes/core.js` 经 `node tools/extract-data.mjs` 生成的数据合同，不要手改。
- 品牌标与类型标：`node tools/build-band-marks.mjs`、`node tools/build-tray-marks.mjs`、`node tools/build-type-web.mjs`；它们把 `app/ui/brand-marks.js` 与 `tools/type-glyphs.mjs` 同步到原生渲染器和托盘位图。
- 开发者验收钩子：`--boot-trace`、`--settings=<page>`、`--panel=<skin>`、`--widget=<form>`、`--band-side=left|right`、`--band-align=left|center|right`、`--band-form=chip|capsule|ring|dial`、`--dump-icons=<dir>`、`--hover-debug`、`--report`。

## 文档地图

| 文档 | 内容 |
| --- | --- |
| [ARCHITECTURE.md](ARCHITECTURE.md) | 目录、模块边界、窗口闸门、数据流、状态机、启动与性能 |
| [VERIFICATION.md](VERIFICATION.md) | 当前版本的自动检查、实机证据、已知差异与验收方法 |
| [CHANGELOG.md](CHANGELOG.md) | 每个版本里用户能感知的变更，以及发布流程 |
| [SECURITY.md](SECURITY.md) | 漏洞报告、只读边界、联网范围与更新校验 |
| [LICENSE](LICENSE) / [TRADEMARK.md](TRADEMARK.md) | GPL-3.0 代码许可与品牌资产边界 |
| [README.en.md](README.en.md) | 英文使用说明 |

## 隐私与安全

- **只读**：只发查询报文，不写灯效、DPI、回报率、宏或固件；不提供任何设备写入界面。
- **免管理员、无服务、无驱动**：HID 查询在当前用户会话完成；任务栏带是任务栏拥有的原生分层窗口，不需要系统服务。
- **零遥测**：没有统计、没有崩溃上报、没有用户行为上传。Raw Input 只用于判断设备是否有活动以安排唤醒读取，不读取输入内容。
- **联网范围**：启动检查默认开启（可关闭），启动约 6 秒后访问 `github.com/Ysto1oarX/VOV/releases/latest` 的跳转地址，再对推导出的 zip 资产发 HEAD 请求核对大小；失败才回退 GitHub API。只有点击「检查更新」才会下载并安装：调用系统 `curl.exe` / `tar.exe` / `cmd.exe`，校验解包后的 `vov.exe` 存在，然后由更新脚本替换并重启。更新资产没有代码签名，更新流程不做独立哈希或签名校验。
- **本地数据**：`%APPDATA%\VOV\state.json` 保存偏好、设备表、名称、隐藏 / 置顶、历史与日志；`%APPDATA%\VOV\notify-state.json` 保存低电 / 满电去重记忆；`%APPDATA%\VOV\pet` 保存自定义角色图。`%LOCALAPPDATA%\VOV` 存 boot / band / hover / edges / crash / hang 日志、任务栏位置与对齐、更新暂存；WebView2 缓存位于 `%LOCALAPPDATA%\com.vov.desktop\EBWebView`。
- **不做的事**：不截屏、不读聊天内容、不扫描其他目录、不写设备设置。

发现安全问题请发邮件到 hyx110702@163.com，不要在公开 issue 里放凭据或私有源码。细节见 [SECURITY.md](SECURITY.md)。

## 许可

代码按 [GNU General Public License v3.0](LICENSE) 发布，SPDX 标识 `GPL-3.0-only`；分发修改版时须保留许可与版权声明，并以同一许可公开对应源代码。

名称、Logo、wordmark、应用图标与界面截图**不随代码授权**，仍保留所有权利；GPL 不授权商标。二次分发修改版时须移除并替换这些品牌资产，见 [TRADEMARK.md](TRADEMARK.md)。

**名字**：正式名称是 `Void Of Voltage`；仓库、标签、资产文件名与日常描述统一用简称 `VOV`。文档与界面首次出现写 `Void Of Voltage（VOV）`，之后用 VOV——只有法律文件、安装包产品名、窗口标题与托盘 tooltip 保留全名。

第三方依赖各自沿用其原有许可。品牌标来自三类图形数据：Simple Icons（CC0）的公开简化标、按官方参考图重画、以及 VOV 自绘字标；它们都是各厂商商标，只用于标明设备属于哪个品牌。

---

Made by [Ysto1oarX](https://github.com/Ysto1oarX) · [GPL-3.0-only](LICENSE)
