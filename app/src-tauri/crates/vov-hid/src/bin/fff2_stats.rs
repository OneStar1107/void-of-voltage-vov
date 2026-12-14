//! 统计 `FFF0/FFF2` 的帧分布。
//!
//! 这个特征值不是「当前状态」而是一帧一帧轮转返回的队列，所以要靠**多次采样**
//! 才能看出每个状态的帧长什么样。用法：`fff2_stats <MAC> [次数]`。
//!
//! 关键要看的是「电量帧」（byte1 == 0x01）里 byte8 的分布：
//! 拔线时那条是 `12 01 00 00 00 4B 03 00 00 14 4B 2E 10`，插线时变成
//! `12 01 00 00 00 4B 03 00 01 14 4B 95 10` —— 差异就在 byte8（00 / 01）。

use std::future::IntoFuture;
use std::thread::sleep;
use std::time::Duration;

use windows::Devices::Bluetooth::BluetoothCacheMode;
use windows::Devices::Bluetooth::BluetoothLEDevice;
use windows::Devices::Bluetooth::GenericAttributeProfile::{GattSession, GattSharingMode};

fn wait<T>(op: windows_future::IAsyncOperation<T>) -> windows::core::Result<T>
where
    T: windows::core::RuntimeType + 'static,
    windows_future::IAsyncOperation<T>: IntoFuture<Output = windows::core::Result<T>>,
    <windows_future::IAsyncOperation<T> as IntoFuture>::IntoFuture:
        std::future::Future<Output = windows::core::Result<T>>,
{
    pollster::block_on(op.into_future())
}

fn read_hex(characteristic: &windows::Devices::Bluetooth::GenericAttributeProfile::GattCharacteristic) -> Option<Vec<u8>> {
    let read = characteristic
        .ReadValueWithCacheModeAsync(BluetoothCacheMode::Uncached)
        .ok()
        .and_then(|op| wait(op).ok())?;
    let buffer = read.Value().ok()?;
    let len = buffer.Length().unwrap_or(0) as usize;
    let mut bytes = vec![0u8; len];
    let reader = windows::Storage::Streams::DataReader::FromBuffer(&buffer).ok()?;
    reader.ReadBytes(&mut bytes).ok()?;
    Some(bytes)
}

fn main() {
    let Some(addr) = std::env::args()
        .nth(1)
        .and_then(|value| u64::from_str_radix(value.trim_start_matches("0x"), 16).ok())
    else {
        eprintln!("usage: fff2_stats <MAC> [samples]");
        return;
    };
    let samples: usize = std::env::args()
        .nth(2)
        .and_then(|value| value.parse().ok())
        .unwrap_or(40);
    println!("addr=0x{addr:012X} samples={samples}");

    let device = match BluetoothLEDevice::FromBluetoothAddressAsync(addr)
        .ok()
        .and_then(|op| wait(op).ok())
    {
        Some(device) => device,
        None => {
            println!("connect failed");
            return;
        }
    };
    println!(
        "device: {} status: {:?}",
        device.Name().map(|v| v.to_string()).unwrap_or_default(),
        device.ConnectionStatus()
    );

    let Ok(device_id) = device.BluetoothDeviceId() else {
        println!("no device id");
        return;
    };
    let Ok(session) = GattSession::FromDeviceIdAsync(&device_id).and_then(|op| wait(op)) else {
        println!("no session");
        return;
    };
    let _ = session.SetMaintainConnection(true);
    sleep(Duration::from_millis(1200));

    let Ok(services) = device.GetGattServicesAsync().and_then(|op| wait(op)) else {
        println!("no services");
        return;
    };
    let Ok(list) = services.Services() else {
        println!("no service list");
        return;
    };

    let mut target = None;
    for index in 0..list.Size().unwrap_or(0) {
        let Ok(service) = list.GetAt(index) else { continue };
        let uuid = service
            .Uuid()
            .map(|value| format!("{value:?}").to_ascii_lowercase())
            .unwrap_or_default();
        if !uuid.starts_with("0000fff0") {
            continue;
        }
        let _ = service
            .OpenAsync(GattSharingMode::SharedReadAndWrite)
            .and_then(|op| wait(op));
        let Ok(characteristics) = service
            .GetCharacteristicsWithCacheModeAsync(BluetoothCacheMode::Uncached)
            .and_then(|op| wait(op))
        else {
            continue;
        };
        let Ok(characteristics) = characteristics.Characteristics() else {
            continue;
        };
        for cindex in 0..characteristics.Size().unwrap_or(0) {
            let Ok(characteristic) = characteristics.GetAt(cindex) else { continue };
            let cuuid = characteristic
                .Uuid()
                .map(|value| format!("{value:?}").to_ascii_lowercase())
                .unwrap_or_default();
            if cuuid.starts_with("0000fff2") {
                target = Some(characteristic);
            }
        }
    }

    let Some(target) = target else {
        println!("FFF2 not found");
        return;
    };

    // 按 byte1 归类，每种帧只记第一次出现的完整内容 + 次数 + byte8 分布。
    let mut buckets: std::collections::BTreeMap<u8, (usize, Vec<u8>, std::collections::BTreeMap<u8, usize>)> =
        std::collections::BTreeMap::new();
    let mut ok = 0usize;
    for _ in 0..samples {
        if let Some(bytes) = read_hex(&target) {
            if bytes.len() < 2 {
                continue;
            }
            ok += 1;
            let head = bytes[1];
            let entry = buckets.entry(head).or_insert_with(|| {
                (0, bytes.clone(), std::collections::BTreeMap::new())
            });
            entry.0 += 1;
            if let Some(eighth) = bytes.get(8) {
                *entry.2.entry(*eighth).or_insert(0) += 1;
            }
        }
    }

    println!("\n=== {ok}/{samples} reads ok, {} distinct byte1 values ===", buckets.len());
    for (head, (count, sample, eighth)) in &buckets {
        print!("byte1=0x{head:02X} x{count}  sample=");
        for byte in sample {
            print!("{byte:02X} ");
        }
        print!("\n            byte8 distribution: ");
        for (value, times) in eighth {
            print!("0x{value:02X} x{times}  ");
        }
        println!();
    }

    let _ = session.SetMaintainConnection(false);
}
