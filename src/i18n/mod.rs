//! User-interface localization.
//!
//! Every user-visible string lives in one of the language files in this
//! directory: `zh_cn.rs` (Simplified Chinese) or `en.rs` (English). The
//! compiler checks that both files provide every field of [`Strings`].

pub mod en;
pub mod zh_cn;

use crate::config::{ProxyProfile, ProxyProtocol};
use serde::{Deserialize, Serialize};
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Language {
    #[default]
    #[serde(rename = "zh_cn", alias = "zh-CN", alias = "zh", alias = "chinese")]
    ZhCn,
    #[serde(rename = "en", alias = "en-US", alias = "en_us", alias = "english")]
    En,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::ZhCn, Self::En];

    pub fn strings(self) -> &'static Strings {
        match self {
            Self::ZhCn => &zh_cn::STRINGS,
            Self::En => &en::STRINGS,
        }
    }

    pub fn toggled(self) -> Self {
        match self {
            Self::ZhCn => Self::En,
            Self::En => Self::ZhCn,
        }
    }

    pub fn native_name(self) -> &'static str {
        self.strings().native_name
    }

    /// First-run default: Simplified Chinese on Chinese-language Windows, and
    /// English everywhere else. Existing configs without a language field keep
    /// the Chinese default via serde.
    pub fn system_default() -> Self {
        let lang_id = unsafe { GetUserDefaultUILanguage() };
        if (lang_id & 0x03ff) == 0x0004 {
            Self::ZhCn
        } else {
            Self::En
        }
    }
}

/// Replace `{name}` placeholders in `template` with the supplied values.
///
/// Language files only contain data, so complex messages are expressed as
/// templates and formatted by this single, language-neutral helper.
pub fn fill(template: &str, args: &[(&str, &str)]) -> String {
    let mut result = template.to_string();
    for (key, value) in args {
        result = result.replace(&format!("{{{key}}}"), value);
    }
    result
}

pub fn protocol_index(protocol: ProxyProtocol) -> usize {
    match protocol {
        ProxyProtocol::HttpHttps => 0,
        ProxyProtocol::Http => 1,
        ProxyProtocol::Https => 2,
        ProxyProtocol::Socks5 => 3,
    }
}

pub fn protocol_label(protocol: ProxyProtocol, lang: Language) -> &'static str {
    lang.strings().protocol_labels[protocol_index(protocol)]
}

pub fn protocol_short(protocol: ProxyProtocol, lang: Language) -> &'static str {
    lang.strings().protocol_short[protocol_index(protocol)]
}

pub fn protocol_description(protocol: ProxyProtocol, lang: Language) -> &'static str {
    lang.strings().protocol_descriptions[protocol_index(protocol)]
}

/// "Profile name · Protocol" used in dropdown options and rule summaries.
pub fn profile_option(profile: &ProxyProfile, lang: Language) -> String {
    fill(
        lang.strings().profile_option,
        &[
            ("name", &profile.name),
            ("protocol", protocol_label(profile.protocol, lang)),
        ],
    )
}

/// OS error text shown inside localized context messages.
pub fn os_error_detail(lang: Language, code: u32) -> String {
    let s = lang.strings();
    match code {
        5 => s.error_access_denied.to_string(),
        2 => s.error_not_found.to_string(),
        _ => std::io::Error::from_raw_os_error(code as i32).to_string(),
    }
}

/// All localized strings. Placeholders in braces (for example `{name}`) are
/// filled with [`fill`]. The two language files are plain data so adding a
/// language means creating one new file and adding one match arm above.
pub struct Strings {
    // ---- Language / general chrome ----------------------------------------
    pub native_name: &'static str,
    pub lang_zh_label: &'static str,
    pub lang_en_label: &'static str,
    pub dialog_title: &'static str,
    pub window_title: &'static str,
    pub header_tagline: &'static str,
    pub header_system_proxy: &'static str,
    pub state_on: &'static str,
    pub state_off: &'static str,
    pub fatal_startup_prefix: &'static str,
    pub cli_help: &'static str,

    // ---- Tabs / footer / buttons ------------------------------------------
    pub tab_profiles: &'static str,
    pub tab_wifi: &'static str,
    pub button_new_profile: &'static str,
    pub button_cancel: &'static str,
    pub button_save_apply: &'static str,
    pub button_set_default: &'static str,
    pub button_is_default: &'static str,
    pub button_duplicate: &'static str,
    pub button_delete: &'static str,
    pub button_use_current_wifi: &'static str,
    pub button_add_rule: &'static str,
    pub button_remove_rule: &'static str,

    // ---- Profile list ------------------------------------------------------
    pub profiles_heading: &'static str,
    pub count_profiles: &'static str,
    pub default_badge: &'static str,
    pub empty_profiles_title: &'static str,
    pub empty_profiles_desc: &'static str,
    pub empty_editor_title: &'static str,
    pub empty_editor_desc: &'static str,

    // ---- Profile editor ----------------------------------------------------
    pub editor_heading: &'static str,
    pub field_name: &'static str,
    pub field_protocol: &'static str,
    pub field_host: &'static str,
    pub field_port: &'static str,
    pub field_bypass: &'static str,
    pub field_bypass_hint: &'static str,
    pub cue_name: &'static str,
    pub cue_host: &'static str,
    pub cue_port: &'static str,
    pub cue_bypass: &'static str,
    pub cue_ssid: &'static str,
    pub preview_label: &'static str,
    pub preview_placeholder: &'static str,
    pub editor_note: &'static str,
    pub protocol_labels: [&'static str; 4],
    pub protocol_short: [&'static str; 4],
    pub protocol_descriptions: [&'static str; 4],
    pub profile_option: &'static str,

    // ---- Wi-Fi page --------------------------------------------------------
    pub auto_switch_title: &'static str,
    pub auto_switch_desc: &'static str,
    pub fallback_label: &'static str,
    pub option_no_profiles: &'static str,
    pub current_wifi_label: &'static str,
    pub no_wifi_short: &'static str,
    pub rules_title: &'static str,
    pub count_rules: &'static str,
    pub rules_desc: &'static str,
    pub ssid_label: &'static str,
    pub rules_profile_column: &'static str,
    pub rules_actions_column: &'static str,
    pub empty_rules_title: &'static str,
    pub empty_rules_desc: &'static str,
    pub rule_missing_profile: &'static str,

    // ---- Footer summary ----------------------------------------------------
    pub footer_summary: &'static str,
    pub footer_summary_no_profiles: &'static str,
    pub source_wifi_rule: &'static str,
    pub source_default: &'static str,
    pub wifi_none: &'static str,

    // ---- Settings notices / dialogs ---------------------------------------
    pub notice_language_changed: &'static str,
    pub error_language_save_failed: &'static str,
    pub notice_default_set: &'static str,
    pub notice_rule_removed: &'static str,
    pub notice_proxy_enabled: &'static str,
    pub notice_proxy_disabled: &'static str,
    pub notice_toggle_failed: &'static str,
    pub new_profile_base: &'static str,
    pub notice_new_profile: &'static str,
    pub duplicate_suffix: &'static str,
    pub duplicate_fallback_name: &'static str,
    pub notice_duplicate: &'static str,
    pub notice_profile_removed: &'static str,
    pub notice_wifi_unavailable: &'static str,
    pub error_add_rule_no_profile: &'static str,
    pub error_selected_profile_missing: &'static str,
    pub notice_rule_added: &'static str,
    pub notice_rule_updated: &'static str,
    pub confirm_discard: &'static str,
    pub error_host_prefix: &'static str,
    pub error_port_range: &'static str,
    pub error_cannot_save: &'static str,
    pub notice_saved_with_warning: &'static str,
    pub notice_saved_active: &'static str,
    pub notice_saved: &'static str,
    pub notice_save_failed: &'static str,
    pub warning_no_profiles_proxy_disabled: &'static str,
    pub current_profile_fallback: &'static str,
    pub error_font_create: &'static str,
    pub error_window_create: &'static str,
    pub error_edit_create: &'static str,
    pub error_gdi_resources: &'static str,

    // ---- Config validation -------------------------------------------------
    pub default_profile_name: &'static str,
    pub host_required: &'static str,
    pub host_too_long: &'static str,
    pub host_scheme: &'static str,
    pub host_whitespace: &'static str,
    pub host_invalid_chars: &'static str,
    pub host_ipv6_invalid: &'static str,
    pub host_has_port: &'static str,
    pub host_format: &'static str,
    pub profile_name_empty: &'static str,
    pub profile_name_too_long: &'static str,
    pub profile_name_control: &'static str,
    pub profile_id_empty: &'static str,
    pub profile_port_range: &'static str,
    pub profile_host_not_normalized: &'static str,
    pub profile_bypass_too_long: &'static str,
    pub profile_bypass_control: &'static str,
    pub validation_profile_prefix: &'static str,
    pub validation_duplicate_id: &'static str,
    pub validation_duplicate_name: &'static str,
    pub validation_proxy_without_profiles: &'static str,
    pub validation_state_without_profiles: &'static str,
    pub validation_select_default: &'static str,
    pub validation_default_missing: &'static str,
    pub validation_rule_ssid_empty: &'static str,
    pub validation_rule_ssid_too_long: &'static str,
    pub validation_ssid_whitespace: &'static str,
    pub validation_ssid_control: &'static str,
    pub validation_rule_profile_missing: &'static str,
    pub validation_rule_duplicate: &'static str,
    pub validation_active_missing: &'static str,
    pub validation_rule_required: &'static str,
    pub validation_rule_too_long: &'static str,
    pub validation_rule_taken: &'static str,

    // ---- Config store ------------------------------------------------------
    pub warning_config_read: &'static str,
    pub warning_config_parse: &'static str,
    pub warning_config_invalid: &'static str,

    // ---- Windows proxy backend --------------------------------------------
    pub proxy_incomplete: &'static str,
    pub proxy_backup_read: &'static str,
    pub proxy_backup_corrupt: &'static str,
    pub proxy_backup_dir: &'static str,
    pub proxy_backup_serialize: &'static str,
    pub proxy_backup_write: &'static str,
    pub proxy_backup_save: &'static str,
    pub proxy_backup_delete: &'static str,
    pub error_access_denied: &'static str,
    pub error_not_found: &'static str,
    pub error_open_registry: &'static str,
    pub error_read_value: &'static str,
    pub error_invalid_dword: &'static str,
    pub error_invalid_string: &'static str,
    pub error_invalid_string_length: &'static str,
    pub error_write_value: &'static str,
    pub error_delete_value: &'static str,
    pub error_settings_changed: &'static str,
    pub error_refresh: &'static str,

    // ---- Wi-Fi diagnostics -------------------------------------------------
    pub wifi_fallback_note: &'static str,

    // ---- Tray, app notifications and startup -------------------------------
    pub tray_tooltip: &'static str,
    pub tray_status_on: &'static str,
    pub tray_status_off: &'static str,
    pub tray_wifi: &'static str,
    pub tray_no_wifi: &'static str,
    pub tray_profile: &'static str,
    pub tray_no_profiles: &'static str,
    pub menu_disable_proxy: &'static str,
    pub menu_enable_proxy: &'static str,
    pub menu_status_on: &'static str,
    pub menu_status_on_no_profile: &'static str,
    pub menu_status_off: &'static str,
    pub menu_wifi_current: &'static str,
    pub menu_wifi_none: &'static str,
    pub menu_auto_switch: &'static str,
    pub menu_settings: &'static str,
    pub menu_exit: &'static str,
    pub menu_copy_powershell_proxy: &'static str,
    pub menu_copy_powershell_proxy_clear: &'static str,
    pub menu_copy_cmd_proxy: &'static str,
    pub menu_copy_cmd_proxy_clear: &'static str,
    pub notice_proxy_env_copied: &'static str,
    pub error_proxy_env_copy: &'static str,
    pub error_no_profiles_tray: &'static str,
    pub error_no_profiles_quick: &'static str,
    pub notice_tray_proxy_on: &'static str,
    pub notice_tray_proxy_off: &'static str,
    pub error_toggle_title: &'static str,
    pub notice_auto_on: &'static str,
    pub notice_auto_off: &'static str,
    pub error_auto_title: &'static str,
    pub confirm_quit: &'static str,
    pub quit_title: &'static str,
    pub startup_reenable_failed: &'static str,
    pub startup_cleanup_failed: &'static str,
    pub error_invalid_config: &'static str,
    pub error_save_config: &'static str,
    pub error_rollback_note: &'static str,
    pub warning_proxy_was_disabled: &'static str,
    pub notice_auto_switched: &'static str,
    pub notice_auto_wifi: &'static str,
    pub notice_auto_no_wifi: &'static str,
    pub error_auto_apply: &'static str,
    pub error_tray_class: &'static str,
    pub error_settings_class: &'static str,
    pub error_instance_handle: &'static str,
    pub error_tray_window: &'static str,
    pub error_tray_icon: &'static str,
    pub error_open_settings: &'static str,
    pub error_single_instance: &'static str,
    pub error_no_profiles_enable: &'static str,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_replaces_named_placeholders() {
        assert_eq!(
            fill(
                "Profile “{name}”: {error} ({name})",
                &[("name", "Office"), ("error", "bad port")]
            ),
            "Profile “Office”: bad port (Office)"
        );
    }

    #[test]
    fn language_has_stable_serde_names_and_aliases() {
        assert_eq!(serde_json::to_string(&Language::ZhCn).unwrap(), "\"zh_cn\"");
        assert_eq!(serde_json::to_string(&Language::En).unwrap(), "\"en\"");
        assert_eq!(
            serde_json::from_str::<Language>("\"zh-CN\"").unwrap(),
            Language::ZhCn
        );
        assert_eq!(
            serde_json::from_str::<Language>("\"en-US\"").unwrap(),
            Language::En
        );
        assert_eq!(Language::ZhCn.toggled(), Language::En);
        assert_eq!(Language::En.toggled(), Language::ZhCn);
    }

    #[test]
    fn both_language_packs_have_translated_core_labels() {
        let zh = Language::ZhCn.strings();
        let en = Language::En.strings();
        for (chinese, english) in [
            (zh.window_title, en.window_title),
            (zh.button_save_apply, en.button_save_apply),
            (zh.rules_title, en.rules_title),
            (zh.empty_rules_desc, en.empty_rules_desc),
            (zh.error_access_denied, en.error_access_denied),
            (zh.validation_duplicate_name, en.validation_duplicate_name),
            (zh.confirm_discard, en.confirm_discard),
        ] {
            assert!(!chinese.is_empty());
            assert!(!english.is_empty());
            assert_ne!(chinese, english);
        }
        // Language names stay in their own language even in the other pack.
        assert_eq!(zh.lang_en_label, "English");
        assert_eq!(en.lang_zh_label, "中文");
    }

    #[test]
    fn protocol_helpers_follow_the_selected_language() {
        assert_eq!(
            protocol_label(ProxyProtocol::Http, Language::ZhCn),
            "仅 HTTP"
        );
        assert_eq!(
            protocol_label(ProxyProtocol::Http, Language::En),
            "HTTP only"
        );
        assert_ne!(
            protocol_description(ProxyProtocol::Socks5, Language::ZhCn),
            protocol_description(ProxyProtocol::Socks5, Language::En)
        );
        let profile = ProxyProfile {
            id: "p-1".into(),
            name: "Office".into(),
            protocol: ProxyProtocol::Http,
            host: "127.0.0.1".into(),
            port: 8080,
            bypass: String::new(),
        };
        assert_eq!(
            profile_option(&profile, Language::En),
            "Office  ·  HTTP only"
        );
        assert_eq!(
            profile_option(&profile, Language::ZhCn),
            "Office  ·  仅 HTTP"
        );
    }

    #[test]
    fn os_error_detail_is_localized() {
        assert!(os_error_detail(Language::ZhCn, 5).contains("访问被拒绝"));
        assert!(os_error_detail(Language::En, 5).contains("Access denied"));
        assert_eq!(
            os_error_detail(Language::En, 2),
            "The registry key or value was not found."
        );
    }
}
