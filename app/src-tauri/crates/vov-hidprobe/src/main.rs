//! Developer probe for the M6 readers. Never shipped in the app bundle.
//!
//! `vov-hidprobe list`  every HID collection the OS exposes
//! `vov-hidprobe bt`    every Bluetooth node with a battery property
//! `vov-hidprobe scan`  one full protocol pass, as JSON (what the app sees)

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
        _ => {
            println!("usage: vov-hidprobe list|bt|scan|props <instance>");
        }
    }
}
