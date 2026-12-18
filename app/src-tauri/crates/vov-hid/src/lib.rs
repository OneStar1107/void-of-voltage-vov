//! VOV M6 transport layer.
//!
//! `hid` talks to HID collections, `bt` reads the battery Windows publishes for
//! paired Bluetooth devices, and `scan` folds both into the candidate list the
//! wizard and the refresh path consume. Protocol byte layouts live in
//! `vov-core::protocols`, not here.

pub mod adapter;
pub mod brand_io;
pub mod ajazz_io;
pub mod apple_ble;
pub mod atk_hechi_io;
pub mod atk_hfd_io;
pub mod atk_holtek_io;
pub mod atk_mouseinfo_io;
pub mod atk_nearlink_io;
pub mod atk_x1_ultimate_io;
pub mod atk_n9_io;
pub mod asus_rog_io;
pub mod asus_rog_audio_io;
pub mod asus_rog_mouse_io;
pub mod atk_v2_io;
pub mod aula_by_io;
pub mod aula_hfd_io;
pub mod bt;
pub mod compx_io;
pub mod xiaomi_io;
pub mod yjx_io;
pub mod corsair_bragi_io;
pub mod corsair_headset_io;
pub mod corsair_legacy_nxp_io;
pub mod corsair_void_elite_io;
pub mod crociris_x7_io;
pub mod dareu_jm_io;
pub mod eightbitdo_io;
pub mod evision_io;
pub mod evo_io;
pub mod flydigi_v1_io;
pub mod gamesir_io;
pub mod hecate_audio_io;
pub mod hyperx_io;
pub mod hyperx_alpha_wireless_io;
pub mod hyperx_cloud3s_io;
pub mod hyperx_flight2_io;
pub mod hyperx_flight_io;
pub mod hyperx_haste_io;
pub mod kzzi_kb_io;
pub mod mchose_audio_io;
pub mod mchose_a7_io;
pub mod mchose_glw_io;
pub mod mchose_glw_ext_io;
pub mod mchose_qhw_io;
pub mod misiom_io;
pub mod pmo_keyboard_io;
pub mod race_io;
pub mod rapoo_active_io;
pub mod rapoo_io;
pub mod razer_io;
pub mod razer_audio_io;
pub mod sinowealth_io;
pub mod skn_io;
pub mod sony_inzone_io;
pub mod sony_gamepad_io;
pub mod vgn_kc2_io;
pub mod vgn_dragonfly3_io;
pub mod steelseries_io;
/// 蓝牙链路的充电状态（华硕私有 GATT 服务 `FFF0` / `FFF2`）。
pub mod bt_gatt;
pub mod hid;
pub mod hidpp_io;
pub mod jieli_io;
pub mod logitech_centurion_io;
pub mod sampler;
pub mod scan;
pub mod strength;
pub mod xinput;
