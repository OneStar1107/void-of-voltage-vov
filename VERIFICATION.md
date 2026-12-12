# 验证记录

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
| <code>demo.gif</code> | 三套皮肤 × 我的设备 / 外观 / 小组件，九帧 |
| <code>panels.png</code> | 三套面板结构 |
| <code>widget-forms.png</code> | VOID 六种小组件形态 |
| <code>widget-void.png</code> | 桌面上的 VOID 多设备小组件 |
| <code>tray-icons.png</code> | 三套皮肤的 24px 托盘设备图标 |
| <code>tray-theme.png</code> | 深色 / 浅色任务栏的墨色与电量色 |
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
- **原生占位带**：没有做；带区仍受第一个 WebView2 窗口限制。
