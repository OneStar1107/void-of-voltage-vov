# 资源清单与来源（ASSET-MANIFEST）

> 生成日期：2026-12-09｜当前共 **172 个文件 / 12.15MB**
> 本文件回答三件事：**每个文件是什么、从哪来、应用化时怎么用**。
> 原始项目：`<原始原型项目目录>`（原件不在本仓库内）。

---

## 1. 顶层目录

| 路径 | 数量 | 大小 | 是什么 |
| --- | --- | --- | --- |
| `PRD.md` | 1 | 20KB | 产品需求文档 v2.0（当前事实） |
| `AI-PROMPT.md` | 1 | 20KB | 应用化完整 AI 提示词 |
| `DESIGN-SPEC.md` | 1 | 20KB | 设计规范（令牌全部来自原型实测值） |
| `ASSET-MANIFEST.md` | 1 | — | 本文件 |
| `README.md` | 1 | — | 导航与快速开始 |
| `AGENTS.md` | 1 | — | 给下一个 AI 的交接说明 |
| `KICKOFF.md` | 1 | 5KB | 开工交接卡（M1 范围 + 验收 + 首条消息模板） |
| `design/` | 77 | 6.3MB | 原型（21）+ 原型配图（4）+ 品牌矢量（23）+ 设计总览截图（29） |
| `assets/` | 69 | 5.6MB | logo（20）/ 图标（12）/ 界面截图（37） |
| `app/` | 10 | 60KB | 机器可读数据（9 JSON）+ 应用化说明 |
| `docs/` | 7 | 80KB | 旧版文档（历史事实） |
| `tools/` | 2 | 7KB | 数据抽取脚本 + 截图脚本 |

---

## 2. design/prototypes/ —— 三套可运行原型（**只读基线，不要改**）

| 文件 | 大小 | 是什么 | 应用化时怎么用 |
| --- | --- | --- | --- |
| `01-void.html` | 110KB | 皮肤 VOID 完整原型 | 视觉/交互最高参照；移植为 `ui/skins/void` |
| `02-aurora.html` | 198KB | 皮肤 AURORA 完整原型 | 同上 → `ui/skins/aurora` |
| `09-porcelain.html` | 132KB | 皮肤 PORCELAIN 完整原型 | 同上 → `ui/skins/porcelain` |
| `core.js` | 59KB | **共享状态引擎**：11 台设备、10 品牌、267 条 i18n、偏好、通知、向导、日志 | 数据事实源；应用里等价移植（保留 `RP.*` 门面） |
| `motion.css` | 6KB | 12 条微交互共享样式 | 直接复用参数 |
| `SPEC.md` | 8KB | 施工规范与验收清单 | 功能验收基线 |
| `index.html` | 6KB | 三套原型入口 | 本地对照 |
| **`11-design-v2.html`** | 52KB | **设计确认稿 v2**：三套结构对照 + 6 项补齐样张 + 12 条微交互 + 功能矩阵 + 技术栈 + 路线（视觉总览，**必看**） | 应用化时的"设计意图说明书"；内容已拆进 PRD/DESIGN-SPEC，见第 12 节追溯表 |
| **`index.html`** | 6KB | **三套原型总览页**：入口 + 每套定位 + 深链用法 + 已知边界 | 需要"为什么是这三套"时的第一页 |
| `shots/`（4 张 PNG） | 0.6MB | `index` / `11-design-v2` 引用的三套预览图（`void-v3` `void-1` `aurora-final` `porcelain-1`） | 这两个页面能正常显示图的依赖，**不要删** |
| `10/12/15/17/18/19-*.html` | 6–51KB | logo 六方案、像素 logo、组合构图、循环动效等探索页 | 品牌资产来源，只引用不改 |
| `13-icon-study.html` | 9KB | 6 个线性图标方向（16/32px 实测） | 图标备选来源 |
| `14-icon-color.html` | 10KB | 6 个彩色渐变图标方向 | 图标备选来源 |
| `16-pet-sprites.html` | 44KB | 宠物精灵图集（4 角色） | 角色组件素材来源 |
| `20-live-check.html` | 5KB | 单一数据源联动验证页 | 验收工具 |
| `brand-test.html` / `logos-sheet.html` | 1KB / 20KB | 品牌对照页 | 参考 |
| `logos/*.svg`（12 个） | 20KB | 设备品牌矢量：asus / corsair / hyperx / logitech / logitechg / nintendo / playstation / razer / republicofgamers / sony / steelseries / xbox（+ `vov/` 11 个） | 注意：这些是**设备品牌**的简化矢量，非 VOV 自有资产 |

> 权属说明：这批设备品牌矢量是**本项目自行设计的简化标志**（2026-12-09 已确认），不存在第三方商标授权问题。
> VOV 自有资产是 `assets/logo/mark-*.svg`。

---

## 3. assets/logo/ —— VOV 自有品牌资产（20 个 SVG）

| 文件 | 用途 |
| --- | --- |
| `mark-256.svg` / `mark-128.svg` / `mark-64.svg` | 完整版标志，512 网格，用于 ≥48px |
| `mark-32-small.svg` / `mark-16-small.svg` | 小尺寸简化版，≤32px 用 |
| `vov-mark.svg` / `vov-mark-light.svg` / `vov-mark-small.svg` | 深底 / 浅底 / 小尺寸三态（**首选这三个**） |
| `pixel-01-ghost-bolt.svg` | 像素幽灵 + 闪电（原始构图） |
| `pixel-02-cell.svg` | 像素电池（备选图标方向） |
| `pixel-03-vov-wordmark.svg` | 像素字标 VOV |
| `pixel-04-two-sprites.svg` | 双精灵（表达"多设备"） |
| `vov-pet-ghost-bolt.svg` / `vov-pet-ghost-bolt-tile.svg` | 幽灵宠物 + 磁贴版（角色组件 / 空态插画） |
| `vov-01-palindrome.svg` ~ `vov-06-block.svg` | 早期六个 logo 方向（**未采用，仅存档**） |

---

## 4. assets/icons/ —— 12 个图标方向

| 文件 | 方向 | 说明 |
| --- | --- | --- |
| `line-01-slit-cell.svg` | 电芯被斜线切开 | 最贴"电量"，16px 可认 |
| `line-02-ring-charge.svg` | 电量环 + 缺口红点 | 适合做充电动画 |
| `line-03-stack-bars.svg` | 三条递减横条 | 最像系统级工具 |
| `line-04-arc-gauge.svg` | 90° 弧 + 红轴心 | 最"工具"的一版 |
| `line-05-matrix-dots.svg` | 十格点阵 | 把百分比图形化 |
| `line-06-aperture.svg` | 实心底挖 V 槽 + 红点 | 做 App 图标最稳 |
| `color-01-buddy.svg` | 绿色渐变 + 表情电池 | 最"会陪你的工具" |
| `color-02-critter.svg` | 紫渐变 + 猫耳电池 | 24px 能认出表情 |
| `color-03-stack-devices.svg` | 三块叠放面板 + 绿色充电点 | 信息感最强 |
| `color-04-neon-dark.svg` | 深色 + 青紫霓虹弧 | 与 VOID 皮肤最搭 |
| `color-05-bolt.svg` | 橙粉紫渐变 + 白闪电 | 小尺寸最醒目 |
| `color-06-loop-ring.svg` | 青蓝渐变 + 断环白点 | 最平静 |

> 决策未定：App 图标最终用哪一个（见 PRD 第 15 节 D5）。

---

## 5. assets/screens/ —— 37 张界面截图

| 皮肤 | 文件 |
| --- | --- |
| VOID | `void-default-1440` `void-panel-1440` `void-settings` `void-wizard` `void-taskbar` `void-logo` |
| AURORA | `aurora-default` `aurora-ring` `aurora-dial` `aurora-panel` `aurora-settings` `aurora-widget-forms` `aurora-set-devices` `aurora-set-alert` `aurora-set-stats` `aurora-wizard` `aurora-pets` |
| PORCELAIN | `porcelain-default` `porcelain-panel` `porcelain-receipt` `porcelain-settings` `porcelain-six` `porcelain-wizard` |
| 品牌/图标 | `brand-logos` `brand-mark` `brand-pixel` `icon-study` `icon-color` `pet-sprites` `logo-loop` |
| 设计总览 | `design-matrix` `design-motion` |

**新位置实跑验证（2026-12-09 新增 3 张）**：`verify-void-live` `verify-aurora-live` `verify-porcelain-live`——
这三张是用无头 Edge 直接从新项目路径 `design/prototypes/` 打开后截的，证明"文件搬过来以后仍然能跑"，不是旧截图。

**用途**：视觉回归的"金标准"。移植到应用后，同条件截图逐张比对，任何可感知差异都要说明原因。

> 新增的 5 张 = 3 套皮肤 + `index` + `11-design-v2`（后两张证明总览页与设计确认稿在新路径下图片都能加载）。

---

## 6. app/data/ —— 机器可读数据（从 core.js 自动抽取）

| 文件 | 内容 | 生成方式 |
| --- | --- | --- |
| `meta.json` | 产品名、engine 指纹（core.js 的 sha256）、5 个存储键、硬约束 | `node tools/extract-data.mjs` |
| `brand.json` | VOV 品牌定义、logo 文件映射、色板、字体、**i18n 覆盖** | 手工维护 |
| `brands.json` | 10 个设备品牌 `{zh,en,abbr,color}` | 自动 |
| `devices.seed.json` | 11 台种子设备 + 字段 schema + 已配对主机表 | 自动 |
| `prefs.default.json` | 全部偏好默认值 + 每个枚举的合法取值 | 自动 |
| `i18n.json` | 267 条中英文案（`zh`/`en` 扁平 + `full` 原始） | 自动 |
| `device-types.json` | 5 种设备类型本地化名 | 自动 |
| `pets.json` | 4 个角色组件 | 自动 |
| `skins.json` | 3 套皮肤 `{id,file,key}` | 自动 |

重新生成：`cd "<项目根目录>" && node tools/extract-data.mjs`
（只读 `design/prototypes/core.js`，不改任何文件；`meta.json` 会记录新的 sha256）

---

## 7. design/overview/ —— 设计阶段总览截图（29 张）

早期风格探索与总览：`00-cover` `01-void` `02-aurora` `03-brands` `07-anniversary` `08-monolith` `09-porcelain`
`10-ember` `10-nebula` `11-motion` `12-bolt` `12-level` `13-assembled` `13-bento` `13-widgets` `14-app`
`15-screens` `16-matrix` + `b-*`（品牌条）/ `w-*`（小组件）+ `motion-aurora.gif`。

用途：说明"为什么选这三套"，**不是**当前交付物。被废弃的 06/08/10 皮肤仍留在这里作记录。

---

## 8. docs/ —— 旧版文档（历史事实，非当前口径）

| 文件 | 原位置 | 内容 |
| --- | --- | --- |
| `legacy-prd.md` | `docs/PRD.md` | 初版 PRD |
| `legacy-prd-v1.1.md` / `legacy-prd-v1.2.md` | `design/` | 前两版 PRD |
| `legacy-feature-inventory.md` | `docs/` | 66 张参考图逐张核对的功能清单（有图号证据） |
| `legacy-tech-stack.md` | `docs/` | 技术栈调研 |
| `legacy-providers.md` | `docs/` | 各品牌读取协议调研 |
| `legacy-research-rog.md` | `docs/` | ROG 参考软件分析 |

**冲突时以 `PRD.md` / `AI-PROMPT.md` / `app/data/` 为准。**

---

## 9. 没有搬过来的东西（留在原项目）

| 内容 | 原因 |
| --- | --- |
| `rog-power/`（C++ 骨架、CMake、provider 源码） | 上一阶段的技术验证代码，与新项目路线未定（PRD D1）冲突；需要时可按 `docs/legacy-tech-stack.md` 重建 |
| `ROG外设软件参考/`、`设计参考/`（90+ 张 QQ 截图） | 参考素材，非交付物；原件保留在原项目 |
| `design/rebuilt/shots/`（343 张中间调试截图） | 只保留验收用的 32 张，其余留在原位 |
| `.tmp_research/`、`_research/`（抓取的仓库与缓存） | 调研缓存，无复用价值 |
| `design/parts/`、`design/styles/`（拼装中间件与旧样式） | 已被 `rebuilt/` 取代 |

> 所有"没搬过来"的东西仍保留在原始原型项目目录中，未随本仓库提供。

---

## 10. 完整性自检

- [x] 三套原型 + core.js + motion.css 全部在 `design/prototypes/`
- [x] 原型之间相对路径未破坏（`<script src="./core.js">` 可直接跑）
- [x] VOV 标志 5 个尺寸 + 明暗版全部在 `assets/logo/`
- [x] `app/data/` 9 个 JSON 全部由脚本生成且可复现（`node tools/extract-data.mjs` 通过）
- [x] 37 张截图在 `assets/screens/`（32 张验收基线 + 5 张新位置实跑）
- [x] 267 条 i18n key 中英完整
- [x] 无凭据、无密钥、无个人信息（已扫"用户目录绝对路径 / api_key / password / secret / token / sk- 前缀"五类模式）
- [x] 三套原型在新路径可渲染（`verify-*.png`，无头 Edge 实跑）

---

## 11. 工具

| 工具 | 用法 | 说明 |
| --- | --- | --- |
| `tools/extract-data.mjs` | `node tools/extract-data.mjs` | 只读 `design/prototypes/core.js`，重新生成 `app/data/` 中 8 个自动文件（不动 `brand.json`） |
| `tools/shoot.ps1` | `powershell -File tools/shoot.ps1 -Page "01-void.html" -Name "check.png"` | 无头 Edge 截图到 `assets/screens/` |

**`shoot.ps1` 两个已踩过的坑（脚本里已修好）**
1. 无头 Edge 的 `--screenshot` 在**中文/全角括号路径**上写不出文件 → 脚本先写 `C:\temp` 再复制。
2. `file://` URL 必须**逐段百分号编码**，否则中文路径打不开 → 脚本用 `[uri]::EscapeDataString` 处理。
3. 脚本文件必须存成 **UTF-8 with BOM**，否则 Windows PowerShell 5.1 会把中文参数读成乱码。


---

## 12. 设计确认稿 v2 / 总览页的内容去哪了（追溯表）

`index.html` 与 `11-design-v2.html` 不是"又一份文档"，它们是**三套原型的对外说明页**。
其中每一条主张都必须在交付物里有落点，否则就是空话。下面是逐条追溯：

| 设计确认稿 / 总览页的说法 | 落在 VOV 的哪里 | 状态 |
| --- | --- | --- |
| 三套结构互不相同（索引式 / 玻璃窗 / 编辑排版） | `DESIGN-SPEC.md` §3 布局骨架 + §4 组件规格 | ✅ 已落 |
| 30 项功能 / 8 页设置 / 3 步向导 | `PRD.md` §6（按可验收条目重数为 34 条）+ §6.5 八页 + §6.4 三步 | ✅ 已落（数量口径写明差异） |
| 6 项补齐：组件四形态、迷你条、桌面宠物、分段环、精选过滤、配对主机名 | `PRD.md` C1/C4/C5/C6、E1、A7 + `prefs.default.json` 对应字段 | ✅ 已落 |
| 12 条微交互（每条可点） | `DESIGN-SPEC.md` §5 动效表 + `motion.css` + 各皮肤 `@keyframes` 清单 | ✅ 已落 |
| 功能矩阵（三套逐条对齐） | `design/prototypes/SPEC.md` §3 验收清单 | ✅ 已落（原件保留） |
| 技术栈（C++20 + Win32 + D2D，不用 Electron） | `PRD.md` §12 增加了"非技术读者版"说明与三路线对照，推荐 Tauri 2 | ⚠️ 待用户选（D1） |
| 路线：确认风格后再写代码 | `PRD.md` §14 里程碑 M0–M7 | ✅ 已落 |
| 深链：`?open=panel` / `?demo=low` / `?tray=ring` / `?lang=en` | `PRD.md` §17 完整参数表（含每套差异） | ✅ 已落 |
| 已知边界：HTML 不是 exe；托盘/任务栏/双屏为页面内模拟；品牌 logo 为简化近似；性能未实测 | `PRD.md` §15 风险 + `README.md` 来源与许可 + 本文第 9 节 | ✅ 已落 |
| 品牌 logo 用官方矢量（ROG/罗技/雷蛇/赛睿/任天堂/Xbox/PlayStation） | `design/prototypes/logos/`（12 个 SVG）+ 本文第 2 节权属说明 | ✅ 已确认自有设计 |
| "原来的 PHOSPHOR / MONOLITH / NEBULA 已删除" | `PRD.md` §5.1 明确标为已废弃；`design/overview/` 保留历史截图 | ✅ 已落 |

**结论**：这两页的**文字主张**已经全部转成可执行条目；**页面本身**作为视觉总览保留在 `design/prototypes/`，
并用 `verify-index-live.png` / `verify-design-v2-live.png` 证明搬迁后仍可正常打开（含配图）。
