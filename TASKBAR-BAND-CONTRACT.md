# 任务栏电量区 · 盒契约

> 0.9.4.1.0.5 起生效。这份文件是任务栏电量区尺寸、位置、层级与避让的唯一事实源；
> 代码、预览、测试、验收都从这里的数字派生。改这里之前，先读第 6 节。

## 0. 一句话

**盒是任务栏的内容条，不是内容的宽度；芯片贴齐它所面对的 Windows 控件，任务栏弹层不能把整条带区盖掉。**

三套皮肤、四种形态、左右两种落点共用同一个盒；任何改动都不许让盒子缩回内容宽、
贴到任务栏顶边、按皮肤换尺寸，或把芯片画到应用按钮/通知区上面。

## 1. 单位与基准

- 所有数字都是 **DIP**（100% 缩放下 1 DIP = 1px）；渲染时只乘一次 DPI 比例。
- 基准任务栏：Windows 11，48 DIP 厚（150% 下 72px），内容条 32 DIP（48px）。
- 本机验收环境：2560×1600 @150%，3 台设备。

## 2. 盒的规则

| 编号 | 规则 | 数值 / 公式 |
| --- | --- | --- |
| B1 | 盒高 = 任务栏内容条，垂直居中 | 32 DIP；y = (任务栏高 − 盒高) / 2 |
| B2 | 水平区域：左侧 | 任务栏左缘 + 8 DIP → 应用按钮组左缘（0 内缩，芯片贴齐应用组） |
| B3 | 水平区域：右侧 | 应用按钮组真实右缘 + 8 DIP → TrayNotifyWnd 左缘 − 2 px（芯片轨道墨与通知区按钮边框留 2px 光学间隙） |
| B4 | 盒宽 = 区域宽（填满），与内容无关 | 不允许 shrink-to-content；不允许固定 420/543 DIP |
| B5 | 行内边距 | 12 DIP 只用于 fit 预算；行位置：左 = 0，中 = (盒宽 − 行宽) / 2，右 = 盒宽 − 行宽 |
| B6 | 垂直 | 每件在盒高内居中；行高不再单独写死（旧 ROW_H=36 会溢出 32 的盒） |
| B7 | 皮肤 | 盒的尺寸与位置与皮肤无关；皮肤只改墨色、字形、品牌标、水位样式 |
| B8 | 溢出 | 最多 4 台；放不下时按 4→3→2→1 减画，绝不裁切；区域窄于 88 DIP（刚好一枚芯片）时整条隐藏并清空命中矩形 |
| B9 | 层级 | 带区由 Shell_TrayWnd 拥有（owner = 任务栏）且**不置顶**，始终与任务栏同属 band 1 并贴在它上面；单次点击后 16ms × 800ms 快速补位，几何每 500ms 复核；Explorer 重启时随任务栏重建 |
| B10 | 右侧对齐 | 右侧落点只允许右对齐，默认右对齐；菜单只显示「右对齐」，旧状态文件启动时改写 |
| B11 | 全屏 | 前台有真正的全屏窗口（或 shell 报 QUNS_RUNNING_D3D_FULL_SCREEN / QUNS_PRESENTATION_MODE）时整条隐藏并清空命中矩形；退出全屏后一个 500ms 复核周期内恢复 |

**应用按钮组的左右缘从哪来：** Windows 11 的 XAML 任务栏没有为每个应用按钮建 HWND，
`ReBarWindow32` 是遗留容器，实测会少 1–2 枚按钮（2 个按钮时 ReBar 66px、真实组 132px；4 个按钮时
ReBar 132px、真实组 264px）。两条通道：

* **居中任务栏用几何镜像**，不依赖 UIA：组右缘 = 任务栏左 + 任务栏右 − Start 左（实测 2/3/4 枚
  按钮误差 ≤1px，且不受 UIA 卡死影响）。
* **左对齐任务栏用 UI Automation，根是 `Taskbar.TaskbarFrameAutomationPeer` 的子项**（不是
  `Shell_TrayWnd` 全树，也不是按 `TaskListButtonAutomationPeer` 类名抓）：子项顺序就是
  Start → 应用按钮 → 通知区按钮，按「相邻间距 > 半个按钮高」分组，含 Start 的那组即应用组；
  取它的左右缘，外加「组右侧还有什么」的左缘（左对齐任务栏上 Widgets 就夹在应用组和通知区之间）。
  根挂在 frame 上还有一个安全收益：带区自己的窗口是 frame 的兄弟，从 `Shell_TrayWnd` 全树找会把
  UIA 引进 WebView 承载的自有窗口，等于让采样线程去等它正要测量的那个 UI 线程。
* **UIA 采样过期就整条隐藏，不退回 ReBar。** 样本超过 30s 未更新、或从未采到，
  `apps_edge::cached()` 返回 `None`，带区走「没空当」分支隐藏——ReBar 偏短会压住最后一枚
  图标，那正是 0.9.4.1.0.3 的故障。左对齐任务栏上采样周期跟随带区的 500ms 复核，新图标最多被盖住
  一轮；居中任务栏上样本只是交叉验证，5s / 1.5s 足够。

**芯片的“贴齐”以可见墨为准：** 右对齐时最后一枚芯片的轨道（VOID 计量条 / AURORA 弧）画到
盒的右缘，盒右缘 = 通知区左缘 − 2px；左对齐时首枚从盒左缘开始，贴 Start。槽位尾部的 18 DIP
留白只放 17% 水印，不参与“贴齐”的视觉判断。

## 3. 单台尺寸（四形态）

| 形态 | 高 | 槽位宽 VOID | AURORA | PORCELAIN |
| --- | --- | --- | --- | --- |
| chip | 26 | 74 | 78 | 78 |
| capsule | 26 | 92 | 112 | 88 |
| ring | 28 | 28 | 28 | 28 |
| dial | 30 | 30 | 30 | 30 |

- 槽位是“最小预算”；实际宽度取 max(最小宽, 内容实测)，所以 100% + 状态标不会被裁。
- 列间距：VOID 3 / AURORA 6 / PORCELAIN 4 DIP；fit 预算 12 DIP。
- 数字字号：chip 13.0 / 14.0 / 14.5；capsule 12.5 / 13.5 / 13.0；ring 8.6 / 8.9 / 9.1；dial 8.4 / 8.7 / 9.1。
- 品牌标：chip 15 / 16 / 15；capsule 15 / 17 / 16。

## 4. 0.9.4.1.0.2/0.3 的实测故障（为什么有 0.9.4.1.0.4）

| 现象 | 实测 | 根因 |
| --- | --- | --- |
| 打开托盘溢出面板后整条带区消失，关掉也不回来 | Shell_TrayWnd 被 Explorer 抬到 topmost 子带最上；带区无任何通知，只有几何变化时才会重设 z-order | 缺少 z-order 守卫；旧的 1.5s 看门狗只比较位置 |
| 芯片离 Start / 通知区各 21px | 盒右缘再内缩 8 DIP，渲染器再留 6 DIP（12+9=21px @150%） | 双边 inset + 统一行内边距 |
| 右侧左对齐时压住应用图标 | 盒左缘 = ReBar 右缘 + 8 DIP；ReBar 比真实应用组少 1–2 枚按钮 | 用 ReBar 当应用组右缘 |
| 点击开始/托盘/时钟时带区一闪一闪，shell 卡住时长时间不回 | topmost 带区让 Windows 把 Shell_TrayWnd 升到 band 6（MOGO）；任何第三方置顶窗都压不过 band 6，重抬只能等 shell 落回 | 0.9.4.1.0.3 的 `WS_EX_TOPMOST` 与 `HWND_TOPMOST` |
| 托盘项多时仍按 4 台画 | 没有「整条隐藏」的状态，命中矩形留在应用按钮上 | 缺少空间不足分支 |

## 5. 防回归（缺一不可）

1. **渲染单测**（cargo test -p vov-band）：3 皮肤 × 4 形态 × 3 对齐 × 1..4 台，断言
   - 左对齐首件 x = 0±0.5；右对齐末件右缘 = 盒宽±0.5；居中时整行中心 = 盒宽/2±0.5；
   - 右对齐最后一枚的轨道墨到达盒右缘（100% 填充时右缘 6px 内有不透明像素）。
2. **几何单测**（cargo test -p vov）：`contract_edges` 在 150% 真实矩形下给出
   - 右侧 (1326, 2150) 与左侧 (12, 1179)；90 DIP 仍可画一枚，窄于 88 DIP 返回 None；100% 左侧只保留外侧 8 DIP。
3. **对齐单测**：右侧任何保存值都被压成 right；左侧保留 left/center/right，缺省 right。
4. **联动门禁**（node tools/linkage-check.mjs）：band-contract 比对盒规则、owner/非置顶、
   点击补位、隐藏分支；band-chips-are-flush 比对渲染器贴边；right-strip-is-right-aligned
   比对 Rust 钳制 + 三菜单隐藏左/中。
5. **运行时日志**：`vov.exe --band-debug` 写 %LOCALAPPDATA%\VOV\band.log：
   - `place:` 一行给出 region / apps=左..右 / neighbor / tray_left / 盒 px 与 DIP；
   - `hide:` 一行给出原因（全屏 / 任务栏不在 / 没空当）与当时的 quns 值；
   - `z-order:` 一行给出重抬时的 under/root。
6. **实机矩阵**：3 皮肤 × 4 形态 × 3 对齐 × 深/浅两主题；本机至少覆盖
   - 右侧右对齐贴通知区、左侧右对齐贴 Start；
   - 打开溢出面板后芯片仍在；
   - 20 个应用按钮时隐藏、关掉后恢复；
   - 真实光标悬停标签。
7. **看门狗**：`band_host::start_watch` 每 500ms 复核几何并补 z-order；`keep_above_taskbar`
   从桌面顶部向下走，命中带区或任务栏即停；`start_raise_burst` 在每次点击后以 16ms 间隔补位
   800ms；`hidden_for_space` 期间不画、不报命中。
8. **应用组左右缘**：居中任务栏用镜像公式，不依赖 UIA；左对齐任务栏走 `apps_edge`
   （独立 MTA 线程、1s 连接/事务超时、根是 TaskbarFrame），采样周期 500ms，超过 30s 过期即隐藏，
   **不许退回 ReBar**；组右侧还有别的按钮时以它的左缘为右边界。
9. **全屏**：`fullscreen.rs` 的纯函数覆盖 shell 状态 2/3、窗口矩形等于显示器矩形、四种边框样式、
   桌面/任务栏类名白名单；判定逻辑不许写进 Win32 调用里，全部可单测。

## 6. 以后要改尺寸，按这个顺序

1. 先改本文件的表（唯一事实源），写清理由与实测影响面。
2. 同步三处：crates/vov-band/src/model.rs 的 slot()/gap()、render.rs 的 item_spec()/num_params()、
   app/ui/vov-band.css 的高度/字号/最小宽、app/ui/vov-band.js 的 SLOT。
3. 跑 cargo test --workspace 与 node tools/linkage-check.mjs；门禁不过不许进下一版。
4. 重跑第 5 节的实机矩阵；至少抽 3 张深色 + 3 张浅色贴进验证记录。
5. 更新 VERIFICATION.md 与 CHANGELOG.md；CHANGELOG 只写用户能感知的变化。

## 7. 0.9.4.1.0.4 实测（150%，3 台设备）

- **右侧 + 右对齐**（3 个应用按钮）：几何镜像得应用组右缘约 1382，TrayNotifyWnd 左缘 2104；
  盒 1394..2102，708×48 px（472×32 DIP）；三枚芯片，最后一枚轨道墨止于 2101，
  「显示隐藏的图标」按钮边框 2103，光学间隙 2px。
- **左侧 + 右对齐**（2 个应用按钮）：盒 12..1179，1167×48 px（778×32 DIP）；轨道墨止于
  1178；Start 按钮 1180，光学间隙 2px。
- **层级**：VovBandHost 与 Shell_TrayWnd 都是 band 1；`GetWindow(band, GW_OWNER) =
  Shell_TrayWnd`。以 16ms 采样点击开始、托盘、时钟、应用图标，未出现被遮挡样本；
  Explorer 重启后带区仍在（窗口随新任务栏重建）。
- **避让**：空当 90 DIP 仍画 1 枚芯片；78 DIP 时 `hide:` 出现、窗口 vis=False、命中清空；
  关闭应用后空当恢复，带区自动恢复三枚芯片。
- **成本**：空闲 30s 单核 0.52%；主进程私有工作集 13.6 MB（0.9.4.1.0.3 基线；
  新的 16ms 补位只在点击后的 800ms 内运行）。
- **测试**：cargo test --workspace 68 + 26 + 187 + 37 + 9 = **327 passed, 0 failed**；
  node tools/linkage-check.mjs **20 / 20 passed**。

## 8. 0.9.4.1.0.5 实测（150%，2560×1600）

**20 / 25 个真实应用按钮（居中）**：空当随应用按钮逐枚 33px 递减，芯片数由 `band.log` 的 `hits:` 里矩形个数读出：

| 空当宽（DIP） | 362 | 340 | 318 | 296 | 274 | 252 | 230 | 208 | 186 | 164 | 142 | 120 | 98 | 76 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 画几枚 | 4 | 4 | 4 | 3 | 3 | 3 | 2 | 2 | 2 | 2 | 1 | 1 | 1 | 隐藏 |
| `place:` 盒 | 543px | 510 | 477 | 444 | 411 | 378 | 345 | 312 | 279 | 246 | 213 | 180 | 147 | — |

- 25 个按钮时最后一行是 `hide: ... the app buttons left no free strip (quns=Some(5))`，窗口 vis=False、命中清空；
  关掉 14 个后回到 274 DIP / 3 枚。
- 同一 exe 的多个副本会被 Windows 并成同一枚按钮（实测 3 份 mstsc = 「3 个运行窗口」一枚），凑按钮必须用不同应用。

**左对齐任务栏**：应用组 0..479（Start 在 x=0），`neighbor=Some(2103)`（通知区），盒 `491..2102` = 1074 DIP，
4 枚芯片贴在通知区一侧；再开 10 个应用 → 应用组 0..1073、盒 `1085..2102` = 678 DIP，芯片始终在应用组右侧 12px 之外。
测完删掉 `TaskbarAl` 回默认居中并重启 Explorer，居中复测 362 DIP / 4 枚正常。

**全屏**：2560×1600 无边框窗口当前台 → `hide: ... a fullscreen window owns the screen (quns=Some(2))`；
窗口关闭后 0.5s 内 `place: 1559..2102 ... 4 chips` 恢复。

**测试**：`cargo test --workspace` 85 + 26 + 187 + 37 + 9 = **344 passed**；几何单测覆盖左右两侧、Widgets 边界、
左对齐 x=0 的组、88 DIP 阈值；`fullscreen::tests` 8 条、`apps_edge::tests` 7 条。

## 9. 全屏、自动隐藏与第三方 bar（0.9.4.1.0.6）

**全屏判定（B11 的实现细则）**：两条依据，任一成立就整条隐藏。

1. 系统说自己在全屏：`SHQueryUserNotificationState` 报 2（D3D 独占）或 3（演示者视图）。
2. 前台窗口矩形的四条边**正好等于**它所在显示器的 `rcMonitor`，且 `style` 无 `WS_DLGFRAME|WS_THICKFRAME`
   `exstyle` 无 `WS_EX_WINDOWEDGE|WS_EX_TOOLWINDOW`。

**依据 1 需要一个守卫（实测教训）**：一台机器上跑一条「铺满屏幕宽度、贴住屏幕底边、96px 高的无边框置顶窗口」（就是 dock 的形态），
系统照样报 2。所以依据 1 只在「前台窗口两个方向都占满 90% 以上」或「读不到前台窗口」时才采信；依据 2 不需要守卫，它本身就是几何。
`large` 一栏会写进 `band.log`，现场能直接看出是哪条依据生效。

**自动隐藏任务栏**：任务栏 rect 移出屏幕（`top >= 屏幕高 - 2`）或不可见时视为「任务栏不在」，电量区收起；
任务栏被唤回后由 500ms 复核把它带回来（实测 236ms）。这段时间**不要**改用更快的轮询：任务栏自己是动画进出的，
更快的复核只会带来抖动，不会更快到肉眼可分辨。

**第三方 bar / dock**：Windows 任务栏不在时，按结构找一条替代 bar，不看产品名——
可见、无标题栏无厚边框、宽度 ≥ 屏幕宽 35%、高 20–220px、底边落在屏幕底边 ±80px、类名不是 shell/桌面/VOV 自己。
命中后盒子 = 这条 bar 的内容条：右侧落点贴 bar 右端、左侧落点贴左端，两边各 8 DIP，宽度上限三枚芯片（240 DIP），垂直居中。
找不到就整条不显示——**绝不在桌面上凭空画一条**。

已知限制（写清楚，不假装）：dock 内部图标位于右端时本版仍可能被电量区盖住（右侧留白通常够用）；
dock 上不使用「对齐」三档（没有应用按钮组可参考，三档等价）；真实第三方 dock 本机未安装，用同形状的自建 bar 验证。

## 10. 0.9.4.1.0.6 实测（150%，2560×1600）

**左侧三种对齐**（区域 12..1080 = 712 DIP，应用组左缘 1080）：

| 对齐 | 首枚芯片 x（CSS，相对盒） | 末枚芯片右缘 | 结论 |
| --- | --- | --- | --- |
| 左 | 0 | 228 | 贴区域左缘（屏幕 12px） |
| 中 | 242 | 470 | (712 − 228) / 2 = 242，精确居中 |
| 右 | 484 | 712 | 贴应用组左缘，不压图标 |

**真实游戏全屏**（《枪神纪》，`LaunchUnrealUWindowsClient`，rect 0,0,2560,1600，style 0x94080000）：
`hide: ... (quns=Some(2) shell=1 window=1 large=1 fg=LaunchUnrealUWindowsClient)`
— 两条依据同时命中；最小化后 1s 内 `place: anchor=taskbar` 恢复。

**自动隐藏**：任务栏 `trayTop=1598`（离屏）时电量区 `vis=False`；鼠标到底边后 112ms 任务栏回位、348ms 电量区出现（236ms 滞后）；
离开后任务栏回 1598、电量区消失，无中间闪烁（40ms 采样只记录到两次状态变化）。

**自建 dock**（2560×96、贴底、置顶、12 枚居中假图标）：任务栏隐藏后 `place: anchor=dock region=2188..2548 tray_left=2560 taskbar_top=1504 taskbar_h=96`
— 360px = 240 DIP，右端距边 12px，垂直居中；左落点 `region=12..372`。截图里三枚芯片与 12 枚假图标完全分离。

**测试**：98 + 26 + 187 + 37 + 9 = **357 passed**；新增 8 条 dock 形状/盒子单测、3 条全屏守卫单测。

## 11. 全屏切换要「一帧内」响应（0.9.4.1.0.7）

0.6 靠 500ms 复核 + 250ms 探测缓存判断全屏：**最坏 750ms 才反应过来**。实测（WinForms 窗口原地从 900×600 变成 2560×1600）：

| | 收起 | 回来 |
| --- | --- | --- |
| 0.6（500ms 轮询） | **561ms** | **590ms** |
| 0.7（WinEvent） | **35–60ms** | **36–72ms** |

（debug 35/36ms；安装版三次 43/72、60/61ms。）做法：`SetWinEventHook` 挂两组事件（都是 `WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS`，在安装线程的消息循环里回调）——
`EVENT_SYSTEM_FOREGROUND`…`EVENT_SYSTEM_MINIMIZEEND`（前台/最小化/还原）与 `EVENT_OBJECT_LOCATIONCHANGE`（只接受 hwnd = 当前前台，
因为游戏自己从窗口切全屏时前台不变、只有矩形和样式变）。回调只做两件事：清掉全屏探测缓存（`invalidate()`）、
post 一次 `relayout`（40ms 节流）。**不要**在这条链路上加轮询：任务栏与游戏自己都有动画，轮询变快只会带来抖动。
钩子装不上的机器仍然有 500ms 看门狗兜底，只是慢回 0.6 的水平。

## 12. dock 里面还是外面（0.9.4.1.0.7）

| dock 形态 | 落点 | 理由 |
| --- | --- | --- |
| 铺满屏幕宽度（`left ≈ 0` 且 `right ≈ 屏宽`，容差 8+8px） | **里面**，贴所选那一端 | 任务栏替换品，两端自带留白 |
| 悬浮式（左右都有边距） | **正上方**，与 dock 同侧对齐，间距 4 DIP | macOS 风格 dock 图标居中、两端几乎没有留白，画在里面必然压图标 |
| 悬浮但在屏幕顶端（上方没空间） | 退回里面 | 没有第二条路 |

实测（900×110 悬浮 dock，底边距屏 40px）：dock top=1450，电量区 y=1396 = 1450 − 6 − 48；
`place: anchor=dock region=1358..1718 taskbar_top=1450 taskbar_h=110`。三枚芯片在 8 个 dock 图标正上方，无重叠。

已知限制：本机没有真实第三方 dock，「悬浮」分支用同形状自建 bar 验证；dock 若把图标铺到最右端、又恰好是铺满屏宽的形态，仍可能被盖。

## 13. 全屏内容一帧都不能被压住（0.9.4.1.0.8）

带区是任务栏（topmost）的 owned window，因此它**永远在所有普通窗口之上**——包括无边框全屏视频/游戏。任何一帧「判断还没跟上」都会表现为芯片画在视频上（已两次截图实证）。

所以改成 **hide-first, decide-after**：`EventSystemForeround/Minimize/LocationChange` 任一触发 → `band_host::hide_all_now()` 立刻 SW_HIDE → 约 12ms 后重判（`post_relayout_soon()`）→ 任务栏那块确实没被盖住才画回。

判据顺序（0.8）：① hide-first 立即收起；② `bar_is_covered` 在**带区自己那块**任务栏做 WindowFromPoint（不是托盘角）；③ 前台窗口几何（无标题栏 && 两轴 ≥90%）；④ Explorer 覆盖层（XamlExplorerHostIslandWindow / ForegroundStaging / TaskListThumbnailWnd / MultitaskingViewFrame）一律排除；⑤ 系统 QUNS 只在完全没有前台窗口时采信；⑥ 几何读失败 600ms 宽限时，若带区自己那块被盖住，立刻收（不等宽限）。

验收：极速连切 72 次（40×无间隔 / 20×60ms / 12×15ms），98 次状态变化，`vis=True 且 quns=2` 的帧数 = **0**。

## 14. 只有「场景真的变了」才可以动带区（0.9.4.1.0.9）

0.8 的 hide-first 方向是对的，但它把「藏一下再画回来」绑在了**每一个窗口事件**上：

| 用户动作 | 0.8 收到的 WinEvent | 0.8 的反应 |
| --- | --- | --- |
| 敲一个字 | `EVENT_OBJECT_LOCATIONCHANGE`（`OBJID_CARET`，文本光标，**根祖先就是前台窗口**） | 隐藏 + 12ms 后重画 |
| 点任务栏图标 / 点桌面 / 右键桌面 | `EVENT_SYSTEM_FOREGROUND` | 隐藏 + 重画 |
| 最大化 / 还原 / 调窗口 | `EVENT_OBJECT_LOCATIONCHANGE`（子窗口也算） | 隐藏 + 重画 |
| Alt-Tab | `FOREGROUND` + 切窗器自身的 `LOCATIONCHANGE` | 隐藏 + 重画 |

实测 band.log：745.9 秒里 **618 次 hide-now**，任意 1 秒内最多 25 次；旧版同一套交互脚本 20 秒里出现 **40 段隐藏、39 帧不可见、最长 185ms**。同时 `schedule_trailing()` 每次都在 WinEvent 回调里 `std::thread::spawn` —— 事件密集时就是线程风暴，而回调是 `extern "system"`，里面 panic 会直接 abort 进程。

### 14.1 事件判据（三条同时成立才算场景变化）

1. `EVENT_OBJECT_LOCATIONCHANGE` 只在 `idObject == OBJID_WINDOW(0)` 时考虑（`OBJID_CARET(-8)` / `OBJID_CLIENT(-4)` / `OBJID_SYSMENU(-1)` / `OBJID_MENU(-3)` 一律丢弃）——打字不再触发。
2. `GetAncestor(hwnd, GA_ROOT)` 必须等于当前前台窗口——子控件不算。
3. 该根窗口**自己的矩形**任一方向变化 ≥ `SCENE_MIN_DELTA_PX = 8` 物理像素（150% 下带区高 48px，8px 是它的六分之一）。低于阈值不刷新缓存，缓慢漂移仍会累加。

`EVENT_SYSTEM_FOREGROUND / MINIMIZESTART / MINIMIZEEND` 本身就是场景变化，直接采信。

### 14.2 藏不藏，看「这个窗口有没有可能盖住电量区」

`covers_the_bar(hwnd)` 只做**窗口几何**（不调 `SHQueryUserNotificationState`，那是跨进程调用）：`window_is_fullscreen` 或 `window_hides_bar` 成立才 `hide_all_now()`。排除条件有三层：

- 本进程自己的窗口；
- `is_shell_class`（桌面 / 任务栏 / `VovBandHost` / `XamlExplorerHostIslandWindow*` 前缀 / `ForegroundStaging` / `TaskListThumbnailWnd` / `MultitaskingViewFrame`）；
- **`belongs_to_shell`：与 `GetShellWindow()` 同进程（explorer.exe）的窗口一律不算遮挡**。这条是结构性的，不靠类名表：切窗器在 26H2 还有 `_WASDK` 变体，类名表永远追不上；而真正的全屏视频/游戏永远不是 explorer.exe。

### 14.3 一个合并器，回调里不起线程

`on_event` 只做两件事：记一个截止时间（`note_relayout`，最早者胜）、必要时藏。真正的 relayout 由一个**常驻单例线程** `relayout_daemon()` 执行，空闲时阻塞在 `Condvar` 上（静止零唤醒）。最小间隔 `RELAYOUT_MIN_GAP_MS = 12`。

### 14.4 藏下去之后必须有界地快回来

带区处于隐藏态时，合并器每 `RELAYOUT_RETRY_MS = 80` 复查一次，最多 `RELAYOUT_RETRIES = 15` 次（≈1.2 秒），之后交回 6 秒看门狗。这样全屏视频关掉后带区约 **29ms（2 帧）** 就回来，而不是等下一轮 6 秒复核；长时间全屏也不会空转。

### 14.5 验收（2026-12-13，150%，2560×1600，同一套脚本）

| 场景 | 0.9.4.1.0.8 | 0.9.4.1.0.9 |
| --- | --- | --- |
| 12 次 Alt-Tab（最大化窗口）+ 6 次 Win+D 切桌面，20 秒 | 98 次变化 / **39 帧不可见** / 40 段隐藏，最长 185ms | 59 次变化 / **0 帧不可见** |
| 13 次点任务栏 + 记事本打字 6 轮 + 最大化还原 + 刷新/右键/点桌面 + 5 次 Alt-Tab，46 秒 | 189 次 hide-now / **43 帧不可见** | **0 次 hide-now / 0 帧不可见** |
| 真无边框全屏窗口 + 22 次 Alt+Tab | — | `vis=True 且 quns=2` = **0**；全屏期间 vis=False 24 帧（正确隐藏）；隐藏后重现 **29ms** |
| 资源 | GDI 23 / USER 44 / 句柄 388 | GDI 23 / USER 46 / 句柄 383（不涨） |
| 空闲 CPU（交替 A/B，同一测法） | 4.06 / 2.60 % 单核 | 2.60 / 3.02 % 单核 |

### 14.6 以后改这一段，按这个顺序查

1. 新加的判据必须能过 `fullscreen::tests`（caret/子物体不算、8px 阈值、切窗器所有变体算 shell）。
2. **不要**在 `on_event` 里加 `std::thread::spawn`、不要在里面做窗口操作以外的重活。
3. `extern "system"` 回调里任何 panic 都会 abort 整个进程：新代码不许 `unwrap()` 在没有把握的地方。
4. 改完必须跑两组：切应用/切桌面（0 帧不可见）与真全屏（`vis=True 且 quns=2` = 0），两者同时成立才算过。
5. `%LOCALAPPDATA%\VOV\crash.log`：进程若因 panic 死掉，这里会留下 `文件:行号`。没有这行才说明是真·干净退出。
