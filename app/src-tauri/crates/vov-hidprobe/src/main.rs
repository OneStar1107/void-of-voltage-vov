//! Developer probe for the M6 readers. Never shipped in the app bundle.
//!
//! `vov-hidprobe list`            every HID collection the OS exposes
//! `vov-hidprobe bt`              every Bluetooth node with a battery property
//! `vov-hidprobe scan`            one full protocol pass, as JSON (what the app sees)
//! `vov-hidprobe props <instance>` the raw Bluetooth property bytes
//! `vov-hidprobe raw <usage> [query]` raw byte dump of one vendor channel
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
        _ => {
            println!(
                "usage: vov-hidprobe list|bt|scan|props <instance>|raw <usage-page-hex> [query-hex]"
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

fn parse_u16(text: &str) -> Option<u16> {
    let trimmed = text.trim().trim_start_matches("0x").trim_start_matches("0X");
    u16::from_str_radix(trimmed, 16).ok()
}
