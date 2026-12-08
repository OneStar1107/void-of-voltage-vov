# 多品牌接入：预留到什么程度

> 回答「除了 ROG，其他品牌的接口有没有预留」。
> 结论：**接口预留了，而且已经写成一个可扩展的层；但只有 6 个 provider 真的实现了，Razer / SteelSeries 只有型号表、没有协议实现。**

## 1. 预留的三个层次

| 层 | 位置 | 作用 | 新增品牌要动吗 |
| --- | --- | --- | --- |
| 接口 | `src/providers/provider.h` | `claim()` 只认领不做 IO；`read()` 只读电量；**类型上没有 write** | 不用 |
| 非 HID 通道 | 同上 `hasExtraSource() / pollExtra()` | 蓝牙 PnP、XInput、手动标定这类不属于 HID 的来源 | 不用 |
| 注册表 | `src/providers/registry.{h,cpp}` | 优先级仲裁（数字小的先）、同一物理设备去重（receiverKey + deviceId + pid） | 加一行 `r.add(MakeXxx())` |
| 型号表 | `src/providers/pid_table.{h,cpp}` | VID/PID → 品牌、型号、类型、连接方式、**可信度** | 加几行 |

## 2. 已经实现的 provider

| # | 文件 | 类 | 优先级 | 覆盖品牌 | 协议依据 | 状态 |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | `asus_rog_omni.cpp` | AsusRogOmni | 10 | ROG 键鼠 / OMNI 接收器 | BatteryHub + G-Helper 一手实现 | 代码完成，未真机 |
| 2 | `asus_rog_headset.cpp` | AsusRogHeadset | 20 | ROG Pelta / Delta II / Cetra | 同上（CC 12 07 / 12 08） | 代码完成，未真机 |
| 3 | `logitech_hidpp.cpp` | LogitechHidpp | 30 | 罗技 HID++ 2.0 | feature 0x1001 电压 + 线性估算 | 代码完成，未真机 |
| 4 | `hid_standard.cpp` | HidStandard | 60 | 所有走标准电量页的品牌 | HID 0x06/0x20、0x85/0x65 | 代码完成，未真机 |
| 5 | `ble_battery.cpp` | BleBattery | 80 | 蓝牙键鼠 / 手柄 / 耳机 | DEVPKEY_Bluetooth_Battery | 代码完成，未真机 |
| 6 | `manual.cpp` | Manual | 99 | 协议完全读不到的设备 | 用户填续航，按时间估算 | 代码完成 |

**只有型号表、没有协议实现**：Razer（0x1532）、SteelSeries（0x1038）——表里标 `Estimated`，意思是「认得品牌，但还没写报文」。

## 3. 加一个新品牌要做的事（三步）

1. 写 `src/providers/xxx.cpp`：一个 `class Xxx final : public IProvider`，实现 `claim()` / `read()`，末尾加一个 `MakeXxx()` 工厂。
2. 在 `builtin.h` 声明工厂；在 `registry.cpp` 的 `BuildDefaultRegistry()` 里加一行，priority 按「厂商私有 < 标准 HID < 蓝牙 < 估算」排。
3. 在 `pid_table.cpp` 加几行 VID/PID。

**UI、枚举、去重、状态机都不用改**——因为它们只消费 `Device`。

## 4. 为什么现在还不能说「能读其他品牌」

三件事没做到，不能含糊：

1. **没有编译验证**。这台机器装了 VS 2022（MSVC 14.44），但**没有 Windows SDK**：`INCLUDE` 里只有 VC 的目录，`windows.h` / `math.h` / `crtdbg.h` 都找不到，连纯标准 C++ 都过不去。所以六个 provider 目前只做过结构检查（类、工厂、优先级都在），**没有一行被编译过**。
2. **没有真机验证**。罗技 HID++ 的 feature 索引、标准页的布局、蓝牙属性的取值，都来自公开文档与他人实现，没有一台真实设备跑通过。
3. **应用外壳没写完**。`CMakeLists.txt` 列了 40 个源文件，实际存在 8 个；`main.cpp`、所有 UI/skin/render/platform 文件都还缺。也就是说：provider 层是真实代码，但整个程序现在还组不起来。

## 5. 可信度怎么在界面里体现

`Confidence` 四档：`Verified`（真机验证）/ `Documented`（有文档或他人实现依据）/ `Estimated`（估算）/ `Unknown`。
三套新皮肤里都留了角标样式，读数是估算时不能在 UI 上伪装成实测——这是比「支持多少品牌」更要紧的诚实问题。