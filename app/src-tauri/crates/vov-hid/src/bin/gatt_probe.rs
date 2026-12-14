//! 一次性探针：连上蓝牙外设，枚举它所有的 GATT 服务与特征值，并尝试读取。
//!
//! 目的只有一个：找到华硕私有服务 `0000FFF0` 下哪一个特征值表示「正在充电」。
//! 官方应用插线瞬间就能显示充电，说明这条通道存在；Windows 的 DEVPKEY 里
//! 没有充电位（实测 1C27 全部节点都没有 Battery 属性），只能走 GATT。
//!
//! 用法：`gatt_probe <MAC>`，MAC 是十二位十六进制（例如 `gatt_probe AABBCCDDEEFF`）。
//! 故意不设默认值：这台机器的地址不该写进公开仓库。

use std::future::IntoFuture;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant};

use windows::core::GUID;
use windows::Devices::Bluetooth::BluetoothCacheMode;
use windows::Devices::Bluetooth::BluetoothLEDevice;
use windows::Devices::Bluetooth::GenericAttributeProfile::{
    GattCharacteristic, GattCharacteristicsResult, GattClientCharacteristicConfigurationDescriptorValue,
    GattDeviceService, GattSession, GattSharingMode, GattValueChangedEventArgs,
};
use windows::Foundation::TypedEventHandler;

/// 华硕私有服务：官方应用显示「充电中」走的就是它。
const VENDOR_SERVICE: GUID = GUID::from_u128(0x0000_FFF0_0000_1000_8000_00805F9B34FB);
/// HID over GATT：兜底，键盘本身的输入报告里有电池/充电位。
const HID_SERVICE: GUID = GUID::from_u128(0x0000_1812_0000_1000_8000_00805F9B34FB);
/// 厂商心跳值：键盘的 byte1 是充电位（0x03 充电 / 0x01 放电），监听期间每秒读一次。
const VENDOR_HEARTBEAT: GUID = GUID::from_u128(0x0000_FFF2_0000_1000_8000_00805F9B34FB);
/// 只通知的特征值：设备主动推的那条通道，缓存值形如 81 03 00 00 …，直接读会回 ProtocolError。
const VENDOR_NOTIFY: GUID = GUID::from_u128(0x0000_FFF4_0000_1000_8000_00805F9B34FB);

/// WinRT 的 `IAsyncOperation` 只实现了 `IntoFuture`（不是 `Future`），
/// 所以要先用 `into_future()` 再交给一个最小执行器 block 住。
fn wait<T>(op: windows_future::IAsyncOperation<T>) -> windows::core::Result<T>
where
    T: windows::core::RuntimeType + 'static,
    windows_future::IAsyncOperation<T>: IntoFuture<Output = windows::core::Result<T>>,
    <windows_future::IAsyncOperation<T> as IntoFuture>::IntoFuture:
        std::future::Future<Output = windows::core::Result<T>>,
{
    pollster::block_on(op.into_future())
}

/// 连设备。失败就隔 2 秒重试，最多三次（蓝牙链路被别的进程占着时很常见）。
fn connect(addr: u64) -> Option<BluetoothLEDevice> {
    const ATTEMPTS: u32 = 3;
    for attempt in 1..=ATTEMPTS {
        match BluetoothLEDevice::FromBluetoothAddressAsync(addr).and_then(|op| wait(op)) {
            Ok(device) => return Some(device),
            Err(error) => {
                println!("FromBluetoothAddress attempt {attempt}/{ATTEMPTS} failed: {error}");
                if attempt < ATTEMPTS {
                    sleep(Duration::from_secs(2));
                }
            }
        }
    }
    None
}

/// 把一次 `GetCharacteristicsAsync` 的结果原样打出来：调用失败、状态码、
/// protocol error、数量，一个都不许静默吞掉——上一版就是在这里 `else { continue }`，
/// 于是 `FFF0`/`1812` 拿到空列表却毫无线索。
/// 返回值带上状态码（0 = Success，-1 = 取不到），调用方据此决定要不要再追问。
fn show_characteristics_result(
    label: &str,
    result: windows::core::Result<GattCharacteristicsResult>,
) -> (Vec<GattCharacteristic>, i32) {
    let value = match result {
        Ok(value) => value,
        Err(error) => {
            println!("{label}: CALL FAILED -> {error}");
            return (Vec::new(), -1);
        }
    };
    let code = value.Status().map(|status| status.0).unwrap_or(-1);
    let status = match value.Status() {
        Ok(status) => format!("{status:?}"),
        Err(error) => format!("<status err {error}>"),
    };
    let protocol = match value.ProtocolError() {
        Ok(reference) => match reference.Value() {
            Ok(code) => format!("Some(0x{code:02X})"),
            Err(_) => "None".to_string(),
        },
        Err(_) => "None".to_string(),
    };
    let chars = match value.Characteristics() {
        Ok(chars) => chars,
        Err(error) => {
            println!("{label}: STATUS={status} PROTOCOL={protocol} Characteristics() FAILED -> {error}");
            return (Vec::new(), code);
        }
    };
    let size = chars.Size().unwrap_or(0);
    println!("{label}: STATUS={status} PROTOCOL={protocol} COUNT={size}");
    let mut out = Vec::new();
    for index in 0..size {
        match chars.GetAt(index) {
            Ok(characteristic) => out.push(characteristic),
            Err(error) => println!("{label}: GetAt({index}) FAILED -> {error}"),
        }
    }
    (out, code)
}

/// 打印一个特征值：UUID、属性位、以及能读到的原始字节（十六进制）。
fn dump_characteristic(characteristic: &GattCharacteristic, indent: &str, uncached: bool) {
    let uuid = match characteristic.Uuid() {
        Ok(uuid) => format!("{uuid:?}"),
        Err(error) => format!("<uuid err {error}>"),
    };
    let props = match characteristic.CharacteristicProperties() {
        Ok(props) => format!("{props:?}"),
        Err(error) => format!("<props err {error}>"),
    };
    let mut line = format!("{indent}char {uuid} props={props}");
    // ReadValueAsync 走 Windows 的 GATT 缓存；Uncached 才强制问设备要一次。
    let read_result = if uncached {
        characteristic
            .ReadValueWithCacheModeAsync(BluetoothCacheMode::Uncached)
            .and_then(|op| wait(op))
    } else {
        characteristic.ReadValueAsync().and_then(|op| wait(op))
    };
    match read_result {
        Err(error) => line.push_str(&format!(" READ FAILED -> {error}")),
        Ok(read) => {
            let status = match read.Status() {
                Ok(status) => format!("{status:?}"),
                Err(error) => format!("<status err {error}>"),
            };
            line.push_str(&format!(" read_status={status}"));
            match read.Value() {
                Err(error) => line.push_str(&format!(" value_err={error}")),
                Ok(buffer) => {
                    let len = buffer.Length().unwrap_or(0) as usize;
                    line.push_str(&format!(" len={len}"));
                    if len > 0 {
                        // IBuffer 没有 ToArray，要用 DataReader 读出来。
                        match windows::Storage::Streams::DataReader::FromBuffer(&buffer) {
                            Err(error) => line.push_str(&format!(" reader_err={error}")),
                            Ok(reader) => {
                                let mut bytes = vec![0u8; len];
                                match reader.ReadBytes(&mut bytes) {
                                    Err(error) => line.push_str(&format!(" read_bytes_err={error}")),
                                    Ok(()) => {
                                        line.push_str(" hex=");
                                        for byte in &bytes {
                                            line.push_str(&format!("{byte:02X} "));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    println!("{line}");
}

/// 一个服务的全部特征值：先按缓存查，缓存里一个都没有就强制走一次链路查询。
/// 两种结果的 STATUS 分开打——缓存为空和 AccessDenied 是两回事。
fn dump_service(service: &GattDeviceService) {
    let (cached, cached_code) = show_characteristics_result(
        "  GetCharacteristicsAsync(cached)",
        service.GetCharacteristicsAsync().and_then(|op| wait(op)),
    );
    if !cached.is_empty() {
        for characteristic in &cached {
            dump_characteristic(characteristic, "    ", false);
        }
        return;
    }
    if cached_code != 0 {
        // 状态不是 Success：先问一句「这个服务能不能打开」。
        // SharingViolation = 被别的进程独占；AccessDenied = 系统/加密策略拒绝；两者要分开写。
        match service
            .OpenAsync(GattSharingMode::SharedReadAndWrite)
            .and_then(|op| wait(op))
        {
            Ok(status) => println!("  OpenAsync(SharedReadAndWrite) -> {:?}", status.0),
            Err(error) => println!("  OpenAsync(SharedReadAndWrite) FAILED -> {error}"),
        }
    }
    let (uncached, _) = show_characteristics_result(
        "  GetCharacteristicsWithCacheModeAsync(Uncached)",
        service
            .GetCharacteristicsWithCacheModeAsync(BluetoothCacheMode::Uncached)
            .and_then(|op| wait(op)),
    );
    for characteristic in &uncached {
        dump_characteristic(characteristic, "    ", false);
    }
    if uncached.is_empty() {
        // 还是没有：把这个服务自己的会话状态打出来，确认链路确实被维持着。
        match service.Session() {
            Ok(session) => println!(
                "  service session: maintain_connection={:?} status={:?}",
                session.MaintainConnection(),
                session.SessionStatus().map(|status| status.0)
            ),
            Err(error) => println!("  service session FAILED -> {error}"),
        }
    }
}

/// 强制走链路读一次特征值，返回 `status=… len=N hex=AA BB`；失败把错误原文带回来，
/// 不静默吞掉——监听期间读 FFF2 失败和「FF 掉了」是完全不同的结论。
fn read_uncached_hex(characteristic: &GattCharacteristic) -> String {
    let read = match characteristic
        .ReadValueWithCacheModeAsync(BluetoothCacheMode::Uncached)
        .and_then(|op| wait(op))
    {
        Ok(read) => read,
        Err(error) => return format!("READ FAILED -> {error}"),
    };
    let status = match read.Status() {
        Ok(status) => format!("{status:?}"),
        Err(error) => format!("<status err {error}>"),
    };
    let buffer = match read.Value() {
        Ok(buffer) => buffer,
        Err(error) => return format!("status={status} value_err={error}"),
    };
    let len = buffer.Length().unwrap_or(0) as usize;
    let mut line = format!("status={status} len={len} hex=");
    match windows::Storage::Streams::DataReader::FromBuffer(&buffer) {
        Err(error) => line.push_str(&format!("<reader err {error}>")),
        Ok(reader) => {
            let mut bytes = vec![0u8; len];
            match reader.ReadBytes(&mut bytes) {
                Err(error) => line.push_str(&format!("<read err {error}>")),
                Ok(()) => {
                    for byte in &bytes {
                        line.push_str(&format!("{byte:02X} "));
                    }
                }
            }
        }
    }
    line
}

/// 订阅 FFF4 的 Notify，保持监听 20 秒；同时每秒读一次 FFF2，给通知打时间线对照。
///
/// 顺序不能反：**先注册 ValueChanged 再写 CCCD**。写 CCCD 成功的那一刻设备就可能
/// 推第一包，先注册才不会漏；反过来会丢掉「插拔瞬间」那一帧，而那正是要找的证据。
fn listen_fff4(device: &BluetoothLEDevice) {
    println!("=== FFF4 notify listen (20s) ===");
    let services = match device
        .GetGattServicesForUuidAsync(VENDOR_SERVICE)
        .and_then(|op| wait(op))
    {
        Ok(result) => result,
        Err(error) => {
            println!("listen: GetGattServicesForUuidAsync FAILED -> {error}");
            return;
        }
    };
    let list = match services.Services() {
        Ok(list) => list,
        Err(error) => {
            println!("listen: Services() FAILED -> {error}");
            return;
        }
    };
    if list.Size().unwrap_or(0) == 0 {
        println!("listen: FFF0 not found");
        return;
    }
    let service = match list.GetAt(0) {
        Ok(service) => service,
        Err(error) => {
            println!("listen: FFF0 GetAt(0) FAILED -> {error}");
            return;
        }
    };
    // 必须先 OpenAsync(SharedReadAndWrite) 再查特征值，否则 GetCharacteristicsAsync 回 AccessDenied(3)。
    match service
        .OpenAsync(GattSharingMode::SharedReadAndWrite)
        .and_then(|op| wait(op))
    {
        Ok(status) => println!("listen: FFF0 OpenAsync -> {:?}", status.0),
        Err(error) => println!("listen: FFF0 OpenAsync FAILED -> {error}"),
    }

    let (chars, _) = show_characteristics_result(
        "listen: FFF0 characteristics(uncached)",
        service
            .GetCharacteristicsWithCacheModeAsync(BluetoothCacheMode::Uncached)
            .and_then(|op| wait(op)),
    );
    let mut notify = None;
    let mut heartbeat = None;
    for characteristic in &chars {
        match characteristic.Uuid() {
            Ok(uuid) if uuid == VENDOR_NOTIFY => notify = Some(characteristic.clone()),
            Ok(uuid) if uuid == VENDOR_HEARTBEAT => heartbeat = Some(characteristic.clone()),
            Ok(_) => {}
            Err(error) => println!("listen: Uuid() FAILED -> {error}"),
        }
    }
    let Some(notify) = notify else {
        println!(
            "listen: FFF4 not found among {} characteristic(s)",
            chars.len()
        );
        return;
    };
    println!(
        "listen: FFF4 found; FFF2 heartbeat {}",
        if heartbeat.is_some() { "found" } else { "missing" }
    );

    let started = Instant::now();
    let received = Arc::new(AtomicUsize::new(0));
    let counter = received.clone();
    let handler = TypedEventHandler::<GattCharacteristic, GattValueChangedEventArgs>::new(
        move |_sender, args| {
            let at = started.elapsed().as_secs_f64();
            // Ref<T> 的 Deref 目标是 T::Default，对这个 WinRT 类不能直接当 &T 用，
            // 走 as_ref() 拿 Option<&T>（事件回调里 sender/args 理论上不会是 null）。
            let Some(args) = args.as_ref() else {
                println!("[T+{at:06.3}s] notify FFF4 <null args>");
                return Ok(());
            };
            let mut line = format!("[T+{at:06.3}s] notify FFF4");
            match args.CharacteristicValue() {
                Err(error) => line.push_str(&format!(" value_err={error}")),
                Ok(buffer) => {
                    let len = buffer.Length().unwrap_or(0) as usize;
                    line.push_str(&format!(" len={len} hex="));
                    match windows::Storage::Streams::DataReader::FromBuffer(&buffer) {
                        Err(error) => line.push_str(&format!("<reader err {error}>")),
                        Ok(reader) => {
                            let mut bytes = vec![0u8; len];
                            match reader.ReadBytes(&mut bytes) {
                                Err(error) => line.push_str(&format!("<read err {error}>")),
                                Ok(()) => {
                                    for byte in &bytes {
                                        line.push_str(&format!("{byte:02X} "));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            counter.fetch_add(1, Ordering::SeqCst);
            println!("{line}");
            Ok(())
        },
    );
    let token = match notify.ValueChanged(&handler) {
        Ok(token) => token,
        Err(error) => {
            println!("listen: ValueChanged register FAILED -> {error}");
            return;
        }
    };
    println!("listen: ValueChanged registered (token={token})");

    match notify
        .WriteClientCharacteristicConfigurationDescriptorAsync(
            GattClientCharacteristicConfigurationDescriptorValue::Notify,
        )
        .and_then(|op| wait(op))
    {
        Ok(status) => println!("listen: CCCD write Notify -> {status:?} (code={})", status.0),
        Err(error) => println!("listen: CCCD write FAILED -> {error}"),
    }

    let mut ticks: u32 = 0;
    while started.elapsed() < Duration::from_secs(20) {
        sleep(Duration::from_secs(1));
        ticks += 1;
        let at = started.elapsed().as_secs_f64();
        match &heartbeat {
            Some(characteristic) => {
                println!("[T+{at:06.3}s] FFF2 {}", read_uncached_hex(characteristic))
            }
            None => println!("[T+{at:06.3}s] FFF2 <not present>"),
        }
    }

    match notify.RemoveValueChanged(token) {
        Ok(()) => println!("listen: ValueChanged removed"),
        Err(error) => println!("listen: RemoveValueChanged FAILED -> {error}"),
    }
    // 把 CCCD 写回 None：订阅留在设备上等于改设备状态，退出前必须恢复默认。
    match notify
        .WriteClientCharacteristicConfigurationDescriptorAsync(
            GattClientCharacteristicConfigurationDescriptorValue::None,
        )
        .and_then(|op| wait(op))
    {
        Ok(status) => println!("listen: CCCD write None -> {status:?} (code={})", status.0),
        Err(error) => println!("listen: CCCD None FAILED -> {error}"),
    }
    println!(
        "listen: done ticks={ticks} notifications={}",
        received.load(Ordering::SeqCst)
    );
}

fn main() {
    let Some(addr) = std::env::args()
        .nth(1)
        .and_then(|value| u64::from_str_radix(value.trim_start_matches("0x"), 16).ok())
    else {
        eprintln!("usage: gatt_probe <MAC>   (twelve hex digits, e.g. AABBCCDDEEFF)");
        return;
    };
    println!("connecting to 0x{addr:012X}");

    let device = match connect(addr) {
        Some(device) => device,
        None => {
            println!("FromBluetoothAddress failed after retries");
            return;
        }
    };
    println!(
        "device: {} connection_status: {:?}",
        device.Name().map(|v| v.to_string()).unwrap_or_default(),
        device.ConnectionStatus()
    );

    // 先建会话再枚举：没有 MaintainConnection，WinRT 可能在服务枚举期间
    // 就把链路挂起，厂商私有服务会拿到一份空特征值列表。
    let device_id = match device.BluetoothDeviceId() {
        Ok(id) => id,
        Err(error) => {
            println!("BluetoothDeviceId failed: {error}");
            return;
        }
    };
    let session = match GattSession::FromDeviceIdAsync(&device_id).and_then(|op| wait(op)) {
        Ok(session) => session,
        Err(error) => {
            println!("GattSession::FromDeviceIdAsync failed: {error}");
            return;
        }
    };
    match session.SetMaintainConnection(true) {
        Ok(()) => println!(
            "session: maintain_connection=true status={:?}",
            session.SessionStatus().map(|status| status.0)
        ),
        Err(error) => println!("SetMaintainConnection failed: {error}"),
    }
    // 留一点时间给链路真正连上，再枚举。
    sleep(Duration::from_millis(1500));
    println!(
        "connection after session: {:?}",
        device.ConnectionStatus()
    );

    let services_result = match device.GetGattServicesAsync().and_then(|op| wait(op)) {
        Ok(result) => result,
        Err(error) => {
            println!("GetGattServices failed: {error}");
            return;
        }
    };
    let status = match services_result.Status() {
        Ok(status) => format!("{status:?}"),
        Err(error) => format!("<status err {error}>"),
    };
    let protocol = match services_result.ProtocolError() {
        Ok(reference) => match reference.Value() {
            Ok(code) => format!("Some(0x{code:02X})"),
            Err(_) => "None".to_string(),
        },
        Err(_) => "None".to_string(),
    };
    let list = match services_result.Services() {
        Ok(list) => list,
        Err(error) => {
            println!("Services failed: {error}");
            return;
        }
    };
    let count = list.Size().unwrap_or(0);
    println!("services: {count} STATUS={status} PROTOCOL={protocol}");

    for index in 0..count {
        let service = match list.GetAt(index) {
            Ok(service) => service,
            Err(error) => {
                println!("service[{index}] GetAt FAILED -> {error}");
                continue;
            }
        };
        let uuid = match service.Uuid() {
            Ok(uuid) => format!("{uuid:?}"),
            Err(error) => format!("<uuid err {error}>"),
        };
        println!("service[{index}] {uuid}");
        dump_service(&service);
    }

    // 兜底：按 UUID 直接点名要，并强制 Uncache。若全量枚举里这两个服务是空的，
    // 这里能看到是「查不到服务」还是「服务在、特征值拿不到」。
    for (label, uuid) in [
        ("0000FFF0 (ASUS vendor)", VENDOR_SERVICE),
        ("00001812 (HID over GATT)", HID_SERVICE),
    ] {
        println!("--- targeted {label} ---");
        let result = match device
            .GetGattServicesForUuidAsync(uuid)
            .and_then(|op| wait(op))
        {
            Ok(result) => result,
            Err(error) => {
                println!("  GetGattServicesForUuidAsync FAILED -> {error}");
                continue;
            }
        };
        let status = match result.Status() {
            Ok(status) => format!("{status:?}"),
            Err(error) => format!("<status err {error}>"),
        };
        let protocol = match result.ProtocolError() {
            Ok(reference) => match reference.Value() {
                Ok(code) => format!("Some(0x{code:02X})"),
                Err(_) => "None".to_string(),
            },
            Err(_) => "None".to_string(),
        };
        let matched = match result.Services() {
            Ok(matched) => matched,
            Err(error) => {
                println!("  STATUS={status} PROTOCOL={protocol} Services() FAILED -> {error}");
                continue;
            }
        };
        let matched_count = matched.Size().unwrap_or(0);
        println!("  STATUS={status} PROTOCOL={protocol} matched={matched_count}");
        for index in 0..matched_count {
            let service = match matched.GetAt(index) {
                Ok(service) => service,
                Err(error) => {
                    println!("  service[{index}] GetAt FAILED -> {error}");
                    continue;
                }
            };
            dump_service(&service);
        }
    }

    // 最后一步：FFF0 那三个值必须确认是「设备真发的」还是「Windows 缓存里的占位」。
    // 强制 Uncached 读两轮，中间隔 2 秒——值会变就是实时状态，两轮一样就是静态信息。
    if let Ok(result) = device
        .GetGattServicesForUuidAsync(VENDOR_SERVICE)
        .and_then(|op| wait(op))
    {
        if let Ok(matched) = result.Services() {
            for index in 0..matched.Size().unwrap_or(0) {
                let Ok(service) = matched.GetAt(index) else {
                    continue;
                };
                // 同一个服务重复 Open 会回 AlreadyOpened，不影响后续读。
                match service
                    .OpenAsync(GattSharingMode::SharedReadAndWrite)
                    .and_then(|op| wait(op))
                {
                    Ok(status) => println!("FFF0 OpenAsync -> {:?}", status.0),
                    Err(error) => println!("FFF0 OpenAsync FAILED -> {error}"),
                }
                for round in 1..=2 {
                    println!("--- FFF0 uncached sample {round}/2 ---");
                    match service
                        .GetCharacteristicsWithCacheModeAsync(BluetoothCacheMode::Uncached)
                        .and_then(|op| wait(op))
                    {
                        Ok(value) => match value.Characteristics() {
                            Ok(chars) => {
                                for cindex in 0..chars.Size().unwrap_or(0) {
                                    if let Ok(characteristic) = chars.GetAt(cindex) {
                                        dump_characteristic(&characteristic, "  ", true);
                                    }
                                }
                            }
                            Err(error) => println!("  Characteristics() FAILED -> {error}"),
                        },
                        Err(error) => println!("  GetCharacteristicsAsync FAILED -> {error}"),
                    }
                    if round == 1 {
                        sleep(Duration::from_secs(2));
                    }
                }
            }
        }
    }

    // 枚举完再订阅通知：这一步是本次探针的真正目的——看设备插拔时有没有主动推 FFF4。
    listen_fff4(&device);

    // 保持到全部打印完再放开，避免枚举中途链路被回收。
    let _ = session.SetMaintainConnection(false);
}
