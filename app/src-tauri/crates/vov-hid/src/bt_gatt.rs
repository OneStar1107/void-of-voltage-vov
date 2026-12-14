//! 蓝牙链路的充电状态。
//!
//! Windows 的 PnP 属性只有电量百分比，没有「在不在充电」——实测把 `1C27` 的所有
//! 节点（含 BLE Battery Service）逐个查过，`DEVPKEY_Bluetooth_Battery` 之外一无所有。
//! 厂商自己的应用插线就能显示充电，靠的是华硕私有 GATT 服务 `0000FFF0`：
//! 其中 `FFF2` 这个特征值的第一、四字节直接表示充电状态。
//!
//! 实测对照（ROG Azoth X，2026-12-14，20 字节）：
//! ```text
//! 插线充电  12 03 00 00 FF 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
//! 拔线放电  12 01 00 00 00 4B 03 00 00 14 4B 2E 10 00 00 00 00 00 00 00
//! ```
//! 所以 `byte1 == 0x03` 就是充电中。电量不从这里取：充电时那两个字节是 00，
//! 电量始终以标准 `180F/2A19` 为准。
//!
//! 这一切都要先 `OpenAsync`——不开服务直接查特征值只会得到 `AccessDenied(3)`，
//! 看起来像权限问题，其实是「服务没打开」。

use std::future::IntoFuture;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::Devices::Bluetooth::BluetoothCacheMode;
use windows::Devices::Bluetooth::BluetoothLEDevice;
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

/// 一次结果缓存：GATT 往返要几百毫秒，而快读循环每 150 毫秒就走一遍。
/// 缓存压到 **2 秒**——插拔最多 2 秒反映，同时避免把蓝牙链路问到发热。
static CACHE: Mutex<Option<(u64, Instant, Option<bool>)>> = Mutex::new(None);
const CACHE_TTL: Duration = Duration::from_secs(2);

/// 「问不到」的冷却：鼠标这类设备的 `FFF2` 不是这套格式，问多少次都是 `None`。
/// 连续 3 次问不到就停 10 分钟，省掉每 2 秒一次的 GATT 往返（200~500ms）。
static GIVE_UP: Mutex<Option<(u64, u8, Instant)>> = Mutex::new(None);
const GIVE_UP_AFTER: u8 = 3;
const GIVE_UP_FOR: Duration = Duration::from_secs(600);

/// `address` 是蓝牙地址（`BTHLE\\DEV_<addr>` 里的那串）。
/// 返回 `Some(true)` = 正在充电、`Some(false)` = 没在充电、`None` = 问不到。
/// `None` 时调用方保持「未知」，让电量上升推断兜底，绝不猜。
pub fn charge_state(address: u64) -> Option<bool> {
    if let Ok(guard) = CACHE.lock() {
        if let Some((cached_address, at, value)) = *guard {
            if cached_address == address && at.elapsed() < CACHE_TTL {
                return value;
            }
        }
    }

    // 冷却中就直接返回「不知道」，不再连 GATT。
    if let Ok(guard) = GIVE_UP.lock() {
        if let Some((cached, misses, at)) = *guard {
            if cached == address
                && misses >= GIVE_UP_AFTER
                && at.elapsed() < GIVE_UP_FOR
            {
                return None;
            }
        }
    }

    let value = read_charge(address);

    if let Ok(mut guard) = GIVE_UP.lock() {
        let misses = guard
            .filter(|(cached, _, _)| *cached == address)
            .map(|(_, misses, _)| misses)
            .unwrap_or(0);
        let next = if value.is_some() { 0 } else { misses.saturating_add(1) };
        *guard = Some((address, next, Instant::now()));
    }
    if let Ok(mut guard) = CACHE.lock() {
        *guard = Some((address, Instant::now(), value));
    }
    value
}

fn read_charge(address: u64) -> Option<bool> {
    // WinRT 必须先初始化。探针是独立进程所以自动初始化了，VOV 主进程不会——
    // 不初始化时所有 WinRT 调用都返回 `CO_E_NOTINITIALIZED`，而我们一路用 `.ok()`
    // 吞掉了错误，表现就是「函数写了、一次都没生效」。MTA 可以重复调用（失败无害）。
    // `RoInitialize` 对同一个线程重复调用会返回 RPC_E_CHANGED_MODE，
    // 已经初始化过也算正常，忽略即可。
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    let device = match BluetoothLEDevice::FromBluetoothAddressAsync(address)
        .ok()
        .and_then(|op| wait(op).ok())
    {
        Some(device) => device,
        None => {
            diag(&format!("connect 0x{address:012X} FAILED"));
            return None;
        }
    };

    // 先保持连接：没有它，服务枚举期间 WinRT 可能掉链。
    let device_id = device.BluetoothDeviceId().ok()?;
    let session = GattSession::FromDeviceIdAsync(&device_id)
        .ok()
        .and_then(|op| wait(op).ok())?;
    let _ = session.SetMaintainConnection(true);

    let services = device
        .GetGattServicesAsync()
        .ok()
        .and_then(|op| wait(op).ok());
    let result = services.and_then(|services| {
        let list = services.Services().ok()?;
        for index in 0..list.Size().unwrap_or(0) {
            let Ok(service) = list.GetAt(index) else {
                continue;
            };
            if uuid_of(service.Uuid()) != ASUS_SERVICE {
                continue;
            }
            // 关键一步：不开服务直接查特征值只会得到 AccessDenied。
            let _ = service
                .OpenAsync(GattSharingMode::SharedReadAndWrite)
                .and_then(|op| wait(op));
            let chars = service
                .GetCharacteristicsWithCacheModeAsync(BluetoothCacheMode::Uncached)
                .ok()
                .and_then(|op| wait(op).ok())?;
            let chars = chars.Characteristics().ok()?;
            for cindex in 0..chars.Size().unwrap_or(0) {
                let Ok(characteristic) = chars.GetAt(cindex) else {
                    continue;
                };
                if uuid_of(characteristic.Uuid()) != ASUS_CHARGE {
                    continue;
                }
                let read = characteristic
                    .ReadValueWithCacheModeAsync(BluetoothCacheMode::Uncached)
                    .ok()
                    .and_then(|op| wait(op).ok())?;
                let buffer = read.Value().ok()?;
                let length = buffer.Length().unwrap_or(0) as usize;
                let mut bytes = vec![0u8; length];
                let reader = windows::Storage::Streams::DataReader::FromBuffer(&buffer).ok()?;
                reader.ReadBytes(&mut bytes).ok()?;
                // 两种状态各 40 次采样、帧完全稳定（2026-12-14，`fff2_stats`）：
                //   插线  `12 01 00 00 00 4C 03 00 01 14 4C 9B 10`  byte1=01 byte8=01
                //   拔线  `12 14 00 00 00 00 00 00 00 00 00 00 00`  byte1=14 byte8=00
                // 电量帧（byte1=01）里的 byte5/byte10 是电量；空闲帧（byte1=14）没有电量。
                // 别的设备（鼠标 PID 1A74）给的是 `51 36 …`，形状完全不同 → None 走推断。
                // 实测拔线后帧形状会变两次：刚拔是空闲帧 `12 14 …`，稳定后回到
                // 电量帧 `12 01 …` 但 byte8 = 00。所以判据按「电量帧 + byte8」来：
                //   (01, 01) 充电    (01, 00) 放电    14 开头 过渡态 → 不知道
                return match (bytes.get(1).copied(), bytes.get(8).copied()) {
                    (Some(0x01), Some(0x01)) => Some(true),
                    (Some(0x01), Some(_)) => Some(false),
                    _ => None,
                };
            }
        }
        None
    });

    let _ = session.SetMaintainConnection(false);
    result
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
