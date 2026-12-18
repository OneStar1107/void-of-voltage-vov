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

## 2026-12-17 · 诊断与工单（T1–T5）

工作区基于 0.12.4（未改版本号、未 commit/push）。

### 自动检查

| 检查 | 结果 |
| --- | --- |
| `node --check`（diag-ui.js / ticket-ui.js / help-launch.js / adapt.js） | 通过 |
| `node tools/linkage-check.mjs` | 26 checks, 26 passed, 0 failed |
| `cargo test --workspace`（TMP/TEMP 指向 E: 盘） | 全绿：vov-core 687+39、vov-band 36、vov-hid 148+168+3+3+7、应用库 148（含 diag/tickets/adapt）均为 0 failed |
| `cargo build`（debug） | 通过（既有项目告警不变） |

### 已做的集成核对

- 三套皮肤设置页均加载 diag-ui / ticket-ui / help-launch；未写 `git commit`。
- 审核并修复：引导流程只由 `vov_diag_finish` 追加一次 finish 阶段；记录官方电量参考值改为标注 baseline 事件，不再追加第二条 baseline。

### 未验证 / 待真机

- 未在本机真实 Tauri 桌面里点完整诊断状态机与工单三分支（本机已有运行中的旧 VOV、C 盘剩余 0 字节；链接需 TMP/TEMP 指向 E: 盘）。
- 诊断 UI 的完整引导 E2E 未跑；工单 UI 只做了 headless Chrome + mock 运行时 57/57 项自测。
- 三皮肤真实截图、高 DPI、屏幕阅读器、真实打开 GitHub/邮件未验证。
- 罗技 G502 真机仍未验证（前一轮工作区改动保留）。
## 2026-12-17 · 0.12.5 小米外设扩展

### 自动检查

| 检查 | 结果 |
| --- | --- |
| `node tools/version-guard.mjs` | 5 checks, 5 passed, 0 failed（0.12.4 → 0.12.5，只动补丁段） |
| `node tools/linkage-check.mjs` | 26 checks, 26 passed, 0 failed |
| `cargo test --workspace`（TEMP/TMP 指向 E: 盘） | 全绿：vov-core 702+39、vov-band 36、vov-hid 169+3+3+7、应用库 148，共 1107 条，0 failed |
| `cargo build --release`（TEMP/TMP 指向 E: 盘） | 通过（2m26s，target/release/vov.exe 15,751,168 字节） |

### 小米外设

- **Xiaomi Mi Mouse 4 Pro**（2717:50FC, MI_02, FF03:0000, 32 字节无编号报告 + Windows Report-ID 0 槽 = 33 字节）：新增 `query_mouse4pro`、`parse_battery4pro`、`mouse4pro_is_candidate` 与扫描接入；只在严格命中 VID/PID、MI_02、FF03:0000、in/out 长度 33、报告 ID 仅 0 时打开设备。协议依据 `.local/repos/myfinder-device-battery/engine/providers/xiaomi_mouse.py`（PR #91）。纯 `vov-core` 单测 7 条（含 level 1..100 全量、level 0/超范围、回显、错误前缀/非零报告 ID 拒绝、错误 collection 不打开设备）。
- **Xiaomi Gaming Mouse 2 有线前缀修正**：2026-12-17 抓取的官方 web G-HUB 脚本按 productId 传前缀：2717:5110（有线）→ payload[0]=0x00，2717:5111（2.4G）→ payload[0]=0x01；回复 byte1 同前缀。`feature_request(pid)` / `parse_reply(pid, reply)` 现在按 pid 生成并严格匹配对应前缀（此前固定 0x01，可能拒收有线回复）。
- **Xiaomi MK84 键盘**（320F:00AA / 00AB, FF1C:0092, Report ID 4, payload 63/31 字节）：新增 `xiaomi_kbd` 模块、`query_mk84` 与 scan 接入。查询 `00 00 16` 补零后末字节校验（官方 `calculateChecksum`，本帧 0xE6）；回复 payload[2]=0x16、payload[4]=chargeState（2 充电，0/1 未充电）、payload[5]=batteryLevel（1..100）。协议依据官方 web G-HUB bundle 静态取证（`Tf={model:"K001",name:"Xiaomi MK84"}`、WebHID filter `320F:00AA/00AB FF1C:0092`、class 包长 63/31、`processStandardReport` case 22）。
- **品牌表回归修复**：工作区里 `app/data/brands.json` 被按当时只有 77 个品牌的 `design/prototypes/core.js` 重新生成，丢掉了 0.12.2 追加的 56 个品牌（apple、beats、aula、xiaomi 等），导致 `extended_matrix` 报 `aula-a7pro-24g -> unknown brand aula`。已把这 56 个品牌补回 `core.js` 的 `BRANDS` 源表并重新 `node tools/extract-data.mjs`，`brands.json` 恢复 133 个品牌且与 HEAD 一致。

### 未验证 / 待真机

- 本机没有小米电竞鼠标 2、Mi Mouse 4 Pro、MK84：三条小米读取路径都只有合成字节单测，未做真机读取。
- Mi Mouse 4 Pro：Windows 真机的 33 字节 WriteFile/ReadFile 时序待硬件确认；协议不报告充电状态（`charging = None`）；未做 USB physical parent 校验（`hid::DeviceInfo` 不暴露该字段）；Windows 未提供报告 caps 时按无编号放行。
- Xiaomi Gaming Mouse 2 有线的 0x00 前缀依据官方 G-HUB 静态脚本修正，尚未在有线真机复测（0.12.4 时期的实现对 5110 也发 0x01）。
- MK84：商业名与 320F VID（EVision 通用控制器）来自官方 G-HUB 路由 `name:"Xiaomi MK84"`，无独立零售页交叉印证；Windows 报告长度、充电状态语义、离线 0% 行为未真机验证。
- 本轮调研过、但无公开协议字节未接入（需真实设备抓包或 AI 适配助手诊断报告逐款适配）：小米无线鼠标 Lite 2/3（2717:503A）、小米键鼠套装 2/3（2717:5055 / 50D2）、小米机械键盘 MK71 Pro、Xiaomi Mouse X1、小米/Redmi Buds 系列（经典蓝牙 RFCOMM 0xFD2D + SAFER+ 或私有 BLE GATT / Fast Pair 广播，VOV 没有对应传输层）。
- 标准 BLE Battery Service `0x180F/0x2A19` 在 VOV 已有通用读取路径，不重复新增；但 `bt.rs` 的 `keep_node` 要求有 PnP 电量 / HOGP 0x1812 / Xbox，且入口只枚举 `BTHLE\`，纯 BLE 音频设备（只有 0x180F）不会进入候选——本轮未改这条通用入口。

## 2026-12-18 · aigo 品牌标 + YJX 平台鼠标电量协议（本地未发布）
- 变更：`app/ui/brand-marks.js` 新增 aigo（24×24 单色路径，77 个品牌）；`brands.json` 134 项（core.js 同步）；`assets/brand-svg/{,light,dark}/aigo.svg`、`marks.rs`、`brand-marks.bin`、README 77 品牌总览图全部重建。
- 新增协议 `yjx-mouse`（`vov-core/protocols/yjx_mouse.rs`、`vov-hid/yjx_io.rs`）：YJX-CHIP 平台 A8A4/A8A5 × PID 2255/2256、`FF01:0010`、64/65 字节报告；只读 0x30 电量查询（三条公开编码依次尝试），回复 `AA 30` 的 payload[8] 为电量、payload[9] 为充电位；0 电量按休眠/离线拒绝，绝不显示 0%。来源：YangMieh/DFM80-SimpleDriver PROTOCOL.md、legard20/Aigo-GM80-Plus-Control、hex-dump/perihub yjx-mice.md、mimuruu/EWEADN-GS02-Pro-Control（MIT）、myfinder-device-battery issue #8/#2336/#1713。
- 自动检查：`cargo test --workspace` 通过（148+36+709+39+169+3+3+7 = 1114 项，0 失败）；`node tools/linkage-check.mjs` 26/26；`cargo build --release` 与 `cargo build --release -p vov-hidprobe` 成功；重建后的 `vov-hidprobe scan` 读回 ROG 战刃 3 AP 66%（本轮中间态）/ 西伯利亚 T7 GT 100% / 飞智 BS2 Pro 94%，errors=[]。
- 安装：E:\Void Of Voltage\vov.exe 已替换为本次 release 构建并重启（旧版备份 `vov.exe.0.12.5-20261218.bak`）；未改版本号。
- 未验证（重要）：本机 `vov-hidprobe list`、历史 PnP 与 VOV 状态均没有爱国者 M186 / A8A4 / A8A5 / 25A7 设备，无法对 M186 抓包或真机确认；YJX 电量解析只有单测（用公开真机回包 `aa 30 a5 0b 0a 01 01 01 2e 00 00 00` 与充电态回包）。aigo GM80 Plus 社区文章提到个别固件 0x30 可能返回静态 80%，本轮标 `trust=documented`，未在 aigo 硬件复测。aigo A100/A108 键盘的 25A7:FA70 接收器没有公开电量通道（反馈称官方软件也读不到），未新增电池读取。

## 2026-12-18 · 0.12.6 发布验证

- 版本：`0.12.6`（Cargo.toml version + release-version、vov-core/Cargo.toml、Cargo.lock、tauri.conf.json、RUN.txt 同步）；`node tools/version-guard.mjs` 5/5。
- `cargo test --workspace`：1114 passed / 0 failed（vov-band 148、外壳 36、vov-core 709、vov-hid 169、验收 39、vov-band 其他 3+3、vov-hidprobe 7 等）；`node tools/linkage-check.mjs` 26/26。
- `cargo build --release` 成功（3m31s）；`dist/VOV-0.12.6-win64/` 9 文件扁平包（含 SHA256SUMS.txt，CRLF），zip 6,312,993 B；`tools/build-installer.ps1` 生成 `dist/VOV0.12.6.exe` 4,818,874 B（FileVersion/ProductVersion 0.12.6）。
- 安装版：`E:\Void Of Voltage\vov.exe` 替换为 0.12.6 并启动（pid 33752），状态文件正常写入；重建后的 `vov-hidprobe scan` 6 台设备、errors=[]（T7 GT 100%、飞智 BS2 Pro 94% 等）。
- 仍未验证：本机未接入爱国者 M186 或任何 A8A4/A8A5 设备，YJX 协议仅单测级验证（真实回包样本 + 充电态样本）；M186 是否走 YJX 平台未知。
