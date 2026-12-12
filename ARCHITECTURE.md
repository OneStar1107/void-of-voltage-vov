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
      taskbar.rs        任务栏 Deskband 宿主、命中测试、悬停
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
      vov-hid/          Win32 HID 枚举与传输
      vov-hidprobe/     无 UI 的扫描/读取命令行
  ui/                   三套皮肤的面板/设置/菜单/任务栏/小组件 + rp.js
design/prototypes/      只读设计基线
tools/                  数据、图标、README 素材生成
~~~

## 数据流

1. <code>vov-core</code> 从 <code>%APPDATA%\VOV\state.json</code> 读偏好与设备表，派生 <code>Snapshot</code>。
2. <code>probe</code> 扫描 HID / 蓝牙，协议解析只产出读数，不写设备。
3. 一次读数落库后，Rust 向所有表面广播 <code>vov://state</code>。
4. 前端 <code>rp.js</code> 同步快照并 <code>emit('state')</code>；面板、设置、任务栏、小组件各自重绘。
5. 前端写入走 <code>invoke</code> 命令，Rust 校验并落盘，再把新快照广播回来；前端从不自己改权威状态。

## 窗口闸门

WebView2 创建/销毁窗口时会在事件循环里跑嵌套消息泵。两个窗口操作重叠时，曾出现主线程永久卡死（0.9.2.3.8）。<code>uiop.rs</code> 的做法是：

- 每个创建/关闭都是一个 <code>defer_named</code> 作业；作业先拿进程级许可，拿不到就 120 ms 后重试。
- 作业里不能再调会拿许可的公开函数，只能调 <code>*_locked</code> 变体。
- 作业超过 20 秒未结束，看门狗写 <code>hang.log</code> 并退出，而不是让 Explorer 一起卡住。

这条规则也解释了为什么面板预建、小组件构建、换肤、任务栏重建都要排队，而不是随手 <code>WebviewWindowBuilder::new</code>。

## 表面

| 表面 | 宿主 | 尺寸 |
| --- | --- | --- |
| 任务栏带 | Deskband11Lib 把 WebView2 作为 <code>WS_CHILD</code> 嵌进 <code>Shell_TrayWnd</code> | 高 54 逻辑像素，左右按可用宽度 |
| 面板 | 独立透明窗口，按皮肤 308×480 / 396×460 / 320×320 | 三套结构 |
| 小组件 | 透明、无边框、不抢焦点 | 六形态 × 三尺寸 |
| 设置 | 一个 1120×780 窗口，换肤只换文档 | 8 页 |
| 悬停标签 | 一个透明小窗口，低层鼠标钩子驱动 | 跟随芯片 |

## 启动

<code>run()</code> 的顺序：boot 打点 → CLI → 单实例 → 预取扫描 → 打开 state → Tauri setup。setup 里先托盘、再调度带区，然后才做通知种子、自启对账、主题监听、鼠标钩子和面板/小组件。启动细节见 [PERFORMANCE.md](PERFORMANCE.md)。

## 只读边界

<code>vov-hid</code> 只调用查询类 API；没有 <code>HidD_SetFeature</code>、没有写输出报告、没有厂商写入命令。协议解析在 <code>vov-core/src/protocols</code>，可以在没有硬件的情况下单测。
