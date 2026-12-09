//! VOV M6 transport layer.
//!
//! `hid` talks to HID collections, `bt` reads the battery Windows publishes for
//! paired Bluetooth devices, and `scan` folds both into the candidate list the
//! wizard and the refresh path consume. Protocol byte layouts live in
//! `vov-core::protocols`, not here.

pub mod bt;
pub mod hid;
pub mod scan;
