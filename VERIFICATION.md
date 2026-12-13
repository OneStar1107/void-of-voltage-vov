# 验证记录

## 2026-12-13 · 0.9.4.1.0.4

环境：Windows 11 26H2，2560×1600 @150%，release 构建，3 台已连接设备（ROG 夜魔 X、ROG 战刃 3 AP、西伯利亚 T7 GT）。

### 自动检查

| 检查 | 结果 |
| --- | --- |
| cargo test --workspace | 68 + 26 + 187 + 37 + 9 = **327 passed, 0 failed** |
| node tools/linkage-check.mjs | **20 / 20 passed**（band-contract 增加 owner/非置顶/点击补位规则） |
| cargo check --workspace | 通过（仅 deskband11lib 未使用依赖警告，旧账） |

### 层级与点击

- 0.9.4.1.0.3 的 topmost 带区会让 `Shell_TrayWnd` 进入 **band 6（MOGO）**：topmost 时 band band=0、tray band=6，带区不可见；去掉 topmost 并设 owner 后 band/tray 都是 **band 1**。
- 实测 `GetWindow(VovBandHost, GW_OWNER) = Shell_TrayWnd`；点击开始、托盘、时钟、应用图标时以 16ms 采样，未出现被遮挡样本（0 次）。
- Explorer 重启后 VOV 进程存活，带区重新落位并可见。
- 隐藏面板不再留下 APPWINDOW 任务栏按钮（EX 0x198，含 TOOLWINDOW；启动后前台仍是用户原窗口）。

### 贴边与避让

- 右侧：盒 1394..2102（708×48px）；最后一枚轨道墨止于 2101，「显示隐藏的图标」按钮边框 2103，光学间隙 **2px**。
- 左侧：盒 12..1179；轨道墨 1178，Start 1180，间隙 2px。
- 几何单测：90 DIP 仍画 1 枚；78 DIP 返回 None（隐藏）；4→3→2→1 的 fit_count 不变。
- 0.9.4.1.0.3 的 20 应用按钮实测（空当 78 DIP → hide、hits 清空、关闭后恢复）仍是本阈值的下界证据；0.9.4.1.0.4 未重新凑满 20 个应用按钮，只做了 90/88/78 DIP 的确定性单测。

### 发版

- 安装：静默覆盖安装到 `E:\Void Of Voltage`，注册表 DisplayVersion = **0.9.4.1.0.4**；安装后的 vov.exe SHA-256 = `9fc2d538743028a79d6588ebd9fc55da1ea52f56861ef65e8790e8085f6030fb`，与 target\release\vov.exe 一致。
- 开机自启：`"E:\Void Of Voltage\vov.exe" --autostart`。
- zip：5,112,032 字节，扁平 10 文件（含 TASKBAR-BAND-CONTRACT.md），sha256 `e8de1432b3658439f25f7c3f1acda5e5f1b101edafadbd81332d33ebae81d911`。
- setup：3,827,457 字节，sha256 `2c730aded572f8247fd68a726cd9205d6d8d3b96e92625b22ebd5ab50548b7f8`。
- Release：<https://github.com/OneStar1107/void-of-voltage-vov/releases/tag/v0.9.4.1.0.4>（待发布后核对 GitHub digest）。

## 2026-12-13 · 0.9.4.1.0.2

环境：Windows 11，2560×1600 @150%，release 构建，3 台已连接设备（ROG 夜魔 X、ROG 战刃 3 AP、西伯利亚 T7 GT）。

### 自动检查

| 检查 | 结果 |
| --- | --- |
| cargo test --workspace | 63 + 25 + 187 + 37 + 9 = **321 passed, 0 failed** |
| node tools/linkage-check.mjs | **18 / 18 passed**（新增 band-contract：Rust / JS / 文档三处 slot 表一致） |
| node tools/verify-band-matrix.mjs | **36 / 36 passed**（3 皮肤 × 4 形态 × 3 对齐） |

### 任务栏盒契约

- 实测盒：733×48 px @ (1359,1540)，DIP 488.7×32；右缘 2092，通知区左缘 2104，差 12px = 8 DIP；y = 任务栏顶 1528 + 12px。
- 36 组几何矩阵逐项断言：盒宽 = 区域宽；左/中/右首末件分别 6 DIP / 居中 / 盒宽-6；每件垂直中心 = 16 DIP；1..4 台都不裁切。
- 深浅两套任务栏各 3 皮肤 × 4 形态截图：24 张，保存在本地 .dsh-meow/band-matrix（不进仓库）。
- 覆盖窗：顶层 WS_EX_LAYERED | NOACTIVATE | TOOLWINDOW | TRANSPARENT，HWND_TOPMOST；任务栏自动隐藏时收起；Explorer 重启后 1.5s 看门狗重新落位。

### 深浅模式

- 浅色系统下实拍：PORCELAIN 设置「外观」1702×1183、PORCELAIN 面板 480×480、三皮肤托盘菜单、悬停标签 296×45、浅色任务栏带 12 张。
- 修复：浅色文字 token（aurora --mut 3.62→6.33、porcelain --mut 4.12→6.23 等）、状态色、电池/环形水位、焦点环、输入框边框、滚动条、皮肤卡边框；VOID 品牌标 100 处硬编码 fill 改 currentColor。
- 主题已恢复为原值（SystemUsesLightTheme=0）。

### 发版检查

- [x] 安装包静默安装到 E:\Void Of Voltage，注册表 DisplayVersion = 0.9.4.1.0.2；安装后的 vov.exe SHA-256 与 target\release\vov.exe 一致（A1C3B5EA…）
- [x] 安装后任务栏带实测：83 / 76（休眠）/ 100，右对齐到通知区前 12px，垂直居中
- [x] 悬停标签实测：DPI 感知光标移到第三枚芯片（2047,1564），hover.log 出现 under=hid-36f9… 与 shown=hid-36f9…
- [x] zip 5,112,687 字节，扁平 9 文件（含 TASKBAR-BAND-CONTRACT.md），sha256 c2923d2b…
- [x] Release 资产 sha256（zip c2923d2b… / setup 8239c168…）与本地一致
- [ ] 卸载回归（保留 %APPDATA%\VOV）

Release：<https://github.com/OneStar1107/void-of-voltage-vov/releases/tag/v0.9.4.1.0.2>（tag → c38cdad）。

## 2026-12-13 · 0.9.4.1.0.1

环境：Windows 11，2560×1600 @150%，release 构建，3 台已连接设备（ROG 夜魔 X、ROG 战刃 3 AP、西伯利亚 T7 GT）。

### 自动检查

| 检查 | 结果 |
| --- | --- |
| <code>cargo test --workspace</code> | 63 + 22 + 187 + 37 + 9 = **318 passed, 0 failed** |
| <code>node tools/linkage-check.mjs</code> | **17 / 17 passed**（中英 key 305 / 305；新增 native-band 两项） |
| <code>cargo check -p vov</code> | 通过，无警告 |

### 任务栏带区（原生）

- 窗口：<code>VovBandHost</code>，<code>Shell_TrayWnd</code> 的分层子窗口，release 实测 rect 482×48 @ (1380,1528)，exstyle = <code>WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT</code>。
- 逐像素透明：把带区 <code>ShowWindow(SW_HIDE)</code> 前后采样芯片之间的 6 个点，颜色完全相同（<code>#232932 / #24272F / #25252C / #25262F / #222933 / #232831</code>，Δ=0），证明是逐像素 alpha 合成而不是不透明贴片。
- 首帧：窗口 43–92 ms；像素准备好 22–57 ms（首次 630×81 绘制 14 ms，之后 0–2 ms）；挂进任务栏的布局回执 1.08–1.35 s。
- 缓存：Explorer 重启后 <code>band-cache-hit</code> 7 ms、0 次重绘；<code>--band-no-cache</code> 对照为 1 ms 渲染 + 3 次后续渲染。
- 形态/皮肤：3 皮肤 × 4 形态 × 深色全部真机截图；浅色任务栏下 3 皮肤截图；与设置页 VOVBand 预览逐张对照。
- 悬停：真实光标停在芯片上，标签显示「ROG 战刃 3 AP · 83% · 已休眠」，位置在芯片正上方；移开后收起。
- 换边/重建：<code>--band-side=left|right</code> 同进程重建，只有一个 <code>VovBandHost</code>；Explorer 重启后带区重新出现，不重复。
- 输入法：创建时 <code>himc 0x34e106ed → 0x0</code>，重挂后复检 <code>0x0</code>；ctfmon / TextInputHost 的启动前后差值为 −0.02 [−0.47..0.00] MiB（基线）与 0 [−0.02..0.00] MiB（原生），属于噪声。
- 内存：启动 8 秒后整树私有工作集 **119.9 → 94.2 MiB**，WebView2 渲染进程 **2 → 1**（剩下的一个是面板）。
- 空闲：15 秒内 <code>band.log</code> 新增 0 行；整树 CPU 0.07%（20 逻辑核口径）。

### 界面证据

12 张深色形态（3 皮肤 × 4 形态）、3 张浅色芯片、1 张悬停标签、1 张设置「外观」页，全部来自最终 release 构建的真机截图（保存在本地验证目录，不进仓库）。

### 发版检查

- [x] 安装包静默安装到 <code>E:\Void Of Voltage</code>，注册表 DisplayVersion = 0.9.4.1.0.1；启动后带区是 <code>VovBandHost</code> 原生窗口，About 页显示 0.9.4.1.0.1
- [x] zip 解压即用（9 个扁平文件，解压直接得到 <code>vov.exe</code> + <code>deskband11lib.dll</code>）
- [x] Release 附件 SHA-256 与 GitHub digest 一致（zip e334ff5b…，setup 475e35c9…）
- [ ] 卸载回归（会删除程序目录与开始菜单项，保留 %APPDATA%\VOV）
- [x] 安装后 Run 键仍为 <code>"E:\Void Of Voltage\vov.exe" --autostart</code>

Release：<https://github.com/OneStar1107/void-of-voltage-vov/releases/tag/v0.9.4.1.0.1>（tag 指向 677abd7）。

## 2026-12-12 · 0.9.4.0.1.4

环境：Windows 11，2560×1600 @150%，release 构建，5 台已连接设备（ROG 夜魔 X、ROG 战刃 3 AP、西伯利亚 T7 GT、Xbox 无线手柄、飞智 BS2 Pro）。

### 自动检查

| 检查 | 结果 |
| --- | --- |
| <code>cargo test --workspace</code> | 49 + 187 + 37 + 9 = **282 passed, 0 failed** |
| <code>node tools/linkage-check.mjs</code> | **15 / 15 passed**（中英 key 305 / 305） |
| <code>node --check</code> 修改过的 UI 脚本 | rp.js / taskbar.js / widget-common.js / settings-void.js 通过 |
| <code>cargo check --workspace</code> | 通过，只有 3 条既有的 dead_code 警告 |

### 启动证据

同一份 exe、同一台机器、连续三次：

- <code>process-age</code> 18–55 ms
- <code>tray-ready</code> 30–40 ms
- <code>band-attached</code> 356–397 ms
- <code>page:band-paint</code> 461–538 ms
- <code>widget-shown</code> 0.9–1.0 s
- <code>discover-prefetch</code> 0.75–0.89 s

完整时间线见 [PERFORMANCE.md](PERFORMANCE.md)；图见 <code>assets/readme/startup.png</code>。

### 界面证据

以下图片都在 <code>assets/readme/</code>，由真实窗口截图/裁剪生成：

| 文件 | 内容 |
| --- | --- |
| <code>hero.png</code> | 三套皮肤的“我的设备”页 |
| <code>demo.gif</code> | 三套皮肤 × 我的设备 / 外观 / 小组件 |
| <code>panels.png</code> | 三套面板结构 |
| <code>widget-forms.png</code> | VOID 六种小组件形态 |
| <code>widget-void.png</code> | 桌面上的 VOID 多设备小组件 |
| <code>tray-icons.png</code> | 三套皮肤的 24px 托盘设备图标 |
| <code>brand-marks.png</code> | 73 个品牌标在深色 / 浅色任务栏下的墨色与四档电量色（托盘真实 24px 位图） |
| <code>brand-marks-list.png</code> | 73 个品牌标带名字的一览，深色 / 浅色各一套 |
| <code>status.png</code> | 八种状态词汇 |
| <code>startup.png</code> | 冷启动时间线 |
| <code>about.png</code> | 关于页的版本、体积、内存、CPU、后台网络与写入次数 |

### 发版检查

- [x] 安装包在本机静默安装、启动（版本 0.9.4.0.1.4，exe SHA-256 9929f589… 与构建产物一致）
- [x] 免安装 zip 解压即用（9 个扁平文件，解压后直接得到 vov.exe）
- [x] README / 中文 / English 的本地链接与图片路径全部存在
- [x] Release 附件 SHA-256 与 GitHub digest 一致（zip 6477c495…，setup bf2aeef0…）
- [x] About 的 homepage 指向 latest release（https://github.com/OneStar1107/void-of-voltage-vov/releases/latest）
- [ ] 卸载回归（会删除程序目录与开始菜单项，保留 %APPDATA%\VOV）

Release：<https://github.com/OneStar1107/void-of-voltage-vov/releases/tag/v0.9.4.0.1.4>（tag 指向 1762fd1）。

> 发版完成后把这一节的复选框按实际结果更新；没有勾的不要写成已验证。

## 未验证 / 已知差异

- **双显示器**：本机只有一块屏；<code>dualScreen</code> 的第二条带区没有实机。
- **非 150% DPI**：125% / 175% 的面板、带区与托盘没有逐像素复测。
- **屏幕阅读器**：用 UI Automation 树核对过控件名称/角色，没有做真人语音转写。
- **真实人手极速连点**：换肤与窗口重建用命令钩子走过同一条路径，没有做人手压力测试。
- **Windows 10 实机**：只在 Windows 11 上验证；WebView2 与任务栏行为可能有差异。
- **罗技 HID++ 实机**：字节级单测通过，本机没有罗技硬件。
- **冷启动第一次**：本轮数字是热缓存连续启动；重启后的第一次启动会受磁盘与登录洪峰影响。
- **双屏 / 非 150% DPI / 运行中缩放**：原生带区只在一台 150% 单屏机器上实测；这几条走同一条重建路径，但没有逐项真机复测。
- **屏幕阅读器**：任务栏带区是非交互显示元素，只保留了 aria 等价物在面板/设置里，没有做真人语音转写。
- **带区即时挂载**：试过不等 Explorer 布局的 <code>attach()</code>，会让带区先出现在左端再跳位，已回退；当前仍等布局回执（1.1–1.3 s）。
