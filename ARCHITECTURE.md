# 架构

VOV 是 Tauri 2 + Rust + WebView2 的单进程 Windows 应用。业务逻辑在 Rust，前端只通过 <code>RP</code> 门面读写快照。

## 目录

~~~text
app/
  data/                 编译期内嵌的数据合同（品牌、类型、i18n、偏好默认值）
  src-tauri/
    src/
      lib.rs            启动装配、托盘/带区/面板/小组件的调度
      tray.rs           应用托盘图标
      traydev.rs        逐设备托盘图标（品牌标记 + 电量填充 + 皮肤外框）
      taskbar.rs        任务栏带区的窗口生命周期、侧别/对齐、全局鼠标钩子
      band_host.rs      原生任务栏带区：分层子窗口、首帧缓存、命中表、IME 解绑
      panel.rs          三套面板窗口、设置窗口
      widget.rs         桌面小组件窗口、位置、锁定/点穿
      menu.rs           三套托盘菜单
      tooltip.rs        任务栏悬停标签
      probe.rs          设备发现、读取编排、快插拔追读
      theme.rs          Windows 明暗与 DPI 广播
      uiop.rs           进程级窗口闸门（一次只允许一个 WebView2 创建/关闭）
      commands.rs       IPC 命令
      updater.rs        GitHub Release 检查与替换
    crates/
      vov-core/         领域层（设备/偏好/状态机/历史/i18n），不依赖 Tauri
      vov-band/         任务栏带区渲染器（GDI+，无 Tauri/WebView）：布局、调色板、命中矩形
      vov-hid/          Win32 HID 枚举与传输
      vov-hidprobe/     无 UI 的扫描/读取命令行
  ui/                   三套皮肤的面板/设置/菜单/小组件 + rp.js（带区已不再有页面）
design/prototypes/      只读设计基线
tools/                  数据、图标、README 素材生成
~~~

## 数据流

1. <code>vov-core</code> 从 <code>%APPDATA%\VOV\state.json</code> 读偏好与设备表，派生 <code>Snapshot</code>。
2. <code>probe</code> 扫描 HID / 蓝牙，协议解析只产出读数，不写设备。
3. 一次读数落库后，Rust 向所有表面广播 <code>vov://state</code>。
4. 前端 <code>rp.js</code> 同步快照并 <code>emit('state')</code>；面板、设置、小组件各自重绘。任务栏带不经过页面：<code>band_host</code> 从同一份快照构建 <code>BandModel</code>，用 <code>signature()</code> 判断是否需要重绘。
5. 前端写入走 <code>invoke</code> 命令，Rust 校验并落盘，再把新快照广播回来；前端从不自己改权威状态。

## 窗口闸门

WebView2 创建/销毁窗口时会在事件循环里跑嵌套消息泵。两个窗口操作重叠时，曾出现主线程永久卡死（0.9.2.3.8）。<code>uiop.rs</code> 的做法是：

- 每个创建/关闭都是一个 <code>defer_named</code> 作业；作业先拿进程级许可，拿不到就 120 ms 后重试。
- 作业里不能再调会拿许可的公开函数，只能调 <code>*_locked</code> 变体。
- 作业超过 20 秒未结束，看门狗写 <code>hang.log</code> 并退出，而不是让 Explorer 一起卡住。

这条规则也解释了为什么面板预建、小组件构建、换肤、任务栏重建都要排队，而不是随手 <code>WebviewWindowBuilder::new</code>。原生带区的 <code>SetParent</code> 也在同一个闸门里执行。

## 表面

| 表面 | 宿主 | 尺寸 |
| --- | --- | --- |
| 任务栏带 | <code>band_host</code> 建一个透明分层子窗口，Deskband11Lib 把它嵌进 <code>Shell_TrayWnd</code>；<code>vov-band</code> 用 GDI+ 画，<code>UpdateLayeredWindow</code> 逐像素合成 | 高 54 逻辑像素（宿主实际给 48 物理像素），左右按可用宽度 |
| 面板 | 独立透明窗口，按皮肤 308×480 / 396×460 / 320×320 | 三套结构 |
| 小组件 | 透明、无边框、不抢焦点 | 六形态 × 三尺寸 |
| 设置 | 一个 1120×780 窗口，换肤只换文档 | 8 页 |
| 悬停标签 | 一个透明小窗口，低层鼠标钩子驱动 | 跟随芯片 |

## 任务栏带区（原生）

带区不再有页面，也不再有 WebView2 surface：

- <code>vov-band</code> 是一个不依赖 Tauri 的渲染 crate：3 皮肤 × 4 形态 × 2 主题 × 7 状态的布局与绘制、两个亮度调色板、品牌/类型轮廓的 SVG 路径解析、GDI+ 文本，输出 premultiplied BGRA 与 DIP 命中矩形。
- <code>band_host</code> 负责窗口：35 行窗口类、DIB section、<code>UpdateLayeredWindow</code>、Explorer 重启/DPI/换边时的重建、首帧缓存、命中测试与 IME 解绑。
- 首帧缓存用 <code>signature(model)</code> 做键；像素尺寸不变且指纹相同就只上传不重绘。重建时先铺上一帧，再按新快照更新。
- 带区不接收输入：<code>WS_EX_TRANSPARENT</code> + <code>WM_NCHITTEST=HTTRANSPARENT</code>，悬停由全局鼠标钩子读命中矩形，标签是独立原生窗口。

## 启动

<code>run()</code> 的顺序：boot 打点 → CLI → 单实例 → 预取扫描 → 打开 state → Tauri setup。setup 里先托盘、再调度带区，然后才做通知种子、自启对账、主题监听、鼠标钩子和面板/小组件。启动细节见 [PERFORMANCE.md](PERFORMANCE.md)。

## 只读边界

<code>vov-hid</code> 只调用查询类 API；没有 <code>HidD_SetFeature</code>、没有写输出报告、没有厂商写入命令。协议解析在 <code>vov-core/src/protocols</code>，可以在没有硬件的情况下单测。

## 启动与性能


这份文档只回答一个问题：VOV 从进程创建到各表面可见，时间花在哪里，哪些是应用能改的，哪些是 Windows 或 Explorer 的硬边界。

### 本机实测

环境：Windows 11，2560×1600 @150%，release 构建，3 台设备，5 次启动的范围。数据来自 <code>%LOCALAPPDATA%\VOV\boot.log</code> 与 <code>band.log</code>。

| 节点 | 实测 | 由谁决定 |
| --- | --- | --- |
| 进程创建 → <code>run()</code> | 18–55 ms | Windows 加载 exe / DLL / 运行时 |
| 托盘图标 | 30–40 ms | 一个原生 <code>Shell_NotifyIcon</code> |
| 带区窗口 | 43–92 ms | 原生 <code>CreateWindowEx</code>；第一次 GDI+ 绘制含字体初始化 14 ms |
| 带区像素准备好 | 22–57 ms | 渲染 0–2 ms + <code>UpdateLayeredWindow</code> 0 ms（首帧 630×81 为 14 ms） |
| 带区挂进任务栏 | 1.08–1.35 s | Deskband11Lib 等 Explorer 布局回执，不是 VOV 绘制 |
| 小组件窗口 | 0.9–1.0 s | 带区之后构建 |
| 第一份新读数 | 0.75–0.89 s | 设备回包；睡着的设备更久 |

这是文件缓存已经热起来的连续启动；真正的开机第一次启动还要加镜像从磁盘读上来的时间。

### 0.9.4.1.0.1 改了什么

1. **带区原生绘制**：删除 taskbar.html/js/css 与带区的 WebView2 surface，改由 <code>vov-band</code>（GDI+）画，<code>band_host</code> 用 <code>UpdateLayeredWindow</code> 把 premultiplied BGRA 合成到任务栏上。三套皮肤 × 四种形态 × 深/浅色全部原生；渲染一帧 0–2 ms（首帧 14 ms 是字体初始化）。
2. **首帧缓存**：缓存以 <code>signature(model)</code> 与像素尺寸为键。重建时先用上一帧立即铺上（7 ms 命中、0 次重绘），再按新快照更新；指纹没变就只上传、不重绘。
3. **内存**：同机同设备、启动 8 秒后的整树私有工作集 **119.9 → 94.2 MiB**（-25.8 MiB，约 -21.5%）；WebView2 渲染进程 **2 → 1**（剩下的一个是面板）。带区窗口本身只有一个 DIB（482×48 时 < 100 KB）。
4. **空闲**：15 秒内 <code>band.log</code> 新增 0 行，带区不重绘；整树 CPU 0.07%（20 逻辑核口径）。

### 带区首帧花在哪

带区窗口在 43–92 ms 就建好并画完了，但 <code>attach_when_layout_ready()</code> 要等 Explorer 第一轮布局才把窗口挂进 <code>Shell_TrayWnd</code>，这个回执在 1.1–1.3 s 到达。试过立即 <code>attach()</code>：窗口会更早出现，但会以请求尺寸（630×81，位置在任务栏左端）停留约 1 秒再跳到最终位置，就是用户明确反对的“跳窗”，所以保留等待布局的路径。绘制不是瓶颈，缓存保证挂上时已经有像素。

### 下一步（如果要做）

1. **双屏 / 非 150% DPI / 运行中缩放**：本机只有一块 150% 的屏；这几条走同一条 <code>TaskbarWindowRecreationRequired</code> 重建路径，但需要真机各自复测。
2. **冷启动专项**：重启后第一次启动采样，区分磁盘、登录洪峰与 Explorer 布局回执。
3. **镜像瘦身 / 预取**：exe 12.2 MB；冷启动磁盘读是确定成本，可评估 ALPF 参数与更小的 release 镜像。

### 复现

~~~powershell
Get-Process vov -ErrorAction SilentlyContinue | Stop-Process -Force
Remove-Item $env:LOCALAPPDATA\VOV\boot.log -ErrorAction SilentlyContinue
& "E:\vov-verify\band-native\vov.exe" --boot-trace --band-debug
Get-Content $env:LOCALAPPDATA\VOV\boot.log
~~~

看这几行：<code>process-age</code>、<code>tray-ready</code>、<code>band-window</code>、<code>band-attach</code>、<code>band-first-frame</code>、<code>band-cache-hit</code>、<code>widget-shown</code>、<code>discover-prefetch</code>；带区自己的时间线在 <code>%LOCALAPPDATA%\VOV\band.log</code>（render/upload/cache/IME）。

### 参考

- [Run and RunOnce Registry Keys（Microsoft）](https://learn.microsoft.com/en-us/windows/win32/setupapi/run-and-runonce-registry-keys)：Run 项不保证执行顺序，也可能为前台体验推迟。
- [WebView2 performance best practices（Microsoft）](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/performance)：第一条就是不要用 WebView2 做首屏。
- [Task Registration Security Checks（MS-TSCH）](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-tsch/d90eccec-83e9-450c-b144-17633c47be9a)：非管理员 + LogonTrigger.UserId=自己 才允许注册。
