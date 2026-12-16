//! M1 acceptance suite (KICKOFF section 6 + AI-PROMPT section 9).
//! Tests use the embedded copy of app/data/*.json and a throwaway state.json.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};
use vov_core::data::validate_devices;
use vov_core::model::{Device, DeviceState, Lang, LocalizedText};
use vov_core::rules;
use vov_core::{DataBundle, Prefs, StateStore, VovError};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "vov-m1-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join("data")
}

fn bundle() -> DataBundle {
    DataBundle::embedded().expect("embedded app/data must load and validate")
}

fn open() -> StateStore {
    open_at(temp_dir().join("state.json"))
}

/// Open a store at a known path and seed the M1 sample table explicitly. The
/// real app now starts with no rows; tests that were written against the sample
/// table ask for it here instead of relying on a production fallback.
fn open_at(path: PathBuf) -> StateStore {
    let mut store = StateStore::open_with_data(path, bundle()).expect("open store");
    for device in store.data().seed.devices.clone() {
        store.upsert_device(device).expect("seed row");
    }
    store
}

fn reopen(path: &Path) -> StateStore {
    StateStore::open_with_data(path.to_path_buf(), bundle()).expect("reopen store")
}

fn sample_device(battery: Option<i32>, charging: bool, asleep: bool) -> Device {
    Device {
        id: "sample".to_string(),
        name: LocalizedText {
            zh: "Sample".to_string(),
            en: "Sample".to_string(),
        },
        brand: "rog".to_string(),
        device_type: "mouse".to_string(),
        conn: "rf".to_string(),
        bt: "2.4G".to_string(),
        battery,
        charging,
        power: if charging {
            vov_core::PowerState::Charging
        } else {
            vov_core::PowerState::Unknown
        },
        wired_only: false,
        asleep,
        connecting: false,
        pinned: false,
        pin_seq: 0,
        trust: "verified".to_string(),
        drain: 2.0,
        provider: "test".to_string(),
        vidpid: "0B05:1ACE".to_string(),
        battery_at: 0,
        rise_at: 0,
        seen: 0,
        hidden: false,
        host: String::new(),
        chip_show: true,
        tray_show: true,
        widget_show: true,
        power_since: 0,
        charge_start: 0,
        charge_entry: 0,
        charge_rate: 0.0,
        charge_samples: 0,
        drain_samples: 0,
        power_off_at: 0,
        sleep_drain: 0.0,
        sleep_samples: 0,
        sleep_since: 0,
        sleep_last_ms: 0,
        sleep_last_drop: 0,
    }
}

// KICKOFF: battery null renders as an em dash, and 0% must never stand in for it.
#[test]
fn null_battery_is_em_dash_and_never_zero() {
    let data = bundle();
    let store = open();
    let unknown = store.by_id("d6").expect("seed d6");
    assert_eq!(unknown.battery, None);
    assert_eq!(rules::fmt_pct(unknown), "\u{2014}");
    assert_ne!(rules::fmt_pct(unknown), "0");

    let zero = sample_device(Some(0), false, false);
    // A real 0 reading stays 0; only null becomes an em dash.
    assert_eq!(rules::fmt_pct(&zero), "0");

    let snapshot = store.snapshot().expect("snapshot");
    let view = snapshot
        .devices
        .iter()
        .find(|view| view.device.id == "d6")
        .expect("d6 view");
    assert_eq!(view.pct, "\u{2014}");
    assert_eq!(view.state, "unknown");
    assert_eq!(
        view.state_label,
        data.i18n.t(Lang::Zh, "stUnknown", &[]).expect("stUnknown")
    );
}

// PRD 7.1: unknown -> asleep -> charging -> full -> low -> ok, order fixed.
#[test]
fn six_states_follow_the_documented_order() {
    let threshold = 20;
    let missing_and_asleep_and_charging = sample_device(None, true, true);
    assert_eq!(
        rules::state_of(&missing_and_asleep_and_charging, threshold),
        DeviceState::Unknown
    );

    let asleep_while_charging = sample_device(Some(55), true, true);
    assert_eq!(
        rules::state_of(&asleep_while_charging, threshold),
        DeviceState::Asleep
    );

    let charging_at_100 = sample_device(Some(100), true, false);
    // Charging is evaluated before full, and full requires "not charging".
    assert_eq!(
        rules::state_of(&charging_at_100, threshold),
        DeviceState::Charging
    );

    let full = sample_device(Some(100), false, false);
    assert_eq!(rules::state_of(&full, threshold), DeviceState::Full);

    let exactly_threshold = sample_device(Some(20), false, false);
    assert_eq!(
        rules::state_of(&exactly_threshold, threshold),
        DeviceState::Low
    );
    let one_above = sample_device(Some(21), false, false);
    assert_eq!(rules::state_of(&one_above, threshold), DeviceState::Ok);

    assert_eq!(DeviceState::Unknown.state_key(), "stUnknown");
    assert_eq!(DeviceState::Ok.as_str(), "ok");
}

#[test]
fn remaining_time_matches_core_js_rules() {
    let data = bundle();
    let i18n = &data.i18n;

    let normal = sample_device(Some(50), false, false);
    let rest = rules::remaining(&normal).expect("remaining");
    assert!(!rest.charging);
    assert_eq!(rest.minutes, 1500);

    let charging = sample_device(Some(0), true, false);
    let rest = rules::remaining(&charging).expect("remaining");
    assert!(rest.charging);
    assert_eq!(rest.minutes, 500);

    let missing = sample_device(None, false, false);
    assert!(rules::remaining(&missing).is_none());
    let asleep = sample_device(Some(50), false, true);
    assert!(rules::remaining(&asleep).is_none());
    let zero_drain = Device {
        drain: 0.0,
        ..sample_device(Some(50), false, false)
    };
    assert_eq!(
        rules::remaining(&zero_drain)
            .expect("fallback rate")
            .minutes,
        1500
    );

    // 50% at 2%/h is 25 hours, so core.js picks the days+hours template.
    let expected = i18n
        .t(Lang::Zh, "remainDays", &[("d", "1"), ("h", "1")])
        .expect("remainDays");
    assert_eq!(
        rules::remain_text(i18n, Lang::Zh, &normal).expect("remain text"),
        expected
    );
    let expected_en = i18n
        .t(Lang::En, "remainDays", &[("d", "1"), ("h", "1")])
        .expect("remainDays en");
    assert_eq!(
        rules::remain_text(i18n, Lang::En, &normal).expect("remain text en"),
        expected_en
    );

    let days = sample_device(Some(100), false, false);
    let text = rules::remain_text(i18n, Lang::Zh, &days).expect("days text");
    assert!(!text.is_empty());
}

#[test]
fn local_clock_uses_the_shell_supplied_utc_offset() {
    assert_eq!(rules::format_hhmm(0, 8 * 60), "08:00");
    assert_eq!(rules::format_hhmm(0, -5 * 60), "19:00");
    assert_eq!(rules::minutes_of_day(0, 8 * 60), 8 * 60);
}

#[test]
fn quiet_hours_handle_overnight_and_boundaries() {
    let data = bundle();
    let mut prefs = data.prefs_defaults.clone();
    prefs.dnd_enabled = true;
    prefs.dnd_from = "23:00".to_string();
    prefs.dnd_to = "08:00".to_string();
    assert!(rules::in_dnd(&prefs, 23 * 60 + 30));
    assert!(rules::in_dnd(&prefs, 7 * 60 + 59));
    assert!(!rules::in_dnd(&prefs, 8 * 60));
    assert!(!rules::in_dnd(&prefs, 12 * 60));

    prefs.dnd_enabled = false;
    assert!(!rules::in_dnd(&prefs, 23 * 60 + 30));

    let mut daytime = data.prefs_defaults.clone();
    daytime.dnd_enabled = true;
    daytime.dnd_from = "09:00".to_string();
    daytime.dnd_to = "17:00".to_string();
    assert!(rules::in_dnd(&daytime, 9 * 60));
    assert!(rules::in_dnd(&daytime, 16 * 60 + 59));
    assert!(!rules::in_dnd(&daytime, 17 * 60));
    assert!(!rules::in_dnd(&daytime, 8 * 60 + 59));
}

// KICKOFF: all 11 seed devices deserialize and pass the schema.
#[test]
fn eleven_seed_devices_load_and_validate() {
    let data = bundle();
    assert_eq!(data.seed.devices.len(), 11);
    validate_devices(&data.seed.devices, &data.brands, &data.types).expect("seed schema");
    assert!(data.seed.devices.iter().any(|device| device.id == "d12"));
    let d6 = data
        .seed
        .devices
        .iter()
        .find(|device| device.id == "d6")
        .expect("d6");
    assert_eq!(d6.battery, None);
    let d5 = data
        .seed
        .devices
        .iter()
        .find(|device| device.id == "d5")
        .expect("d5");
    assert!(!d5.host.is_empty(), "hosts map must be applied during load");
    assert_eq!(d5.seen, 40);
}

#[test]
fn schema_rejects_out_of_contract_values() {
    let data = bundle();
    let mut broken = data.seed.devices.clone();
    broken[0].battery = Some(101);
    let error = validate_devices(&broken, &data.brands, &data.types).expect_err("battery 101");
    assert!(error.to_string().contains("battery"));

    let mut broken = data.seed.devices.clone();
    broken[0].vidpid = "0b05:1ace".to_string();
    let error = validate_devices(&broken, &data.brands, &data.types).expect_err("lowercase vidpid");
    assert!(error.to_string().contains("vidpid"));

    let mut broken = data.seed.devices.clone();
    broken[0].trust = "guessed".to_string();
    assert!(validate_devices(&broken, &data.brands, &data.types).is_err());

    let mut broken = data.seed.devices.clone();
    broken[1].id = broken[0].id.clone();
    assert!(validate_devices(&broken, &data.brands, &data.types).is_err());
}

#[test]
fn i18n_has_matching_keys_in_both_languages() {
    // The count is read from the data bundle instead of a literal: the copy deck
    // grows with each milestone, and what must hold is that both languages carry
    // exactly the declared key set and never shrink below the M1 baseline.
    let data = bundle();
    let declared = data.i18n.key_count();
    assert!(declared >= 267, "copy deck shrank below the M1 baseline: {declared}");
    let zh = data.i18n.active_map(Lang::Zh);
    let en = data.i18n.active_map(Lang::En);
    assert_eq!(zh.len(), declared);
    assert_eq!(en.len(), declared);

    let mut keys: Vec<&String> = data.i18n.keys().collect();
    keys.sort();
    for index in (0..keys.len()).step_by(13).take(20) {
        let key = keys[index];
        for lang in [Lang::Zh, Lang::En] {
            let text = data.i18n.t(lang, key, &[]).expect("sampled key");
            assert!(!text.trim().is_empty(), "empty text for {key}");
        }
        // Only the Chinese map is checked against the key: a fallback would put an
        // ASCII key where CJK text belongs, while an English label may legitimately
        // be the same short word as its key (`to` really is "to").
        let zh = data.i18n.t(Lang::Zh, key, &[]).expect("sampled key");
        assert_ne!(zh.as_str(), key.as_str(), "missing translation fell back to the key: {key}");
    }
}

#[test]
fn missing_i18n_key_fails_closed() {
    let data = bundle();
    let error = data
        .i18n
        .t(Lang::Zh, "thisKeyDoesNotExist", &[])
        .expect_err("missing key must fail");
    assert!(matches!(error, VovError::I18n(_)));
}

#[test]
fn brand_overrides_replace_legacy_copy() {
    let data = bundle();
    assert_eq!(
        data.i18n.t(Lang::Zh, "appName", &[]).expect("appName"),
        "Void Of Voltage"
    );
    let line = data.i18n.t(Lang::En, "brandLine", &[]).expect("brandLine");
    assert!(line.starts_with("Void Of Voltage"));
    assert!(!line.contains("ROG"));
}

// KICKOFF: restore defaults must equal prefs.default.json field by field.
#[test]
fn reset_prefs_equals_defaults_json() {
    let raw = fs::read_to_string(data_dir().join("prefs.default.json")).expect("prefs file");
    let file: Value = serde_json::from_str(&raw).expect("prefs json");
    let expected = file.get("defaults").expect("defaults").clone();

    let mut store = open();
    store
        .set_pref("threshold", &json!(30))
        .expect("change threshold");
    store.set_pref("lang", &json!("en")).expect("change lang");
    store.reset_prefs().expect("reset prefs");

    let actual = serde_json::to_value(store.prefs()).expect("prefs json out");
    assert_eq!(actual, expected);
    assert!(store.prefs().read_only);
    assert!(!store.prefs().telemetry);
}

#[test]
fn pref_setter_rejects_invalid_and_locked_values() {
    let mut store = open();
    assert!(store.set_pref("threshold", &json!(25)).is_err());
    assert!(store.set_pref("readOnly", &json!(false)).is_err());
    assert!(store.set_pref("telemetry", &json!(true)).is_err());
    assert!(store.set_pref("noSuchPref", &json!(1)).is_err());
    // A preference that no longer exists is not a preference: the setter says
    // so instead of storing a value nothing reads.
    assert!(store.set_pref("panelOpacity", &json!(92)).is_err());
    assert!(store.set_pref("density", &json!("dense")).is_err());
    assert!(store.set_pref("dndFrom", &json!("25:00")).is_err());
    store
        .set_pref("threshold", &json!(30))
        .expect("valid threshold");
    assert_eq!(store.prefs().threshold, 30);
}

#[test]
fn wizard_progress_survives_a_reopen() {
    let dir = temp_dir();
    let path = dir.join("state.json");
    {
        let mut store = open_at(path.clone());
        store
            .wizard_set(&json!({
                "deviceId": "d6",
                "step": 3,
                "path": "capture",
                "hours": 9.5,
                "done": false
            }))
            .expect("wizard set");
        assert!(store.wizard().updated_at > 0);
    }
    // The bytes must be on disk, not just in the dropped struct.
    let raw = fs::read_to_string(&path).expect("state file");
    let value: Value = serde_json::from_str(&raw).expect("state json");
    assert_eq!(value["rp.wizard.v3"]["step"], 3);
    assert_eq!(value["rp.wizard.v3"]["path"], "capture");

    let store = reopen(&path);
    assert_eq!(store.wizard().device_id.as_deref(), Some("d6"));
    assert_eq!(store.wizard().step, 3);
    assert_eq!(store.wizard().path.as_deref(), Some("capture"));
    assert_eq!(store.wizard().hours, 9.5);
    assert!(!store.wizard().done);
    assert!(store.wizard().updated_at > 0);
}

#[test]
fn stored_prefs_are_merged_and_sanitized_against_the_options() {
    let dir = temp_dir();
    let path = dir.join("state.json");
    fs::write(
        &path,
        r#"{"schemaVersion":1,"rp.prefs.v3":{"threshold":30,"lang":"en","trayForm":"bogus","density":"dense","readOnly":false,"telemetry":true}}"#,
    )
    .expect("write partial prefs");
    let store = StateStore::open_with_data(path, bundle()).expect("open partial prefs");
    assert_eq!(store.prefs().threshold, 30);
    assert_eq!(store.prefs().lang, "en");
    assert_eq!(store.prefs().tray_form, "chip");
    // The removed panelOpacity/density keys in an old file are simply ignored:
    // the panel is opaque and the density is standard by construction now.
    assert_eq!(store.prefs().refresh_min, 5);
    assert!(store.prefs().read_only);
    assert!(!store.prefs().telemetry);
    assert!(!store.prefs().widget_topmost, "old state files default topmost off");
    // A state file with no device list means "nothing read yet": the prototype's
    // eleven sample devices are no longer injected as the starting table.
    assert!(store.devices().is_empty());
}

#[test]
fn retired_icon_display_mode_falls_back_to_card() {
    let dir = temp_dir();
    let path = dir.join("state.json");
    fs::write(
        &path,
        r#"{"schemaVersion":1,"rp.prefs.v3":{"displayMode":"icon"}}"#,
    )
    .expect("write retired display mode");
    let mut store =
        StateStore::open_with_data(path, bundle()).expect("open retired display mode");
    assert_eq!(store.prefs().display_mode, "card");
    assert!(
        store.set_pref("displayMode", &json!("icon")).is_err(),
        "the removed option must not be writable"
    );
    store
        .set_pref("displayMode", &json!("right"))
        .expect("remaining modes still write");
    assert_eq!(store.prefs().display_mode, "right");
}

#[test]
fn invalid_stored_device_quarantines_the_state_file() {
    let dir = temp_dir();
    let path = dir.join("state.json");
    let mut bad = serde_json::to_value(bundle().seed.devices).expect("seed json");
    bad[0]["battery"] = json!(150);
    fs::write(
        &path,
        serde_json::to_string(&json!({
            "schemaVersion": 1,
            "rp.devices.v3": bad
        }))
        .expect("state json"),
    )
    .expect("write invalid device");
    let store = StateStore::open_with_data(path, bundle()).expect("recover invalid device");
    assert!(store.recovered().is_some());
    // Recovery resets to "nothing read yet", not to the sample table.
    assert!(store.devices().is_empty());
}

#[test]
fn an_empty_device_list_is_a_legal_state() {
    let data = bundle();
    // Nothing attached yet is a real answer, so the schema accepts it. Every row
    // that *is* present still has to satisfy the contract below.
    validate_devices(&[], &data.brands, &data.types).expect("empty list is legal");
}

#[test]
fn an_empty_array_in_state_is_kept_empty() {
    let dir = temp_dir();
    let path = dir.join("state.json");
    fs::write(&path, r#"{"schemaVersion":1,"rp.devices.v3":[]}"#).expect("write empty table");
    let store = StateStore::open_with_data(path, bundle()).expect("open empty table");
    assert!(store.recovered().is_none(), "an empty table is not corruption");
    assert!(
        store.devices().is_empty(),
        "the seed table must not be refilled into an empty state"
    );
}

#[test]
fn purge_seed_devices_empties_the_table_and_survives_a_restart() {
    let dir = temp_dir();
    let path = dir.join("state.json");
    let mut store = StateStore::open_with_data(path.clone(), bundle()).expect("open store");
    // Insert the sample rows explicitly (a fresh app install starts empty), then
    // prove the one-time migration removes them and keeps it removed.
    for device in bundle().seed.devices {
        store.upsert_device(device).expect("seed row");
    }
    assert_eq!(store.devices().len(), 11);
    assert!(store.purge_seed_devices().expect("purge"), "11 rows removed");
    assert!(store.devices().is_empty());
    assert!(
        !store.purge_seed_devices().expect("second purge"),
        "a second purge must be a no-op"
    );
    drop(store);
    let reopened = StateStore::open_with_data(path, bundle()).expect("reopen");
    assert!(
        reopened.devices().is_empty(),
        "the purged table must stay empty after a restart"
    );
    assert!(reopened.recovered().is_none());
}

#[test]
fn mark_presence_keeps_the_last_reading() {
    let mut store = open();
    // d12 is the awake one in the sample table; d5 ships asleep, which is the
    // state this function is asked to produce.
    let before = store.by_id("d12").expect("d12").battery;
    assert!(before.is_some(), "d12 ships with a level");
    assert!(store.mark_presence("d12", true).expect("asleep"));
    let device = store.by_id("d12").expect("d12");
    assert!(device.asleep);
    assert_eq!(
        device.battery, before,
        "a device that stopped answering keeps its last level"
    );
    assert!(
        !store.mark_presence("d12", true).expect("already asleep"),
        "no change is reported as no change"
    );
    assert!(store.mark_presence("d12", false).expect("awake"));
    assert!(!store.by_id("d12").expect("d12").asleep);
    assert!(store.mark_presence("nope", true).is_err(), "unknown id");
}

#[test]
fn wizard_setter_validates_step_and_path() {
    let mut store = open();
    assert!(store.wizard_set(&json!({ "step": 4 })).is_err());
    assert!(store.wizard_set(&json!({ "path": "magic" })).is_err());
    assert!(store.wizard_set(&json!({ "hours": -1.0 })).is_err());
    assert!(store.wizard_set(&json!({ "unknown": true })).is_err());
    store.wizard_set(&json!({ "step": 2 })).expect("step 2");
    store.wizard_next().expect("next");
    assert_eq!(store.wizard().step, 3);
    store.wizard_next().expect("next clamps");
    assert_eq!(store.wizard().step, 3);
    store.wizard_back().expect("back");
    assert_eq!(store.wizard().step, 2);
    store.wizard_reset().expect("reset");
    assert_eq!(store.wizard().step, 1);
    assert!(store.wizard().path.is_none());
}

#[test]
fn pinning_has_no_cap_and_the_newest_pin_leads() {
    let dir = temp_dir();
    let path = dir.join("state.json");
    {
        let mut store = open_at(path.clone());
        assert_eq!(store.pinned().len(), 4);
        for id in ["d5", "d6", "d7"] {
            store.pin(id, true).expect("pin");
        }
        // 0.9.4.0.1.3: the panel's "lock to the top" is unlimited. The old rule
        // silently unpinned the sixth device when a seventh was added.
        assert_eq!(store.pinned().len(), 7);
        let newest_first: Vec<&str> = {
            let mut pinned = store.pinned();
            pinned.sort_by(|a, b| b.pin_seq.cmp(&a.pin_seq));
            pinned.iter().map(|device| device.id.as_str()).collect()
        };
        assert_eq!(&newest_first[..3], ["d7", "d6", "d5"]);
        // Unpin then pin again: the second pin is the newest ticket, so it goes
        // above everything that was pinned before it.
        store.pin("d6", false).expect("unpin");
        assert_eq!(store.by_id("d6").expect("d6").pin_seq, 0);
        store.pin("d6", true).expect("re-pin");
        let mut pinned = store.pinned();
        pinned.sort_by(|a, b| b.pin_seq.cmp(&a.pin_seq));
        let leader = pinned[0].id.clone();
        assert_eq!(leader, "d6");
    }
    // The ticket order is part of the saved state, not a runtime accident.
    let reopened = reopen(&path);
    let order: Vec<&str> = {
        let mut pinned = reopened.pinned();
        pinned.sort_by(|a, b| b.pin_seq.cmp(&a.pin_seq));
        pinned.iter().map(|device| device.id.as_str()).collect()
    };
    assert_eq!(order[0], "d6");
}

#[test]
fn hide_unpins_and_forget_removes_persistently() {
    let dir = temp_dir();
    let path = dir.join("state.json");
    {
        let mut store = open_at(path.clone());
        store.hide("d1", true).expect("hide");
        assert!(!store.by_id("d1").expect("d1").pinned);
        assert!(store.by_id("d1").expect("d1").hidden);
        store.forget("d6").expect("forget");
        assert!(store.by_id("d6").is_none());
    }
    let store = reopen(&path);
    assert!(store.by_id("d1").expect("d1").hidden);
    assert!(!store.by_id("d1").expect("d1").pinned);
    assert!(store.by_id("d6").is_none());
    assert_eq!(store.devices().len(), 10);
}

#[test]
fn rename_trims_to_32_characters_and_persists() {
    let dir = temp_dir();
    let path = dir.join("state.json");
    let long = "x".repeat(40);
    {
        let mut store = open_at(path.clone());
        store.rename("d1", &long).expect("rename");
        let renamed = store.by_id("d1").expect("d1");
        assert_eq!(renamed.name.zh.chars().count(), 32);
        assert_eq!(renamed.name.en.chars().count(), 32);
        assert!(store.rename("d1", "   ").is_err());
    }
    let store = reopen(&path);
    assert_eq!(store.by_id("d1").expect("d1").name.zh.chars().count(), 32);
}

#[test]
fn prefs_and_language_survive_a_reopen() {
    let dir = temp_dir();
    let path = dir.join("state.json");
    {
        let mut store = open_at(path.clone());
        store.set_pref("threshold", &json!(30)).expect("threshold");
        store.set_lang("en").expect("lang");
    }
    let store = reopen(&path);
    assert_eq!(store.prefs().threshold, 30);
    assert_eq!(store.prefs().lang, "en");
    let snapshot = store.snapshot().expect("snapshot");
    assert_eq!(snapshot.lang, "en");
    assert_eq!(
        snapshot.i18n.get("appName").map(String::as_str),
        Some("Void Of Voltage")
    );
}

#[test]
fn state_file_uses_the_prototype_storage_keys_from_meta() {
    let dir = temp_dir();
    let path = dir.join("state.json");
    {
        let mut store = open_at(path.clone());
        store.pin("d5", true).expect("write");
    }
    let raw = fs::read_to_string(&path).expect("state file");
    let value: Value = serde_json::from_str(&raw).expect("state json");
    for key in [
        "rp.prefs.v3",
        "rp.devices.v3",
        "rp.wizard.v3",
        "rp.log.v3",
        "rp.pet.v1",
    ] {
        assert!(value.get(key).is_some(), "missing {key}");
    }
    assert_eq!(value.get("schemaVersion").and_then(Value::as_u64), Some(1));
}

#[test]
fn log_is_capped_at_200_and_persists() {
    let dir = temp_dir();
    let path = dir.join("state.json");
    {
        let mut store = open_at(path.clone());
        for index in 0..205 {
            store
                .add_log("test", &format!("entry {index}"), &format!("entry {index}"))
                .expect("log");
        }
        assert_eq!(store.log().len(), 200);
        assert_eq!(store.log()[0].zh, "entry 204");
    }
    let store = reopen(&path);
    assert_eq!(store.log().len(), 200);
    assert_eq!(store.log()[0].zh, "entry 204");
}

#[test]
fn notifications_respect_the_cap_and_store_titles_from_i18n() {
    let mut store = open();
    let item = store.notify("low", Some("d4")).expect("notify low");
    assert_eq!(item.dev.as_deref(), Some("d4"));
    assert!(!item.title.is_empty());
    assert!(item.title.contains("15"));
    assert!(!item.muted, "quiet hours default to off");

    for _ in 0..10 {
        store.notify("test", None).expect("notify test");
    }
    assert_eq!(store.notifs().len(), 8);
    let first = &store.notifs()[0];
    assert_eq!(first.kind, "test");
}

#[test]
fn battery_null_round_trips_as_null() {
    let dir = temp_dir();
    let path = dir.join("state.json");
    {
        let mut store = open_at(path.clone());
        assert_eq!(store.set_battery("d6", None).expect("set null"), None);
        assert_eq!(
            store.set_battery("d1", Some(250)).expect("clamp"),
            Some(100)
        );
        assert_eq!(store.by_id("d1").expect("d1").battery, Some(100));
    }
    let store = reopen(&path);
    assert_eq!(store.by_id("d6").expect("d6").battery, None);
    assert_eq!(store.by_id("d1").expect("d1").battery, Some(100));
}

#[test]
fn set_device_rejects_unknown_fields_and_bad_values() {
    let mut store = open();
    assert!(store.set_device("d6", &json!({ "battery": 101 })).is_err());
    assert!(store
        .set_device("d6", &json!({ "trust": "guessed" }))
        .is_err());
    assert!(store.set_device("d6", &json!({ "pinned": true })).is_err());
    store
        .set_device("d6", &json!({ "battery": 44, "trust": "estimated" }))
        .expect("valid preview write");
    assert_eq!(store.by_id("d6").expect("d6").battery, Some(44));
    assert_eq!(store.by_id("d6").expect("d6").trust, "estimated");
}

#[test]
fn corrupt_state_is_quarantined_and_defaults_are_used() {
    let dir = temp_dir();
    let path = dir.join("state.json");
    fs::write(&path, "{ this is not json").expect("write corrupt");
    let store = StateStore::open_with_data(path.clone(), bundle()).expect("recover");
    assert!(store.recovered().is_some());
    // Recovery resets to "nothing read yet"; the eleven sample devices are no
    // longer what a reset restores.
    assert!(
        store.devices().is_empty(),
        "a quarantined file must reset to no devices"
    );
    let backups: Vec<_> = fs::read_dir(&dir)
        .expect("read dir")
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("state.corrupt-")
        })
        .collect();
    assert_eq!(backups.len(), 1);
}

#[test]
fn a_state_file_that_is_not_utf8_is_quarantined_instead_of_blocking_startup() {
    let dir = temp_dir();
    let path = dir.join("state.json");
    // What PowerShell's Set-Content does to a UTF-8 file: every non-ASCII
    // character becomes a byte that cannot be decoded as UTF-8.
    let mut bytes = br#"{"schemaVersion":1,"rp.devices.v3":[{"id":"d1","name":{"zh":""#.to_vec();
    bytes.extend_from_slice(&[0xB4, 0xBB, 0xBD, 0xC7]);
    bytes.extend_from_slice(br#"","en":"x"}}]}"#);
    fs::write(&path, bytes).expect("write non-utf8 state");
    let store = StateStore::open_with_data(path.clone(), bundle()).expect("startup must recover");
    assert!(store
        .recovered()
        .expect("a reason is reported")
        .contains("UTF-8"));
    assert!(
        store.devices().is_empty(),
        "a quarantined file must reset to no devices"
    );
    assert!(path.exists(), "a fresh state file replaces the quarantined one");
    let backups = fs::read_dir(&dir)
        .expect("read dir")
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("state.corrupt-"))
        .count();
    assert_eq!(backups, 1, "the unreadable file is kept for inspection");
}

#[test]
fn snapshot_derives_everything_the_ui_renders() {
    let store = open();
    let snapshot = store.snapshot().expect("snapshot");
    assert_eq!(snapshot.devices.len(), 11);
    assert_eq!(snapshot.i18n.len(), store.data().i18n.key_count());
    assert!(snapshot.i18n.len() >= 267);
    assert_eq!(snapshot.skins.len(), 3);
    assert_eq!(snapshot.pets.len(), 4);
    assert_eq!(snapshot.device_types.len(), 5);
    assert!(snapshot.app.read_only);
    assert!(!snapshot.app.telemetry);
    assert_eq!(snapshot.app.max_taskbar, 6);
    assert_eq!(snapshot.app.name, "Void Of Voltage");
    assert!(!snapshot.in_dnd);
    assert!(!snapshot.diag_text.is_empty());
    // No pass has measured anything in a fresh store, so the curve is empty and
    // the UI shows its 数据不足 state. It must never fall back to a made-up one.
    assert!(snapshot.devices[0].history7.is_empty());
    assert!(snapshot.devices[0].history14.is_empty());

    for view in &snapshot.devices {
        assert!(
            matches!(
                view.state.as_str(),
                "ok" | "low" | "charging" | "full" | "asleep" | "unknown"
            ),
            "unexpected state {}",
            view.state
        );
        assert!(!view.name_text.is_empty());
        assert!(!view.type_label.is_empty());
        // The power triple the next UI batch renders: a state, its i18n key and
        // the resolved sentence. Never empty, never a placeholder.
        assert!(
            matches!(
                view.power.as_str(),
                "charging" | "fullOnPower" | "poweredIdle" | "unplugged" | "offline" | "unknown"
            ),
            "unexpected power state {}",
            view.power
        );
        assert!(view.power_key.starts_with("pw"), "{}", view.power_key);
        assert!(!view.power_label.trim().is_empty(), "{}", view.power_key);
    }
    let d3 = snapshot
        .devices
        .iter()
        .find(|view| view.device.id == "d3")
        .expect("d3");
    assert_eq!(d3.state, "charging");
    assert!(!d3.remain_text.is_empty());
    let d6 = snapshot
        .devices
        .iter()
        .find(|view| view.device.id == "d6")
        .expect("d6");
    assert_eq!(d6.pct, "\u{2014}");
    assert!(d6.remaining.is_none());
    let json = serde_json::to_value(&snapshot).expect("snapshot json");
    let raw_d6 = json["devices"]
        .as_array()
        .expect("array")
        .iter()
        .find(|item| item["id"] == "d6")
        .expect("d6 json");
    assert_eq!(raw_d6["battery"], Value::Null);
    assert_eq!(raw_d6["pct"], "\u{2014}");
    // camelCase on the wire, exactly what RP will read.
    assert_eq!(raw_d6["power"], "unknown");
    assert_eq!(raw_d6["powerKey"], "pwUnknown");
    assert_eq!(raw_d6["powerLabel"], "无法判断");
}

#[test]
fn history_is_empty_until_the_device_was_really_measured() {
    let store = open();
    // The seed rows carry a level but no measurement: nothing may be drawn.
    assert!(store.history("d3", 14).expect("history").is_empty());

    // One real pass (a store-level apply_reading) is still not a curve...
    let mut store = open();
    let mut now = 1_000u64;
    let mut pass = |store: &mut StateStore, level: i32| {
        let update = vov_core::ReadingUpdate::new(
            Some(level),
            "verified",
            "test",
            now,
        )
        .with_transport(vov_core::Transport::Wired);
        store.apply_reading("d3", &update).expect("apply");
        now += 30_000;
    };
    pass(&mut store, 59);
    assert!(store.history("d3", 14).expect("history").is_empty());

    // ...and two are: the level the device reported, not a generated wobble.
    pass(&mut store, 60);
    let series = store.history("d3", 14).expect("history");
    assert_eq!(series.len(), 2);
    assert_eq!(series[0].value, 59);
    assert_eq!(series[1].value, 60);
    // Same store, same answer: the curve is a function of the samples.
    assert_eq!(store.history("d3", 14).expect("again"), series);
}

#[test]
fn refresh_fails_without_faking_readings() {
    let mut store = open();
    let before = store.by_id("d1").expect("d1").battery;
    let result = store.refresh();
    assert!(matches!(result, Err(VovError::ReadUnavailable)));
    assert_eq!(store.by_id("d1").expect("d1").battery, before);
}

#[test]
fn exporting_the_log_writes_a_real_file() {
    let mut store = open();
    store
        .add_log("test", "export check", "export check")
        .expect("log");
    let path = store.export_log().expect("export");
    assert!(path.exists());
    let content = fs::read_to_string(&path).expect("read export");
    assert!(content.contains("export check"));
}

#[test]
fn prefs_defaults_match_the_json_file_field_by_field() {
    let data = bundle();
    let raw = fs::read_to_string(data_dir().join("prefs.default.json")).expect("prefs file");
    let file: Value = serde_json::from_str(&raw).expect("prefs json");
    let expected = file.get("defaults").expect("defaults");
    let actual = serde_json::to_value(&data.prefs_defaults).expect("serialize defaults");
    assert_eq!(&actual, expected);
    let _: &Prefs = &data.prefs_defaults;
}

#[test]
fn widget_state_is_opt_in_and_survives_a_reload() {
    let path = temp_dir().join("state.json");
    let mut store = open_at(path.clone());
    assert!(!store.widget().visible, "the desktop widget is opt-in");
    assert_eq!(store.widget().x, None);

    store.set_widget_visible(true).expect("show");
    store.set_widget_position(1800, 240).expect("place");
    let reopened = reopen(&path);
    assert!(reopened.widget().visible);
    assert_eq!(reopened.widget().x, Some(1800));
    assert_eq!(reopened.widget().y, Some(240));

    let mut reopened = reopened;
    reopened.set_widget_visible(false).expect("hide");
    let hidden = reopen(&path);
    assert!(!hidden.widget().visible);
    assert_eq!(
        hidden.widget().x,
        Some(1800),
        "hiding keeps the last position for the next show"
    );
}

#[test]
fn widget_topmost_defaults_off_and_is_writable() {
    let mut store = open();
    assert!(!store.prefs().widget_topmost, "topmost must default to off");
    store
        .set_pref("widgetTopmost", &json!(true))
        .expect("enable topmost");
    assert!(store.prefs().widget_topmost);
    store
        .set_pref("widgetTopmost", &json!(false))
        .expect("disable topmost");
    assert!(!store.prefs().widget_topmost);
}
