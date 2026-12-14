# 架构

VOV 是 Tauri 2 + Rust 的单进程 Windows 桌面应用。业务逻辑在 `vov-core` 与 `vov-hid`；WebView2 只承载面板、设置、桌面小组件和皮肤化托盘菜单，任务栏电量带与悬停标签是原生 Win32 / GDI+ 窗口。前端只通过 `RP` 门面读写快照。

## 目录

~~~text
app/
  data/                 编译期内嵌的数据合同（品牌、类型、i18n、偏好默认值）
  src-tauri/
    src/
      lib.rs            启动装配、托盘/带区/面板/小组件的调度
      main.rs           GUI 入口
      tray.rs           应用托盘图标、左键开关面板、右键菜单
      traydev.rs        逐设备托盘图标（品牌标记 + 电量填充 + 皮肤外框）
      taskbar.rs        任务栏带生命周期、侧别/对齐、全屏与 dock 避让、鼠标钩子
      band_host.rs      原生任务栏带：分层弹窗、首帧缓存、命中表、IME 解绑
      panel.rs          三套面板窗口、设置窗口、换肤导航与保留分区
      widget.rs         桌面小组件窗口、位置、锁定、点穿、四种落点
      menu.rs           三套皮肤化托盘菜单
      tooltip.rs        原生 GDI 悬停标签（独立线程与消息泵）
      probe.rs          设备发现、读取编排、watch_wake、T7 过渡追读
      refresh.rs        唯一的周期读取时钟
      activity.rs       Raw Input 设备活动（只管设备句柄/类型，不读内容）
      sampler / vov-hid  设备能力与统一采样适配
      vov-core          设备表、偏好、状态机、历史、i18n、协议解析
      theme.rs          Windows 明暗、DPI、设备增删与电源事件
      fullscreen.rs     全屏检测与让路
      dock.rs / apps_edge.rs  第三方 dock 与真实任务栏应用按钮组
      notify.rs         三类通知、去重、免打扰与全屏排队
      updater.rs        更新检查、下载、解包与替换
      pet.rs           自定义角色图导入
      elevation.rs / instance.rs  自动降权与单实例
      uiop.rs           进程级窗口闸门
      hangguard.rs / crashlog.rs / boot.rs  看门狗、崩溃与启动打点
      metrics.rs / memtrim.rs  关于页指标与工作集修剪
      commands.rs       IPC 命令
    crates/
      vov-core/         领域层（无 Tauri）：模型、偏好、规则、供电、采样策略、协议解析、历史、i18n
      vov-band/         原生带渲染器（GDI+，无 Tauri/WebView）：3 皮肤 × 4 形态 × 明暗 × 状态、布局与命中矩形
      vov-hid/          Win32 HID 枚举/重叠传输、蓝牙 GATT、采样适配
      vov-hidprobe/     无 UI 的扫描/读取命令行
  ui/                   三套皮肤的面板/设置/菜单/小组件、rp.js、brand-marks.js、audit.js
design/prototypes/      只读设计基线与数据生成源
tools/                  数据、品牌/类型位图、README 素材与检查脚本
~~~

`deskband11lib` 仍作为历史依赖出现在 `Cargo.toml` 与安装脚本的打包清单里，但当前任务栏带由 `band_host.rs` 直接创建并拥有分层弹窗，不调用 Deskband DLL。

## 进程、窗口与线程

常驻的业务进程只有一个 `vov.exe`。它通过命名互斥量 `Local\VoidOfVoltage-single-instance` 保持单实例；如果从提权环境启动，会用 Explorer 的中等完整性令牌重启一份普通权限副本后退出，避免用户会话里的任务栏窗口被 UIPI 挡住。只有用户手动点击检查更新时才会临时调用系统 `curl.exe`、`tar.exe`、`cmd.exe`；`vov-hidprobe` 只是开发 CLI。

WebView2 只在四处出现：

| 表面 | 窗口与宿主 | 说明 |
| --- | --- | --- |
| 面板 | `panel` / `panel-aurora` / `panel-porcelain`，无边框透明、置顶、不分任务栏 | 只构建当前皮肤；VOID 308×480、AURORA 396×460、PORCELAIN 320×320；默认约带区首帧后 500 ms 预建，隐藏后裁剪工作集，闲置关闭 |
| 设置 | 一个 1120×780 窗口 | 三套皮肤共用尺寸；换肤用 `window.navigate` 原位换文档并保留分区，不新建窗口、不位移 |
| 桌面小组件 | 一个 `widget` 窗口 | 首次显示时建、关闭即销毁；透明、无边框、不抢焦点、不进 Alt+Tab |
| 托盘菜单 | `vov-menu-<generation>` | 皮肤化弹出窗，换肤用新一代标签重建；左键开关面板，右键弹菜单 |

`tauri.conf.json` 的 `windows` 为空，没有启动时静态预建的窗口。

以下表面独立于 WebView2：

- **任务栏带**：每个真实任务栏一个 `VovBandHost` 顶层 `WS_POPUP` 分层窗口，由 `Shell_TrayWnd` 拥有（`GWLP_HWNDPARENT`），不置顶、不进 Alt+Tab、不接收鼠标；`vov-band` 输出预乘 BGRA，`band_host` 用 `UpdateLayeredWindow` 合成。它不是 `Shell_TrayWnd` 的子窗口，不需要 Deskband 托管。
- **悬停标签**：原生 GDI 小窗，在独立线程与消息泵上运行；主线程只投递显示/隐藏消息，每 500 ms 复核光标是否仍在同一芯片上，单次最长 30 秒。全局低级鼠标钩子只作快路径。
- **托盘**：应用图标与可选的逐设备图标通过 `Shell_NotifyIcon` 注册；设备图标默认关闭，设置 01 页逐台开启后才出现。

线程与事件边界：

| 执行体 | 职责 |
| --- | --- |
| 主线程 / Tauri 事件循环 | 创建/关闭 WebView2 窗口，建拆任务栏带，安装鼠标钩子 |
| `uiop` 窗口闸门 | 串行化所有窗口作业；进程级许可、忙则 120 ms 重试；`hangguard` 监控超过 20 秒的窗口作业 |
| `refresh` 定时线程 | 全应用唯一的周期时钟；按偏好、充电、全休眠和全屏状态决定下次唤醒 |
| `probe::watch_wake` | 单个线程掌管充电行、休眠行、过渡行与 T7；逐条同步采样，全部休眠时条件变量等待，不做设备 I/O |
| `theme` 隐藏窗口与工作线程 | 接收设备增删、电源、恢复、DPI、主题广播；40 ms 防抖后触发完整扫描与追读 |
| `activity`（同一隐藏窗口） | Raw Input 只取设备句柄与类型、VID/PID，用 100 ms 节流通知 watcher；不读取按键、坐标或 HID 负载 |
| `tooltip` 线程 | 原生标签窗口与消息泵、GDI 绘制 |
| `traydev` 线程 | 逐设备托盘图标的绘制与 `Shell_NotifyIcon` 通道 |
| `updater` 线程 | 启动检查与手动下载/替换 |

## 窗口闸门

WebView2 创建/销毁窗口时会在事件循环里跑嵌套消息泵。两个窗口操作重叠曾让主线程永久卡死（0.9.2.3.8）。`uiop.rs` 的规则：

- 每个窗口创建/关闭、任务栏带建/拆都是 `uiop::defer_named` 作业；作业先拿进程级许可，拿不到就 120 ms 后重试。
- 作业里不能再调会拿许可的公开函数，只能调 `*_locked` 变体；`uiop::tests::a_window_job_never_calls_a_gate_taking_builder` 会扫描源码防止回归。
- 换肤拆成多个作业回合：先建新面板，再退休旧面板，最后让设置窗口换文档；每个作业执行时才读取当前皮肤。
- 面板退休用 `close()` + `panel::allow_close`，不同标签的窗口（如菜单）可以直接新建再销毁旧窗。
- IPC 线程不调用窗口 getter（可见性、`url`、`hwnd`、缩放、外框尺寸等），要数据就维护内存态。
- 窗口作业超过 20 秒未结束，看门狗写 `%LOCALAPPDATA%\VOV\hang.log` 并以退出码 70 结束，而不是让 Explorer 一起卡住。

## 数据流与存储

1. `vov-core` 从 `%APPDATA%\VOV\state.json` 读偏好与设备表（`schemaVersion`、`rp.prefs.v3`、`rp.devices.v3`、`rp.wizard.v3`、`rp.log.v3`、`rp.pet.v1`、`rp.widget.v1`、`rp.history.v1`），派生 `Snapshot`。
2. `probe` 扫描 HID / 蓝牙，适配器只产出统一 `Sample`；协议解析不写设备。
3. `StateStore::apply_sample` 是硬件采样的唯一写入口；一次采样落库后向所有表面广播 `vov://state`。
4. 前端 `rp.js` 收快照并 `emit(state)`；面板、设置、小组件各自重绘。任务栏带不经过页面：`band_host` 从同一份快照构建 `BandModel`，按 `signature()` 判断是否需要重绘。
5. 前端写入走 `invoke` 命令，Rust 校验并落盘，再把新快照广播回来；前端从不自己改权威状态。

存储分工：

- `state.json`：偏好、设备表（含名称、隐藏、置顶 ticket、表面开关、读数）、历史日记录。写入走临时文件、备份与替换；损坏的文件重命名为 `state.corrupt-<毫秒>.json` 后从默认值启动。样本环只在内存，不落盘；日历史最多 30 天。
- `notify-state.json`：低电 / 满电 6 小时去重记忆；充电提醒是会话内状态，不持久化。
- `%APPDATA%\VOV\pet`：用户导入的角色图。
- `%LOCALAPPDATA%\VOV`：`boot.log`、`band.log`、`hover.log`、`edges.log`、`crash.log`、`hang.log`、`taskbar-side.txt`、`taskbar-align.txt`、更新暂存 `update/`。
- WebView2 缓存：`%LOCALAPPDATA%\com.vov.desktop\EBWebView`。

## 设备状态与统一采样

设备主状态 `DeviceState` 有 7 个值：`ok`、`low`、`charging`、`full`、`asleep`、`connecting`、`unknown`（界面词：正常、电量偏低、充电中、满电、已休眠、正在连接、读不到）。规则顺序：`connecting` 最先，其次无电量 `unknown`，再 `asleep`、`charging`、`battery>=100` 的 `full`、`<= threshold` 的 `low`、其余 `ok`。Snapshot 还会在通道不可达或休眠超过 30 分钟无新读数时，把展示状态覆盖为 `unlinked`（界面词「未连接」，可带「N 分钟前读数」）；任务栏带把它映射到 Unknown 的中性墨色。

供电状态 `PowerState` 是另一条轴，共 6 个值：`Charging`、`FullOnPower`、`PoweredIdle`、`Unplugged`、`Offline`、`Unknown`，对应界面六条供电标签。`Device.charging` 只是 `power == Charging` 的投影。迟滞：进入 Charging 需 2 次采样且 60 秒；FullOnPower 2 次且 120 秒；PoweredIdle / Unplugged 3 次且 90 秒；无应答离线 180 秒；充电结论无新证据 180 秒过期；设备自报 `charge_flag = Some(false)` 当次退出充电；下降永不产生充电。

缺电量的处理：`battery = None` 显示 `—`，永远不编码成 0%。已休眠、正在连接、未连接会保留最后一次真实电量并标出状态；T7 / T7 GT 的充电曲线投影带 `≈`，上限 99%，只在设备正在充电且最近没有真实读数时生效，真实读数回来立即覆盖。

统一采样 `vov-core::sampling`：

- `SampleStatus` 四态：`Verdict`（新的电量/充电结论）、`Alive`（已知无结论心跳）、`Miss`（真实尝试无应答）、`Deferred`（未尝试或缓存冷却）；`ChannelState` 为可达/不可达。
- `Consistency` 为 `Single`、`Agree`、`Conflict`、`Missing`；容差 1 个百分点。`reconcile_battery` 只在双源差 ≤1 pp 时采信厂商值，冲突时把本次电量置空、保留上次实测值；`reconcile_sample` 不覆盖设备自报的充电位。
- presence 策略按设备类型分档：Standard 档快速轮询 2 次 miss 且静默 ≥3.5 s 进入 connecting，快速 4 次或慢速 3 次 miss 且静默足够久进入 asleep；BLE 键盘 1 次 miss 即 connecting、3 次真实失败且静默 ≥4 s 进入 asleep/unreachable；BLE 鼠标的休眠门槛为 ≥6 s。5 秒设备活动窗内阻止超时，`Alive` 心跳不能唤醒休眠设备，只有 `Verdict` 恢复在线。
- Raw Input 活动把休眠 / 不可达行推入 connecting 并触发强制重读；BLE 只在该设备活动窗口内读 GATT，确认休眠后停止轮询。

读取节奏：

- 周期定时器只有一个：`refresh.rs`；常规 1 / 5 / 15 / 30 分钟（默认 5），`chargeBoost` 且存在充电行时压到最多 60 秒，`sleepBackoff` 且全部 asleep/unknown 时翻倍、封顶 3600 秒。全屏游戏 / 演示时暂停周期扫描，每 20 秒短醒检查。
- `watch_wake`：有充电行时 250 ms；有 10 秒内键鼠输入或任意活动时 500 ms，否则 2 秒；休眠行 150 ms / 2.5 秒，但行本身处于 asleep 且不活跃时直接跳过；T7 过渡行 1 秒 / 2.5 秒；有 GATT 工作最多 400 ms；有 connecting 行最多 250 ms；任何 `poll_work` 都不存在时等待 30 秒条件变量、无设备 I/O。
- 设备事件：`WM_DEVICECHANGE` / `WM_POWERBROADCAST` 40 ms 防抖；设备到达后完整扫描并追读 `[0,150,400,900,1800] ms` 五次；移除、恢复、AC 切换只读一次。T7 专用 `kick_transition` 在 `0/80/160/320/640/1200/2000 ms` 直接探测过渡行。

协议适配器在 `vov-core/src/protocols/` 与 `vov-hid/src/`：ASUS Omni（2.4G 键盘 `FF00` / 鼠标 `FF01`，有线 `1C24` / `1A70`，64 字节报告，配对 PID `1C25` / `1A72`，Overlapped 读）、ASUS 蓝牙厂商 GATT（`FFF0/FFF2`，键盘 `12 01`/`AA 55`，鼠标 `12 07`，已知心跳与过渡帧区分）、XIBERIA T7（`36F9:F008`，`55 65 00`）与 T7 GT（`36F9:F009`，`55 10 01 00`，link-down 判在供电）、Logitech HID++ 2.0（`1000/1001/1004`，`0x07` 兜底）、Windows 蓝牙电池属性。

## 任务栏带区（原生）

- `vov-band` 不依赖 Tauri/WebView：3 皮肤 × 4 形态 × 明暗主题 × 状态（ok / low / charging / full / asleep / connecting / unknown）的布局与绘制，输出预乘 BGRA 与 DIP 命中矩形。最多 4 台，`fit_count` 按可用宽度递减回退 4→3→2→1，不裁切。
- `band_host`：每个任务栏一个由 `Shell_TrayWnd` 拥有的 `WS_POPUP` 分层窗口，样式 `WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT`；不置顶，随任务栏同层；用 `CreateDIBSection` + `UpdateLayeredWindow` 上传。创建时解绑输入法上下文。
- 数值契约：内容盒高 32 DIP，右侧盒请求 420 DIP、左侧 543 DIP（实际可用宽度夹在 220–1200 DIP），任务栏内边距 8 DIP，右侧光学间隙 2 px，可用宽 <88 DIP 整条隐藏。芯片槽宽（VOID / AURORA / PORCELAIN）：chip 74/78/78，capsule 92/112/88，ring 28/28/28，dial 30/30/30 DIP；高度 26/26/28/30 DIP。右侧 AURORA 胶囊四枚超宽，实际最多画 3 枚。
- 视觉：chip 形态有 17% 墨的类型轮廓水印（VOID/PORCELAIN 21px，AURORA 20px）；胶囊、环、表盘没有水印。休眠把修饰降到 38% 并保留数字与空心环；满电画勾，充电画闪电；未连接/连接超时归入中性暗色与问号，正在连接显示三点且不亮数字。
- 命中与悬停：按带窗口客户区矩形和 DIP 命中表判断光标所在芯片；芯片不接收点击、不弹面板。悬停标签每 500 ms 复核光标与文案，单次 30 秒上限；teardown 会停看门狗。
- 避让：`taskbar.rs`、`fullscreen.rs`、`dock.rs`、`apps_edge.rs` 读取真实任务栏按钮组、全屏前台窗口和第三方 dock；Explorer 重启后由看门狗重建，DPI 变化 900 ms 防抖后重建；首帧缓存按 `signature(model)` 与像素尺寸命中。

## 启动与性能

环境：Windows 11，2560×1600 @150%，release 0.9.6，6 台设备。下列为一次连续启动（文件缓存已热）的 `boot.log` 打点，单位毫秒；不是开机登录时的磁盘冷启动。

| 节点 | 实测 | 由谁决定 |
| --- | --- | --- |
| `process-age` 标记 | 18 ms | Windows 加载 exe / DLL / 运行时 |
| 托盘图标就绪 | 30 ms | 原生 `Shell_NotifyIcon` |
| 任务栏带窗口创建 | 43 ms | 原生 `CreateWindowEx` + 分层窗口 |
| 任务栏带首帧 | 74 ms | `vov-band` 绘制 + `UpdateLayeredWindow` |
| 带区附着到任务栏布局 | 75 ms | 原生 owner 关系，无需 Deskband 回执 |
| 面板窗口预建 | 634 ms | 当前皮肤 WebView2，按需 |
| 面板页就绪（设置 01） | 1049 ms | WebView2 首帧，与任务栏带不在同一启动路径 |
| 首次完整扫描完成（预取） | 927 ms（`discover-prefetch:6dev`） | 设备回包，睡着的设备更久 |
| 启动补扫完成 | 4228 ms | setup 后 2.5 秒发起的第二次扫描 |
| 工作集修剪 | 7036 ms | 启动后 7 秒的一次 `trim_working_set` |

同一版本三次连续启动的同类数字范围：进程标记 17–20 ms、托盘 30–43 ms、带窗口 43–53 ms、带首帧 69–86 ms、带附着 70–88 ms、设置面板页 1048–1060 ms、修剪 7039–7050 ms。完整启动顺序：`crashlog` → `boot` → `apply_cli` → 单实例 → `probe::prefetch_start`（与 WebView2 初始化并行）→ `StateStore::open_default` → Tauri `setup`：托盘先就绪 → 调度/创建原生带区 → 通知种子、自启对账、主题监听、鼠标钩子 → 延迟预建当前皮肤面板 → 启动唯一周期时钟 → 启动 `discover` 并 2.5 秒后补扫 → 按需构建小组件/设置/菜单。

复现（先关闭正在运行的 VOV，再用 release 产物）：

~~~powershell
Remove-Item "$env:LOCALAPPDATA\VOV\boot.log" -ErrorAction SilentlyContinue
& .\app\src-tauri\target\release\vov.exe --boot-trace
Get-Content "$env:LOCALAPPDATA\VOV\boot.log"
~~~

关注 `process-age`、`tray-ready`、`band-window`、`band-first-frame`、`band-attached`、`panel-prebuild-begin`、`settings-ready:panel`、`discover-prefetch`、`working-set-trimmed`。图见 `assets/readme/startup.png`（由 `tools/make-startup.py` 读取本地 `boot-clean.log` 生成）。

## 只读边界

`vov-hid` 只调用查询类 API，没有 `HidD_SetFeature`、没有写输出报告、没有厂商写入命令；Windows 蓝牙电池走系统缓存属性，只读。协议解析在 `vov-core/src/protocols`，可以在没有硬件的情况下单测。
