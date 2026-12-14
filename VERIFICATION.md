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
- Release：<https://github.com/OneStar1107/VOV/releases/tag/v0.9.4.1.0.4>（待发布后核对 GitHub digest）。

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

Release：<https://github.com/OneStar1107/VOV/releases/tag/v0.9.4.1.0.2>（tag → c38cdad）。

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

Release：<https://github.com/OneStar1107/VOV/releases/tag/v0.9.4.1.0.1>（tag 指向 677abd7）。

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
- [x] About 的 homepage 指向 latest release（https://github.com/OneStar1107/VOV/releases/latest）
- [ ] 卸载回归（会删除程序目录与开始菜单项，保留 %APPDATA%\VOV）

Release：<https://github.com/OneStar1107/VOV/releases/tag/v0.9.4.0.1.4>（tag 指向 1762fd1）。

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

## 验收说明书


给拿到 VOV 安装包或压缩包的人。看完这一份，三个问题都有答案：**怎么启动它**、**看到什么算成功**、**看到什么算失败**。

不需要读代码，也不需要命令行基础——第 6 节是给排查问题的人留证据用的。

判定只有三种：**通过**、**不通过**、**不判**（本说明书不覆盖的情况，见第 5 节）。没有「大概没问题」这一档。

---

### 1. 怎么启动

### 1.1 安装版（推荐）

1. 双击安装包，装完**不需要重启**。
2. 打开安装目录里的 `vov.exe`。本机实测路径是 `E:\Void Of Voltage\vov.exe`；安装时选在哪，就在哪。
3. 想让它登录后自动起：托盘右键勾选「开机自启」，或安装时勾选。它会写一条注册表启动项 `"<安装目录>\vov.exe" --autostart`。
4. 安装目录里的 `deskband11lib.dll` **不能删**。任务栏电量带靠它挂进 Explorer；删了只剩托盘图标和面板。

不需要管理员权限，不装系统服务，不装驱动。第一次启动会向 GitHub 请求一次更新检查（只查版本，不上传任何东西）；离线时静默失败，不影响读数。想关掉：**设置 → 通用 → 更新**。

### 1.2 便携版（zip）

解压到任意目录（中文路径可用），双击 `vov.exe`。**必须**和 `deskband11lib.dll` 在同一个目录，否则任务栏带不会出现。

### 1.3 已经开着一份？

VOV 只允许运行一份。第二次双击会立刻退出——这是设计，不是崩溃，也不会出现两个托盘图标。要重开，先**托盘右键 → 退出**。

### 1.4 确认它真的在跑

- 任务管理器 → 详细信息：有 `vov.exe`（正常会有几个 `msedgewebview2.exe` 子进程，那是界面）。
- 通知区域：出现 VOV 图标。深色任务栏上是浅色幽灵+闪电，浅色任务栏上是深色版本。
- 第一次启动图标可能落在溢出区（`^`）：这是 Windows 的收纳规则，拖到任务栏上即可，不是故障。

---

### 2. 看到什么算成功

### 2.1 三条硬门槛（任何一条不成立 → 不通过）

1. 托盘出现 VOV 应用图标，且 Windows「其他系统托盘图标」列表里**只有一条** VOV。
2. 任务栏出现电量芯片（每侧最多 4 枚），每枚显示设备类型轮廓水印和**真实电量百分比**。
3. 任何界面都**不出现 `0%`**。读不到就显示 `—`。

### 2.2 启动速度

release 构建、2560×1600 @150%、本机实测（不同版本略有差异，参考量级）：

| 里程碑 | 参考值 |
| --- | --- |
| 托盘图标出现 | ≤ 100 ms |
| 任务栏带出现 | ≤ 700 ms |
| 芯片首帧 | ≤ 1.5 s |
| 第一条真实读数 | ≤ 2 s（设备在睡觉时更久，见 2.4） |

冷启动到看见芯片正常在 1 秒上下。**超过 5 秒仍然空白，按第 3 节查。**

### 2.3 界面（逐项点一遍）

- **左键托盘图标** → 面板打开，列出全部设备。点空白处或别的窗口，面板自动关闭。
- **右键托盘图标** → 菜单五项：立即刷新 / 开机自启 / 任务栏位置 / 设置 / 退出 VOV。
- **面板齿轮** → 设置窗口，左栏 8 页：我的设备、外观、小组件、提醒、读取、通用、统计、关于。
- **外观页换皮肤**：点另一套皮肤后不闪白、不跳窗、不重新居中，换完仍停在外观页。三套皮肤（VOID / AURORA / PORCELAIN）结构不同，不是换颜色。
- **Esc 关闭设置**；顶栏可以拖动窗口。
- **悬停任务栏芯片**：约 1 秒内出现标签「名字 · 电量 · 状态」，移开后收起。
- **关于页**：版本号与你下载的 Release 标题一致；内存读数是单进程私有工作集（约 10 MB 量级）；空闲 CPU 在任务管理器里接近 0。

### 2.4 读数语义（VOV 的核心，逐条对照）

| 情况 | 应该看到 |
| --- | --- |
| 设备正常应答 | 名字 + 真实百分比 + 类型水印 |
| 设备不应答 / 睡着 | 保留上次读数并变暗，不归零 |
| 正在充电 | 闪电标记；充满显示勾 |
| 有线或底座供电但电量读不到 | 如实报「已通电」，不编一个百分比 |
| 刚断线又重连（T7 GT 约 9 秒） | 显示「正在连接」，不是旧数字 |
| 协议不支持 / 读不到 | `—` |

### 2.5 资源占用（任务管理器）

| 指标 | 通过线 | 实测参考 |
| --- | --- | --- |
| 空闲 CPU（vov.exe 与子进程合计） | ≤ 1% | 约 0.1% |
| 内存（同上，私有工作集合计） | ≤ 120 MiB | 约 94 MiB |
| 静止时 | 不持续重绘、不常驻轮询 | 任务栏心跳日志 15 秒 0 行 |

### 2.6 退出与重启

托盘右键 → 退出：进程消失、任务栏芯片消失、托盘图标消失。再启动一次能正常起来，不残留第二份实例。

---

### 3. 看到什么算失败

按症状查。最后一列是**先做什么**，不需要看代码。

| 症状 | 说明 | 先做什么 |
| --- | --- | --- |
| 双击没反应，托盘也没有图标 | 已有一份在跑，或 WebView2 缓存坏了 | 任务管理器看有没有 `vov.exe`：有就结束它；没有就删 `%LOCALAPPDATA%\com.vov.desktop\EBWebView` 再启动 |
| 托盘有图标，任务栏没有芯片 | 任务栏带没挂上（历史上是提权启动导致） | 用普通权限启动；看 `%LOCALAPPDATA%\VOV\band.log` 有没有 `band-attached` |
| 任何位置出现 `0%` | 违反硬约束 | 记下设备名与截图，报问题 |
| 插着设备但列表是空的 | 设备枚举或协议读取失败 | 运行 `vov.exe --report`（见第 6 节），把输出附上 |
| 电量明显偏错（例如西伯利亚 T7 GT 显示 87 而官方软件 100） | 走错了查询命令，停在接收器缓存值 | 报问题，附 `--report` 输出与设备型号 |
| 面板或设置是白窗、点不动 | WebView2 卡死 | 结束进程重开；仍然白窗就删 `EBWebView` 缓存 |
| 换皮肤时闪白 / 窗口跳位 / 黑屏 1–2 秒 | 换肤链路回归 | 报问题，附录屏或截图 |
| 悬停芯片永远不出现标签 | 悬停标签链路断 | 用 `vov.exe --hover-debug` 启动，看 `hover.log` 里有没有 `shown=` |
| 芯片压住开始按钮 / 时钟 / 通知区 | 任务栏几何回归 | 报问题，附分辨率与缩放比例 |
| 空闲 CPU > 2% 或内存 > 200 MiB | 轮询或动画回归 | 报问题，附任务管理器截图 |
| 第二次启动出现两个托盘图标 | 单实例失效 | 报问题 |
| 通知文案带 emoji、中英混排或促销口气 | 文案规则回归 | 报问题，附截图 |

### 3.1 三条红线

出现任意一条即判**不通过**，不需要再讨论性能或外观：

1. 界面显示 `0%`。
2. 有假按钮：点了没反应，或假装成功。
3. 需要管理员才能用，或写了设备设置（灯效 / DPI / 回报率 / 宏）。

---

### 4. 不算失败（别误判）

- 启动后 1–2 秒内芯片还没出来：设备正在应答，协议读取有等待。
- 某台设备变暗、显示上次电量：它睡着了，这是设计。
- 西伯利亚 T7 GT 显示「正在连接」约 9 秒：2.4G 链路在重建。
- 一台可读设备都没有时任务栏空着：不画假芯片。
- 通知没弹出来：可能被 Windows 专注助手或通知设置拦了，用 `vov.exe --notify-test` 对照。
- 更新检查失败：离线或 GitHub 不可达，不影响电量读取。
- 第一次启动托盘图标在溢出区：Windows 的收纳规则，拖出来即可。

---

### 5. 本说明书不覆盖

以下情况没有实机证据，**不作为通过或不通过的依据**。遇到时只需要如实记录现象，不要下结论：

- 双显示器。
- 100% / 125% / 175% 等缩放（本机只在 150% 验过）。
- 屏幕阅读器。
- 真实人手插拔线缆的时序（自动化证据来自系统消息注入）。
- 不在支持列表里的设备（ASUS Omni、西伯利亚 T7 / T7 GT、罗技 HID++、Windows 蓝牙标准电量；见 RUN.txt）。

---

### 6. 留证据（可选，30 秒）

不是为了修 bug，是为了让问题可复现、可回溯。

1. **导出设备表**：在安装目录执行

   ```text
   vov.exe --report > %TEMP%\vov-report.txt
   ```

   它**不用关掉正在运行的 VOV**，直接打印设备表并退出（正常 exit 0）。每行是 Tab 分隔的：名字、连接方式、状态、电源、标准码、标签。输出形如：

   ```text
   <设备名>	rf	ok	unknown	201-2	2.4G 无线连接	201-2 2.4G 无线连接
   ```

2. **日志目录**：`%LOCALAPPDATA%\VOV\`
   - `boot.log`：启动打点，需要加 `--boot-trace` 启动。
   - `band.log`：任务栏带。
   - `hover.log`：悬停标签，需要加 `--hover-debug` 启动。

3. **状态文件**：`%APPDATA%\VOV\state.json`。删掉整个 `%APPDATA%\VOV` 目录等于恢复出厂设置（偏好、设备名、隐藏/置顶、通知记忆一起清掉）。

4. **开发者自检**（源码检出）：`cargo test --workspace` 与 `node tools/linkage-check.mjs`；逐项证据在 [VERIFICATION.md](VERIFICATION.md)，启动数字在 [PERFORMANCE.md](PERFORMANCE.md)。

---

### 7. 回执模板

复制填写，比一整段描述更好定位问题：

```text
版本（关于页）：
Windows 版本 / 缩放：
安装版还是便携版：
连接了哪些设备：

硬门槛：1 托盘图标 [通过/不通过]  2 任务栏芯片 [通过/不通过]  3 无 0% [通过/不通过]
启动到看见芯片大约多久：
空闲 CPU / 内存（任务管理器）：
失败的症状与复现步骤：
附件：--report 输出、日志、截图
```

---

判定示例：三条硬门槛全过、启动 ≤ 2 秒、读数语义对、资源在通过线内、退出干净 → **通过**。
任何一条硬门槛失败，或出现 3.1 的红线 → **不通过**。落在第 4 节或第 5 节里的现象，记录但不判。
