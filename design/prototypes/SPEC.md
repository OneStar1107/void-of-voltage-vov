# 六套皮肤 · 完整可运行实现 · 施工规范 v1

> 目标：把 `design/设计确认稿.html` 的设计理念做成 **六个能点的完整应用**。
> 每个皮肤的**界面结构、信息架构、导航方式、面板形态都必须不同**；**功能一个不少**（30 项 + 8 页设置 + 三步向导）。
> 数据与状态由共享引擎 `core.js` 提供，皮肤只负责渲染与交互。**不要修改 core.js，不要修改别人的皮肤文件。**

## 1. 文件

| 文件 | 皮肤 | 一句话定位 |
| --- | --- | --- |
| `01-void.html` | 01 VOID | 命令行式单列工作台（参考实现，先读它） |
| `02-aurora.html` | 02 AURORA | 浅色玻璃 · 居中悬浮窗口 · 卡片 |
| `09-porcelain.html` | 09 PORCELAIN | 白纸黑字 · 编辑排版 · 收据式面板 |
| `index.html` | — | 总览 / 对照 / 入口（由 lead 负责） |

全部纯静态：`<script src="./core.js"></script>`（classic script，**不能**用 `type="module"`，file:// 会挂）。
无 CDN、无外部字体、无图片依赖；图形全部用 CSS/SVG/inline 生成。

## 2. 共享引擎 core.js（已写好，直接用）

```js
RP.on(fn)              // 订阅任何状态变化；fn(reason)。渲染函数里统一 registerRender()
RP.emit('x')           // 手动通知
RP.devices             // 10 台设备（对象数组，见下）
RP.prefs / RP.setPref(k, v) / RP.getPref(k) / RP.resetPrefs()
RP.stateOf(d)          // 'ok' | 'low' | 'charging' | 'full' | 'asleep' | 'unknown'
RP.stateKey(d)         // i18n key: stOk / stLow / ...
RP.nameOf(d) / RP.brandOf(d) / RP.typeLabel(d) / RP.remaining(d) / RP.remainText(d)
RP.fmtPct(d)           // '86' / '—'
RP.pinned() / RP.loose() / RP.visible()
RP.pin(id, on) / RP.rename(id, name) / RP.hide(id, on) / RP.forget(id) / RP.setDev(id, patch)
RP.refresh()           // 模拟一次读取（会写日志、触发 'refresh'）
RP.history(d, days)    // [{day, value}] 14 天
RP.notify('low'|'full'|'test', d)   // 生成通知；尊重免打扰，返回 {item, muted}
RP.wizard             // {deviceId, step, path, hours, done}
RP.wizardSet(patch) / RP.wizardNext() / RP.wizardBack() / RP.wizardReset()
RP.t(key, vars) / RP.lang() / RP.setLang('zh'|'en')
RP.time(ts) / RP.agoText(ts) / RP.escape(str)
RP.log / RP.exportLog() / RP.diagText() / RP.addLog(kind, zh, en)
RP.inDnd()             // 是否在免打扰时段
RP.SKINS               // [{id, file, key}] 6 套，用于换肤入口
RP.BRANDS / RP.TYPE_LABEL / RP.MAX_TASKBAR (6)
```

设备对象：`{id, name:{zh,en}, brand, type, conn('rf'|'bt'|'usb'|'multi'), bt, battery(0-100|null), charging, asleep, pinned, trust('verified'|'documented'|'estimated'|'unknown'), drain, provider, vidpid, hidden?}`

**i18n 是硬要求**：所有可见文案走 `RP.t('key')`，或在 HTML 上写 `data-t="key"` 再统一替换。
中英切换必须整页生效（含设置页、通知、向导、菜单）。不要硬编码中文。

## 3. 每个皮肤必须实现的能力（验收清单）

### 3.1 桌面舞台
1. **任务栏电量区**：常驻任务栏右侧；四种形态可切（chip / 胶囊 / 数字环 / 刻度表盘）；1–6 台并排，超出折叠 `+N`；品牌字母 chip + 品牌色角标；低电量只把数字与下划线转红；充电 `⚡`；充满 `✓`；休眠旧值置灰；未知 `—`。
2. **托盘图标**：环或点阵数字，随最低电量重绘；hover tooltip（设备名 + 电量 + 更新时间）。
3. **点托盘 → 面板**：`N 台设备`、每行类型图标 + 名称 + 连接方式 + 百分比 + 剩余时间；点行 = 固定/取消固定；底部 `已固定 N 台到任务栏 · 点空白收起`；Esc / 点空白 / 再点托盘都能关。
4. **面板内换肤三圆点**（改变本皮肤的强调色档，不跳页）。
5. **面板内搜索**：Ctrl+K 聚焦，过滤设备，空态文案。
6. **右键菜单**：立即刷新 / 开机自启（可勾） / 只显示已固定 / 适配新设备… / 设置… / 退出。
7. **桌面小组件**：六形态可切（multi / ring / squircle / capsule / battery / digits）+ 三尺寸 + 可拖动（8px 吸附）+ 锁定 / 点穿 / 充电动效开关。
8. **通知气泡**：低电量 / 充满 / 测试通知；免打扰时静默但仍记录一条「已静音」。
9. **双屏**：设置开关；开启时舞台出现第二块屏幕的任务栏方块。

### 3.2 设置窗口（八页，全部可点、即时生效、可恢复默认）
1. **我的设备**：在线/休眠/未连接分组；改名（内联输入 ≤32 字）、隐藏、固定、移除；「检测到的其他设备」；`读不到电量？` → 向导；重新扫描（有进行中状态）。
2. **外观**：任务栏四形态；面板配色三档；皮肤（6 套缩略，点别的皮肤 `window.open` 打开对应文件）；跟随系统明暗；双屏；信息密度；面板不透明度（滑杆）；换肤过渡说明。
3. **小组件**：六形态 × 三尺寸真实预览；锁定 / 点穿 / 动效；桌面层说明。
4. **提醒**：总开关；阈值 15/20/30；充满也提醒；免打扰开关 + 起止时间；全屏游戏延后；测试通知。
5. **读取**：间隔 1/5/15/30 分钟；充电加速；休眠退避；只读模式（锁定不可关）；立即读取（显示上次时间与耗时）；读不到的设备 + 原因 + 排障；读取器列表。
6. **通用**：语言（跟随/中/英）；开机自启；启动最小化；单实例（锁定说明）；Ctrl+K；减少动效；恢复默认；导出诊断。
7. **统计**：7/14 天曲线（RP.history）；日均耗电；按速率估算续航；空态。
8. **关于**：版本/体积/内存/CPU/后台网络；**只读承诺**（0 次写入）；隐私（零遥测）；更新检查（检查中→已是最新）；日志最近 20 条 + 导出；协议参考。

### 3.3 三步适配向导（真的记住进度）
- 第 1 步选设备；第 2 步选方式（按续航估算 / 自己抓包 / 让 AI 带）；第 3 步验证读数。
- 每步 `RP.wizardSet`；重开页面后恢复步骤与路径；顶部显示「已保存：第 N 步」。
- 三条路各有真实内容：估算要输入小时数并给出百分比；抓包给报文格式与输入框；AI 给可复制提示词。
- 完成时把该设备标成 `trust:'estimated'` 并给一个读数。

### 3.4 状态与无障碍
- **六态**：正常 / 低电 / 充电 / 充满 / 休眠（旧值置灰 + 时间）/ 未知（`—`，不写 0%）。
- 演示控件：「状态预演」可把第 1 台设备切成六态之一，用于验收。
- 键盘：面板 ↑↓、Enter 固定、Esc 关、Ctrl+K 搜索；设置导航 Tab 可达；焦点环可见。
- `prefers-reduced-motion` / 「减少动效」时关动画。
- 语义：`role="dialog"`、`aria-label`、`aria-live` 于通知与读数。

## 4. 六套皮肤必须长得不一样（结构差异，不靠换色）

| 皮肤 | 舞台布局 | 面板形态 | 设置导航 | 小组件区 | 向导 |
| --- | --- | --- | --- | --- | --- |
| VOID | 全屏暗色工作台，左一列长文档 + 右 320px 常驻 live 栏 | 右下角直角 popover，通高列表 | 左侧数字索引 01–08，单列滚动（无 tab） | live 栏顶部横向磁贴条 | 全屏黑底，编号命令行式 |
| AURORA | 浅色渐变 + 居中 1120px 悬浮窗（红黄绿点） | 右上角圆角 18px 卡片，2×2 设备卡 | 左图标胶囊栏 + 中卡列表 + 右预览 | 圆角发光磁贴 + 环形 | 居中大卡 + 三张大选项卡 |
| PORCELAIN | 纸白文档：180px 页边目录 + 正文 | 收据式窄条（点线引导） | 页边编号 + 章节标题，行内控件（下划线） | 索引卡（胶带角） | 纸质表单三步 |


## 5. 代码约定

- 单文件 HTML，`<meta charset="utf-8">`，`<title>` 写清皮肤名。
- `<body data-skin="void">`。
- 一个 `<script>` 在 `core.js` 之后，用 IIFE 包住；`render()` 订阅 `RP.on(render)`。
- 不写内联 `onclick=`；统一 `addEventListener` + 事件委托 `data-act`。
- 不许出现 TODO、占位、点了没反应的按钮。
- JS 插值统一 `RP.escape`。
- 1440×900 与 1280×800 下不横向滚动；设置页内容超出时内部滚动。

## 6. 自检（交付前必须做）

1. 打开页面无白屏、无控制台报错（可用 oil_ui_shoot 截图看）。
2. 截图三张：默认态、打开面板、打开设置；自己 read_image 看一遍，确认没有重叠/溢出/空白。
3. 逐条对照第 3 节，确认 8 页设置都能到达、向导三步能走完、六态能切。
4. 中英切换各看一次。
