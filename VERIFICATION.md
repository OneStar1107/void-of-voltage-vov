# 验证记录

本文件记录当前公开版本 **0.9.6** 的自动检查、实机证据与已知差异；更早版本的记录保留在 Git 历史中。

## 2026-12-14 · 0.9.6 文档与媒体重建

环境：Windows 11 26H2，2560×1600 @150%，安装版 `vov.exe`（文件版本 0.9.6），设备表 6 台（ROG 战刃 3 AP、ROG 夜魔 X、西伯利亚 T7 GT、Xbox 无线手柄、飞智 BS2 Pro、ROG 夜魔）。

### 自动检查

| 检查 | 结果 |
| --- | --- |
| `cargo test --workspace`（`app/src-tauri`，本地 MSVC + Windows SDK） | **113 + 27 + 253 + 37 + 20 = 450 passed, 0 failed, 0 ignored**（外壳 113、`vov-band` 27、`vov-core` 253、验收 37、`vov-hid` 20；doc-tests 0） |
| `node tools/linkage-check.mjs` | **20 checks, 20 passed, 0 failed**（i18n 306 / 306；三皮肤、三菜单、三组件、设置分区、偏好消费者、原生带区与契约） |
| `node tools/version-guard.mjs` | **2 checks, 2 passed, 0 failed**（当前为三段 0.9.6；本机克隆无 `v*` tag，只做格式检查） |

存在既有编译器警告（未使用依赖 `deskband11lib`、`vov-hid/src/scan.rs` 中未读取的赋值等），不影响测试结果。

### 实机界面证据

以下截图均来自上面那份 0.9.6 安装版，真实窗口、150%，由本机 `ok-use` 截取；原始图保存在本地 `docs/media/raw096/`（`docs/` 不进公开仓库）。

| 表面 | 采集内容 |
| --- | --- |
| 设置 | 三套皮肤 × 8 页，共 24 张：我的设备 / 外观 / 小组件 / 提醒 / 读取 / 通用 / 统计 / 关于；窗口均为 1680×1170 物理像素（1120×780@150%） |
| 面板 | VOID 462×720、AURORA 594×690、PORCELAIN 480×480（物理像素）；`--panel=<skin> --panel-sticky` |
| 任务栏带 | VOID / AURORA / PORCELAIN × 图标+数字 / 胶囊条 / 数字环 / 刻度表盘，共 12 张，都是 `VovBandHost` 实际窗口的屏幕合成 1:1 截图（675×48 物理像素，32 DIP 盒） |
| 桌面小组件 | VOID 多设备形态真实窗口 354×204；设置 03 页的六形态实时缩略图 |
| 托盘设备图标 | `--dump-icons` 从运行中的 VOV 导出：三皮肤 × 键盘 / 鼠标 / 耳机，各 24px（2358 字节 BMP），三份皮肤文件哈希互不相同 |

本轮截图中两台 ROG 设备的真实状态为「未连接」（键盘保留 87%、鼠标保留 100%），T7 GT 为满电 100%；README 的芯片图与状态说明如实反映这个时刻，没有改成演示数字。

### 启动时间线

清空 `%LOCALAPPDATA%\VOV\boot.log` 后，以 `--boot-trace` 启动 release 0.9.6，6 台设备，单次记录如下（文件缓存已热，属于连续启动，不是登录后的磁盘冷启动）：

| 标记 | 时间 |
| --- | --- |
| `process-age` | 18 ms |
| `tray-ready` | 30 ms |
| `band-window` | 43 ms |
| `band-first-frame` | 74 ms |
| `band-attached` | 75 ms |
| `panel-prebuild-begin` | 634 ms |
| `discover-prefetch:6dev` | 927 ms |
| `settings-ready:panel` | 1049 ms |
| `discover-scan-done:6dev`（启动补扫） | 4228 ms |
| `working-set-trimmed` | 7036 ms |

另外两次同条件连续启动：进程标记 17–20 ms、托盘 30–43 ms、带窗口 43–53 ms、带首帧 69–86 ms、设置面板页 1048–1060 ms。原始记录：本地 `docs/media/raw096/boot-clean.log`、`boot-run1..3.log`。

### 说明文档与媒体

- `README.md` 与 `README.en.md` 按 0.9.6 重写为镜像结构：首屏结论 + 主图；核心能力表；项目特色；长内容全部放进 `<details>`；快速开始、源码构建、文档地图、隐私与安全、许可。
- 重建的媒体：`assets/readme/` 下 `hero.png`、`panels.png`、`chips.png`、`chips-en.png`、`tray-icons.png`、`widget-forms.png`、`widget-void.png`、`status.png`、`status-en.png`、`startup.png`、`about.png`、`demo.gif`（9 帧）、`band-forms.png`；`brand-marks.png` 与 `brand-marks-list.png` 已由 2026-12-14 的 75 品牌源生成，本轮核对后保留。
- 生成脚本全部改为读取 `docs/media/raw096`：`tools/make-readme-media.py`、`make-panels.py`、`make-chip-sheet.py`、`make-tray-sheet.py`、`make-status.py`、`make-startup.py`。
- 发布前检查：README 内相对链接与图片目标均存在、`<details>` / `<summary>` 配对、两个 README 的章节与图片数量一致、禁止词（未完成 / 未验证 / 未实现 / 待办 / 已知限制及英文对应）为 0。
- 重写了 `ARCHITECTURE.md`（删去指向已不存在的 `PERFORMANCE.md` 的链接与旧 Deskband 子窗口描述，改为原生分层弹窗、统一采样、实际线程与启动数据）、`VERIFICATION.md`、`SECURITY.md`、`RUN.txt`、`app/README.md`，并修正 `TRADEMARK.md`、`assets/tray/README.md` 中的品牌来源分类。

### 本轮未重拍 / 未验证

- 没有重新拍托盘右键菜单、悬停标签、通知弹窗、适配向导、英文界面与浅色模式界面；这些由代码、既有测试与联动门禁覆盖，但不是本轮新图。
- 双显示器、非 150% DPI、运行中缩放、屏幕阅读器、Windows 10 实机、真实人手极速连点仍未有当前版本的真机证据。
- 罗技 HID++ 2.0 只有字节级单测，本机没有罗技硬件；蓝牙厂商 GATT 的实时读数依赖当前实际外设，本轮没有人工插拔数据线复测。
- “磁盘冷启动 / 开机登录后的第一次启动”未测；启动图表是热缓存连续启动。
- 安装包静默安装 / 卸载回归、自动更新完整端到端流程未在本轮重跑。

## 验收方法

1. 从 [最新 Release](https://github.com/Ysto1oarX/VOV/releases/latest) 下载 zip 解压或运行安装包，打开 `vov.exe`。
2. 任务栏带与托盘出现且只运行一个实例；左键托盘开合面板，右键打开菜单，菜单与面板齿轮可进设置。
3. 设置 8 页可切换；切皮肤时窗口不重建、不跳位、保留当前分区；Esc 关闭设置。
4. 任务栏带显示在线设备的真实读数，无读数的设备显示 — 或保留最后实测值并标状态，不出现假 0%。
5. 面板可搜索、置顶、拖拽重排；重启后顺序保留。
6. 设置 03 页可切换六种小组件形态、S/M/L 与四种落点；回到桌面看小组件位置与形态。
7. 设置 06 页可关闭启动更新检查；设置 08 页的版本、内存、CPU 读数与系统观察一致。

判定只有三档：**通过 / 不通过 / 不覆盖**；上面「本轮未重拍 / 未验证」的项目属于不覆盖，不代表通过。
