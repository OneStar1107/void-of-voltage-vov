//! ShanWan (山湾/山弯) gamepad recognition.
//!
//! Public sources checked by the 2026-12-15 brand survey (Octans, X-Battery,
//! BatteryHub/WDBM, Voltide, HaloBattery, myfinder, GitHub search) contain no
//! battery protocol for ShanWan controllers. VOV therefore only recognises the
//! documented VID:PID identities and shows the type; it never invents a level.
//! 20BC shares its vendor id with Betop (北通), so those PIDs are only accepted
//! when the product string itself names ShanWan.

pub const ID: &str = "shanwan";

const ROWS: &[(u16, u16, bool)] = &[
    // (vid, pid, requires_name)
    (0x2563, 0x0523, false), (0x2563, 0x0526, false), (0x2563, 0x0527, false),
    (0x2563, 0x0555, false), (0x2563, 0x0575, false), (0x2563, 0x0599, false),
    (0x2563, 0x0676, false),
    (0x20BC, 0x0055, true), (0x20BC, 0x5500, true), (0x20BC, 0x5501, true),
    (0x20BC, 0x5001, true),
    (0x25F0, 0xC131, false),
];

pub fn classify(vid: u16, pid: u16, product: &str) -> Option<&'static str> {
    let lower = product.to_ascii_lowercase();
    let named = lower.contains("shanwan") || lower.contains("shan wan") || product.contains("山湾") || product.contains("山弯");
    ROWS.iter()
        .find(|(v, p, needs_name)| *v == vid && *p == pid && (!*needs_name || named))
        .map(|_| "ShanWan 手柄")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_20bc_ids_require_the_name() {
        assert_eq!(classify(0x20BC, 0x5500, "ShanWan Q34B"), Some("ShanWan 手柄"));
        assert_eq!(classify(0x20BC, 0x5500, "Betop Gamepad"), None);
        assert_eq!(classify(0x20BC, 0x5500, ""), None);
        assert_eq!(classify(0x2563, 0x0523, "Wireless Controller"), Some("ShanWan 手柄"));
        assert_eq!(classify(0x25F0, 0xC131, "Gamepad"), Some("ShanWan 手柄"));
        assert_eq!(classify(0x25F0, 0x0001, "Gamepad"), None);
    }
}
