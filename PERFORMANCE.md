# 启动与性能

这份文档只回答一个问题：VOV 从进程创建到各表面可见，时间花在哪里，哪些是应用能改的，哪些是 Windows 或 Explorer 的硬边界。

## 本机实测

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

## 0.9.4.1.0.1 改了什么

1. **带区原生绘制**：删除 taskbar.html/js/css 与带区的 WebView2 surface，改由 <code>vov-band</code>（GDI+）画，<code>band_host</code> 用 <code>UpdateLayeredWindow</code> 把 premultiplied BGRA 合成到任务栏上。三套皮肤 × 四种形态 × 深/浅色全部原生；渲染一帧 0–2 ms（首帧 14 ms 是字体初始化）。
2. **首帧缓存**：缓存以 <code>signature(model)</code> 与像素尺寸为键。重建时先用上一帧立即铺上（7 ms 命中、0 次重绘），再按新快照更新；指纹没变就只上传、不重绘。
3. **内存**：同机同设备、启动 8 秒后的整树私有工作集 **119.9 → 94.2 MiB**（-25.8 MiB，约 -21.5%）；WebView2 渲染进程 **2 → 1**（剩下的一个是面板）。带区窗口本身只有一个 DIB（482×48 时 < 100 KB）。
4. **空闲**：15 秒内 <code>band.log</code> 新增 0 行，带区不重绘；整树 CPU 0.07%（20 逻辑核口径）。

## 带区首帧花在哪

带区窗口在 43–92 ms 就建好并画完了，但 <code>attach_when_layout_ready()</code> 要等 Explorer 第一轮布局才把窗口挂进 <code>Shell_TrayWnd</code>，这个回执在 1.1–1.3 s 到达。试过立即 <code>attach()</code>：窗口会更早出现，但会以请求尺寸（630×81，位置在任务栏左端）停留约 1 秒再跳到最终位置，就是用户明确反对的“跳窗”，所以保留等待布局的路径。绘制不是瓶颈，缓存保证挂上时已经有像素。

## 下一步（如果要做）

1. **双屏 / 非 150% DPI / 运行中缩放**：本机只有一块 150% 的屏；这几条走同一条 <code>TaskbarWindowRecreationRequired</code> 重建路径，但需要真机各自复测。
2. **冷启动专项**：重启后第一次启动采样，区分磁盘、登录洪峰与 Explorer 布局回执。
3. **镜像瘦身 / 预取**：exe 12.2 MB；冷启动磁盘读是确定成本，可评估 ALPF 参数与更小的 release 镜像。

## 复现

~~~powershell
Get-Process vov -ErrorAction SilentlyContinue | Stop-Process -Force
Remove-Item $env:LOCALAPPDATA\VOV\boot.log -ErrorAction SilentlyContinue
& "E:\vov-verify\band-native\vov.exe" --boot-trace --band-debug
Get-Content $env:LOCALAPPDATA\VOV\boot.log
~~~

看这几行：<code>process-age</code>、<code>tray-ready</code>、<code>band-window</code>、<code>band-attach</code>、<code>band-first-frame</code>、<code>band-cache-hit</code>、<code>widget-shown</code>、<code>discover-prefetch</code>；带区自己的时间线在 <code>%LOCALAPPDATA%\VOV\band.log</code>（render/upload/cache/IME）。

## 参考

- [Run and RunOnce Registry Keys（Microsoft）](https://learn.microsoft.com/en-us/windows/win32/setupapi/run-and-runonce-registry-keys)：Run 项不保证执行顺序，也可能为前台体验推迟。
- [WebView2 performance best practices（Microsoft）](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/performance)：第一条就是不要用 WebView2 做首屏。
- [Task Registration Security Checks（MS-TSCH）](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-tsch/d90eccec-83e9-450c-b144-17633c47be9a)：非管理员 + LogonTrigger.UserId=自己 才允许注册。
