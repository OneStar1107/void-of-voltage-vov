//! 蓝牙链路的充电状态。
//!
//! Windows 的 PnP 属性只有电量百分比，没有「在不在充电」——实测把 `1C27` 的所有
//! 节点（含 BLE Battery Service）逐个查过，`DEVPKEY_Bluetooth_Battery` 之外一无所有。
//! 厂商自己的应用插线就能显示充电，靠的是华硕私有 GATT 服务 `0000FFF0`：
//! 其中 `FFF2` 这个特征值不是「单一状态」，而是设备轮转返回的一串帧：
//!
//! 2026-12-14 20:23~20:28 以 4 Hz 连续读 ROG Azoth X（夜魔 X）实测：
//! ```text
//! 充电稳定   12 01 00 00 00 4D 03 00 01 14 4D D3 10 ...   byte1=01 byte8=01
//!             中间偶尔夹一帧 12 03 00 00 02 00 ...
//!             交替换出 AA 55 00 00 00 4D 03 00 01 14 4D BA 10 ...  同样是电量+充电位
//! 放电稳定   12 01 00 00 00 4D 03 00 00 14 4D 4B 10 ...   byte1=01 byte8=00
//! 拔线后     12 14 00 00 00 00 ...（连续约 24 秒）之后才出现上面的 01/00 帧
//! 过渡事件   12 12 00 00 01 06 ... / 12 14 02 00 41 32 ...（序列号 ASCII）等
//! 不认识的   51 36 ...（鼠标 Gladius III；插拔无差异，判不了）
//! ```
//! 所以一次 read 落在非 01 帧上时不是「不在充电」，只是这帧没带结论：
//! - 一帧里没结论就继续读到拿到结论或超时；
//! - 12 14 00.. 的空闲帧只在拔线后的过渡窗口出现（稳定充电 500+ 次读取里一次都没有），
//!   把它当作设备自己在说「未充电」，可把拔线识别从等 01/00 帧的 20~30 秒缩到几秒；
//! - 设备收到过结论后，短暂的非结论帧不会把上一次结论抹掉（HOLD），避免充电时
//!   夹一帧 12 03 就闪一下；
//! - 缓存与失败冷却按地址分开：多台蓝牙设备不再互相顶掉缓存/计数，未连接或格式
//!   不认识的设备快速跳过并各自冷却，谁也不能拖慢键盘的轮询。
//!
//! 这一切都要先 `OpenAsync`——不开服务直接查特征值只会得到 `AccessDenied(3)`，
//! 看起来像权限问题，其实是「服务没打开」。

use std::collections::HashMap;
use std::future::IntoFuture;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::Devices::Bluetooth::{BluetoothCacheMode, BluetoothConnectionStatus, BluetoothLEDevice};
use windows::Devices::Bluetooth::GenericAttributeProfile::{GattSession, GattSharingMode};

const ASUS_SERVICE: &str = "0000fff0-0000-1000-8000-00805f9b34fb";
const ASUS_CHARGE: &str = "0000fff2-0000-1000-8000-00805f9b34fb";

/// WinRT 的 `IAsyncOperation` 只实现 `IntoFuture`（不是 `Future`），
/// 要先 `into_future()` 再交给一个最小执行器 block 住。
fn wait<T>(op: windows_future::IAsyncOperation<T>) -> windows::core::Result<T>
where
    T: windows::core::RuntimeType + 'static,
    windows_future::IAsyncOperation<T>: IntoFuture<Output = windows::core::Result<T>>,
    <windows_future::IAsyncOperation<T> as IntoFuture>::IntoFuture:
        std::future::Future<Output = windows::core::Result<T>>,
{
    pollster::block_on(op.into_future())
}

/// 一个地址最近一次确定结论（充电位 + 同一帧里的电量）。
#[derive(Clone, Copy)]
struct Verdict {
    charging: bool,
    battery: Option<i32>,
    at: Instant,
}

/// 一个地址自己的状态。旧版是全局各一个槽，第二台设备一调用就把第一台的缓存和
/// 未命中计数顶掉：缓存永远不命中、冷却也永远凑不满 3 次。
#[derive(Default)]
struct Entry {
    verdict: Option<Verdict>,
    /// 下一次允许真正访问 GATT 的时刻。
    next_try: Option<Instant>,
    /// 「从没见过结论」的设备的连续失败次数，达到阈值进入冷却。
    misses: u8,
    /// 只要产出过一次结论，它就是真键盘——瞬断/异常帧永远不把它当成鼠标踢掉。
    recognized: bool,
    /// 最近一次读到任何已知厂商帧（Verdict 或 NoVerdict）的时刻。
    frame_at: Option<Instant>,
}

/// 一次蓝牙查询的结果：充电位与电量各自可为 None（那部分这帧没说）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BtStatus {
    pub charge: Option<bool>,
    pub battery: Option<i32>,
    /// 最近一次结论是不是「刚刚从设备读到的」。旧结论被 HOLD 沿用时为 false——
    /// 调用方据此区分「设备在说话」和「只是记着上一次的值」。
    pub fresh: bool,
    /// 刚刚是否读到了任何「认识的厂商帧」（哪怕这帧没带电量/充电位，如鼠标 51 36 心跳）。
    /// 证明设备醒着、在回话，不能因为没拿到结论就把它标成休眠。
    pub alive: bool,
}
/// 一个结论超过这么久没有被新的厂商帧确认，就不再算 fresh。
const FRESH_FOR: Duration = Duration::from_millis(1200);

static ENTRIES: Mutex<Option<HashMap<u64, Entry>>> = Mutex::new(None);

/// 确定结论的缓存时间：主循环 250ms 一轮，这里 400ms 让稳定充电时大约每 0.7~1.1 秒重读一次。
const VERDICT_TTL: Duration = Duration::from_millis(400);
/// 收到「认识的帧但没带结论」后，隔多久再读：帧是轮转的，马上再读通常就轮到电量帧。
const NOT_YET_RETRY: Duration = Duration::from_millis(120);
/// 没见过的设备失败后的重试间隔；3 次失败 → 10 分钟冷却（鼠标这类 FFF2 不是这套格式）。
const FAILED_RETRY: Duration = Duration::from_millis(500);
const GIVE_UP_AFTER: u8 = 3;
const GIVE_UP_FOR: Duration = Duration::from_secs(600);
/// 认识的键盘链路瞬断后的重试间隔。
const RECOGNIZED_FAILED_RETRY: Duration = Duration::from_millis(400);
/// 短暂没有结论帧时，上一次结论最多沿用多久。超过就当「不知道」，交给状态机老化。
const HOLD: Duration = Duration::from_secs(6);

/// 单帧的解码结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChargeSample {
    /// 这帧带了明确的充电位（以及同一帧的 byte5/byte10 电量，合法时）。
    Verdict { charging: bool, battery: Option<i32> },
    /// 这是这台厂商设备的帧，但这帧不带结论（状态/事件/过渡帧）。
    NoVerdict,
    /// 不认识的前缀、连不上、没开服务、读失败、没有 FFF2。
    Failed,
}

/// 只看字节，可单测。
fn decode_frame(bytes: &[u8]) -> ChargeSample {
    // 电量帧里 byte5 与 byte10 都是电量：2026-12-14 探针 10 分钟 2000 帧里一直是 77/77，
    // 同时间 Windows PnP 蓝牙属性报 78、华硕官方应用显示 77——官方读的就是这份厂商帧。
    // 两个字节一致且 1..=100 才算数；充电时若为 0/0 就没有电量，但充电位仍有效。
    let battery = |bytes: &[u8]| -> Option<i32> {
        if bytes.get(1) == Some(&0x07) {
            // 鼠标的 12 07 帧：byte4=电量（0x56=86%），byte9 才是充电位。
            let v = *bytes.get(4)? as i32;
            return (1..=100).contains(&v).then_some(v);
        }
        let a = *bytes.get(5)? as i32;
        let b = *bytes.get(10)? as i32;
        (a == b && (1..=100).contains(&a)).then_some(a)
    };
    match (bytes.first().copied(), bytes.get(1).copied()) {
        // 电量帧：byte1 = 01，byte5/byte10 是电量，byte8 充电位（01 充电 / 00 放电）。
        (Some(0x12), Some(0x01)) if bytes.len() > 8 => ChargeSample::Verdict {
            charging: bytes[8] == 0x01,
            battery: battery(bytes),
        },
        // 充电时设备会在 12 01 与 AA 55 两种电量帧之间轮换，字段布局相同；全零的 AA55 是断流帧。
        (Some(0xAA), Some(0x55)) if bytes.len() >= 13 && bytes[5] != 0 => {
            ChargeSample::Verdict {
                charging: bytes[8] == 0x01,
                battery: battery(bytes),
            }
        }
        // 空载荷的 12 14：拔线后的过渡窗口里连续出现；稳定充电段没有出现。
        (Some(0x12), Some(0x14)) if bytes.len() >= 3 && bytes[2..].iter().all(|b| *b == 0) => {
            ChargeSample::Verdict {
                charging: false,
                battery: None,
            }
        }
        // 鼠标 Gladius III（BLE PID 1A74）的充电位帧：12 07 00 00 <电量> 02 14 <xx> 10 <01充电/00未充>。
        // 2026-12-14 插拔实测：插线时 21:26:37 / 21:27:51 读到 byte9=01，拔线后 21:27:37/41、21:28:20 读到 00。
        // 以前只看 FFF2 第一帧 51 36…（那是另一种帧）才误以为鼠标没有充电位。
        (Some(0x12), Some(0x07)) if bytes.len() >= 10 => match bytes[9] {
            0x01 => ChargeSample::Verdict {
                charging: true,
                battery: battery(bytes),
            },
            0x00 => ChargeSample::Verdict {
                charging: false,
                battery: battery(bytes),
            },
            _ => ChargeSample::NoVerdict,
        },
        // 12 03（周期性状态）、12 12（事件）、12 14 02..（序列号）都是设备在说话，只是没结论。
        (Some(0x12), _) => ChargeSample::NoVerdict,
        // 鼠标的常见帧 51 36 只是心跳/占位帧，不代表格式不认识；以前把它当 Failed，
        // 读到它就整次放弃、不再往后读，结果永远碰不到后面的 12 07 充电帧（移动中也判休眠）。
        (Some(0x51), Some(0x36)) => ChargeSample::NoVerdict,
        (Some(0xAA), _) | (Some(0x22), _) => ChargeSample::NoVerdict,
        _ => ChargeSample::Failed,
    }
}

/// `address` 是蓝牙地址（`BTHLE\\DEV_<addr>` 里的那串）。
/// 返回充电位与（能读到时）厂商帧里的电量。不阻塞其他地址：每个地址有自己的缓存、
/// 重试节拍和冷却。问不到时返回默认值（两个字段都是 None）。
pub fn status(address: u64) -> BtStatus {
    let now = Instant::now();
    let held = |entry: &Entry, now: Instant| -> BtStatus {
        entry
            .verdict
            .filter(|v| now.duration_since(v.at) <= HOLD)
            .map(|v| BtStatus {
                charge: Some(v.charging),
                battery: v.battery,
                fresh: now.duration_since(v.at) <= FRESH_FOR,
                alive: entry
                    .frame_at
                    .map(|t| now.duration_since(t) <= FRESH_FOR)
                    .unwrap_or(false),
            })
            .unwrap_or_default()
    };
    let Ok(mut guard) = ENTRIES.lock() else { return BtStatus::default() };
    let map = guard.get_or_insert_with(HashMap::new);
    let entry = map.entry(address).or_default();
    if let Some(next_try) = entry.next_try {
        if now < next_try {
            return held(entry, now);
        }
    }
    drop(guard);

    let read_started = Instant::now();
    let sample = read_charge(address);
    let read_ms = read_started.elapsed().as_millis();
    if std::env::var_os("VOV_BT_TRACE").is_some() {
        let unix_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        diag(&format!(
            "t={unix_ms} addr=0x{address:012X} sample={sample:?} read_ms={read_ms}"
        ));
    }
    let now = Instant::now();
    let Ok(mut guard) = ENTRIES.lock() else { return BtStatus::default() };
    let entry = guard
        .get_or_insert_with(HashMap::new)
        .entry(address)
        .or_default();
    match sample {
        ChargeSample::Verdict { charging, battery } => {
            entry.verdict = Some(Verdict {
                charging,
                battery,
                at: now,
            });
            entry.recognized = true;
            entry.frame_at = Some(now);
            entry.misses = 0;
            entry.next_try = Some(now + VERDICT_TTL);
            BtStatus {
                charge: Some(charging),
                battery,
                fresh: true,
                alive: true,
            }
        }
        ChargeSample::NoVerdict => {
            entry.frame_at = Some(now);
            entry.next_try = Some(now + NOT_YET_RETRY);
            held(entry, now)
        }
        ChargeSample::Failed => {
            if entry.recognized {
                entry.next_try = Some(now + RECOGNIZED_FAILED_RETRY);
            } else {
                entry.misses = entry.misses.saturating_add(1);
                if entry.misses >= GIVE_UP_AFTER {
                    entry.misses = 0;
                    entry.next_try = Some(now + GIVE_UP_FOR);
                } else {
                    entry.next_try = Some(now + FAILED_RETRY);
                }
            }
            held(entry, now)
        }
    }
}

/// 兼容旧调用方：只关心充电位。
pub fn charge_state(address: u64) -> Option<bool> {
    status(address).charge
}

/// 这个地址是否曾经给出过厂商帧结论（说明它是能说这套协议的设备，例如夜魔 X 键盘）。
/// 从没给过结论的（鼠标、断开的旧键盘）不参与「未激活就隐藏电量」的逻辑。
pub fn recognized(address: u64) -> bool {
    let Ok(guard) = ENTRIES.lock() else { return false };
    guard
        .as_ref()
        .and_then(|map| map.get(&address))
        .map(|entry| entry.recognized)
        .unwrap_or(false)
}

fn read_charge(address: u64) -> ChargeSample {
    // WinRT 必须先初始化。MTA 可以重复调用（失败无害）；RPC_E_CHANGED_MODE 说明已初始化，忽略。
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    let device = match BluetoothLEDevice::FromBluetoothAddressAsync(address)
        .ok()
        .and_then(|op| wait(op).ok())
    {
        Some(device) => device,
        None => {
            diag(&format!("connect 0x{address:012X} FAILED"));
            return ChargeSample::Failed;
        }
    };

    // 关键：先看链路在不在。已断开的那台老夜魔（0xF268116BD371）不先看状态直接
    // 去 GetGattServicesAsync 会卡 8~15 秒才失败；几十万次扫描都在等它，把正在
    // 充电的键盘轮询从 0.25 秒拖到 8~10 秒。断开的设备当场跳过，由调用方冷却。
    let connected = device
        .ConnectionStatus()
        .map(|status| status == BluetoothConnectionStatus::Connected)
        .unwrap_or(false);
    if !connected {
        diag(&format!("skip 0x{address:012X} not connected"));
        return ChargeSample::Failed;
    }

    let device_id = match device.BluetoothDeviceId() {
        Ok(id) => id,
        Err(_) => return ChargeSample::Failed,
    };
    let session = match GattSession::FromDeviceIdAsync(&device_id)
        .ok()
        .and_then(|op| wait(op).ok())
    {
        Some(session) => session,
        None => return ChargeSample::Failed,
    };
    let _ = session.SetMaintainConnection(true);

    let result = read_from_services(&device);

    let _ = session.SetMaintainConnection(false);
    result
}

/// 打开 FFF0/FFF2，读一帧；没结论就间隔 120ms 继续读，最多 10 帧或 1500ms。
fn read_from_services(device: &BluetoothLEDevice) -> ChargeSample {
    let services = match device
        .GetGattServicesAsync()
        .ok()
        .and_then(|op| wait(op).ok())
    {
        Some(services) => services,
        None => return ChargeSample::Failed,
    };
    let list = match services.Services() {
        Ok(list) => list,
        Err(_) => return ChargeSample::Failed,
    };
    for index in 0..list.Size().unwrap_or(0) {
        let Ok(service) = list.GetAt(index) else { continue };
        if uuid_of(service.Uuid()) != ASUS_SERVICE {
            continue;
        }
        // 关键一步：不开服务直接查特征值只会得到 AccessDenied。
        let _ = service
            .OpenAsync(GattSharingMode::SharedReadAndWrite)
            .and_then(|op| wait(op));
        let chars = match service
            .GetCharacteristicsWithCacheModeAsync(BluetoothCacheMode::Uncached)
            .ok()
            .and_then(|op| wait(op).ok())
            .and_then(|result| result.Characteristics().ok())
        {
            Some(chars) => chars,
            None => return ChargeSample::Failed,
        };
        for cindex in 0..chars.Size().unwrap_or(0) {
            let Ok(characteristic) = chars.GetAt(cindex) else { continue };
            if uuid_of(characteristic.Uuid()) != ASUS_CHARGE {
                continue;
            }
            let deadline = Instant::now() + Duration::from_millis(1500);
            let mut saw_vendor_frame = false;
            for _ in 0..10 {
                let Some(read) = characteristic
                    .ReadValueWithCacheModeAsync(BluetoothCacheMode::Uncached)
                    .ok()
                    .and_then(|op| wait(op).ok())
                else {
                    return ChargeSample::Failed;
                };
                let Some(bytes) = read_value_bytes(&read) else { return ChargeSample::Failed };
                match decode_frame(&bytes) {
                    ChargeSample::Verdict { .. } => return decode_frame(&bytes),
                    ChargeSample::NoVerdict => saw_vendor_frame = true,
                    // 第一帧就是怪格式（鼠标 51 36…）的话不用再读，直接算失败去冷却。
                    ChargeSample::Failed => {
                        return if saw_vendor_frame { ChargeSample::NoVerdict } else { ChargeSample::Failed };
                    }
                }
                if Instant::now() >= deadline {
                    break;
                }
                // 鼠标的 FFF2 值更新比连续 read 慢：10 次毫秒级连读经常全撞在同一个
                // 51 36 心跳上（实测 gatt_probe 每约 1 秒读一次才能看到 12 07）。
                // 非结论帧之间停 120ms，让设备有机会刷新到下一帧；键盘首帧有结论时不等待。
                std::thread::sleep(Duration::from_millis(120));
            }
            return if saw_vendor_frame { ChargeSample::NoVerdict } else { ChargeSample::Failed };
        }
        return ChargeSample::Failed;
    }
    ChargeSample::Failed
}

fn read_value_bytes(
    read: &windows::Devices::Bluetooth::GenericAttributeProfile::GattReadResult,
) -> Option<Vec<u8>> {
    let buffer = read.Value().ok()?;
    let length = buffer.Length().ok()? as usize;
    let mut bytes = vec![0u8; length];
    let reader = windows::Storage::Streams::DataReader::FromBuffer(&buffer).ok()?;
    reader.ReadBytes(&mut bytes).ok()?;
    Some(bytes)
}

/// 诊断日志：`%LOCALAPPDATA%\VOV\bt-gatt.log`（GUI 进程没有可看的 stderr）。
pub fn diag(line: &str) {
    use std::io::Write;
    let Some(local) = std::env::var_os("LOCALAPPDATA") else { return };
    let path = std::path::PathBuf::from(local).join("VOV").join("bt-gatt.log");
    let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(file, "{line}");
    }
}

fn uuid_of(uuid: windows::core::Result<windows::core::GUID>) -> String {
    match uuid {
        Ok(value) => format!("{value:?}").to_ascii_lowercase(),
        Err(_) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verdict(sample: ChargeSample) -> (bool, Option<i32>) {
        match sample {
            ChargeSample::Verdict { charging, battery } => (charging, battery),
            other => panic!("not a verdict: {other:?}"),
        }
    }

    fn hex(text: &str) -> Vec<u8> {
        text.split_whitespace()
            .map(|part| u8::from_str_radix(part, 16).expect("hex"))
            .collect()
    }

    #[test]
    fn a_battery_frame_carries_the_charge_bit_in_byte_eight() {
        let charging = hex("12 01 00 00 00 4D 03 00 01 14 4D D3 10 00 00 00 00 00 00 00");
        let discharging = hex("12 01 00 00 00 4D 03 00 00 14 4D 4B 10 00 00 00 00 00 00 00");
        assert_eq!(verdict(decode_frame(&charging)), (true, Some(77)));
        assert_eq!(verdict(decode_frame(&discharging)), (false, Some(77)));
    }

    #[test]
    fn the_alternating_aa55_battery_frame_has_the_same_layout() {
        let charging = hex("AA 55 00 00 00 4D 03 00 01 14 4D BA 10 00 00 00 00 00 00 00");
        let discharging = hex("AA 55 00 00 00 4D 03 00 00 14 4D 43 10 00 00 00 00 00 00 00");
        assert_eq!(verdict(decode_frame(&charging)), (true, Some(77)));
        assert_eq!(verdict(decode_frame(&discharging)), (false, Some(77)));
        assert_eq!(
            decode_frame(&hex("AA 55 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00")),
            ChargeSample::NoVerdict,
            "the all-zero AA55 is a broken-link frame, not a battery verdict"
        );
    }

    #[test]
    fn the_empty_idle_frame_is_not_charging_but_the_serial_frame_is_not_a_verdict() {
        let idle = hex("12 14 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00");
        let serial = hex("12 14 02 00 41 32 36 31 30 34 33 30 32 35 39 36 00 00 00 00");
        assert_eq!(verdict(decode_frame(&idle)), (false, None));
        assert_eq!(decode_frame(&serial), ChargeSample::NoVerdict);
    }

    #[test]
    fn status_and_event_frames_are_not_mistaken_for_a_charge_bit() {
        for frame in [
            "12 03 00 00 02 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00",
            "12 12 00 00 01 06 00 00 00 00 00 00 00 00 00 00 00 00 00 00",
            "22 01 00 00 01 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00",
        ] {
            assert_eq!(decode_frame(&hex(frame)), ChargeSample::NoVerdict, "{frame}");
        }
    }

    #[test]
    fn the_mouse_12_07_frame_carries_both_level_and_charge_bit() {
        // 2026-12-14 实测插线帧（byte4=0x56=86%，byte9=01 充电）。
        assert_eq!(
            verdict(decode_frame(&hex("12 07 00 00 56 02 14 6A 10 01 00 00 00 00 00 00 00 00 00 00"))),
            (true, Some(86))
        );
        // 拔线帧（byte9=00 未充电）。
        assert_eq!(
            verdict(decode_frame(&hex("12 07 00 00 56 02 14 13 10 00 00 00 00 00 00 00 00 00 00 00"))),
            (false, Some(86))
        );
        // 51 36 是鼠标常见心跳帧：认识它、但没有结论，必须继续读后面的帧，
        // 不能当 Failed 直接放弃（否则读不到 12 07 充电帧）。
        assert_eq!(
            decode_frame(&hex("51 36 00 00 01 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00")),
            ChargeSample::NoVerdict
        );
    }

    #[test]
    fn a_mouse_heartbeat_frame_is_known_but_carries_no_verdict() {
        assert_eq!(
            decode_frame(&hex("51 36 00 00 01 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00")),
            ChargeSample::NoVerdict
        );
    }
}
