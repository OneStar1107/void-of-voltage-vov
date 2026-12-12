# 启动与性能

这份文档只回答一个问题：VOV 从进程创建到四个表面可见，时间花在哪里，哪些是应用能改的，哪些是 Windows 或 WebView2 的硬边界。

## 本机实测

环境：Windows 11，2560×1600 @150%，release 构建，5 台设备，三次启动的范围。数据来自 <code>%LOCALAPPDATA%\VOV\boot.log</code>，启动参数 <code>--boot-trace --autostart</code>。

| 节点 | 实测 | 由谁决定 |
| --- | --- | --- |
| 进程创建 → <code>run()</code> | 18–55 ms | Windows 加载 exe / DLL / 运行时 |
| 托盘图标 | 30–40 ms | 一个原生 <code>Shell_NotifyIcon</code> |
| 任务栏带窗口 | 356–397 ms | 第一个 WebView2 窗口 |
| 带区首帧 | 461–538 ms | 缓存快照 + 页面首帧 |
| 小组件窗口 | 0.9–1.0 s | 带区之后构建，避开第一个 WebView2 |
| 第一份新读数 | 0.75–0.89 s | 设备回包；睡着的设备更久 |

这是**文件缓存已经热起来**的连续启动。真正的开机第一次启动还要加镜像从磁盘读上来的时间，旧版实测可以到 2 秒以上；所以不要把 0.46 s 当成每台电脑每次开机的保证。

## 0.9.4.0.1.4 改了什么

1. **缓存首帧**：<code>rp.js</code> 把上一份只含显示字段的快照写进本地 WebView profile；任务栏和小组件在 <code>vov_bootstrap</code> 返回前就能画。真实快照随后覆盖，不把缓存当新读数。
2. **带区优先**：面板预建与小组件构建都等 <code>band-paint</code> / <code>band-attached</code>，不在带区页面加载时抢同一个 WebView2。
3. **顺序前移**：托盘和带区先调度；通知种子、自启对账、主题监听、鼠标钩子后移。
4. **诊断**：<code>--boot-trace</code> 增加 <code>process-age</code>，区分 Windows 加载与 VOV 自己的初始化。

## 真正的瓶颈

第一个 WebView2 窗口（环境 + 浏览器进程 + 窗口 + SetParent）是 356–631 ms 量级，而且**整段占住主线程**。微软 WebView2 性能文档的第一条建议就是“不要用 WebView2 做首屏”；Tauri 2 也没有暴露可复用的 <code>CoreWebView2Environment</code> 句柄。因此：

- 托盘可以做到毫秒级，因为它不经过 WebView2。
- 带区内容只要由 WebView2 画，就不可能稳定在 100 ms 内。
- 把首屏换成原生 GDI/D2D 占位带，预期能把“带区有内容”压到 80–150 ms；代价是为三套皮肤 × 四种形态再做一套渲染与布局，并接受两套绘制可能不一致。

本轮没有做原生占位带，也没有偷偷加服务或驱动。原因：

- 原生占位带是双份布局，和“一套渲染”原则冲突，需要单独的设计与验证预算。
- Windows 服务/驱动要管理员安装，违反“免管理员、无服务”；而且同类产品（G HUB、Synapse）上了服务仍然首帧慢，服务买不到首帧。
- 计划任务 <code>LogonTrigger</code> 用当前用户的 <code>UserId</code> 可以免管理员注册（MS-TSCH 权限矩阵），但它只能改善“进程什么时候被拉起”，不能早于任务栏存在，也不能减少 WebView2 的时间；本轮继续用 HKCU Run 键。

## 下一步（如果要做）

1. **原生占位带**：带区窗口一挂上就用 GDI/D2D 画上一份缓存芯片，WebView2 首帧后无缝替换；只做当前形态，其他形态等 WebView2。
2. **镜像瘦身 / 预取**：exe 12.4 MB；冷启动磁盘读是确定成本，可评估 ALPF 参数与更小的 release 镜像。
3. **冷启动专项**：重启后第一次启动采样，区分磁盘、登录洪峰和 WebView2 冷启动；本轮数据是热缓存。

## 复现

~~~powershell
Get-Process vov -ErrorAction SilentlyContinue | Stop-Process -Force
Remove-Item $env:LOCALAPPDATA\VOV\boot.log -ErrorAction SilentlyContinue
& "E:\vov-verify\0.9.4.0.1.4\vov.exe" --boot-trace --autostart
Get-Content $env:LOCALAPPDATA\VOV\boot.log
~~~

看这几行：<code>process-age</code>、<code>tray-ready</code>、<code>band-attached</code>、<code>page:band-paint</code>、<code>widget-shown</code>、<code>discover-prefetch</code>。

## 参考

- [Run and RunOnce Registry Keys（Microsoft）](https://learn.microsoft.com/en-us/windows/win32/setupapi/run-and-runonce-registry-keys)：Run 项不保证执行顺序，也可能为前台体验推迟。
- [WebView2 performance best practices（Microsoft）](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/performance)：第一条就是不要用 WebView2 做首屏。
- [Task Registration Security Checks（MS-TSCH）](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-tsch/d90eccec-83e9-450c-b144-17633c47be9a)：非管理员 + LogonTrigger.UserId=自己 才允许注册。
