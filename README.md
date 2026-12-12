<div align="center">

# Void Of Voltage

**任务栏上直接看见每一台外设的电量。只读、免管理员、无服务、零遥测。**

[演示](#演示) · [快速开始](#快速开始) · [核心能力](#核心能力) · [三套皮肤](#三套皮肤) · [识别与读取](#识别与读取) · [文档](#文档地图) · [验证](#验证) · [English](README.en.md)

![release](https://img.shields.io/github/v/release/OneStar1107/void-of-voltage-vov?label=release&color=FF002C)
![platform](https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-2563EB)
![stack](https://img.shields.io/badge/Tauri%202-Rust-4F46E5)
![license](https://img.shields.io/badge/license-Personal%201.0-8A8A93)
![readonly](https://img.shields.io/badge/read--only-no%20device%20writes-37D67A)
![telemetry](https://img.shields.io/badge/telemetry-zero-37D67A)

<img src="assets/readme/hero.png" width="100%" alt="VOV 三套皮肤：VOID、AURORA、PORCELAIN 的我的设备页">

<sub>VOID / AURORA / PORCELAIN：同一份设备事实，三套结构，不是三套换色。</sub>

</div>

---

## 这是什么

VOV 把鼠标、键盘、耳机、手柄的电量放到你已经在看的地方：任务栏、通知区、桌面小组件，以及一个点开即用的面板。

它只发查询报文，不写灯效、DPI、回报率或宏；不装服务、不装驱动、不要管理员；没有遥测，默认不联网，只有你允许的更新检查会访问 GitHub。

一个进程，四个表面：

| 表面 | 你看到什么 | 三套皮肤怎么不同 |
| --- | --- | --- |
| **任务栏电量区** | 最多 4 台设备的实时电量，四种形态，左右两侧都能放 | 槽位、字形、品牌标、分隔线、环和刻度都按皮肤重画 |
| **通知区托盘** | 应用图标 + 可逐台打开的设备图标；名字·电量·状态 tooltip | 设备图标的三套外框：无框 / 细环 / 双线方框 |
| **面板** | 搜索、置顶、改名、隐藏、逐台表面开关 | 单列仪表列表 / 两列玻璃卡片 / 纸面收据 |
| **桌面小组件** | 六种形态、三种尺寸、四种落点、角色与充电动效 | 同一形态在三套皮肤里有三套材质和排印 |

设置窗口把以上全部收进 8 页；适配向导负责没有公开协议的新设备；托盘菜单只留五项。

## 演示

<img src="assets/readme/demo.gif" width="100%" alt="三套皮肤：我的设备、外观（任务栏形态）、小组件">

<sub>九帧，全部来自 0.9.4.0.1.4 的真实窗口：三套皮肤 × 我的设备 / 外观 / 小组件。没有合成界面。</sub>

| 帧 | 看什么 |
| --- | --- |
| VOID · 我的设备 | 单列仪表、等宽数字、2px 红色刻度、右侧实时预览 |
| VOID · 外观 | 四种任务栏形态、显示位置、托盘标出类型、皮肤卡 |
| VOID · 小组件 | 六种形态的真实 iframe 预览 |
| AURORA · 我的设备 | 玻璃卡片、两列网格、发丝环、无硬边线 |
| AURORA · 外观 | 胶囊 / 环 / 表盘、三段弧、右侧任务栏条 |
| AURORA · 小组件 | 浅色玻璃下的六形态 |
| PORCELAIN · 我的设备 | 纸白收据、衬线数字、双线、点线、撕裂边 |
| PORCELAIN · 外观 | PLATE 01 的四形态、墨线水位、皮肤卡 |
| PORCELAIN · 小组件 | 纸面下的六形态 |

## 核心能力

| 能力 | 具体做了什么 |
| --- | --- |
| **四种任务栏形态** | 图标+数字、胶囊条、数字环、刻度表盘；每套皮肤一套尺寸与画法，按可用宽度自动减台，不裁切 |
| **三套托盘外设图标** | 品牌标记当进度条、三档电量色、充电闪电、无读数只画底；深色任务栏白墨、浅色任务栏黑墨 |
| **三套面板结构** | VOID 单列仪表 / AURORA 两列卡片 / PORCELAIN 纸面收据；同一套搜索、置顶、改名、隐藏、表面开关 |
| **六种小组件形态** | 多设备、环形刻度、柔角方块、横向胶囊、经典电池、轻盈数字；S/M/L 三尺寸，四种落点 |
| **真实只读读取** | ASUS Omni、西伯利亚 T7 / T7 GT、罗技 HID++ 2.0、Windows 蓝牙电池；只发查询，不发写入 |
| **状态词汇** | 正常 / 偏低 / 充电中 / 满电 / 已休眠 / 正在连接 / 读不到 / 未连接；读不到显示 —，永远不是 0% |
| **插拔与休眠** | HID 插拔即时读；2.4G 通道按采样间隔分档判休眠；唤醒后先显示上次读数，再补新读数 |
| **设置 8 页** | 我的设备 / 外观 / 小组件 / 提醒 / 读取 / 通用 / 统计 / 关于；改动即写，没有保存按钮 |
| **跟随 Windows 明暗** | 任务栏带与托盘图标实时换墨；面板与设置窗口保持各自皮肤 |
| **中英双语与可访问性** | 三套皮肤同一套 i18n；Esc 关窗、焦点回卷、减少动效双通道、aria/title 水合 |

## 三套皮肤

<img src="assets/readme/panels.png" width="100%" alt="VOID、AURORA、PORCELAIN 三套面板">

<sub>同一批设备、同一时刻、同样的 150% 缩放。三套面板的宽高、分组、数字字体和分隔方式都不同。</sub>

### VOID · 深色工作台

- 左侧 01–08 索引栏，右侧实时预览；等宽数字、全大写小标签、2px 红色刻度。
- 面板是单列仪表列表：线框设备图标、右侧大号数字、悬停才浮现的置顶/隐藏。
- 任务栏芯片 22px，带 17% 类型轮廓水印；胶囊 20px、环 24px、表盘 26px。
- 适合长时间盯数据的人：低对比背景，只有数字和状态占墨。

### AURORA · 浅色玻璃

- 卡片式两列网格，发丝边、轻投影、无硬分隔线；蓝色只出现在环、星标和充电位。
- 面板是两列设备卡：图标、大号数字、名字，底部搜索和工具行；第三台设备自然落到第二行。
- 任务栏用电容式胶囊、三段弧环和带刻度的表盘；设置页右侧是一条真实任务栏预览。
- 适合浅色桌面：信息靠留白分组，不靠线。

### PORCELAIN · 纸白收据

- 纸白底、衬线数字、双线外框、点线分隔、撕裂边和日期；像一张刚打印出来的电量小票。
- 面板是 320×320 的收据：设备行、合计/平均、底部工具行；状态词在右侧固定列。
- 任务栏芯片是品牌标 + 衬线数字 + 数字正下方的墨线；PLATE 01 是它的形态样本。
- 适合喜欢纸面排印的人：没有发光，没有渐变，只有墨和留白。

> 三套皮肤共享同一份 <code>RP</code> 设备事实和同一套表面规则；换肤只换文档，不重开窗口、不位移、不闪白，并保留当前分区。

## 任务栏电量区

四种形态，三套皮肤各一套尺寸：

| 形态 | 画什么 | 槽位宽（VOID / AURORA / PORCELAIN） | 高 |
| --- | --- | --- | --- |
| 图标 + 数字 | 品牌标 + 数字 + 单位；VOID 额外带类型水印 | 62 / 65 / 66 px | 22 px |
| 胶囊条 | 品牌标 + 数字 + 状态词 + 电量条 | 78 / 96 / 74 px | 20 px |
| 数字环 | 一段弧 + 中心数字 | 24 px | 24 px |
| 刻度表盘 | 刻度 + 指针 + 中心数字 | 26 px | 26 px |

- 左右两侧、左/中/右对齐；按可用宽度最多画 4 台，放不下就少画一台，不裁切、不叠字。
- 布局最多每 6 秒复核一次；静止时零帧，不常驻轮询。
- 芯片只显示，不响应点击；悬停由独立低层鼠标钩子驱动，标签写「名字 · 电量 · 状态」。
- 读不到电量显示 —；休眠芯片保留上次读数并变暗，左上角一个空心环，不伪造 0%。

## 通知区托盘

<img src="assets/readme/tray-icons.png" width="72%" alt="三套皮肤的 24px 托盘设备图标：无框、细环、双线方框">

<sub>真实的 24px 图标，由 <code>--dump-icons</code> 从运行中的 VOV 导出；深色任务栏。左列键盘、中列鼠标、右列耳机。</sub>

<img src="assets/readme/tray-theme.png" width="100%" alt="深色与浅色任务栏下的托盘图标对比">

<sub>同一枚图标在深色与浅色任务栏下的墨色与三档电量色；白标在浅色任务栏上不会消失。</sub>

- 应用图标是 24px 的幽灵 + 闪电；设备图标把品牌标记当进度条。
- 三档电量色：≤20% 红、21–50% 黄、51–100% 绿；充电时标记缩到 18px，右上角浮一枚闪电。
- 读不到电量只画底色，tooltip 显示 —；没有品牌标记的设备用统一的圆角方框 + 横杠。
- 三套皮肤三套外框：VOID 无框、AURORA 细环、PORCELAIN 双线方框。
- 设备图标默认在 Windows 溢出区，可在设置 01 页逐台打开；tooltip 始终是「名字 · 电量 · 状态」。
- 右键菜单只有五项：立即刷新 / 开机自启 / 任务栏位置 / 设置 / 退出；菜单跟随保存的皮肤。

## 面板

- **VOID**：308×480，单列列表，线框图标 + 大号数字；悬停出现置顶/隐藏。
- **AURORA**：396×460，两列卡片，搜索框、星标、设备图标；第三台落到第二行。
- **PORCELAIN**：320×320，纸面收据，设备行、合计/平均、底部工具行。

三套都支持：

- 搜索（Ctrl+K）；置顶没有数量上限，后置顶的排在上面，再点一次取消并回到原位置；置顶顺序写进状态文件。
- 改名（最多 32 字符）、隐藏 / 恢复显示、忘记设备；隐藏设备留在「未在任务栏显示」分组里，不会消失。
- 逐台开关托盘 / 任务栏 / 小组件三个表面；在线、休眠、隐藏分组。
- 点击面板外、Esc、面板自己的 × 关闭；焦点陷阱与 Esc 在设置窗口同样生效。
- 置顶只影响面板列表；任务栏与小组件仍按设备表顺序画，避免两个表面各说一套。

## 桌面小组件

<img src="assets/readme/widget-forms.png" width="100%" alt="VOID 的六种小组件形态真实预览">

<sub>六种形态来自同一张小组件页面的真实 iframe，不是效果图。</sub>

<img src="assets/readme/widget-void.png" width="46%" align="right" alt="VOID 多设备小组件在桌面上的样子">

| 形态 | 适合 |
| --- | --- |
| 多设备 | 一台以上设备，名字 + 电量 + 状态 + 剩余时间 |
| 环形刻度 | 单台设备，环 + 数字 |
| 柔角方块 | 单台设备，圆角方块 + 数字 |
| 横向胶囊 | 一条横排，品牌标 + 电量 + 状态 |
| 经典电池 | 名字 + 电池 + 电量 + 状态四列 |
| 轻盈数字 | 大号数字，适合只放一台 |

- 三种尺寸 S / M / L（0.8 / 1 / 1.25），六种形态都支持；最多 4 台。
- 四种落点：卡片窗 / 任务栏上方居中 / 屏幕右侧 / 右上角悬浮数字标；固定落点不可拖。
- 自由拖动按 8px 网格吸附，工作区钳制，越界回弹；位置跨重启记住。
- 锁定、鼠标点穿、充电动效三个开关；4 个内置像素角色，情绪随主设备状态，也可以导入自己的 PNG / GIF / WebP / JPEG（≤4 MB）。
- 透明、无边框、不抢焦点、不进 Alt+Tab；静止零帧，没有无限闪烁动画。
- 「只看已固定」读面板的置顶集合；「全部设备」按设备表顺序取前 4 台。

## 设置、向导、通知与悬停

| 表面 | 细节 |
| --- | --- |
| **设置 8 页** | 我的设备 / 外观 / 小组件 / 提醒 / 读取 / 通用 / 统计 / 关于；三套皮肤各自一套结构；窗口统一 1120×780，换肤只换文档，不位移 |
| **适配向导** | 选设备 → 选方式（估算 / 抓包 / AI）→ 验证；估算值标 estimated，真实读数之后覆盖 |
| **通知** | 低电量 / 充满 / 充电中三类，各自开关；6 小时记忆跨重启；文案不用 emoji，只说事实与下一步 |
| **悬停标签** | 名字 · 电量 · 状态；三套皮肤三种墨色；不依赖 DOM hover，指针停在芯片上就会出 |
| **托盘菜单** | 五项，跟随保存的皮肤；AURORA/PORCELAIN 的卡片高度单独校正，不裁最后一项 |

> 系统通知是否出现取决于 Windows 的通知设置、免打扰与全屏状态；VOV 负责发出，不伪造「已显示」。

## 识别与读取

VOV 只发查询报文，不写设备。四条读取路径都在 Rust 侧，协议解析可以无硬件单测：

| 路径 | 设备 / 传输 | 查询与证据 | 本机验证 |
| --- | --- | --- | --- |
| **ASUS Omni** | ROG 夜魔 X / 战刃 3 AP，2.4G；<code>0xFF00</code> 键盘、<code>0xFF01</code> 鼠标 | 14 字节厂商报告，配对 PID <code>0x1C25</code> / <code>0x1A72</code>；必须用 <code>FILE_FLAG_OVERLAPPED</code> 读，<code>HidD_GetInputReport</code> 对这三条通道返回全零 | 两个通道实机读数稳定 |
| **西伯利亚 T7** | 36F9:F008，<code>0xFF00</code> | <code>55 65 00</code>，300 ms 超时，byte[3] 电量 | 实机 |
| **西伯利亚 T7 GT** | 36F9:F009，<code>0xFF90</code> | <code>55 10 01 00</code>，900 ms 超时，byte[7] 电量；<code>55 10 01 08 00 64 36 00</code>（链路断开）判为在充电位/数据线供电 | 实机 100%，与官方 HUB 一致 |
| **罗技 HID++ 2.0** | <code>0x1000</code> / <code>0x1001</code> / <code>0x1004</code> | 字节级解析与单测 | 本机没有罗技硬件，**实机未验证** |
| **Windows 蓝牙电池** | 标准蓝牙电池属性 <code>{104EA319-6EE2-4701-BD47-8DDBF425BBE5}</code> | 只接收有 HID / 音频 profile 或名字像外设的设备；手机不进列表 | 飞智 BS2 Pro / Xbox 无线手柄实机 |

**读取节奏**

- 常规 1 / 5 / 15 / 30 分钟；充电行 1 分钟；全部休眠时放慢一倍。
- ASUS 两个通道单独轮询：有人在用键鼠 500 ms，空闲 2 s。
- HID 插入 / 移除立刻读，随后 0 / 250 / 700 / 1500 / 3500 / 7000 ms 追读。
- 2.4G 通道连续 4 次不应答（快速采样约 2 秒）判休眠；慢采样是 3 次 + 45 秒静默。
- 休眠芯片保留上次读数并变暗；唤醒后先显示上次读数，再由新读数覆盖。

<img src="assets/readme/status.png" width="100%" alt="VOV 状态词汇：正常、电量偏低、充电中、满电、已休眠、正在连接、读不到、未连接">

<sub>状态是读数的上下文，不是装饰。没有可信读数时显示 —，永远不写 0%。</sub>

**充电识别**：设备自己报「不在充电」时当次采样就退出充电/满电；没有充电位的硬件靠「6 小时内上升 ≥1 个百分点、至少 2 次采样且间隔 ≥60 秒」推断；3 分钟没有新证据就作废结论。下降永远不会产生「正在充电」。

## 启动与性能

<img src="assets/readme/startup.png" width="100%" alt="VOV 冷启动实测时间线：进程创建、托盘、带区窗口、带区首帧、第一份新读数">

<sub>release、150%、5 台设备，一次完整启动的 boot.log 打点。带区首帧用的是上一份真实读数的缓存。</sub>

本机实测（0.9.4.0.1.4，三次启动的范围）：

| 节点 | 实测 | 说明 |
| --- | --- | --- |
| 进程创建 → <code>run()</code> | 18–55 ms | Windows 加载 exe / DLL / 运行时，应用代码改不了 |
| 托盘图标 | 30–40 ms | 一个原生 <code>Shell_NotifyIcon</code>，不经过 WebView2 |
| 任务栏带窗口 | 356–389 ms | 第一个 WebView2 窗口，整段占住主线程 |
| 带区首帧 | 461–538 ms | 缓存快照先画，真实快照随后覆盖 |
| 小组件窗口 | 0.9–1.0 s | 带区首帧后构建；比旧版固定 1.2 s 更早，且不与带区抢第一个 WebView2 |
| 第一份新读数 | 0.75–0.89 s | 设备回包时间；睡着的设备会更久 |

0.9.4.0.1.4 做了四件事：

1. **缓存首帧**：<code>RP</code> 把上一份只含显示字段的快照写进本地 WebView profile；任务栏和小组件在 bootstrap IPC 返回前就能画。
2. **带区优先**：面板预建和小组件构建都等 <code>band-paint</code>，不再在带区页面加载时抢同一个 WebView2。
3. **顺序前移**：托盘和带区先调度，通知种子、自启对账、主题监听、鼠标钩子全部后移。
4. **诊断**：<code>--boot-trace</code> 多记一条 <code>process-age</code>，区分「Windows 加载」和「VOV 自己」。

<img src="assets/readme/about.png" width="70%" alt="VOV 关于页：版本 0.9.4.0.1.4、体积 12.1 MB、常驻 8.4 MB、空闲 CPU 0.16%、0 次请求、0 次写入">

<sub>关于页把版本、体积、常驻内存、空闲 CPU、后台网络与只读写入次数直接放在界面上；数字来自 <code>vov_app_metrics</code> 的实时采样。</sub>

**诚实的边界**：托盘已经在毫秒级；带区仍受第一个 WebView2 窗口限制。要让带区稳定在 150 ms 内，必须把首屏从 WebView2 换成原生 GDI/D2D 绘制，等于为三套皮肤 × 四种形态再做一套渲染器。本轮没有偷偷做一半，原因、方案和预期收益见 [PERFORMANCE.md](PERFORMANCE.md)。

## 快速开始

| 下载 | 适合 |
| --- | --- |
| [VOV 安装包](https://github.com/OneStar1107/void-of-voltage-vov/releases/latest)（<code>VOV0.9.4.0.1.4.exe</code>） | 装完从开始菜单启动；当前用户安装，不需要管理员 |
| [免安装 zip](https://github.com/OneStar1107/void-of-voltage-vov/releases/latest)（<code>VOV-0.9.4.0.1.4-win64.zip</code>） | 解压任意目录，双击 <code>vov.exe</code> |

Windows 10 / 11 x64，需要系统自带的 **WebView2**（Windows 11 自带；Windows 10 一般也已随 Edge 安装）。

1. 运行安装包或解压 zip。
2. 双击 <code>vov.exe</code>；第一次启动会自动扫描已连接的外设，任务栏与托盘出现。
3. 托盘右键 → 设置；或左键托盘打开面板。
4. 在设置 01 页逐台决定托盘 / 任务栏 / 小组件；在 02 页选任务栏形态、位置和皮肤。
5. 开机自启在托盘右键或设置 06 页打开。

- 只允许一个实例：再次启动会直接退出，不会出现两套任务栏带。
- 卸载：设置 → 应用 → Void Of Voltage；程序目录和开始菜单项会删除，<code>%APPDATA%\VOV</code> 保留偏好与设备名，要彻底清干净就手动删掉。
- 安装包没有代码签名，其他电脑首次运行可能出现 SmartScreen「未知发布者」，可点「仍要运行」。
- 更新器只认 GitHub 的 HTTPS 与 <code>VOV-&lt;版本&gt;-win64.zip</code> 的结构；下载、替换、重开都在 VOV 内完成。

## 从源码构建

~~~powershell
# 工作目录：app/src-tauri
cmd /c "E:\sdk-nuget\build-vov.bat build --release"
# 产物：target/release/vov.exe + 同目录 deskband11lib.dll
npx @tauri-apps/cli build --bundles nsis
~~~

- 需要 Rust MSVC 工具链、Visual Studio 2022 C++ 生成工具、Windows 10/11 SDK。
- <code>cargo test --workspace</code> 覆盖外壳与 <code>vov-core</code>；<code>vov-core</code> 不依赖 Tauri，可单独测。
- 数据合同由 <code>app/data/*.json</code> 提供，由 <code>design/prototypes/core.js</code> 经 <code>tools/extract-data.mjs</code> 生成，不要手改。
- 本地验收钩子：<code>--boot-trace</code>、<code>--settings=&lt;page&gt;</code>、<code>--panel=&lt;skin&gt;</code>、<code>--widget=&lt;form&gt;</code>、<code>--dump-icons=&lt;dir&gt;</code>、<code>--report</code>。

## 验证

每次发版至少跑：

~~~powershell
cargo test --workspace
node tools/linkage-check.mjs
~~~

- <code>linkage-check.mjs</code> 是 15 项联动门禁：中英 key 一致、每个设备页面订阅 <code>vov://state</code>、<code>chipShow/widgetShow</code> 只在 <code>rp.js</code> 判定、三套设置页/小组件/菜单/面板动作一致、偏好有写有读、悬停标签状态色齐全、缺文件直接失败。
- 启动验证：<code>vov.exe --boot-trace --autostart</code>，读 <code>%LOCALAPPDATA%\VOV\boot.log</code>。
- 托盘图标：<code>vov.exe --dump-icons=&lt;dir&gt;</code>，导出真实的 24px 位图。
- 界面证据：三套皮肤 × 我的设备 / 外观 / 小组件 / 面板；本次截图与时间线在 [VERIFICATION.md](VERIFICATION.md)。

**未验证**：双显示器、非 150% DPI、屏幕阅读器真实语音、真实人手极速连点、Windows 10 实机、罗技 HID++ 实机。已知差异写在 [VERIFICATION.md](VERIFICATION.md)。

## 文档地图

| 文档 | 内容 |
| --- | --- |
| [CHANGELOG.md](CHANGELOG.md) | 每个版本只写用户能感知的变更 |
| [PERFORMANCE.md](PERFORMANCE.md) | 启动时间线、改了什么、WebView2 的真实下限、下一步 |
| [VERIFICATION.md](VERIFICATION.md) | 命令、证据、未验证项 |
| [SECURITY.md](SECURITY.md) | 漏洞报告、只读边界、更新校验 |
| [RELEASING.md](RELEASING.md) | 版本号、构建、打包、打标签、发 Release |
| [ARCHITECTURE.md](ARCHITECTURE.md) | 当前目录、模块边界、窗口闸门、数据流 |
| [LICENSE](LICENSE) / [TRADEMARK.md](TRADEMARK.md) | 个人使用许可与品牌资产边界 |

## 隐私与安全

- **只读**：只发查询报文，不写灯效、DPI、回报率、宏或固件。
- **免管理员、无服务、无驱动**：HID 查询在当前用户会话完成；任务栏带通过 Deskband 挂进 Explorer。
- **零遥测**：没有统计、没有崩溃上报、没有后台网络请求。
- **唯一联网**：启动时一次 GitHub Release API 查询（可在设置关掉）；「检查更新」下载我们自己发布的 <code>win64.zip</code>。
- **数据在本机**：<code>%APPDATA%\VOV\state.json</code> 保存偏好、设备名、隐藏/置顶、日志与通知记忆；删除该目录即清空。
- **不做的事**：不截屏、不读聊天内容、不扫描其他目录、不写设备设置。

发现安全问题请发邮件到 hyx110702@163.com，不要在公开 issue 里放凭据或私有源码。细节见 [SECURITY.md](SECURITY.md)。

## 许可

代码按 [VOV 个人使用许可 1.0](LICENSE)：仅限个人、非商业使用，不得再分发或用于组织。名称、Logo、wordmark、应用图标与截图不随代码授权，见 [TRADEMARK.md](TRADEMARK.md)。商业授权联系：hyx110702@163.com。

第三方依赖各自沿用其原有许可；品牌标记来自 Simple Icons（CC0 图形数据），是各厂商商标，只用于标明设备属于哪个品牌。

---

Made by [OneStar1107](https://github.com/OneStar1107) · [VOV 个人使用许可 1.0](LICENSE)
