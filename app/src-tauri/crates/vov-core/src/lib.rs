//! VOV M1 domain layer: the single source of truth for devices, six-state rules,
//! i18n, preferences, wizard progress, logs and notifications.
//!
//! The crate has no Tauri dependency, so `cargo test` in app/src-tauri runs the
//! acceptance suite without compiling the WebView shell.

pub mod charge;
pub mod curve;
pub mod data;
pub mod diag;
pub mod error;
pub mod i18n;
pub mod model;
pub mod power;
pub mod prefs;
pub mod protocols;
pub mod rules;
pub mod samples;
pub mod sampling;
pub mod standard;
pub mod store;
pub mod view;

pub use data::{DataBundle, StorageKeys};
pub use error::VovError;
pub use i18n::I18n;
pub use model::{
    Device, DeviceState, HistoryPoint, Lang, LocalizedText, LogEntry, Notification, PetState,
    PowerState, Remaining, WidgetState, Wizard,
};
pub use power::{resolve, Signals, Transport, Watch};
pub use prefs::Prefs;
pub use samples::{Sample, Samples, Trend};
pub use sampling::{PresenceEffect, PresenceInput, PresenceMemory, PresencePolicy, PresenceProfile, Sample as UnifiedSample, SampleStatus};
pub use sampling as unified;
pub use standard::{StandardView, StateDef};
pub use store::{
    default_state_path, Applied, ReadingUpdate, StateFile, StateStore,
};
pub use view::{AppInfo, DeviceView, Snapshot};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
