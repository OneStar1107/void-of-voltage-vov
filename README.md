<div align="center">

# Void Of Voltage

**任务栏上直接看见每一台外设的电量。只读、免管理员、无服务、零遥测。**

[演示](#演示) · [核心能力](#核心能力) · [项目细节](#项目细节) · [快速开始](#快速开始) · [从源码构建](#从源码构建) · [文档](#文档地图) · [隐私与安全](#隐私与安全) · [许可](#许可) · [English](README.en.md)

![release](https://img.shields.io/github/v/release/OneStar1107/VOV?label=release&color=FF002C)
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

VOV 把鼠标、键盘、耳机、手柄的电量放到你已经在看的地方：任务栏、通知区、桌面小组件，还有一个点开即用的面板。

它只发查询报文，不写灯效、DPI、回报率或宏；不装服务、不装驱动、不要管理员；没有遥测，默认不联网，只有你允许的更新检查会访问 GitHub。

| 表面 | 你看到什么 | 三套皮肤怎么不同 |
| --- | --- | --- |
| **任务栏电量区** | 最多 4 台设备的实时电量，四种形态，左右两侧都能放 | 槽位、字形、品牌标、分隔线、环与刻度全部按皮肤重画 |
| **通知区托盘** | 应用图标 + 可逐台打开的设备图标，tooltip 是「名字 · 电量 · 状态」 | 设备图标三套外框：无框 / 细环 / 双线方框 |
| **面板** | 搜索、置顶、改名、隐藏、逐台表面开关 | 单列仪表 / 两列玻璃卡片 / 纸面收据 |
| **桌面小组件** | 六种形态、三种尺寸、四种落点、角色与充电动画 | 同一形态在三套皮肤里有三套材质与排印 |

四条约束贯穿全部界面：**读不到显示 —，永远不是 0%**；**只发查询，不写设备**；**静止零帧**；**不抢焦点，不进 Alt+Tab**。

## 演示

<img src="assets/readme/demo.gif" width="100%" alt="三套皮肤：我的设备、外观（任务栏形态）、小组件">

<sub>三套皮肤 × 我的设备 / 外观 / 小组件，全部来自真实窗口，没有合成界面。</sub>

## 核心能力

| 能力 | 做到什么 |
| --- | --- |
| **四种任务栏形态** | 图标 + 数字、胶囊条、数字环、刻度表盘；每套皮肤一套尺寸与画法，按可用宽度自动减台，不裁切 |
| **避让与全屏让路** | 居中与左对齐都读真实应用按钮组，读不到就整条收起；全屏、第三方 dock、自动隐藏各有明确落点 |
| **三套托盘外设图标** | 品牌标记当进度条、三档电量色、充电闪电；深色任务栏白墨、浅色任务栏黑墨 |
| **三套面板结构** | 单列仪表 / 两列卡片 / 纸面收据；同一套搜索、置顶、改名、隐藏、表面开关 |
| **六种小组件形态** | 多设备、环形刻度、柔角方块、横向胶囊、经典电池、轻盈数字；S / M / L 三尺寸，四种落点 |
| **真实只读读取** | ASUS Omni、西伯利亚 T7 / T7 GT、罗技 HID++ 2.0、Windows 蓝牙电池；只发查询，不发写入 |
| **六态判定** | 正常 / 偏低 / 充电中 / 满电 / 已休眠 / 读不到，另有正在连接与未连接 |
| **设置 8 页** | 我的设备 / 外观 / 小组件 / 提醒 / 读取 / 通用 / 统计 / 关于；改动即写，没有保存按钮 |
| **跟随 Windows 明暗** | 任务栏带与托盘图标实时换墨；面板与设置窗口保持各自皮肤 |
| **中英双语与可访问性** | 同一套 i18n；Esc 关窗、焦点回卷、减少动效双通道、aria / title 水合 |

实现分层见 [ARCHITECTURE.md](ARCHITECTURE.md)，启动与内存数据见 [PERFORMANCE.md](PERFORMANCE.md)，逐项证据见 [VERIFICATION.md](VERIFICATION.md)。

## 三套皮肤

<img src="assets/readme/panels.png" width="100%" alt="VOID、AURORA、PORCELAIN 三套面板">

<sub>同一批设备、同一时刻、同样的 150% 缩放。三套面板的宽高、分组、数字字体与分隔方式都不同。</sub>

- **VOID · 深色工作台**：左侧 01–08 索引栏，等宽数字、全大写小标签、2px 红色刻度；面板是单列仪表列表，悬停才浮现置顶与隐藏。
- **AURORA · 浅色玻璃**：两列设备卡，发丝边、轻投影、无硬分隔线；蓝色只出现在环、星标与充电位。
- **PORCELAIN · 纸白收据**：纸白底、衬线数字、双线外框、点线分隔、撕裂边；像一张刚打印出来的电量小票。

> 三套皮肤共享同一份设备事实与同一套表面规则；换肤只换文档，不重开窗口、不位移、不闪白，并保留当前分区。

## 项目细节

<details>
<summary><b>图标 + 数字：类型水印与休眠</b></summary>

<img src="assets/readme/chips.png" width="100%" alt="三套皮肤的任务栏芯片：类型轮廓水印、休眠空心环、充电闪电与满电勾">

<sub>150% 真实界面截图的 1:1 裁切；放大图为 NEAREST 3×。左起：休眠的鼠标 85%、休眠的键盘 77%、满电的耳机 100%。</sub>

芯片不是「一个图标加一个百分数」。品牌标在左，数字在中间，数字背后压着一枚 21px 的设备类型轮廓——鼠标、键盘、耳机、手柄各一副外轮廓，17% 墨，只放在右端。同尺寸的 logo 与轮廓放在一起会缠成一团，所以类型提示退到数字背后：先认类型，再读数字。

休眠是一等状态，不是「读不到」：修饰降到 38%，数字保留最后一次真实读数，左上角亮起 4px 空心环；充满画勾，充电画闪电，读不到才显示 —。三套皮肤用三种排印画同一件事：VOID 等宽数字 + 2.5px 直尺；AURORA 细体数字 + 1px 连续弧；PORCELAIN 衬线数字 + 1px 墨线。水印、空心环、闪电与勾都是绝对定位层，不占槽位宽度。

</details>

<details>
<summary><b>通知区托盘</b></summary>

<img src="assets/readme/tray-icons.png" width="72%" alt="三套皮肤的 24px 托盘设备图标">

<img src="assets/readme/brand-marks.png" width="100%" alt="品牌标在深色与浅色任务栏下的墨色与四档电量色">

<sub>真实的 24px 图标，由 `--dump-icons` 从运行中的 VOV 导出；放大为 NEAREST 2×。</sub>

- 应用图标是 24px 的幽灵 + 闪电；设备图标把品牌标记当进度条，三档电量色：≤20% 红、21–50% 黄、51–100% 绿。
- 充电时标记缩到 18px，右上角浮一枚闪电；读不到电量只画底色，tooltip 显示 —。
- 三套外框：VOID 无框、AURORA 细环、PORCELAIN 双线方框；没有品牌标记的设备用统一的圆角方框 + 横杠。
- 设备图标默认在 Windows 溢出区，可在设置 01 页逐台打开；右键菜单只有五项：立即刷新 / 开机自启 / 任务栏位置 / 设置 / 退出。

</details>

<details>
<summary><b>品牌标</b></summary>

<img src="assets/readme/brand-marks-list.png" width="100%" alt="VOV 品牌标一览：75 个品牌在深色与浅色任务栏下的墨色">

<sub>75 个品牌，深色与浅色任务栏各一套墨色；每个标记都来自产品实际绘制的那份 24×24 路径。</sub>

- 9 个品牌用官方简化标（Simple Icons，CC0 图形数据）：ROG 眼、罗技 G、雷蛇、赛睿靶、Xbox、PlayStation、微软四方、森海塞尔、Poly。
- 其余 66 个按官方图逐像素描摹成 24×24 单色矢量：任天堂双 Joy-Con、海盗船的帆、金士顿的头、Wooting 的框、HHKB、Realforce、IQUNIX、VGN、Finalmouse、Keychron、珂芝、NewMen……不手绘近似。
- 每个标是一条 24×24 路径，没有背景、渐变与嵌入位图；`assets/brand-svg/` 给了三套导出：`<id>.svg`（`fill="currentColor"`）、`light/`（深墨）、`dark/`（浅墨）。
- 芯片、面板、设置、小组件与托盘共用同一条路径：`app/ui/brand-marks.js` 是唯一来源，`tools/build-band-marks.mjs` 与 `tools/build-tray-marks.mjs` 分别生成带区与托盘位图。

</details>

<details>
<summary><b>面板</b></summary>

- 搜索（Ctrl+K）；置顶没有数量上限，后置顶的排在上面，再点一次取消并回到原位置，顺序写进状态文件。
- 改名（最多 32 字符）、隐藏 / 恢复显示、忘记设备；隐藏设备留在「未在任务栏显示」分组里，不会消失。
- 逐台开关托盘 / 任务栏 / 小组件三个表面；在线、休眠、隐藏分组。
- 点击面板外、Esc、面板自己的 × 关闭。置顶只影响面板列表；任务栏与小组件仍按设备表顺序画，避免两个表面各说一套。

</details>

<details>
<summary><b>桌面小组件</b></summary>

<img src="assets/readme/widget-forms.png" width="100%" alt="VOID 的六种小组件形态真实预览">

<img src="assets/readme/widget-void.png" width="46%" align="right" alt="VOID 多设备小组件在桌面上的样子">

六种形态：多设备、环形刻度、柔角方块、横向胶囊、经典电池、轻盈数字；三种尺寸 S / M / L（0.8 / 1 / 1.25），最多 4 台。

- 四种落点：卡片窗 / 任务栏上方居中 / 屏幕右侧 / 右上角悬浮数字标；固定落点不可拖。
- 自由拖动按 8px 网格吸附，工作区钳制，越界回弹；位置跨重启记住。
- 锁定、鼠标点穿、充电动效三个开关；4 个内置像素角色，情绪随主设备状态，也可导入自己的 PNG / GIF / WebP / JPEG（≤4 MB）。
- 透明、无边框、不抢焦点、不进 Alt+Tab；静止零帧。

</details>

<details>
<summary><b>设置、向导与通知</b></summary>

| 表面 | 细节 |
| --- | --- |
| **设置 8 页** | 我的设备 / 外观 / 小组件 / 提醒 / 读取 / 通用 / 统计 / 关于；三套皮肤各自一套结构，窗口统一 1120×780 |
| **适配向导** | 选设备 → 选方式（估算 / 抓包 / AI）→ 验证；估算值标 estimated，真实读数之后覆盖 |
| **通知** | 低电量 / 充满 / 充电中三类各自开关，6 小时记忆跨重启；文案不用 emoji，只说事实与下一步 |
| **悬停标签** | 名字 · 电量 · 状态；三套皮肤三种墨色；原生小窗，指针停在芯片上就会出 |

</details>

<details>
<summary><b>识别与读取</b></summary>

四条读取路径都在 Rust 侧，协议解析可以无硬件单测；只发查询报文，不写设备。

| 路径 | 传输 | 查询与解析 |
| --- | --- | --- |
| **ASUS Omni** | ROG 夜魔 X / 战刃 3 AP，2.4G，`0xFF00` 键盘、`0xFF01` 鼠标 | 14 字节厂商报告，配对 PID `0x1C25` / `0x1A72`；必须用 `FILE_FLAG_OVERLAPPED` 读 |
| **西伯利亚 T7** | 36F9:F008，`0xFF00` | `55 65 00`，300 ms 超时，byte[3] 电量 |
| **西伯利亚 T7 GT** | 36F9:F009，`0xFF90` | `55 10 01 00`，900 ms 超时，byte[7] 电量；链路断开的空包判为在供电 |
| **罗技 HID++ 2.0** | `0x1000` / `0x1001` / `0x1004` | 字节级解析与单测 |
| **Windows 蓝牙电池** | 标准蓝牙电池属性 `{104EA319-6EE2-4701-BD47-8DDBF425BBE5}` | 只接收有 HID / 音频 profile 或名字像外设的设备，手机不进列表 |

读取节奏：常规 1 / 5 / 15 / 30 分钟，充电行 1 分钟，全部休眠时放慢一倍；ASUS 两个通道单独轮询（有人在用键鼠 500 ms，空闲 2 s）；HID 插拔立刻读，随后按 0 / 250 / 700 / 1500 / 3500 / 7000 ms 追读。

<img src="assets/readme/status.png" width="100%" alt="VOV 状态词汇：正常、电量偏低、充电中、满电、已休眠、正在连接、读不到、未连接">

<sub>状态是读数的上下文，不是装饰。没有可信读数时显示 —，永远不写 0%。</sub>

充电识别：设备自己报「不在充电」时当次采样就退出充电 / 满电；没有充电位的硬件靠「6 小时内上升 ≥1 个百分点、至少 2 次采样且间隔 ≥60 秒」推断；下降永远不会产生「正在充电」。

</details>

<details>
<summary><b>启动与常驻</b></summary>

任务栏电量区由 GDI+ 直接绘制，三套皮肤 × 四种形态全部原生重绘，不常驻 WebView2；换肤、换边、缩放或 Explorer 重启后先用上一帧像素铺上，再更新。创建与重挂时都会解绑输入法上下文。

启动时序、内存与空闲 CPU 的实测数据见 [PERFORMANCE.md](PERFORMANCE.md)。

</details>

## 快速开始

| 下载 | 说明 |
| --- | --- |
| [VOV 免安装包](https://github.com/OneStar1107/VOV/releases/latest) | 解压到任意目录，双击 `vov.exe`；免管理员、无服务、不写设备设置 |

Windows 10 / 11 x64，需要系统自带的 **WebView2**（Windows 11 自带；Windows 10 一般也已随 Edge 安装）。

1. 解压 zip，双击 `vov.exe`。
2. 第一次启动自动扫描已连接的外设，任务栏与托盘随即出现。
3. 托盘右键 → 设置；或左键托盘打开面板。
4. 在 01 页逐台决定托盘 / 任务栏 / 小组件，在 02 页选形态、位置与皮肤。

- 只允许一个实例：再次启动会直接退出，不会出现两套任务栏带。
- 开机自启在托盘右键或设置 06 页打开；卸载在「设置 → 应用 → Void Of Voltage」，`%APPDATA%\VOV` 保留偏好与设备名。
- 安装包没有代码签名，其他电脑首次运行可能出现 SmartScreen「未知发布者」，点「仍要运行」即可。

## 从源码构建

~~~powershell
# 工作目录：app/src-tauri
cmd /c "E:\sdk-nuget\build-vov.bat build --release"
# 产物：target/release/vov.exe + 同目录 deskband11lib.dll
npx @tauri-apps/cli build --bundles nsis
~~~

- 需要 Rust MSVC 工具链、Visual Studio 2022 C++ 生成工具、Windows 10/11 SDK。
- `cargo test --workspace` 覆盖外壳与 `vov-core`（`vov-core` 不依赖 Tauri，可单独测）；`node tools/linkage-check.mjs` 校验三套皮肤、三套菜单、偏好与 i18n 的联动。
- 数据合同由 `app/data/*.json` 提供，由 `design/prototypes/core.js` 经 `tools/extract-data.mjs` 生成，不要手改。
- 本地验收钩子：`--boot-trace`、`--settings=<page>`、`--panel=<skin>`、`--widget=<form>`、`--band-align=left|center|right`、`--dump-icons=<dir>`、`--report`。

## 文档地图

| 文档 | 内容 |
| --- | --- |
| [ARCHITECTURE.md](ARCHITECTURE.md) | 目录、模块边界、窗口闸门、数据流 |
| [PERFORMANCE.md](PERFORMANCE.md) | 启动时间线、内存与空闲 CPU、WebView2 的下限 |
| [VERIFICATION.md](VERIFICATION.md) | 命令、证据与已知差异 |
| [ACCEPTANCE.md](ACCEPTANCE.md) | 验收说明书：怎么启动、什么算成功、什么算失败 |
| [CHANGELOG.md](CHANGELOG.md) | 每个版本里用户能感知的变更 |
| [SECURITY.md](SECURITY.md) | 漏洞报告、只读边界、更新校验 |
| [RELEASING.md](RELEASING.md) | 版本号、构建、打包、打标签、发 Release |
| [LICENSE](LICENSE) / [TRADEMARK.md](TRADEMARK.md) | GPL-3.0 代码许可与品牌资产边界 |

## 隐私与安全

- **只读**：只发查询报文，不写灯效、DPI、回报率、宏或固件。
- **免管理员、无服务、无驱动**：HID 查询在当前用户会话完成；任务栏带通过 Deskband 挂进 Explorer。
- **零遥测**：没有统计、没有崩溃上报、没有后台网络请求。
- **唯一联网**：启动时一次 GitHub Release API 查询（可在设置关掉）；「检查更新」下载我们自己发布的 `win64.zip`。
- **数据在本机**：`%APPDATA%\VOV\state.json` 保存偏好、设备名、隐藏 / 置顶、日志与通知记忆；删除该目录即清空。
- **不做的事**：不截屏、不读聊天内容、不扫描其他目录、不写设备设置。

发现安全问题请发邮件到 hyx110702@163.com，不要在公开 issue 里放凭据或私有源码。细节见 [SECURITY.md](SECURITY.md)。

## 许可

代码按 [GNU General Public License v3.0](LICENSE) 发布，SPDX 标识 `GPL-3.0-only`；分发修改版时须保留许可与版权声明，并以同一许可公开对应源代码。

名称、Logo、wordmark、应用图标与截图**不随代码授权**，仍保留所有权利；GPL 不授权商标。二次分发修改版时须移除并替换这些品牌资产，见 [TRADEMARK.md](TRADEMARK.md)。

**名字**：正式名称是 `Void Of Voltage`；仓库、标签、资产文件名与日常描述统一用简称 `VOV`。文档与界面首次出现写 `Void Of Voltage（VOV）`，之后一律用 VOV——只有法律文件、安装包产品名和窗口标题保留全名。

第三方依赖各自沿用其原有许可。有公开简化标的品牌使用 Simple Icons 的图形数据（CC0），其余品牌使用 VOV 自己画的几何字标；两者都是各厂商商标，只用于标明设备属于哪个品牌。

---

Made by [OneStar1107](https://github.com/OneStar1107) · [GPL-3.0-only](LICENSE)
