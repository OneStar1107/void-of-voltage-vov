//! Developer probe for the M6 readers. Never shipped in the app bundle.
//!
//! `vov-hidprobe list`            every HID collection the OS exposes
//! `vov-hidprobe bt`              every Bluetooth node with a battery property
//! `vov-hidprobe scan`            one full protocol pass, as JSON (what the app sees)
//! `vov-hidprobe props <instance>` the raw Bluetooth property bytes
//! `vov-hidprobe raw <usage> [query]` raw byte dump of one vendor channel
//! `vov-hidprobe repeat <usage> <query> [count] [interval-ms] [timeout-ms]`
//!                                resend one query and count how often it answers
//! `vov-hidprobe last <usage> [len]` the last input report the driver already
//!                                holds, without waiting for a new one
//!
//! `raw` exists so the evidence in docs/charging-detection.md §8 is one command
//! instead of a throwaway P/Invoke script. It is read-only in the same sense as
//! every other reader here: the only report it writes is the query the caller
//! passes, and it prints what came back without interpreting it.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("list") => {
            for info in vov_hid::hid::list() {
                println!("{}", info.label());
                println!("  key  = {}", info.key);
                println!("  path = {}", info.path);
            }
        }
        Some("bt") => {
            for node in vov_hid::bt::read_all() {
                println!(
                    "{} | level={:?} connected={:?} | vidpid={:?} profiles={:?} | {}",
                    node.name, node.level, node.connected, node.vidpid, node.services, node.instance
                );
            }
        }
        Some("xinput") => {
            println!(
                "xinput1_4 available={} identity_query={}",
                vov_hid::xinput::available(),
                vov_hid::xinput::identity_query_available()
            );
            for pad in vov_hid::xinput::enumerate() {
                println!(
                    "slot={} identity={:?} battery_type=0x{:02X} level=0x{:02X} query_ok={} => {:?}",
                    pad.slot,
                    pad.identity,
                    pad.battery_type,
                    pad.battery_level,
                    pad.battery_query_ok,
                    vov_hid::xinput::classify(pad.battery_type, pad.battery_level)
                );
            }
        }
        Some("scan") => {
            let scan = vov_hid::scan::scan();
            println!("{}", serde_json::to_string_pretty(&scan).unwrap_or_default());
        }
        Some("props") => {
            let target = args.get(1).cloned().unwrap_or_default();
            for (label, kind, bytes) in vov_hid::bt::dump_properties(&target) {
                println!("{label}: kind=0x{kind:02X} {} bytes", bytes.len());
                println!("  {:02X?}", bytes);
            }
        }
        Some("raw") => raw(args.get(1), args.get(2)),
        Some("repeat") => repeat(
            args.get(1),
            args.get(2),
            args.get(3),
            args.get(4),
            args.get(5),
        ),
        Some("last") => last(args.get(1), args.get(2)),
        _ => {
            println!(
                "usage: vov-hidprobe list|bt|scan|props <instance>|raw <usage-page-hex> [query-hex]|\
                 repeat <usage-page-hex> <query-hex> [count] [interval-ms] [timeout-ms]|\
                 last <usage-page-hex> [len]"
            );
        }
    }
}

/// Dump one vendor channel: write the optional query, then print every byte that
/// came back. Nothing is parsed, so a byte nobody has explained yet stays visible.
fn raw(page: Option<&String>, query: Option<&String>) {
    let Some(page) = page else {
        println!("usage: vov-hidprobe raw <usage-page-hex> [query-hex]");
        return;
    };
    let Some(page) = parse_u16(page) else {
        println!("{page} is not a usage page in hex, e.g. 0xFF90");
        return;
    };
    let query = match query {
        Some(text) => match vov_core::protocols::parse_hex(text) {
            Ok(bytes) => Some(bytes),
            Err(error) => {
                println!("query is not hex: {}", error.text());
                return;
            }
        },
        None => None,
    };
    let mut found = 0usize;
    for info in vov_hid::hid::list() {
        if info.usage_page != page {
            continue;
        }
        found += 1;
        println!("=== {} {}", info.vidpid(), info.label());
        let device = match vov_hid::hid::open(&info.path) {
            Ok(device) => device,
            Err(error) => {
                println!("  open failed: {error}");
                continue;
            }
        };
        if let Some(query) = query.as_ref() {
            // Pad to the output report length the device declares, exactly as the
            // readers do: a short write is rejected by some stacks.
            let mut report = query.clone();
            let length = info.output_len.max(report.len() as u16) as usize;
            report.resize(length, 0);
            if let Err(error) = device.write_report(&report) {
                println!("  write failed: {error}");
                continue;
            }
            println!("  wrote  {:02X?}", report);
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
        let length = info.input_len.max(64) as usize;
        match device.read_report(length, 800) {
            Ok(answer) => {
                println!("  read   {} bytes", answer.len());
                println!("  {:02X?}", answer);
            }
            Err(error) => println!("  read failed: {error}"),
        }
    }
    if found == 0 {
        println!("no HID collection with usage page 0x{page:04X}");
    }
}

/// Resend one query in a tight window and count how often the device answers.
///
/// A sleeping peripheral normally answers nothing, but a receiver may wake it for
/// the length of one query. Counting the answers is the only way to tell "never"
/// from "one in twenty", and "one in twenty" is not a usable path: the caller has
/// to know which one it is before any reader may promise a sleeping read.
fn repeat(
    page: Option<&String>,
    query: Option<&String>,
    count: Option<&String>,
    interval: Option<&String>,
    timeout: Option<&String>,
) {
    let (Some(page), Some(query)) = (page, query) else {
        println!("usage: vov-hidprobe repeat <usage-page-hex> <query-hex> [count] [interval-ms] [timeout-ms]");
        return;
    };
    let Some(page) = parse_u16(page) else {
        println!("{page} is not a usage page in hex, e.g. 0xFF00");
        return;
    };
    let query = match vov_core::protocols::parse_hex(query) {
        Ok(bytes) => bytes,
        Err(error) => {
            println!("query is not hex: {}", error.text());
            return;
        }
    };
    let count: u32 = count.and_then(|text| text.parse().ok()).unwrap_or(20);
    let interval: u64 = interval.and_then(|text| text.parse().ok()).unwrap_or(200);
    let timeout: u32 = timeout.and_then(|text| text.parse().ok()).unwrap_or(120);

    let mut found = 0usize;
    for info in vov_hid::hid::list() {
        if info.usage_page != page {
            continue;
        }
        found += 1;
        println!("=== {} {}", info.vidpid(), info.label());
        let mut report = query.clone();
        let length = info.output_len.max(report.len() as u16) as usize;
        report.resize(length, 0);
        let read_len = info.input_len.max(64) as usize;
        let start = std::time::Instant::now();
        let mut answered = 0u32;
        let mut attempts = 0u32;
        let mut marks = String::new();
        for index in 0..count {
            let attempt = std::time::Instant::now();
            attempts += 1;
            // A fresh handle per attempt: a timed-out overlapped read is cancelled,
            // and this keeps one cancelled read from queueing in front of the next.
            let device = match vov_hid::hid::open(&info.path) {
                Ok(device) => device,
                Err(error) => {
                    println!("  [{index:>2}] open failed: {error}");
                    break;
                }
            };
            if let Err(error) = device.write_report(&report) {
                marks.push('w');
                println!("  [{index:>2}] write failed: {error}");
            } else {
                match device.read_report(read_len, timeout) {
                    Ok(answer) => {
                        answered += 1;
                        marks.push('A');
                        println!(
                            "  [{index:>2}] {:>4} ms ANSWER {}",
                            attempt.elapsed().as_millis(),
                            hex_prefix(&answer)
                        );
                    }
                    Err(error) => {
                        marks.push('.');
                        if index + 1 == count {
                            println!("  [{index:>2}] no answer ({error})");
                        }
                    }
                }
            }
            let spent = attempt.elapsed().as_millis() as u64;
            if spent < interval {
                std::thread::sleep(std::time::Duration::from_millis(interval - spent));
            }
        }
        println!("  marks: {marks}");
        println!(
            "  summary: {answered}/{attempts} answered in {} ms",
            start.elapsed().as_millis()
        );
    }
    if found == 0 {
        println!("no HID collection with usage page 0x{page:04X}");
    }
}

/// The last input report the driver already holds, without waiting for a new one.
///
/// This is the other door on an input-only collection: [`repeat`] waits for the
/// next report, this asks for the one that is already buffered.
fn last(page: Option<&String>, len: Option<&String>) {
    let Some(page) = page else {
        println!("usage: vov-hidprobe last <usage-page-hex> [len]");
        return;
    };
    let Some(page) = parse_u16(page) else {
        println!("{page} is not a usage page in hex, e.g. 0xFFC0");
        return;
    };
    let len: usize = len.and_then(|text| text.parse().ok()).unwrap_or(64);
    let mut found = 0usize;
    for info in vov_hid::hid::list() {
        if info.usage_page != page {
            continue;
        }
        found += 1;
        println!("=== {} {}", info.vidpid(), info.label());
        let device = match vov_hid::hid::open(&info.path) {
            Ok(device) => device,
            Err(error) => {
                println!("  open failed: {error}");
                continue;
            }
        };
        match device.last_input_report(len) {
            Ok(answer) => {
                println!("  last   {} bytes", answer.len());
                println!("  {:02X?}", answer);
            }
            Err(error) => println!("  last failed: {error}"),
        }
    }
    if found == 0 {
        println!("no HID collection with usage page 0x{page:04X}");
    }
}

/// The first bytes of an answer, with a marker for the rest.
fn hex_prefix(bytes: &[u8]) -> String {
    let head = &bytes[..bytes.len().min(16)];
    let tail = bytes.len().saturating_sub(head.len());
    if tail == 0 {
        format!("{head:02X?}")
    } else {
        format!("{head:02X?} +{tail}")
    }
}

fn parse_u16(text: &str) -> Option<u16> {
    let trimmed = text.trim().trim_start_matches("0x").trim_start_matches("0X");
    u16::from_str_radix(trimmed, 16).ok()
}
