# 技术栈与项目结构（最终建议）

> 版本 v1.0 ｜ 2026-12-09 ｜ 结论来自对 5 个参考项目的源码通读 + 性能目标反推
> 这份文档回答两件事：**用什么做**、**代码怎么摆**。最后给出「设计参考里每个功能落在哪个模块」。

---

## 1. 决策摘要

| # | 决策点 | 选择 | 为什么 | 被否掉的方案 |
| --- | --- | --- | --- | --- |
| 1 | 语言 / 运行时 | **C++20 + Win32 + Direct2D/DirectWrite** | 空闲 8–16MB 可实测达到；D2D 有 GPU 合成，60fps 动画不吃 CPU | Electron（90MB+）；Tauri（WebView2 常驻 60MB+）；.NET WinForms（30MB+，GC 抖动） |
| 2 | UI 框架 | **不用框架**，自绘 + 一层极薄组件层 | 7 套皮肤需要完全不同的排版；框架的布局系统反而是负担 | WinUI3（体积与启动速度）、Qt（+15MB） |
| 3 | 任务栏电量区 | **Shell_TrayWnd 的分层子窗口**（layered child），贴在 TrayNotifyWnd 左侧；Explorer 重启后按 TaskbarCreated 重建 | 比置顶浮窗更好：跟随任务栏移动/显隐/隐藏，不必每帧校正位置，也不抢焦点。BatteryHub 与 MouseDock 都是这样做的 | 置顶浮窗（要轮询位置）、deskband（Win11 已移除） |
| 4 | 桌面小组件 | **WS_EX_LAYERED + WS_EX_NOACTIVATE + 桌面层** | 不抢焦点、不进 Alt-Tab、Win+D 后仍在；点穿可选 | 普通置顶窗口（挡游戏）、WallpaperEngine 层（脆弱） |
| 5 | HID 访问 | **SetupAPI 枚举 + CreateFile 重叠 IO** | 零依赖、可控超时；能拿到 UsagePage 与 collection 路径 | hidapi（多一层依赖，可作备选） |
| 6 | 配置 | **单个 JSON（自写解析器）+ 原子写** | 无第三方依赖、可手改、体积小 | SQLite（过重）、注册表（不可移植） |
| 7 | 皮肤系统 | **令牌结构体 + 每皮肤一个 draw 模块（编译进 exe）** | 7 套共用组件原语，只有令牌与少量专属绘制不同 | 运行时 DLL 皮肤（本版不需要）、自造 CSS 引擎（造轮子） |
| 8 | 动画 | **按需帧（frame-on-demand）+ 统一时钟** | 静止时 0 帧 0 CPU；只有动画未完成时才 60fps | 常驻 60fps 循环（费电，违背低占用） |

### 竞品实测基线（用来校准目标，不是照抄宣传）

| 工具 | 体积 | 内存 | 技术栈 |
| --- | --- | --- | --- |
| BatteryHub | ~350 KB | ~2 MB | 纯 C++/Win32，无服务、无运行时 |
| Octans | — | <5 MB（自称空闲 0% CPU） | 原生 C |
| MouseDock | ~82 MB 单文件 | — | C# / .NET 10 自包含 |
| HaloBattery | — | — | Python + PyInstaller |

结论：**几百 KB + 几 MB 内存只有纯原生做得到**；C# / Python 天然上到数十 MB。本项目定 8–16MB、exe ≤1.5MB 是可达目标（不是营销数字）。
### 为什么「低占用」和「多动效」能同时成立

占用高不是「画得多」，而是「一直在画」。三条硬规则：

1. **静止即停帧**：AnimClock 只有在存在进行中的动画时才注册 16ms 定时器；全部结束时 KillTimer，窗口不再 invalidate。
2. **可见性门控**：窗口不可见（最小化、被全屏独占、Win+D 后不在桌面层）→ 立刻停表，并取消所有无限循环动画。
3. **缓存而非重绘**：文字用 DirectWrite 的 glyph run 缓存，图标用 D2D geometry 缓存，皮肤切换才重建；每帧只重画变化的层。

---

## 2. 分层架构

~~~
┌─────────────────────────────────────────────────────────────┐
│ Shell 层：tray / taskbar-band / widget / settings / notify   │  窗口、消息、输入
├─────────────────────────────────────────────────────────────┤
│ View 层：7 个 skin drawer + 共用组件（行、环、条、卡、开关）    │  只读 Device/Reading
├─────────────────────────────────────────────────────────────┤
│ State 层：DeviceStore（设备 + 历史 + 设置） + AnimClock        │  单一事实源
├─────────────────────────────────────────────────────────────┤
│ Provider 层：品牌读取器注册表（ROG Omni / HID++ / Razer …）    │  只产出 Reading
├─────────────────────────────────────────────────────────────┤
│ Transport 层：HID 重叠 IO / BLE / XInput / PnP 属性            │  超时、重试、并发保护
└─────────────────────────────────────────────────────────────┘
~~~

单向数据流：

~~~
枚举(1s) ─→ 路由 ─→ provider.Read() ─→ Reading{%,充电,睡眠} ─→ DeviceStore.Merge()
                                                                      │
                                          ┌───────────────────────────┴──────────┐
                                          ↓                                      ↓
                                    View 重绘（按需）                    历史聚合（1 小时粒度）
~~~

---

## 3. 目录结构

~~~
rog-power/
├─ CMakeLists.txt                  # 顶层；/W4 /permissive- /O2；静态链接 CRT
├─ cmake/toolchain-msvc.cmake
├─ LICENSE                          # MIT
├─ NOTICE.md                        # 致谢与协议来源（合规）
├─ README.md
│
├─ src/
│  ├─ main.cpp                      # WinMain：单实例、DPI、装配、消息循环
│  │
│  ├─ core/                         # 无窗口依赖，可单测
│  │  ├─ device.h / .cpp            # Device、Reading、Kind、Link、状态机
│  │  ├─ device_store.h / .cpp      # 设备表 + 别名/隐藏/排序 + 合并规则
│  │  ├─ history.h / .cpp           # 14 天按小时聚合、日均、ETA 估算
│  │  ├─ settings.h / .cpp          # 读写 settings.json（原子）
│  │  ├─ json.h / .cpp              # 极简 JSON（解析 + 序列化，约 400 行）
│  │  ├─ i18n.h / .cpp              # 编译期字符串表（zh/en）
│  │  └─ log.h                      # 只在 --debug 时输出，不落盘
│  │
│  ├─ transport/                    # 硬件访问；唯一允许调 Win32 IO 的地方
│  │  ├─ hid_enum.h / .cpp          # SetupAPI 枚举 → HidInterface[]
│  │  ├─ hid_device.h / .cpp        # 打开/关闭、重叠读、Feature/Output 写、超时
│  │  ├─ hid_path.h / .cpp          # 解析 mi_02&col0N，得到 collection 身份
│  │  ├─ ble_battery.h / .cpp       # 蓝牙 PnP 电量（DEVPKEY_Bluetooth_Battery）
│  │  └─ xinput_battery.h / .cpp    # 手柄四档
│  │
│  ├─ providers/                    # 品牌读取器：一个品牌一个（或一组）文件
│  │  ├─ provider.h                 # IProvider + ProviderRegistry
│  │  ├─ registry.cpp               # 注册顺序与优先级
│  │  ├─ asus_rog_omni.cpp          # ROG Omni 接收器（配对列表 + 0x02/0x03）
│  │  ├─ asus_rog_headset.cpp       # ROG 耳机（0xCC / 0x12）
│  │  ├─ asus_rog_direct.cpp        # 单设备直连 / 蓝牙
│  │  ├─ logitech_hidpp.cpp         # HID++ 2.0（0x1000/0x1001/0x1004）
│  │  ├─ razer.cpp                  # Razer vendor HID
│  │  ├─ steelseries.cpp            # SteelSeries
│  │  ├─ glorious.cpp               # Glorious
│  │  ├─ compx_family.cpp           # Compx/Sonix 芯片方案（覆盖多家）
│  │  ├─ vaxee.cpp / zowie.cpp / pulsar.cpp / gwolves.cpp / lamzu.cpp
│  │  ├─ mchose.cpp / rapoo.cpp / hyperx.cpp / rongyuan.cpp
│  │  ├─ hid_standard.cpp           # 标准 HID Battery Strength（最终兜底）
│  │  ├─ pid_table.h / .cpp         # PID → 型号名（表驱动，易扩）
│  │  └─ manual.h / .cpp            # 手动标定 / 按续航估算
│  │
│  ├─ render/                       # 绘制基础设施
│  │  ├─ d2d_factory.h / .cpp       # 设备无关资源（Factory、DXGI）
│  │  ├─ surface.h / .cpp           # 每窗口 RenderTarget + DPI 换算
│  │  ├─ text_cache.h / .cpp        # DirectWrite 文本布局与 glyph 缓存
│  │  ├─ geom_cache.h / .cpp        # 圆/环/胶囊/角标 geometry 缓存
│  │  ├─ anim.h / .cpp              # AnimClock、Tween、Spring、缓动表
│  │  └─ color.h                    # OKLab 混合、alpha 合成、对比度校验
│  │
│  ├─ skin/                         # 7 套皮肤
│  │  ├─ skin.h                     # SkinTokens（颜色/字阶/圆角/动效参数）
│  │  ├─ skin_manager.h / .cpp      # 当前皮肤、切换过渡、跟随系统
│  │  ├─ widgets.h / .cpp           # 共用原语：Row/Tile/Ring/Bar/Segmented/Toggle
│  │  ├─ s1_void.cpp                # 01 VOID
│  │  ├─ s2_aurora.cpp              # 02 AURORA
│  │  ├─ s3_telemetry.cpp           # 03 TELEMETRY
│  │  ├─ s4_paper.cpp               # 04 PAPER
│  │  ├─ s5_sticker.cpp             # 05 STICKER
│  │  ├─ s6_phosphor.cpp            # 06 PHOSPHOR
│  │  └─ s7_anniversary.cpp         # 07 ANNIVERSARY 20
│  │
│  ├─ ui/
│  │  ├─ taskbar_band.h / .cpp      # 任务栏电量区（四种形态）
│  │  ├─ tray.h / .cpp              # 托盘图标与菜单（重绘而非删加）
│  │  ├─ panel.h / .cpp             # 弹窗面板（含「飞入固定」动效）
│  │  ├─ widget.h / .cpp            # 桌面小组件（三档、拖动、吸附、点穿）
│  │  ├─ settings.h / .cpp          # 设置窗口（六页）
│  │  ├─ wizard.h / .cpp            # 未知设备三步向导
│  │  └─ notify.h / .cpp            # 系统通知（低电量 / 充满）
│  │
│  ├─ platform/
│  │  ├─ win_app.h / .cpp           # 单实例、自启(.lnk)、DPI、崩溃恢复
│  │  ├─ layered_window.h / .cpp    # 分层/无激活窗口 + 桌面层
│  │  ├─ tray_icon.h / .cpp         # Shell_NotifyIcon（含 PostQuitMessage 修正）
│  │  ├─ autostart.h / .cpp
│  │  └─ diag.h / .cpp              # 诊断信息（脱敏）
│  │
│  └─ res/
│     ├─ strings.zh.h / strings.en.h
│     ├─ icons/*.svg → 编译进 geometry
│     └─ app.rc / app.ico / manifest（PerMonitorV2）
│
├─ tests/
│  ├─ fake_provider.h               # 注入固定读数/延迟/失败
│  ├─ test_device_merge.cpp
│  ├─ test_history.cpp
│  ├─ test_json.cpp
│  ├─ test_skin_tokens.cpp          # 令牌完整性 + 对比度门禁
│  └─ golden/                       # 每皮肤 × 每状态 的基准帧
│
├─ tools/
│  ├─ shot.cpp                      # 离屏渲染任意皮肤/状态 → PNG（黄金图来源）
│  ├─ hid_probe.cpp                 # 命令行枚举/读电量，排障用
│  └─ perf.cpp                      # 10 分钟内存/CPU 采样
│
└─ packaging/
   ├─ rog-power.iss                 # Inno Setup
   └─ sign.ps1
~~~

---

## 4. 核心接口

### 4.1 设备与读数（唯一事实源）

~~~cpp
// core/device.h
enum class Kind { Mouse, Keyboard, Headset, Gamepad, Unknown };
enum class Link { Rf24, Bluetooth, Wired, Unknown };
enum class Conn { Offline, Online, Sleeping, Charging, ChargingInferred, Full };

struct Reading {
    int   percent = -1;          // -1 = 未知
    bool  charging = false;
    bool  chargingKnown = false; // true=设备上报；false=推断
    int   voltageMv = -1;
    Clock::time_point at{};
    std::string error;           // 人类可读原因
};

struct Device {
    std::string  id;             // 稳定标识（接收器实例 + report + PID）
    std::string  alias, model, brand;
    uint16_t     vid = 0, pid = 0;
    Kind         kind = Kind::Unknown;
    Link         link = Link::Unknown;
    Conn         conn = Conn::Offline;
    Reading      reading;
    std::wstring hidPath;        // 对应具体 collection
    int          reportId = 0;
    Confidence   trust = Confidence::Unknown;  // Verified / Documented / Unknown
};
~~~

trust 是**界面的一部分**：真机验证过 → 品牌标签实色描边；只有文档 → 灰；未知 → 虚线框 + 「适配」。

### 4.2 Provider 接口

~~~cpp
// providers/provider.h
class IProvider {
public:
    virtual ~IProvider() = default;
    virtual const char* name() const = 0;
    virtual int  priority() const = 0;                 // 越小越先
    virtual bool claim(const HidInterface&, Claim&) = 0;   // 只认领，不做 IO
    virtual void read(const Claim&, std::vector<Reading>& out) = 0;
    virtual void onUnplug(const Claim&) {}
};
~~~

设计要点：

- **claim 与 read 分离**：枚举只做认领，避免 1 秒一次的枚举触发一堆 HID 会话。
- **一个 provider 可以产出多台设备**（Omni 接收器一次返回键盘 + 鼠标）。
- **禁止写**：接口里根本没有 write，设备设置永远碰不到。

### 4.3 皮肤令牌

~~~cpp
// skin/skin.h
struct SkinTokens {
    Color bg, surface, surfaceAlt, ink, ink2, ink3, hairline;
    Color accent, ok, warn, low, charge;
    float radiusPanel, radiusCard, radiusControl;
    Face  display, title, body, label;   // family/size/weight/tracking
    Motion motion;                       // enterMs/exitMs/valueMs/overshoot/easing
    bool  dark;                          // 跟随系统时选哪套
    bool  grain;                         // 是否叠噪点/扫描线
    bool  reducedMotionSafe;
};

class ISkin {
public:
    virtual const SkinTokens& tokens() const = 0;
    virtual void drawPanel(Canvas&, const DeviceStore&) = 0;
    virtual void drawWidget(Canvas&, const DeviceStore&, WidgetSize) = 0;
    virtual void drawBand(Canvas&, const DeviceStore&, BandForm) = 0;
    virtual void drawSettingsChrome(Canvas&, SettingsPage) = 0;
    virtual void drawTrayGlyph(Canvas&, const DeviceStore&, int px) = 0;
};
~~~

**为什么这样切**：7 套皮肤共享 widgets.cpp 里的「行 / 环 / 条 / 开关」原语，但每套自己决定排版
（单列 / 网格 / 仪表栈 / 编辑跨页 / 便当格 / 终端 / 奖章）。所以「六套完全不同」是**结构级**差异，不是换色。

### 4.4 动画时钟

~~~cpp
class AnimClock {
public:
    void  start(AnimId, int ms, Easing, float from, float to);
    bool  busy() const;              // 有未完成动画？
    float value(AnimId) const;
    void  tick(int64_t nowUs);       // 16ms 定时器驱动
    void  suspendAll();              // 窗口不可见：清表 + KillTimer
};
~~~

规则：**没有 busy() 就不画**。这一条决定了 0.1% 空闲 CPU。

---

## 5. 多品牌接入（「以后能接任何品牌」的实现）

~~~cpp
// providers/registry.cpp
std::vector<std::unique_ptr<IProvider>> BuildProviders() {
    std::vector<std::unique_ptr<IProvider>> v;
    v.push_back(std::make_unique<AsusRogOmni>());      // 1
    v.push_back(std::make_unique<AsusRogHeadset>());   // 2
    v.push_back(std::make_unique<LogitechHidpp>());    // 3
    v.push_back(std::make_unique<Razer>());            // 4
    v.push_back(std::make_unique<CompxFamily>());      // 5 覆盖 ATK/VXE/Pulsar/DAREU/iRocks…
    v.push_back(std::make_unique<Vaxee>());            // 6
    v.push_back(std::make_unique<Zowie>());            // 7
    v.push_back(std::make_unique<SteelSeries>());      // 8
    v.push_back(std::make_unique<Glorious>());         // 9
    v.push_back(std::make_unique<Mchose>());           // 10
    v.push_back(std::make_unique<Rapoo>());            // 11
    v.push_back(std::make_unique<HyperX>());           // 12
    v.push_back(std::make_unique<Rongyuan>());         // 13 接收器多设备
    v.push_back(std::make_unique<HidStandard>());      // 14 标准 HID（兜底）
    v.push_back(std::make_unique<BleBattery>());       // 15 蓝牙（兜底）
    v.push_back(std::make_unique<XInputBattery>());    // 16 手柄（兜底）
    v.push_back(std::make_unique<ManualEstimate>());   // 17 人工兜底
    return v;
}
~~~

**接入一个新品牌的最小改动**（有抓包时约 30–90 分钟）：

1. pid_table.cpp 加几行 PID → 型号；
2. 新建 providers/xxx.cpp，实现 claim + read；
3. tests/fake_provider.h 加一条假读数；
4. 报文未知时，用 tools/hid_probe.cpp 抓两次不同电量的包，比对字节。

**UI 零改动**。这是把「品牌」做成 provider 而不是做成 if-else 的价值。

---

## 6. 功能 → 模块 → 验收 矩阵

| 功能 | 主要模块 | 验收要点 | 风险 |
| --- | --- | --- | --- |
| F1 任务栏电量区 | ui/taskbar_band + skin/* | 四形态、6 台不换行、低电量唯一红 | 需监听任务栏尺寸/位置变化 |
| F2 托盘图标 | ui/tray + platform/tray_icon | 32px 可辨、只改不删加、退出无残留 | 高 DPI 需多尺寸重绘 |
| F3 弹窗面板 | ui/panel | ≤120ms、不抢焦点、Esc 关闭 | 焦点陷阱 |
| F4 桌面小组件 | ui/widget + platform/layered_window | 桌面层、可锁、可点穿、8px 拖动阈值、边缘吸附 | Win+D 后层级 |
| F5 充电状态 | core/device_store | 区分上报/推断/充满 | 推断误判（掉电抖动） |
| F6 低电量提醒 | ui/notify | 跨阈值一次、免打扰静默但标红 | 系统通知被关闭 |
| F7 设备管理 | core/device_store + ui/settings | 改名/隐藏/排序/移出任务栏 | 稳定 ID 冲突 |
| F8 读取设置 | core/settings + 调度器 | 间隔、充电加速、休眠退避、立即刷新 | 频率过高被设备限流 |
| F9 常驻退出 | platform/win_app | 单实例、关窗不退、退出无僵尸 | 托盘窗口销毁需 PostQuitMessage |
| F10 设置六页 | ui/settings | 六页全可交互、即时生效、恢复默认 | 状态同步 |
| F11 七套皮肤 | skin/* + render/* | 即时切换、420ms 过渡、令牌驱动 | 每皮肤排版差异需独立测试 |
| F12 双语 | core/i18n | 跟随系统、即时切换、不截断 | 中文宽度 |
| F13 未知设备向导 | ui/wizard | 三条路、进度记忆 | 抓包学习需 pcap 解析 |
| F14 诊断信息 | platform/diag | 一键复制、脱敏 | 路径含用户名 |
| F15 使用统计 | core/history | 14 天、日均、ETA、跨重启 | 样本不足时显示「估算中」 |
| F16 空与错误 | 各 View | 五种状态各有文案与下一步 | 文案准确性 |
| **F17 多品牌** | providers/* + pid_table | 至少 ROG 与 2 个其他品牌可读；未知设备有「适配」入口；信任分级如实显示 | 未验证型号必须标灰 |

---

## 7. 测试策略

| 层 | 方法 | 证据 |
| --- | --- | --- |
| core | 纯函数单测（合并、历史、JSON、i18n） | CTest 通过数 |
| provider | fake_provider 注入「正常 / 慢 / 无应答 / 异常帧 / 0% 充电」 | 每种状态都有断言 |
| 皮肤 | tools/shot 离屏渲染 7 皮肤 × 8 状态 = 56 帧，与 golden 比对（SSIM ≥ 0.99） | 「换皮肤不改功能」的最强证据 |
| 窗口 | 脚本化冒烟：启动→读→切皮肤→开小组件→退出→查残留进程 | Get-Process 输出 |
| 性能 | tools/perf 采样 10 分钟：工作集 / CPU / 帧数 | 写进 CI 报告 |
| 真机 | 至少 1 台 ROG（Omni）+ 1 台其他品牌 | 记录 VID:PID 与读数 |

**黄金图测试是这套架构的关键**：皮肤就是渲染代码，只有图像级回归才能防「改一个皮肤把另一个搞坏」。

---

## 8. 构建与发布

~~~powershell
cmake -S . -B build -G "Visual Studio 17 2022" -A x64
cmake --build build --config Release
ctest --test-dir build -C Release --output-on-failure
iscc packaging\rog-power.iss        # 可选安装包
~~~

- 静态链接 CRT（/MT），产物单 exe ≤ 1.5MB；
- manifest 声明 PerMonitorV2；
- 可选代码签名（未签名时首次运行有 SmartScreen 提示，README 写清楚）；
- 不写日志文件；--debug 才输出控制台。

---

## 9. 性能守则（十条，写进代码评审）

1. 静止不绘帧；AnimClock.busy() 为 false 时不 invalidate。
2. 窗口不可见 → suspendAll()；恢复时从「当前值」继续，不补帧。
3. 文字与几何缓存，皮肤切换才重建。
4. HID 读取放独立线程，UI 线程只读快照。
5. 同一 HID 句柄**不做并发阻塞读 + 写**（会杀进程，实测教训）。
6. 枚举 1 秒一次足够；设备数变化才触发全量刷新。
7. 不乱发查询：遵守 pollSec，充电才加速，休眠退避。
8. 托盘图标「改」不「删加」，高 DPI 预生成 16/20/24/32。
9. 通知只在跨阈值触发一次，去重键 =（设备, 阈值, 充电周期）。
10. 空槽也会回 asleep —— 只有本会话曾清醒应答过的设备才允许显示「睡眠」。
11. 读不到就显示「—」，永远不编数字；0 不等于没电。
12. 退出时显式释放 HID 句柄、停表、PostQuitMessage，保证 0 残留。
13. ROG 必须按型号表取偏移（Falchion [11]、Strix Carry [7]×25、老款鼠标 0–4 档×25），不能写死一条报文。

---

## 10. 风险与对策

| 风险 | 对策 |
| --- | --- |
| 你的 ROG 型号不在 PID 表 | 标准 HID 兜底 + 手动标定 + 向导；先跑 tools/hid_probe 确认能否读到 |
| 其他品牌协议没有抓包 | 先接 HidStandard / BLE（覆盖面比想象大）；再逐个补 provider |
| Win11 任务栏改版导致贴靠位置失效 | 监听 TaskbarCreated 与尺寸变化，兜底用「屏幕右下角固定锚点」 |
| 黄金图在不同 DPI/缩放不一致 | 离屏渲染固定 DPI 1.0；窗口层单独做 DPI 矩阵截图 |
| 皮肤越多编译体积越大 | 每个 draw 模块 ≤ 8KB 代码；必要时按皮肤拆成可选编译单元 |

---

## 11. 与参考项目的关系（复用边界）

| 项目 | 拿到什么 | 没拿什么 |
| --- | --- | --- |
| Voltide（MIT） | provider 分层思想、ROG Omni 协议事实与 PID 表 | C# 代码 |
| Octans（GPL-3.0） | 原生 C 极简渲染思路、i18n/更新器结构启发 | 任何源码/资源 |
| BatterySenti（GPL-3.0） | 四形态任务栏、面板飞行固定、未知设备向导的**交互设计** | 任何源码/资源 |
| 2.4G-battery-viewer（未声明） | HID 并发坑、托盘僵尸进程、自启用 .lnk 等**工程教训** | 代码与文案 |
| Armoury Crate 截图 | 20 周年构图、金色与黑的配色关系 | ROG 之眼商标本体 |

本项目为**独立实现**，自 2026-12-09 起以 **GPL-3.0-only** 发布（此前为 VOV 个人使用许可 1.0）。
## 12. 「秒识别」与「近乎零占用」怎么同时成立

这两件事表面矛盾：要快就得常驻轮询，要省就得什么都不做。解法是把「感知」和「查询」分开。

### 12.1 感知：不轮询设备，只等系统通知

| 时机 | 动作 | 耗时 |
| --- | --- | --- |
| 设备插入 / 拔出 | `WM_DEVICECHANGE` → 只对该 GUID 定向重扫，不扫全树 | 30–120ms |
| 系统唤醒 / 会话解锁 | 退避补采 3s → 5s → 10s → 15s，拿到即停 | 首值 3s 内 |
| 用户打开面板 | **先用缓存值渲染**（0ms），再异步刷新并原地替换 | 首帧 ≤16ms |
| 定时 | 空闲 5 分钟一次（可调），充电时 60s | — |
| 窗口隐藏 / 最小化 | 停表、停止所有动画、释放 D2D 设备 | 0 帧 |

### 12.2 查询：一条常驻 IO 线程，句柄不反复开关

- 一个 `HidWorker` 线程持有所有句柄，用 `OVERLAPPED` + `WaitForMultipleObjects` 等待，**不 sleep 轮询**。
- 句柄在设备生命周期内保持打开；拔出才关。反复 `CreateFile` 是本类工具最大的隐藏开销。
- **同一句柄绝不并发阻塞读写**（这是 2.4G-battery-viewer 踩过的坑，会直接卡死进程）。
- 读超时：键鼠 500ms、耳机 1200ms；超时即标记「未应答」，保留旧值。

### 12.3 渲染：静止零帧，动效按需

- `AnimClock::busy()` 为假时**不申请任何帧**；只有状态变化或动画进行中才 `InvalidateRect`。
- 任务栏区是 `Shell_TrayWnd` 的子窗口，位置由系统负责，**不需要每帧校正坐标**（置顶浮窗方案才需要）。
- 面板用独立 `DirectComposition` 视觉树，开合只有一次提交。

### 12.4 内存与体积

- 不链接 Qt / WebView2 / .NET；`/MT` 静态 CRT，单 exe。
- 皮肤是代码不是资源：每套皮肤一个 `ISkin` 实现，共用同一份几何与字体缓存。
- 图标用矢量路径 + `ID2D1PathGeometry` 缓存，不加载 PNG。
- 设备表用静态 `constexpr` 数组，进只读段，不占堆。

### 12.5 数字（设计目标，M1 后替换为实测）

| 场景 | 目标 |
| --- | --- |
| 冷启动到托盘 | <300ms |
| 面板打开到可见 | ≤120ms |
| 插拔到列表更新 | ≤300ms |
| 空闲 CPU（10 分钟平均） | ≤0.1% |
| 工作集内存 | 8–16MB |
| exe | ≤1.5MB |

## 13. 17 项补全功能 → 落在哪个模块

| 功能 | 模块 | 文件（计划） |
| --- | --- | --- |
| 品牌 chip / 角标 | 任务栏绘制 | `ui/taskbar_band.cpp` |
| 面板内换肤 | 皮肤注册表 | `skin/registry.cpp` |
| 六种小组件形态 | 组件布局器 | `ui/widget/layout.cpp` |
| 三步适配向导 + 进度记忆 | 向导状态机 | `ui/wizard.cpp` + `core/wizard_state.cpp` |
| 右键菜单设备列表 | 托盘 | `ui/tray.cpp` |
| 显示方式四选一 | 窗口管理 | `ui/window_host.cpp` |
| 环样式（连续/三段） | 皮肤 token | `skin/tokens.h` |
| 全屏延后提醒 | 提醒器 | `core/notifier.cpp` |
| 免打扰时段 | 提醒器 | `core/notifier.cpp` |
| 双屏 | 任务栏宿主 | `ui/band_host.cpp` |
| 只读承诺页 | 设置窗口 | `ui/settings/pages.cpp` |
| 零遥测声明 | 关于页 | 同上 |
| Ctrl+K | 面板 | `ui/panel.cpp` |
| 迷你条 | 小组件 | `ui/widget/layout.cpp` |
| 改名/隐藏/固定 | 设备存储 | `core/device_store.cpp` |
| 统计趋势 | 采样库 | `core/history.cpp` |
| 脱敏诊断导出 | 诊断 | `core/diag.cpp` |

## 14. 补上的非功能项（你没想到但必须有）

1. **只读安全**：所有 provider 接口**没有 write 方法**，从类型上禁止误写设备。
2. **崩溃安全配置**：写临时文件 → `FlushFileBuffers` → `MoveFileEx(REPLACE_EXISTING)`，断电不坏档。
3. **单实例 + 复活**：互斥体 + 已有实例时 `PostMessage` 唤出面板。
4. **Explorer 重启自愈**：监听 `TaskbarCreated`，重建子窗口。
5. **DPI 感知**：Per-Monitor V2，125%/150% 下不糊、不错位。
6. **高对比度与读屏**：每个 chip 有 `UIA Name`（「战刃 3，86%，充电中」）。
7. **减少动态效果**：读系统设置，全套皮肤自动降级为纯淡入。
8. **便携模式**：`--portable` 时配置写到 exe 同目录。
9. **无需管理员**：纯用户态、HKCU 自启、无服务无驱动。
10. **可回滚**：配置带版本号，升级失败自动回退上一份。
## 15. 皮肤与动效（按你的反馈定稿）

- 主皮肤集合固定为五套：**01 VOID / 02 AURORA / 08 MONOLITH / 09 PORCELAIN / 10 NEBULA**。
- 20 周年金色皮肤已撤下（暖金 + 黑被认为老气），文件保留在 design 附录，不进入交付。
- 08 的强调色由铜 `#C8874E` 改为冷银 `#8FA6BF`；10 由暖熔金整体改为冷靛蓝 `#080A12 / #6E8BFF / #48E0E8`。
- 动效规范见 `design/parts/p11-motion.html`（43 条，全部可运行动画），实现时按表执行，不自创曲线。
## 16. 动效的边界（已定）

任务栏那一小块**永远静止**：只随数值变化重绘一次，不做液面起伏、不做呼吸、不做扫光。

液面、呼吸、扫光、轨道环这些常驻动画只允许出现在两处：**面板打开期间**与**桌面小组件**。窗口隐藏即停表，这一点不变。

理由：任务栏是所有窗口下方一直可见的一块，它一动就等于整机常态动画；以 ≤0.1% 空闲 CPU 为验收线，这条不能破。