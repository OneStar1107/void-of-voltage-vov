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

</div>

---

## 这是什么

Void Of Voltage（VOV）把你的鼠标、键盘、耳机、手柄电量放到你已经在看的地方：任务栏、通知区、桌面小组件，以及一个点开即用的面板。

它只发只读查询，不写灯效、DPI、回报率或宏；不装服务、不装驱动、不要管理员；没有遥测。联网只发生在可关闭的启动更新检查和手动「检查更新」。

| 表面 | 你会看到什么 |
| --- | --- |
| **任务栏电量区** | 最多 4 台设备的真实电量，四种形态全部支持有线供电 ∞；默认左侧，可切右侧，也可跟随所选显示器；只展示，不抢焦点 |
| **通知区托盘** | Windows「其他系统托盘图标」里只有一个 VOV 应用入口；每台设备可在设置里单独开启托盘图标，提示为「名字 · 电量 · 状态」或「名字 · 有线供电」 |
| **面板** | 搜索、置顶、拖拽重排；改设备名、隐藏、移除、逐台表面开关都在设置 01 页 |
| **桌面小组件** | 六种形态、三种尺寸、卡片窗 / 任务栏 / 屏幕右侧三种显示方式、始终置顶开关、内置角色与自定义图片 |
| **设置与显示** | 8 页设置；显示设置读取真实显示器并以带编号的排列图选择；设置窗口最小化保留任务栏 VOV 图标，关闭后隐藏到托盘 |

四条约束贯穿全部界面：**读不到电量显示 —，永远不是 0%**；**有线供电是电源状态，不伪装成百分比**；**只发查询，不写设备**；**静止零帧，不抢焦点，不进 Alt+Tab**。

## 演示

<img src="assets/readme/demo.gif" width="100%" alt="三套皮肤：我的设备、外观、小组件，以及有线供电示意">

## 核心能力

| 能力 | 做到什么 |
| --- | --- |
| **四种任务栏形态** | 图标 + 数字、胶囊条、数字环、刻度表盘；三套皮肤各一套尺寸与画法，按可用宽度自动减台，不裁切 |
| **有线供电** | 只能有线供电、没有电池的键盘、鼠标、手柄：四种任务栏形态、三套面板、设置页、六种小组件、托盘图标与悬停标签统一显示 ∞、插头微标与冷青满格；深色与浅色任务栏各自适配，统计页不画假曲线 |
| **真实显示器选择** | 读取 Windows 上实际连接的显示器、相对位置、分辨率、缩放、主屏标记与编号；三套皮肤各自绘成可点击的显示器排列图，任务栏带和小组件跟随选择 |
| **避让与全屏让路** | 按真实任务栏按钮组定位；空间不足自动减台；全屏、自动隐藏、第三方 dock 各有落点 |
| **三套托盘设备图标** | 品牌标 + 电量进度、三档电量色、充电闪电；默认不注册设备图标，在设置 01 页逐台打开 |
| **三套面板结构** | 单列仪表 / 两列卡片 / 纸面收据；共享搜索、置顶、拖拽与键盘重排 |
| **六种小组件形态** | 多设备、环形刻度、柔角方块、横向胶囊、经典电池、轻盈数字；S / M / L 三尺寸，卡片窗 / 任务栏 / 屏幕右侧三种显示方式 |
| **真实只读读取** | 覆盖 ROG / 华硕、罗技、雷蛇、赛睿、海盗船、雷柏、ATK、VGN、迈从、飞智、西伯利亚、HyperX、Sony、8BitDo、HECATE、达尔优等品牌外设，以及 Windows 蓝牙电池、标准 HID Battery Strength 和通用有线 HID |
| **状态与供电分开** | 正常 / 电量偏低 / 充电中 / 满电 / 已休眠 / 正在连接 / 有线供电 / 读不到 / 未连接；供电状态单独表达 |
| **设置 8 页** | 我的设备 / 外观 / 小组件 / 提醒 / 读取 / 通用 / 统计 / 关于；改动即写，没有保存按钮 |
| **中英双语与可访问性** | 同一套 i18n；Esc 关窗、焦点回卷、减少动效双通道、aria / title 水合；任务栏带、托盘图标与悬停提示跟随 Windows 明暗 |

<img src="assets/readme/wired.png" width="100%" alt="有线供电示意：三套皮肤 × 四种任务栏形态 × 深色与浅色任务栏">

## 项目特色

<img src="assets/readme/panels.png" width="100%" alt="VOID、AURORA、PORCELAIN 三套面板">

- **VOID · 深色工作台**：左侧 01–08 索引与右侧实时预览；单列面板、等宽数字、红色标线与红色选中态。
- **AURORA · 浅色玻璃**：浅色卡片、蓝色强调与胶囊按钮；两列卡片面板，蓝色只落在选中与充电等关键位置。
- **PORCELAIN · 纸白收据**：纸白底、衬线数字、墨线与红色印章；面板是一张可置顶的纸面收据。

三套皮肤共享同一份设备数据与表面规则。**设置窗口**换肤只换文档：同一窗口、同一尺寸、原位替换，并保留当前分区；面板、小组件、托盘菜单与任务栏带各自按当前皮肤重绘。

### 选择显示器

<img src="assets/readme/display-picker.png" width="100%" alt="三套皮肤的真实显示器排列选择器">

VOV 会读取当前连接的显示器，按真实相对位置与逻辑尺寸画出带编号的排列图；选中的显示器有高亮边框，底部显示名称、分辨率与主屏标记。多台显示器时另有「全部显示器」选项。

## 项目细节

<details>
<summary><b>有线供电：全局联动</b></summary>

<img src="assets/readme/wired-panels.png" width="100%" alt="有线供电：VOID、AURORA、PORCELAIN 三套电量面板">

<img src="assets/readme/wired-widgets.png" width="100%" alt="有线供电：三套皮肤 × 六种小组件形态">

 ∞ 只表示「线缆持续供电」，不是电量百分比：任务栏的图标 + 数字、胶囊条、数字环、刻度表盘都显示 ∞（不带 %）、插头微标，以及冷青色的满轨 / 满环 / 满刻度 / 满指针；三套面板、三套设置、六种小组件、托盘设备图标和悬停标签用同一种语义。纯有线设备没有电池可测，统计页直接说明没有电量曲线，不显示电量历史或等待进度。

</details>

<details>
<summary><b>任务栏电量区：三套皮肤 × 四种形态</b></summary>

<img src="assets/readme/band-forms.png" width="100%" alt="三套皮肤 × 四种任务栏形态：图标 + 数字、胶囊条、数字环、刻度表盘">

任务栏带由 `vov-band` 原生 GDI+ 绘制，挂在任务栏拥有的透明分层窗口上，不常驻 WebView2。盒高 32 DIP，最多 4 台。默认停靠左侧，可切到右侧；可用宽度不足 88 DIP 时整条收起。

芯片只展示电量，不响应点击，也不弹出面板；悬停出现原生小窗标签。任务栏带跟随 Windows 明暗，设置页预览固定深色。

</details>

<details>
<summary><b>图标 + 数字：类型水印、状态与有线供电</b></summary>

<img src="assets/readme/chips.png" width="100%" alt="三套皮肤的任务栏芯片：类型轮廓水印、读数、休眠、充电与满电">

品牌标在左，数字在中间，右侧压着 17% 墨的类型轮廓水印（鼠标、键盘、耳机、手柄）。水印只存在于图标 + 数字形态，且不占槽位宽度。

- **状态**：已休眠保留最后一次真实读数并变暗；充电画闪电；满电画勾；读不到用中性暗色与问号；正在连接显示三点。
- **有线供电**：四种形态全部支持——数字槽显示 **∞（不带 %）**，插头微标挂在图标 / 仪表的右上角，水位、弧线、刻度与指针走满并换成冷青色；深色与浅色任务栏各有独立的冷青墨色。
- **不造假**：没有可信电量时显示 —，永远不写 0%；有线供电不生成电量曲线，也不触发低电量提醒。

</details>

<details>
<summary><b>通知区托盘</b></summary>

<img src="assets/readme/tray-icons.png" width="72%" alt="三套皮肤的 24px 托盘设备图标">

<img src="assets/readme/brand-marks.png" width="100%" alt="品牌标在深色与浅色任务栏下的墨色与电量状态">

- 应用图标为 24px；左键开合面板，右键打开当前皮肤的菜单：立即刷新 / 开机自启 / 任务栏位置（左·右与对齐）/ 设置 / 退出 VOV。
- **Windows 的「其他系统托盘图标」里只保留一个 VOV**；设备图标在任务栏托盘里单独显示，可在设置 01 页逐台打开或关闭。
- 设备图标用品牌标记当电量进度，按三档电量着色：≤20% 红、21–50% 黄、51–100% 绿；充电时右上角叠加闪电。提示文字为「名字 · 电量 · 状态」，有线设备为「名字 · 有线供电」。
- 三套外框：VOID 无框、AURORA 细环、PORCELAIN 双线方框。

</details>

<details>
<summary><b>品牌标</b></summary>

<img src="assets/readme/brand-marks-list.png" width="100%" alt="VOV 品牌标一览：76 个品牌在深色与浅色任务栏下的墨色">

76 个品牌，每个品牌一条 24×24 路径，深色与浅色任务栏各一套墨色。品牌标来源包括 Simple Icons（CC0）的公开简化图形、按官方参考重画的单色剪影，以及 VOV 自绘的几何字标；它们都是各厂商商标，只用于标明设备属于哪个品牌，详见 [TRADEMARK.md](TRADEMARK.md)。

</details>

<details>
<summary><b>面板</b></summary>

- 三套面板都支持 Ctrl+K 搜索、点击行或卡片切换置顶、拖拽重排、Alt+↑/↓ 键盘重排。置顶没有数量上限，最新置顶排最上面，再点一次取消并回到设备表原位置。
- 面板显示全部可见设备；不按表面开关筛选，也不显示隐藏设备。改名、隐藏 / 恢复、移除设备、逐台开关托盘 / 任务栏 / 小组件都在设置 01 页。
- 点击空白、Esc 或面板自己的关闭按钮即可收起；PORCELAIN 的 ⋯ 菜单提供「刷新快照 / 关闭面板」。
- 有线设备在面板里显示 ∞ 与插头标记；当所有可见设备都是有线供电时，面板头部的汇总值也显示 ∞。

</details>

<details>
<summary><b>桌面小组件</b></summary>

<img src="assets/readme/widget-forms.png" width="100%" alt="VOID 设置 03 页的六种小组件形态">

<img src="assets/readme/widget-void.png" width="40%" align="right" alt="VOID 多设备小组件">

六种形态：多设备、环形刻度、柔角方块、横向胶囊、经典电池、轻盈数字；三种尺寸 S / M / L，最多四台；卡片无外阴影。

- 三种显示方式：卡片窗（自由拖动按 8px 网格吸附，工作区钳制，位置跨重启保留）/ 任务栏 / 屏幕右侧。
- 内置四个角色（史莱姆 / 小幽灵 / 电量猫 / 小机器人），也可导入自己的 PNG / GIF / WebP / JPEG（≤4 MiB）。
- 开关：锁定位置、始终置顶、鼠标点穿（点穿后右上角抓手仍可拖）、充电动效。透明、无边框、不抢焦点、不进 Alt+Tab；静止零帧。
- 有线供电设备在六种小组件形态中都显示 ∞、插头标记与冷青满格，状态词为「有线供电」。

</details>

<details>
<summary><b>设置、向导与通知</b></summary>

| 页面 | 内容 |
| --- | --- |
| **01 我的设备** | 按在线 / 休眠 / 未在任务栏显示分组；改名、置顶、隐藏 / 恢复、移除、拖拽或 Alt+↑/↓ 排序；逐台开关托盘、任务栏、小组件；打开「适配新设备」或「AI 适配助手」 |
| **02 外观** | 任务栏形态、显示位置、逐设备托盘图标类型角标、实时预览、三张皮肤卡、电量环样式、已配对主机、显示器选择 |
| **03 小组件** | 桌面显示开关、六形态缩略图、S/M/L、全部 / 只看精选、显示方式（卡片窗 / 任务栏 / 屏幕右侧）、角色与自定义图、锁定、始终置顶、回到默认位置、点穿、充电动效 |
| **04 提醒** | 低电量提醒与阈值 15 / 20 / 30、充满提醒、开始充电提醒、免打扰时段、全屏游戏或演示时延后 |
| **05 读取** | 刷新间隔 1 / 5 / 15 / 30 分钟、充电时加快、休眠降频、立即读取、读取器列表与错误提示 |
| **06 通用** | 中文 / English、开机自启、启动后最小化到托盘、单实例、启动检查更新、Ctrl+K 快速搜索、减少动效、恢复默认 |
| **07 统计** | 7 天 / 14 天按设备查看；电量曲线、阈值线、使用耗电、待机耗电、已记录天数；纯有线设备显示「有线供电 · 没有电池可测，没有电量曲线」 |
| **08 关于** | 版本、程序体积、内存、空闲 CPU、检查更新与下载安装状态 |
| **适配向导** | 选设备 → 选方式（估算 / 抓包 / AI）→ 验证；估算值标为估算，真实读数之后覆盖 |
| **AI 适配助手** | 选设备 → 生成只读诊断与提示词 → 交给任意 Agent → 粘贴返回的 JSON 规则 → 校验并实测 → 保存；窗口按皮肤分为三套 |
| **通知** | 低电量与充满按 6 小时去重；充电提醒每次充电会话一次；三类开关独立；免打扰期间静音，全屏告警在退出后合并补发 |
| **窗口** | 设置统一 1120×780，三套皮肤各自布局；换肤原地换文档并保留分区；最小化保留任务栏 VOV 图标，关闭后隐藏到托盘 |

</details>

<details>
<summary><b>识别与状态</b></summary>

<img src="assets/readme/status.png" width="100%" alt="VOV 设备状态：正常、电量偏低、充电中、满电、已休眠、正在连接、有线供电、读不到、未连接">

VOV 只读取设备公开或厂商协议的电量字段，覆盖以下来源：

| 来源 | 设备 |
| --- | --- |
| **Windows 蓝牙电池 / 标准 HID Battery Strength** | 蓝牙外设、支持 Battery Strength 的 HID 设备 |
| **ASUS ROG / Omni、ASUS 蓝牙 GATT** | ROG 夜魔、战刃、龙鳞、龙骑士等键盘、鼠标、耳机 |
| **罗技 HID++ 2.0 / LIGHTSPEED** | 罗技鼠标与耳机 |
| **雷蛇、赛睿、海盗船、HyperX、雷柏、达尔优、AULA、EVision、Sinowealth 等** | 对应键盘、鼠标、耳机 |
| **ATK / VGN / 迈从 / 西伯利亚 / 飞智 / 8BitDo / Sony / HECATE 等** | 对应鼠标、键盘、耳机、手柄 |
| **通用 USB HID 有线外设 / XInput 有线手柄** | 只有有线供电、没有电池通道的键盘、鼠标、手柄，显示「有线供电」∞ |
| **适配助手导入的只读规则** | 用户或社区补充的 HID 查询规则 |

- 常规读取间隔 1 / 5 / 15 / 30 分钟，默认 5 分钟；充电设备可加速到 1 分钟；休眠或全部读不到时退避，最长 1 小时；全屏游戏或演示时暂停周期读取。
- 设备自报「不在充电」时立即退出充电；没有充电位的设备靠上升证据推断（需两次采样与 60 秒门槛）；下降永不产生「正在充电」。
- 厂商电量与 Windows 缓存相差不超过 1 个百分点才采信，冲突时保留上次实测；正在连接是过渡态，只能由新的真实读数结束。

协议与采样细节见 [ARCHITECTURE.md](ARCHITECTURE.md) 与 [VERIFICATION.md](VERIFICATION.md)。

</details>

<details>
<summary><b>启动与常驻</b></summary>

<img src="assets/readme/startup.png" width="100%" alt="0.11.8 启动时间线：进程 24ms、托盘 69ms、任务栏带窗口 85ms、带首帧 112ms、设置页 630ms、首次全量扫描 1033ms">

托盘与任务栏带先起：进程 24ms、托盘 69ms；原生带区窗口约 85ms 建出、112ms 画出首帧；设置页约 630ms 就绪，首次全量扫描约 1033ms（6 台设备，150%，`--boot-trace`）。7 秒后做一次工作集修剪。Explorer 重启、DPI 变化或换边后，带区会重建并优先使用上一帧缓存。

<img src="assets/readme/about.png" width="80%" alt="VOV 设置 08 关于页">

</details>

## 快速开始

| 下载 | 说明 |
| --- | --- |
| [最新 Release](https://github.com/Ysto1oarX/VOV/releases/latest) | 同时提供 `VOV-<版本>-win64.zip` 免安装包与 `VOV<版本>.exe` NSIS 安装包；免安装包解压后双击 `vov.exe` 即可 |

Windows 10 / 11 x64，需要系统自带的 **WebView2**（Windows 11 自带；Windows 10 一般也已随 Edge 安装）。

1. 解压 zip，或运行安装包后打开 `vov.exe`。
2. 第一次启动自动扫描已连接的外设，任务栏带与托盘随即出现。
3. 左键托盘开合面板，右键托盘打开菜单；菜单里的「设置」或面板齿轮进入设置。
4. 在 01 页逐台决定托盘 / 任务栏 / 小组件，02 页选任务栏形态、皮肤与显示器，03 页选小组件形态、尺寸与显示方式。

- 只允许一个实例：再次启动会直接退出。
- 开机自启默认开启，可在托盘菜单或设置 06 页关闭；安装版的卸载入口在「设置 → 应用 → Void Of Voltage」。
- 删除 `%APPDATA%\VOV` 与 `%LOCALAPPDATA%\VOV` 可清除偏好、通知记忆、日志与更新暂存。
- 程序没有代码签名，其他电脑首次运行可能出现 SmartScreen「未知发布者」，点「仍要运行」即可。

## 从源码构建

~~~powershell
# 工作目录：app/src-tauri
cargo build --release
# 产物：target/release/vov.exe

# 仓库根目录：生成 NSIS 安装包（输出到 dist/）
powershell -File tools/build-installer.ps1
~~~

- 需要 Rust MSVC 工具链、Visual Studio 2022 C++ 生成工具、Windows 10/11 SDK、Node.js（生成与门禁脚本）与 WebView2 Runtime。
- `cargo test --workspace` 覆盖外壳与 `vov-core`、`vov-hid`、`vov-hidprobe`、`vov-band`；`node tools/linkage-check.mjs` 校验三套皮肤、菜单、偏好与 i18n 联动；`node tools/verify-band-matrix.mjs` 校验带区几何。
- `app/data/*.json` 由 `design/prototypes/core.js` 经 `node tools/extract-data.mjs` 生成，不要手改。
- 品牌标与类型标：`node tools/build-band-marks.mjs`、`node tools/build-tray-marks.mjs`、`node tools/build-type-web.mjs`。
- 开发钩子：`--settings=<page>`、`--panel=<skin>`、`--widget=<form>`、`--skin-test=<skin>`、`--boot-trace`、`--dump-icons=<dir>` 等。

## 文档地图

| 文档 | 内容 |
| --- | --- |
| [ARCHITECTURE.md](ARCHITECTURE.md) | 目录、模块边界、窗口闸门、数据流、状态机、启动与性能 |
| [VERIFICATION.md](VERIFICATION.md) | 自动检查、实机证据与验收方法 |
| [CHANGELOG.md](CHANGELOG.md) | 每个版本的更新记录 |
| [SECURITY.md](SECURITY.md) | 漏洞报告、只读边界、联网范围与更新校验 |
| [LICENSE](LICENSE) / [TRADEMARK.md](TRADEMARK.md) | GPL-3.0 代码许可与品牌资产边界 |
| [README.en.md](README.en.md) | 英文使用说明 |

## 隐私与安全

- **只读**：只发查询报文，不写灯效、DPI、回报率、宏或固件。
- **免管理员、无服务、无驱动**：HID 查询在当前用户会话完成；任务栏带是任务栏拥有的原生窗口。
- **零遥测**：没有统计、没有崩溃上报、没有用户行为上传。Raw Input 只判断设备是否有活动。
- **联网范围**：启动检查可以关闭；启动约 6 秒后访问 GitHub 最新 Release 信息；只有点击「检查更新」才会下载并安装。更新资产没有代码签名或独立哈希校验。
- **本地数据**：`%APPDATA%\VOV` 保存状态、通知去重记忆与自定义角色图；`%LOCALAPPDATA%\VOV` 保存日志、任务栏位置与更新暂存；WebView2 缓存位于 `%LOCALAPPDATA%\com.vov.desktop\EBWebView`。

发现安全问题请发邮件到 hyx110702@163.com，不要在公开 issue 里放凭据或私有源码。细节见 [SECURITY.md](SECURITY.md)。

## 许可

代码按 [GNU General Public License v3.0](LICENSE) 发布，SPDX 标识 `GPL-3.0-only`；分发修改版时须保留许可与版权声明，并以同一许可公开对应源代码。

名称、Logo、wordmark、应用图标与界面截图**不随代码授权**，仍保留所有权利；GPL 不授权商标。二次分发修改版时须移除并替换这些品牌资产，见 [TRADEMARK.md](TRADEMARK.md)。

**名字**：正式名称是 `Void Of Voltage`；仓库、标签、资产文件名与日常描述统一用简称 `VOV`。文档与界面首次出现写 `Void Of Voltage（VOV）`，之后用 VOV。

第三方依赖各自沿用其原有许可。品牌标来自 Simple Icons（CC0）的公开简化标、按官方参考图重画、以及 VOV 自绘字标；它们都是各厂商商标，只用于标明设备属于哪个品牌。

---

Made by [Ysto1oarX](https://github.com/Ysto1oarX) · [GPL-3.0-only](LICENSE)
