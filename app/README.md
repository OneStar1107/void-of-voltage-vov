# app/ —— 应用目录

`app/` 包含运行时的全部内容：数据合同、Tauri 外壳与 Rust 工作区、三套皮肤的前端。架构与线程边界见仓库根 [ARCHITECTURE.md](../ARCHITECTURE.md)。

## 目录

```text
app/
├─ data/                  运行时数据合同（由 tools/extract-data.mjs 生成，不要手改）
├─ ui/                    三套皮肤：panel / aurora / porcelain / settings-* / widget-* / menu-* / rp.js
└─ src-tauri/
   ├─ Cargo.toml          工作区：vov 外壳 + vov-core + vov-hid + vov-hidprobe + vov-band
   ├─ tauri.conf.json     没有静态启动窗口，窗口由 Rust 按需构建
   ├─ capabilities/       Tauri 权限
   ├─ src/                Tauri 外壳与 Windows 集成（详见 ARCHITECTURE.md 的目录表）
   └─ crates/
      ├─ vov-core/        领域层，无 Tauri：模型、偏好、规则、供电、统一采样、协议、历史、i18n
      ├─ vov-hid/         Win32 HID / 蓝牙 GATT / 统一采样适配
      ├─ vov-hidprobe/    无 UI 的扫描 CLI
      └─ vov-band/        原生 GDI+ 任务栏带渲染器
```

## 运行测试

```powershell
cd app/src-tauri
cargo test --workspace     # 外壳 + 四个工作区 crate
cargo test -p vov-core     # 只测领域层，迭代更快
cargo check -p vov         # 只检查外壳
```

前提：Rust MSVC 工具链、Visual Studio 2022 C++ 生成工具、Windows 10/11 SDK、WebView2 Runtime。数据与 UI 联动检查还需要 Node.js：

```powershell
node tools/linkage-check.mjs
node tools/version-guard.mjs
node tools/extract-data.mjs   # 重新生成 app/data/*.json（除 brand.json）
```

## 构建

```powershell
cd app/src-tauri
cargo build --release
# 产物 target/release/vov.exe；安装脚本还要打包 target/release/deskband11lib.dll 这一遗留依赖
cd ../..
powershell -File tools/build-installer.ps1
```

## UI 规则

- 三套皮肤共享同一个 `rp.js` 门面与同一份 `vov://state` 快照；设备作用域只写在 `rp.js`，面板是总表，不按表面开关过滤。
- 面板、设置、小组件、菜单都用 WebView2；任务栏带与悬停标签是原生窗口。创建/关闭 WebView2 窗口只能放在 `uiop::defer_named` 作业里，作业内只能调 `*_locked` 函数。
- 面板的置顶顺序只写在 `RP.panelOrder()`：置顶设备按最新 ticket 在前，其余按设备表顺序；`pinSeq` 无上限并持久化。
- 设置窗口只有一个 1120×780 文档容器；换肤走 `navigate` 原位替换并保留分区，不重建窗口、不 `center()`。
- 任务栏带和小组件共享同一份六形态/尺寸/状态渲染规则（JS 预览与 `vov-band` 各有门禁核对）；改布局先跑 `node tools/linkage-check.mjs` 与 `node tools/verify-band-matrix.mjs`。
- 数据合同 `app/data/*.json` 由 `design/prototypes/core.js` 生成；新增偏好必须有默认值、读取消费者与 UI 入口，否则联动门禁失败。

## 状态文件

路径：`%APPDATA%\VOV\state.json`；另有 `notify-state.json`（低电 / 满电去重）与 `pet/`。

```json
{
  "schemaVersion": 1,
  "rp.prefs.v3": {},
  "rp.devices.v3": [],
  "rp.wizard.v3": {},
  "rp.log.v3": [],
  "rp.pet.v1": {},
  "rp.widget.v1": {},
  "rp.history.v1": {}
}
```

写入走 `state.json.tmp` → 备份 → 替换；损坏的 state 会重命名为 `state.corrupt-<毫秒>.json` 后从默认值启动，不会被静默忽略。样本环只在内存，日历史持久化、最多 30 天。

本地日志与运行标记在 `%LOCALAPPDATA%\VOV`（`boot.log`、`band.log`、`hover.log`、`edges.log`、`crash.log`、`hang.log`、`taskbar-side.txt`、`taskbar-align.txt`、更新暂存）。
