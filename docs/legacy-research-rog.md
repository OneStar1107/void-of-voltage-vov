# 调研证据账本 · ROG 协议 / 20 周年视觉 / 同类产品 / 性能基线

> 2026-12-09 ｜ 本机 web_search / web_fetch 的 provider 未注册，DuckDuckGo / Google 均不可达。
> 实际取证路径：直连 HTTP 抓取 + GitHub REST API + Baidu + 官方站点与官方 CDN 资源。
> 凡未取到证据的条目都标「未找到可靠来源」，不臆造。

## 一、ROG 电量协议（一手代码 / 真实转储）

### 1.1 ROG 不用标准 HID Battery Strength

标准页确实存在（HID Generic Device Controls 0x06/0x20；Battery System 0x85/0x65），BatteryHub 的 generic 驱动就是这么判断的。但**多个 ROG 设备的真实 HID 集合转储里都没有 0006:0020**：

| 设备 | 暴露的集合 |
| --- | --- |
| ROG OMNI RECEIVER 0B05:1ACE | FF02 / FF00 / FF01 / FFC0–C2 + 0001:0006 |
| ROG Azoth X | FF00 / FF01 / FF02 + FFC0–C2 |
| ROG Claymore II | FF00:0001 65/65 |
| ROG Pelta | FF00:0001 / FF07:0212 / FF0B:0104 |
| ASUS MD200 | FF01:0001 65/65、FF0A:0001 33/33 |

**结论：没有任何可证实的 ROG 型号走标准电量页。** 标准 HID 只作其他品牌的兜底。

### 1.2 键鼠协议骨架（BatteryHub rog.cpp / G-Helper AsusMouse.cs 交叉验证）

- 查询：[reportId][0x12][sub]；键盘 sub 0x01，鼠标 sub 0x07。
- 有效：[1]==0x12 且 [2]==sub；[1..2]==FF AA = 设备没应答（睡眠/关机）。
- 偏移按含 report id 的字节：键盘电量 [6]、充电 [9]==1；鼠标电量 [5]、充电 [10]!=0。
- 例外：**Falchion 系列电量在 [11]**；Strix Carry 在 [7]；老款鼠标是 0–4 粗档 ×25。
- 采集窗口：键鼠 500ms；收到 <11 字节即失败。
- 通道：OMNI 键盘 col02（0xFF00, rid 0x02）、鼠标 col03（0xFF01, rid 0x03）；直连/普通 dongle 多为 interface 1 无编号报告、输出 65 字节。

### 1.3 OMNI 配对表

- 在 mi_02&col01 写 **01 A0 00 00**，读 64 字节。
- **应答从 byte 5 起，每 4 字节一个槽位**，前两字节 LE16 PID，**遇 PID 0 结束**（没有数量字节）。
- 用 PID 反查型号表后分通道读电量。
- **空槽也回 FF AA**：只有本会话曾清醒应答过的设备才允许显示「睡眠」。
- 同 PID 冲突：Azoth 96 HE（1C10）挂在 SpeedNova 8K 接收器 1AD0 上，而 1AD0 同时是 Harpe II Ace 通道 → 读取但不 claim。
- 多接收器去重**不要用 Container ID**，用路径去掉 &colXX 后的实例段。

### 1.4 耳机 / 耳塞

- 集合 0xFF00 / usage 0x0001，interface 3，64 字节。
- CC 12 07 → [5] 休眠分钟、**[6] 电量%**（0xFE=未知）、[7] 低电提醒%。CC 12 08 → [5]==1 充电。
- 首包延迟可达 ~750ms，窗口给 1200ms；FF AA（在 [5..6] 或 [1..2]）表示睡眠。
- Cetra Open Wireless（0B05:1CAC）：CC 12 12 → [5] 左、[6] 右、[7] 盒（盒电量非实时，0 视为未上报）。

### 1.5 蓝牙

- 属性键 DEVPKEY_Bluetooth_Battery = {104EA319-6EE2-4701-BD47-8DDBF425BBE5}, PID 2；配合 DEVPKEY_Device_IsConnected 判断在线。
- **ROG 蓝牙可用性未证实**：peripheral-battery-tray 的 ROG 支持表里蓝牙一栏全是 Not supported。
- 因此蓝牙只作通用兜底：读到就显示，不承诺 ROG 蓝牙一定有值。

### 1.6 工程坑（都有代码/issue 佐证）

- 休眠：FF AA → 保留上次读数并置灰，绝不显示 0%。
- 0 不等于没电（鼠标侧 0 = 不可用）。
- 独占访问：必须 FILE_SHARE_READ | FILE_SHARE_WRITE，否则和 Armoury Crate 打架；失败按 READ|WRITE → READ → 0 权限逐级降级。
- 厂商 UWP 独占后连枚举都拿不到名字，要从设备路径反解 VID/PID。
- 充电位不统一（键盘 [9]、鼠标 [10]、耳机 CC 12 08 的 [5]），不能一个 offset 通吃。
- 「未知」哨兵值存在（Pelta 0xFE）；0 还会连带影响在线判断（G-Helper 用 Battery > 0 判就绪）。
- 唤醒后要有限次退避补采（3s / 5s / 10s / 15s），不是查一次没有就算了。
- 查询要有节流；内核驱动与 G-Helper 都在限频。

### 1.7 型号表规模

BatteryHub 的 kModels 覆盖约 50 个 PID：Azoth / Azoth Extreme / Azoth X / Falchion / Falchion RX / Strix Scope II 96 系列键盘；Chakram / Gladius II·III / Keris / Spatha / Pugio / Strix Carry / Impact 系列鼠标。实现清单可直接按此建表。

## 二、ROG 20 周年视觉（官方资源）

### 2.1 官方配比（最硬的一条文字证据）

> ROG Black 70% · ROG Red 2% · Crystal Lens 18% · Radiant Gold 10%
> 来源：https://rog.asus.com/content/rog-edition-20/

### 2.2 色值

| 用途 | 值 | 出处 |
| --- | --- | --- |
| Radiant Gold 主色 | **#EACB72** | 官方 20 周年页 hd-style.css（全页出现 20 次） |
| 金色渐变 | #F6D77B / #D5AD4D / #BEA250 | 同上 |
| 色卡实测 | 亮部 #F2D377 / 暗部 #CCA448 | 官方 radient-gold.png 像素统计 |
| 20 周年红 | **#D81522** | hd-style.css |
| ROG Black | #131313 / 次层 #1D2124 | hd-style.css |
| 分隔线灰 | #8C8F90 / #9E9E9F | 官方装饰 SVG |

未找到：Pantone / CMYK 官方值；**「官方 ROG 红 = #FF002C」无法证实**（实测到的是 #CC000E 站内主红、#D81522 周年红、#F51928 色卡）。

### 2.3 标识构成（看官方素材得出）

- 「20」是**空心线框数字**：外轮廓 + 内轮廓双线，内部带极细技术制图线；「0」右下伸出一条约 60° 的斜向尖角尾巴。
- 「ANNIVERSARY」小号大写、强字距，**压在「20」的左下角**，不是居中在下方。
- ROG 之眼是**独立的「水晶镜片」素材**（黑玻璃 + 白高光边），与数字并置，不是把眼睛嵌进 0 里。
- 官方对两者的命名：Signature Pro-Developed Shape / ROG Edition 20 themed ROG Eye。
- 未找到官方标识规范（间距、最小尺寸、安全边距、单色版）。

### 2.4 品牌基础

- 标语：For Those Who Dare（站点级，全大写首字母、独立成句）。
- 字体（官方 fontHQ.css）：**ROGFonts-Regular、Trade Gothic LT Pro、Roboto Condensed**，fallback Segoe UI。**没有「ROG Sans」这个说法**。桌面程序可用替代：窄体无衬线 + 大写字距（本项目用 Bahnschrift 代替，需注明是替代）。
- ROG 之眼 SVG（logo-rog.svg）：三条渐细刀锋状封闭填充路径，无描边；负空间约 1:1；视觉重心偏右下；与 REPUBLIC OF GAMERS 字标横向 lockup；SVG 不含颜色（currentColor），所以「ROG logo 的官方红」不存在唯一值。

### 2.5 官网 UI 可量化部分

- 底色 #131313 / #1D2124；装饰体系是 1px 级灰色发丝线 + 斜切 / 网格。
- text-transform: uppercase 出现 4 次；letter-spacing 集中在 0.04em 与 0.018em。
- border-radius：0 出现 2 次，另有 5 / 12 / 20 / 44 / 48px —— **主结构直角，按钮类可为胶囊**，不是绝对无圆角。
- 红色只占 2%，是点缀与描边。
- Armoury Crate 客户端设计规范：**未找到任何官方公开文档**，以上是官网实测值，用于近似需标注为推断。

## 三、同类产品 UI 与信息层级

- **BatteryHub**：托盘直接画文字（🎧 30% 🖱 93%）；≤20% 变红；充电蓝 ⚡、充满绿 ✓；睡眠文字变暗保留旧值；6+ 种托盘样式（Icon / compact percentage / compact bar / Ring / device icon / battery percentage）；同类设备加 ≤3 字母角标（MX、PRO）；支持品牌色；多显示器每屏都画。
- **peripheral-battery-tray**：托盘图标就是百分比数字；低电橙红、充电绿、睡眠转灰、从未读到过则灰空电池。点击→卡片：百分比 + 条 + 连接方式 + 充电 + 最后读取时间 + 刷新。掉电 5 点后给剩余时间估算。
- **HaloBattery**：环形；20% 阈值；充电时「绿色脉冲」，只报充电无百分比时「绿色弧线旋转」——两种动画区分两种状态。
- **Octans**：面板点卡片即钉到任务栏，可多台；每设备可选图标；6 语言；110+ 品牌。
- **MouseDock**：任务栏电量环（绿/红/蓝/虚线未知），连续圆环或三段弧；六种形态；充电波浪填充；读数过期保留旧值并暂停动效；同接收器与设备合并成一台。

**共同骨架**：状态层（数字+状态色+图形）→ 身份层（名称+类型图标+连接）→ 时间层（最后更新 / 剩余估算，且标「估算」）→ 动作层（刷新/设置）。

**共同底线**：读不到就显示未知/破折号，绝不编数字。

## 四、性能基线

| 工具 | 体积 | 内存 | CPU | 栈 |
| --- | --- | --- | --- | --- |
| BatteryHub | ~350 KB | ~2 MB | 未标注 | 纯 C++/Win32，无服务无运行时 |
| Octans | — | <5 MB | 自称常驻 0% | 原生 C |
| 2.4G Battery Tray | — | — | 空闲不轮询 | Python 标准库 + ctypes + tkinter |
| MouseDock | ~82 MB | — | — | C# / .NET 10 自包含 |
| HaloBattery | — | — | — | Python + PyInstaller |

**「381KB」这个数字未找到出处**，可核实的是 BatteryHub ~350KB / ~2MB。「0% CPU」只有 Octans 这么写，应理解为「空闲时无可测 CPU」。

做到极低占用的手段（均有代码级证据）：

1. 原生 Win32 + 系统绘制，不用 UI 框架。
2. 把自己做成 **Shell_TrayWnd 的分层子窗口**，而不是独立浮窗（跟随任务栏、不抢焦点、Explorer 重启后重建）。
3. 无后台服务、无驱动、按需启动。
4. SetTimer + 阻塞消息循环，空闲不轮询。
5. WM_DEVICECHANGE 事件驱动替代高频轮询。
6. 补采用有限次退避（3/7/15s），拿到值即停。
7. 查询节流。
8. 只在数值/状态变化时重绘。
9. 主动内存回收（BatteryHub 有 memory_trim.h）。
10. 反例：.NET 自包含 82MB；Python 需 _internal 目录。

## 五、本报告修正了项目的哪些决定

| # | 原决定 | 修正为 |
| --- | --- | --- |
| 1 | 任务栏用置顶浮窗贴靠托盘 | **Shell_TrayWnd 分层子窗口**，TaskbarCreated 重建 |
| 2 | 标准 HID 是兜底链第一环（含 ROG） | 标准 HID 只兜其他品牌，**ROG 全走厂商页** |
| 3 | 配对表 byte[3] 是设备数 | **byte 5 起 4 字节槽位，遇 PID 0 结束** |
| 4 | 键盘电量固定 [6] | **必须按型号表**（Falchion [11] 等） |
| 5 | 金色 #C9A227 取样值 | **#EACB72 / #F6D77B / #D5AD4D / #BEA250**，官方配比 70/2/18/10 |
| 6 | ANNIVERSARY 居中在 20 下方 | **压在其左下角**，20 为空心线框 |
| 7 | 「ROG 无圆角」 | 主结构直角，**按钮类可为胶囊**（官方 CSS 有 20/44/48px） |
| 8 | 字体用 Bahnschrift「贴近 ROG」 | 官方是 ROGFonts / Trade Gothic LT Pro；Bahnschrift 是**替代**，需注明 |

## 六、明确未找到可靠来源

ROG 20 周年 Pantone/CMYK 官方值；ROG 红单一官方 HEX 文件；20 周年官方壁纸下载页；Armoury Crate 客户端设计规范；Armoury Crate 20 周年皮肤官方确认（社区文章未能打开验证）；ROG 走标准 HID Battery Strength 的任何型号；381KB 这个具体数字；OpenRGB 支持 ROG 外设电量的证据。

## 七、主要一手来源

- BatteryHub：https://github.com/krisgfx9/Wireless-Device-Battery-Monitor （src/drivers/rog.cpp、generic.cpp、hid.cpp、refresh_policy.h）
- G-Helper：https://github.com/seerge/g-helper （app/Peripherals/PeripheralsProvider.cs、Mouse/AsusMouse.cs）
- peripheral-battery-tray：https://github.com/SteveWang92/peripheral-battery-tray
- Linux hid-asus.c：https://github.com/torvalds/linux/blob/master/drivers/hid/hid-asus.c
- 2.4G Battery Tray：https://github.com/laomo6/2.4G-Battery-Tray
- Octans：https://github.com/s0ng1v/Octans
- HaloBattery：https://github.com/HeyOkay/HaloBattery
- MouseDock：https://github.com/late-autumn-gif/mousedock
- ROG Edition 20：https://rog.asus.com/content/rog-edition-20/
- 官方 20 周年样式表：https://dlcdnwebimgs.asus.com/files/media/202605/3c67630a-cb61-422c-80a7-72835a6a2c21/v2/css/hd-style.css
- 官方字体清单：https://rog.asus.com/rog/nuxtStatic/css/fontHQ.css
- 官方 ROG logo SVG：https://rog.asus.com/rog/nuxtStatic/img/logo-rog.svg