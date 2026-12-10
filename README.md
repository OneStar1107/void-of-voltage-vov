# Void Of Voltage（VOV）

只读的 Windows 外设电量工具：任务栏上直接看到鼠标、键盘、耳机、手柄的电量，点开是面板，桌面还放得下一块小组件。**不写设备、不联网、不要管理员。**

- 下载：[最新 Release](https://github.com/OneStar1107/void-of-voltage-vov/releases/latest)（安装包 `VOV-<版本>-win64-setup.exe`，或免安装 `VOV-<版本>-win64.zip`）
- 更新记录：[CHANGELOG.md](CHANGELOG.md) · 发布流程：[RELEASING.md](RELEASING.md)
- 许可：[LICENSE](LICENSE) · 品牌资产：[TRADEMARK.md](TRADEMARK.md)

---

## 能做什么

- **任务栏电量区**：左侧空白区或通知区域左侧，四种形态（chip / capsule / ring / dial）；按可用宽度显示，不再有 `+N` 按钮；点一下打开面板并定位到那台设备，悬停显示设备名 + 电量。
- **托盘**：左键开面板；右键是 VOV 自己画的菜单（跟随皮肤），只有五项——立即刷新 / 开机自启 / 任务栏位置 / 设置 / 退出。每台设备的托盘图标默认在 Windows 溢出区，可在系统设置里自行打开；设置 01 页能逐台决定它是否出现在托盘或任务栏。
- **真实读数**：启动后自动扫描并落成设备表（不再有内置演示设备）。支持 ASUS Omni 配对表 + 双通道（ROG 夜魔 X / 战刃 3 AP）、西伯利亚 T7 / T7 GT、Logitech HID++ 2.0、标准蓝牙电池（飞智 / Xbox 等）；只发查询报文，读不到就显示 `—`。
- **三步适配向导**：选设备 → 选方式（估算 / 抓包 / AI）→ 验证；完成后读数标「估算」，真实读数之后会覆盖。
- **三套皮肤**：VOID（深色等宽）、AURORA（浅色玻璃）、PORCELAIN（纸白收据）。三套结构不同，不是换色。
- **桌面小组件**：六形态 × 三尺寸（S/M/L），可拖动、8px 吸附、越界回弹、位置跨重启记住；四种落点（卡片窗 / 任务栏上方 / 屏幕右侧 / 悬浮数字标）；锁定 / 鼠标点穿 / 充电动效三个开关；4 个内置像素角色，情绪随电量；可导入自己的 PNG/GIF/WebP/JPEG（≤4 MB）。
- **设置 8 页**：我的设备 / 外观 / 小组件 / 提醒 / 读取 / 通用 / 统计 / 关于。全部偏好真实读写，恢复默认与出厂值逐字段一致。
- **读得准**：按 1/5/15/30 分钟真的读一次（充电时 1 分钟、全部休眠时放慢一倍）；设备的充电位一报“正在充”立刻显示闪电。
- **检查更新**：打开时静默查一次 GitHub；点“检查更新”会在 VOV 内下载、安装并自动重开。这是唯一联网的功能，可在设置里关掉。
- **跟随 Windows 明暗**：任务栏带与托盘图标实时换墨；面板与设置窗口保持各自皮肤。

**读不到就显示 `—`，永远不会把未知写成 0%。**

## 还没做

- 低电量/充满提醒：偏好存在，但还没接进通知循环（设置页有行内说明）。
- 罗技 HID++ 只做了字节级单测，本机没有罗技硬件，**实机未验证**；ASUS Omni 只验证了本机 ROG 夜魔 X / 战刃 3 AP 两个通道，Falchion / Strix Carry 的电量偏移仍是文档布局。
- 设备表只显示实际扫描到的设备；没有设备时列表为空是正常状态。插入新接收器或在设置 01「重新扫描」里添加。
- 双屏、125% / 175% 缩放、屏幕阅读器未验证。
- 任务栏迷你条：0.1.0 不做，设置里已不再出现该控件。
- 双屏、125% / 175% 缩放、屏幕阅读器：只在本机单屏 150% 实测过。
- 更新没有代码签名：比对的是 GitHub 的 HTTPS 与发行包结构，下载的是我们自己发的 `win64.zip`。
- 安装包用 Tauri 的 NSIS 模板；卸载只删程序目录，`%APPDATA%\VOV` 保留（重装后偏好还在）。

## 运行

- Windows 10 / 11 x64，需要系统自带的 **WebView2**（Win11 自带）。
- 安装：跑 `VOV-<版本>-win64-setup.exe`（当前用户安装，不需要管理员）。免安装：解压 zip 后双击 `vov.exe`。
- 只允许一个实例：再次启动会直接退出，不会出现两套任务栏带。
- 卸载：设置 → 应用 → Void Of Voltage。程序目录与开始菜单项会删掉，`%APPDATA%\VOV` 保留偏好与设备名；要彻底清干净就手动删掉那个文件夹。

## 从源码构建

```powershell
# cargo 不在 PATH 时用项目脚本（内部调 vcvars64 + Windows SDK）
cmd /c "E:\sdk-nuget\build-vov.bat build --release"   # 工作目录 app/src-tauri
# 产物：app/src-tauri/target/release/vov.exe + 同目录 deskband11lib.dll
npx @tauri-apps/cli build --bundles nsis              # 安装包，工作目录 app/src-tauri
```

## 目录

| 路径 | 内容 |
| --- | --- |
| `app/` | Tauri 2 应用；业务逻辑在 `app/src-tauri/crates/vov-core`（可单独 `cargo test`） |
| `app/ui/` | 面板、托盘菜单、设置、任务栏带、小组件（三套皮肤各一套） |
| `app/data/` | 由 `design/prototypes/core.js` 生成的数据合同，不要手改 |
| `design/prototypes/` | 三套可运行设计原型（设计基线） |
| `assets/` | 标志、图标、截图 |
| `tools/` | 数据与图标生成脚本 |
| `CHANGELOG.md` | 版本与更新说明 |

更细的应用结构与分层见 [app/README.md](app/README.md)。

## 许可

代码按 [VOV 个人使用许可 1.0](LICENSE)：仅限个人、非商业使用，不得再分发或用于组织。名称、Logo、wordmark、应用图标与截图不随代码授权，见 [TRADEMARK.md](TRADEMARK.md)。商业授权联系：hyx110702@163.com。