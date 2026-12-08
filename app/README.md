# app/ —— 应用目录（M1 / M2 已建立）

> 本目录包含数据事实（`data/`）、M1 数据层（`src-tauri/`）与 RP 门面（`ui/`）。
> 不要在这里放原型 HTML——原型在 `design/prototypes/`，是只读验收基线。

---

## M1 · 数据层（2026-12-09 建立）

```text
app/
├─ data/                       只读数据事实（9 个 JSON，生成脚本见 tools/extract-data.mjs）
├─ src-tauri/
│  ├─ Cargo.toml               workspace；cargo test 同时覆盖外壳与 vov-core
│  ├─ tauri.conf.json          Tauri 2 配置；M1 默认不显示窗口
│  ├─ capabilities/default.json
│  ├─ src/                     Tauri 外壳：lib.rs / main.rs / commands.rs / tray.rs / panel.rs
│  └─ crates/vov-core/         领域层（无 Tauri 依赖，可独立测试）
│     ├─ src/data.rs           读取并校验 app/data/*.json（编译期内嵌）
│     ├─ src/model.rs          设备 / 向导 / 日志 / 通知 / 六态模型
│     ├─ src/rules.rs          六态顺序、剩余时间、免打扰、历史曲线
│     ├─ src/i18n.rs           267 key 校验、t(key, vars)、品牌覆盖
│     ├─ src/prefs.rs          默认值 / options / 严格 setter / 恢复默认
│     ├─ src/store.rs          state.json 读写、设备/偏好/向导/日志/通知
│     └─ tests/m1_acceptance.rs
└─ ui/
   ├─ rp.js                    RP 门面（方法签名对齐 design/prototypes/core.js）
   ├─ index.html               M1 开发验证页（不是三套皮肤）
   ├─ dev.css
   ├─ panel.html               M2 托盘弹出面板（按 rebuilt 01-void 复刻）
   ├─ panel.css
   ├─ panel.js
   └─ brand-marks.js           M2 设备品牌标记（与复刻稿同源）
```

### 运行测试

```powershell
cd app/src-tauri
cargo test                 # 外壳 + vov-core（31 项 M1 单测）
cargo test -p vov-core     # 只测领域层，迭代更快
cargo check -p vov         # 只检查 Tauri 外壳
```

前提：Rust（MSVC 工具链）+ Visual Studio 2022 C++ 生成工具 + Windows 10/11 SDK，
并在已配置 MSVC 链接器与 SDK 的终端里运行（例如 Developer PowerShell for VS 2022）。
Tauri 外壳在 M1 不显示窗口；需要查看开发验证页时设置 `VOV_SHOW_DEV_WINDOW=1` 后运行。

### 状态文件

路径：`%APPDATA%\VOV\state.json`。顶层键沿用原型的 localStorage 键名，
并与 `meta.json.storageKeys` 逐一校验：

```json
{
  "schemaVersion": 1,
  "rp.prefs.v3": { },
  "rp.devices.v3": [ ],
  "rp.wizard.v3": { },
  "rp.log.v3": [ ],
  "rp.pet.v1": { "image": "", "name": "" }
}
```

写入使用 `state.json.tmp` → 备份 `state.json.bak` → 替换；
损坏的 state.json 会重命名为 `state.corrupt-<毫秒>.json`，然后从默认值开始，
不会被静默忽略。

### M1 与 core.js 的已知差异

1. **六态顺序按 PRD §7.1**：`unknown → asleep → charging → full → low → ok`。
   因此 `battery=null` 的设备即使 `asleep=true` 也是 `unknown`；
   `charging=true && battery=100` 是 `charging`（core.js 会返回 `full`）。
2. **恢复默认不保留当前皮肤**：严格写回 `prefs.default.json`（KICKOFF §6 要求逐字段相等）。
3. **忘记设备不会在重启后复活**：state.json 里的设备表是权威；core.js 会补回缺失的默认设备。
4. **日志由 i18n key 组合生成**：原型在 core.js 里硬编码中英日志文案，应用版不把中文写进 Rust。
5. **`RP.refresh()` 在 M1 明确失败**（`E_READ_UNAVAILABLE`），不伪造读数；协议读取在 M6。
6. **RP 变更方法返回 Promise**（`setPref` / `pin` / `rename` / `wizardSet` …），读取仍是同步快照；
   移植皮肤时在 `await` 后渲染或用 `RP.on(render)` 接收 Rust 事件。
   `RP.exportLog()` 也返回 Promise（成功值为日志文件路径），不是 core.js 的布尔值。

---

## M2 · 托盘 + 面板（2026-12-09 建立）

- 托盘图标按最低电量重绘：环形进度；低电红、充电/充满绿、休眠/未知灰、正常白。
- 悬停提示：设备名 · 电量 · 状态 · 读数时间；没有真实读数时明确显示 `—`。
- 右键菜单：打开面板、全部设备、只看已固定、退出 VOV。
- 左键托盘开关面板；面板内点空白、Esc、右上角 ×、再点托盘都能关闭。
- 键盘：↑/↓ 移动，Enter 固定/取消固定，Esc 关闭，Ctrl+K 聚焦搜索。
- 面板按 `design/rebuilt/01-void.html` 1:1 复刻：像素标、设备数、刷新/关闭、
  搜索、`全部`/`桌面`、品牌标记、底部固定提示；内容宽 296、高 468。
- 面板数据仍来自 M2 种子快照；M6 之前没有真实 HID 读数。复刻稿没有顶部
  “示例/过期”横幅，因此当前数值只用于 M2 视觉验收，M6 必须替换为真实读数。

开发时可用 `VOV_SHOW_PANEL=1` 直接打开面板；正常使用从托盘左键打开。

尚未接入（按里程碑延后，不在 M2 冒充完成）：

- 立即刷新 / 真实 HID 读取：M6。
- 设置页：M4。
- 自启与单实例：M7。
- 适配新设备：M4/M6。
- 三套皮肤速切与完整三套面板：后续皮肤里程碑；M2 先落一套 VOID 面板。

---

## 后续里程碑目标结构（M2–M7）

```text
app/
├─ data/                       已就位：9 个 JSON，应用的初始事实
├─ src-tauri/
│  ├─ crates/vov-core/         M1 领域层（设备/偏好/向导/日志/i18n/六态）
│  ├─ crates/vov-hid/          待建：设备枚举 + 协议读取（M6）
│  └─ src/win32/               待建：托盘、任务栏 band、双屏、自启、单实例（M2/M3/M7）
└─ ui/
   ├─ rp.js                    RP 门面（M1 已建立）
   ├─ skins/void/              ← 从 01-void.html 移植（M2+）
   ├─ skins/aurora/            ← 从 02-aurora.html 移植（M2+）
   └─ skins/porcelain/         ← 从 09-porcelain.html 移植（M2+）
```

---

## 移植原则（决定成败的三条）

1. **保留 `RP` 门面**。原型里三套皮肤只调用 `RP.*`（见 `design/prototypes/SPEC.md` 第 2 节）。
   应用里做同名对象、内部改成 `invoke(...)` + 事件同步，皮肤文件几乎只需换一行 `<script src>`。
2. **数据字段一个都不改名**。`battery` / `asleep` / `trust` / `drain` / `vidpid` / `seen` 与 `devices.seed.json` 保持完全一致，
   否则三套皮肤、统计曲线、向导的判定会一起错。
3. **UI 只渲染，不做业务判断**。六态判定、阈值、免打扰、剩余时间全部在 Rust 侧算好再推给 UI。

---

## 数据校验（M1 已做到的检查）

```text
[x] 读入 i18n.json 后，默认中文下所有 t(key) 都有值；缺失立即 fail closed
[x] 读入 prefs.default.json 后，"恢复默认"写回的值与文件逐字段相等
[x] devices.seed.json 的 11 台设备全部通过 schema 校验（battery 允许 null）
[x] meta.json 的 storageKeys 与应用实际使用的键一致
[x] brand.json 的 i18nOverrides 生效：关于页显示 Void Of Voltage，不是 ROG POWER
```

---

## 重新生成数据

```bash
cd "<项目根目录>"
node tools/extract-data.mjs
```

脚本只读取 `design/prototypes/core.js`，不会修改任何源文件；输出覆盖 `app/data/` 中除 `brand.json` 之外的 8 个文件。
