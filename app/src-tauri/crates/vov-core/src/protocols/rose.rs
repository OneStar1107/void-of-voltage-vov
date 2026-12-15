//! Rose Technics ROSE FIRST ANGEL (弱水时砂 炽天使) recognition.
//!
//! The 2.4G dongle is 38FF:0001: a composite USB audio + HID device whose
//! HID interface is Consumer Control (usage page 0x000C, usage 0x0001,
//! 3-byte input, no output and no feature reports). Hardware captures
//! (vigil-watt docs/hardware/brands/rose.md, 2026-10-05/18) prove there is
//! no battery channel on the 2.4G dongle. VOV therefore recognises the
//! headset and reports no level (—); Bluetooth mode continues to use the
//! Windows HFP battery property through the normal Bluetooth reader.

pub const ID: &str = "rose";
pub const VID_24G: u16 = 0x38FF;
pub const PID_24G: u16 = 0x0001;
pub const CONSUMER_PAGE: u16 = 0x000C;
pub const CONSUMER_CONTROL: u16 = 0x0001;

pub fn is_24g_dongle(vid: u16, pid: u16, page: u16, usage: u16) -> bool {
    vid == VID_24G && pid == PID_24G && page == CONSUMER_PAGE && usage == CONSUMER_CONTROL
}

pub fn display_names() -> (&'static str, &'static str) {
    ("弱水时砂 炽天使", "ROSE FIRST ANGEL")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_consumer_collection_of_the_2_4g_dongle_is_admitted() {
        assert!(is_24g_dongle(0x38FF, 0x0001, 0x000C, 0x0001));
        assert!(!is_24g_dongle(0x38FF, 0x0001, 0xFF00, 0x0001), "audio function is not HID");
        assert!(!is_24g_dongle(0x38FF, 0x0002, 0x000C, 0x0001));
        assert!(!is_24g_dongle(0x04F3, 0x026F, 0x000C, 0x0001), "Elan is a different device");
        assert_eq!(display_names().0, "弱水时砂 炽天使");
        assert_eq!(display_names().1, "ROSE FIRST ANGEL");
    }
}
