//! Pure configuration model: profiles, Wi-Fi rules and their validation.
//!
//! This module deliberately contains no Windows API calls so that the matching
//! and validation rules can be unit-tested on any host.

use crate::i18n::{Language, fill};
use serde::{Deserialize, Serialize};
use std::net::Ipv6Addr;
use std::str::FromStr;

pub const CONFIG_VERSION: u32 = 1;
pub const DEFAULT_BYPASS: &str = "localhost;127.*;10.*;172.16.*;192.168.*;<local>";
pub const MAX_SSID_BYTES: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyProtocol {
    /// One HTTP proxy endpoint used for both HTTP and HTTPS requests (most common).
    HttpHttps,
    Http,
    Https,
    Socks5,
}

impl ProxyProtocol {
    pub const ALL: [Self; 4] = [Self::HttpHttps, Self::Http, Self::Https, Self::Socks5];

    /// Value written to `ProxyServer` under Internet Settings.
    pub fn registry_value(self, host: &str, port: u16) -> String {
        let host = if host.contains(':') && !host.starts_with('[') {
            format!("[{host}]")
        } else {
            host.to_string()
        };
        let endpoint = format!("{host}:{port}");
        match self {
            Self::HttpHttps => format!("http={endpoint};https={endpoint}"),
            Self::Http => format!("http={endpoint}"),
            Self::Https => format!("https={endpoint}"),
            Self::Socks5 => format!("socks={endpoint}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProxyProfile {
    pub id: String,
    pub name: String,
    pub protocol: ProxyProtocol,
    pub host: String,
    pub port: u16,
    #[serde(default = "default_bypass")]
    pub bypass: String,
}

fn default_bypass() -> String {
    DEFAULT_BYPASS.to_string()
}

impl ProxyProfile {
    pub fn endpoint(&self) -> String {
        if self.host.contains(':') && !self.host.starts_with('[') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }

    pub fn registry_value(&self) -> String {
        self.protocol.registry_value(&self.host, self.port)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WifiRule {
    /// SSID as reported by Windows. Matching is exact and case-sensitive, as
    /// Wi-Fi SSIDs are case-sensitive byte strings.
    pub ssid: String,
    pub profile_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedProfile<'a> {
    pub profile: &'a ProxyProfile,
    /// `Some(ssid)` when a Wi-Fi rule matched, `None` when the default was used.
    pub matched_ssid: Option<&'a str>,
}

impl ResolvedProfile<'_> {
    pub fn is_wifi_rule(&self) -> bool {
        self.matched_ssid.is_some()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default = "default_version")]
    pub version: u32,
    /// Language used by the settings window, tray menu and all notifications.
    /// Older config files without this field remain in Simplified Chinese.
    #[serde(default)]
    pub language: Language,
    #[serde(default)]
    pub profiles: Vec<ProxyProfile>,
    #[serde(default)]
    pub wifi_rules: Vec<WifiRule>,
    #[serde(default)]
    pub fallback_profile_id: Option<String>,
    #[serde(default = "default_auto_switch")]
    pub auto_switch: bool,
    /// The user's desired master state. When true, a profile is always resolved
    /// (a non-empty profile list always has a fallback), so the manual proxy is
    /// enabled in the registry.
    #[serde(default)]
    pub proxy_enabled: bool,
    /// Profile most recently written to Windows. Informational; recomputed when
    /// the proxy is enabled or the active network changes.
    #[serde(default)]
    pub active_profile_id: Option<String>,
}

fn default_version() -> u32 {
    CONFIG_VERSION
}

fn default_auto_switch() -> bool {
    true
}

impl Default for AppConfig {
    fn default() -> Self {
        let id = "p-local".to_string();
        let zh = Language::ZhCn.strings();
        Self {
            version: CONFIG_VERSION,
            language: Language::ZhCn,
            profiles: vec![ProxyProfile {
                id: id.clone(),
                name: zh.default_profile_name.to_string(),
                protocol: ProxyProtocol::HttpHttps,
                host: "127.0.0.1".to_string(),
                port: 7890,
                bypass: DEFAULT_BYPASS.to_string(),
            }],
            wifi_rules: Vec::new(),
            fallback_profile_id: Some(id),
            auto_switch: true,
            proxy_enabled: false,
            active_profile_id: None,
        }
    }
}

impl AppConfig {
    /// Starter configuration for a fresh or reset config in `language`.
    pub fn default_for_language(language: Language) -> Self {
        let mut config = Self::default();
        config.language = language;
        if let Some(profile) = config.profiles.first_mut() {
            if profile.id == "p-local" {
                profile.name = language.strings().default_profile_name.to_string();
            }
        }
        config
    }

    pub fn profile_by_id(&self, id: &str) -> Option<&ProxyProfile> {
        self.profiles.iter().find(|p| p.id == id)
    }

    pub fn profile_index(&self, id: &str) -> Option<usize> {
        self.profiles.iter().position(|p| p.id == id)
    }

    pub fn fallback_profile(&self) -> Option<&ProxyProfile> {
        self.fallback_profile_id
            .as_deref()
            .and_then(|id| self.profile_by_id(id))
            .or_else(|| self.profiles.first())
    }

    /// Resolve the profile that should be in effect for the given current SSID.
    ///
    /// * Auto-switch on and the SSID has a rule -> that rule's profile.
    /// * Otherwise -> the default profile.
    /// * No profiles -> `None`.
    pub fn resolve(&self, wifi_ssid: Option<&str>) -> Option<ResolvedProfile<'_>> {
        if self.auto_switch {
            if let Some(ssid) = wifi_ssid {
                if let Some(rule) = self.wifi_rules.iter().find(|rule| rule.ssid == ssid) {
                    if let Some(profile) = self.profile_by_id(&rule.profile_id) {
                        return Some(ResolvedProfile {
                            profile,
                            matched_ssid: Some(rule.ssid.as_str()),
                        });
                    }
                }
            }
        }
        self.fallback_profile().map(|profile| ResolvedProfile {
            profile,
            matched_ssid: None,
        })
    }

    pub fn rule_for_ssid(&self, ssid: &str) -> Option<&WifiRule> {
        self.wifi_rules.iter().find(|rule| rule.ssid == ssid)
    }

    /// Keep structural invariants after the user deletes profiles or rules.
    ///
    /// Rules that point at missing profiles are removed. If any profiles remain
    /// the fallback is guaranteed to point at one of them; if none remain all
    /// proxy state is cleared.
    pub fn repair(&mut self) {
        let lang = self.language;
        for profile in &mut self.profiles {
            if let Ok(host) = normalize_host(&profile.host, lang) {
                profile.host = host;
            }
        }
        let valid_ids: Vec<String> = self.profiles.iter().map(|p| p.id.clone()).collect();
        self.wifi_rules
            .retain(|rule| valid_ids.iter().any(|id| id == &rule.profile_id));
        let fallback_ok = self
            .fallback_profile_id
            .as_ref()
            .is_some_and(|id| valid_ids.iter().any(|valid| valid == id));
        if !fallback_ok {
            self.fallback_profile_id = self.profiles.first().map(|p| p.id.clone());
        }
        if self.profiles.is_empty() {
            self.wifi_rules.clear();
            self.fallback_profile_id = None;
            self.auto_switch = false;
            self.proxy_enabled = false;
            self.active_profile_id = None;
        } else if !self.proxy_enabled {
            self.active_profile_id = None;
        } else if !self
            .active_profile_id
            .as_ref()
            .is_some_and(|id| valid_ids.iter().any(|valid| valid == id))
        {
            self.active_profile_id = self.fallback_profile_id.clone();
        }
    }

    /// Return the next stable profile id (`p-1`, `p-2`, ...).
    pub fn next_profile_id(&self) -> String {
        let mut highest = 0u32;
        for profile in &self.profiles {
            if let Some(number) = profile
                .id
                .strip_prefix("p-")
                .and_then(|n| n.parse::<u32>().ok())
            {
                highest = highest.max(number);
            }
        }
        format!("p-{}", highest.saturating_add(1))
    }

    /// Return a unique display name based on `base`.
    pub fn unique_profile_name(&self, base: &str) -> String {
        if !self
            .profiles
            .iter()
            .any(|p| p.name.eq_ignore_ascii_case(base))
        {
            return base.to_string();
        }
        for n in 2..10_000 {
            let candidate = format!("{base} {n}");
            if !self
                .profiles
                .iter()
                .any(|p| p.name.eq_ignore_ascii_case(&candidate))
            {
                return candidate;
            }
        }
        format!("{base} {}", self.profiles.len() + 1)
    }
}

/// Normalize and validate a user-entered proxy host.
///
/// Accepts hostnames, IPv4 and IPv6 literals. IPv6 can be written with or
/// without brackets; brackets are added when the value is stored. A scheme,
/// path, credentials, whitespace or a port suffix is rejected.
pub fn normalize_host(input: &str, lang: Language) -> Result<String, String> {
    let s = lang.strings();
    let host = input.trim();
    if host.is_empty() {
        return Err(s.host_required.to_string());
    }
    if host.len() > 253 {
        return Err(s.host_too_long.to_string());
    }
    if host.contains("://") {
        return Err(s.host_scheme.to_string());
    }
    if host.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(s.host_whitespace.to_string());
    }
    if host.chars().any(|c| {
        matches!(
            c,
            '/' | '\\' | '@' | ';' | '=' | '?' | '#' | ',' | '"' | '\''
        )
    }) {
        return Err(s.host_invalid_chars.to_string());
    }

    if let Some(inner) = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        if Ipv6Addr::from_str(inner).is_err() {
            return Err(s.host_ipv6_invalid.to_string());
        }
        return Ok(format!("[{}]", inner.to_ascii_lowercase()));
    }
    if host.contains(':') {
        // Unbracketed IPv6 is accepted and normalized with brackets. A
        // host:port pair is rejected because the port belongs in its own field.
        if Ipv6Addr::from_str(host).is_ok() {
            return Ok(format!("[{}]", host.to_ascii_lowercase()));
        }
        return Err(s.host_has_port.to_string());
    }
    if host.starts_with('.') || host.ends_with('.') || host.contains("..") || host.starts_with('-')
    {
        return Err(s.host_format.to_string());
    }
    let valid = host.chars().all(|c| {
        c.is_alphanumeric() || matches!(c, '-' | '.' | '_') || (!c.is_ascii() && !c.is_control())
    });
    if !valid {
        return Err(s.host_invalid_chars.to_string());
    }
    Ok(host.to_string())
}

pub fn validate_profile_shape(profile: &ProxyProfile, lang: Language) -> Result<(), String> {
    let s = lang.strings();
    let name = profile.name.trim();
    if name.is_empty() {
        return Err(s.profile_name_empty.to_string());
    }
    if name.chars().count() > 40 {
        return Err(s.profile_name_too_long.to_string());
    }
    if name.chars().any(|c| c.is_control()) {
        return Err(s.profile_name_control.to_string());
    }
    if profile.id.trim().is_empty() {
        return Err(s.profile_id_empty.to_string());
    }
    if profile.port == 0 {
        return Err(s.profile_port_range.to_string());
    }
    let normalized = normalize_host(&profile.host, lang)?;
    if normalized != profile.host {
        return Err(fill(
            s.profile_host_not_normalized,
            &[("host", &normalized)],
        ));
    }
    if profile.bypass.chars().count() > 1024 {
        return Err(s.profile_bypass_too_long.to_string());
    }
    if profile.bypass.chars().any(|c| c.is_control()) {
        return Err(s.profile_bypass_control.to_string());
    }
    Ok(())
}

/// Validate a complete configuration. Error strings use `config.language`.
pub fn validate_config(config: &AppConfig) -> Result<(), String> {
    let lang = config.language;
    let s = lang.strings();
    for (index, profile) in config.profiles.iter().enumerate() {
        validate_profile_shape(profile, lang).map_err(|err| {
            fill(
                s.validation_profile_prefix,
                &[("name", &profile.name), ("error", &err)],
            )
        })?;
        if config.profiles[..index].iter().any(|p| p.id == profile.id) {
            return Err(fill(s.validation_duplicate_id, &[("id", &profile.id)]));
        }
        if config.profiles[..index]
            .iter()
            .any(|p| p.name.trim().eq_ignore_ascii_case(profile.name.trim()))
        {
            return Err(fill(
                s.validation_duplicate_name,
                &[("name", profile.name.trim())],
            ));
        }
    }

    if config.profiles.is_empty() {
        if config.proxy_enabled {
            return Err(s.validation_proxy_without_profiles.to_string());
        }
        if config.fallback_profile_id.is_some() || !config.wifi_rules.is_empty() {
            return Err(s.validation_state_without_profiles.to_string());
        }
    } else {
        let fallback = config
            .fallback_profile_id
            .as_deref()
            .ok_or_else(|| s.validation_select_default.to_string())?;
        if config.profile_by_id(fallback).is_none() {
            return Err(s.validation_default_missing.to_string());
        }
    }

    for (index, rule) in config.wifi_rules.iter().enumerate() {
        if rule.ssid.is_empty() {
            return Err(s.validation_rule_ssid_empty.to_string());
        }
        if rule.ssid.len() > MAX_SSID_BYTES {
            return Err(fill(
                s.validation_rule_ssid_too_long,
                &[("ssid", &rule.ssid)],
            ));
        }
        if rule.ssid.trim() != rule.ssid {
            return Err(s.validation_ssid_whitespace.to_string());
        }
        if rule.ssid.chars().any(|c| c.is_control()) {
            return Err(s.validation_ssid_control.to_string());
        }
        if config.profile_by_id(&rule.profile_id).is_none() {
            return Err(fill(
                s.validation_rule_profile_missing,
                &[("ssid", &rule.ssid)],
            ));
        }
        if config.wifi_rules[..index]
            .iter()
            .any(|other| other.ssid == rule.ssid)
        {
            return Err(fill(s.validation_rule_duplicate, &[("ssid", &rule.ssid)]));
        }
    }

    if let Some(active) = &config.active_profile_id {
        if config.profile_by_id(active).is_none() {
            return Err(s.validation_active_missing.to_string());
        }
    }
    Ok(())
}

/// Validate a user-entered SSID for a Wi-Fi rule.
pub fn validate_rule_ssid(
    ssid: &str,
    config: &AppConfig,
    replacing: bool,
) -> Result<String, String> {
    let s = config.language.strings();
    let ssid = ssid.trim();
    if ssid.is_empty() {
        return Err(s.validation_rule_required.to_string());
    }
    if ssid.len() > MAX_SSID_BYTES {
        return Err(s.validation_rule_too_long.to_string());
    }
    if ssid.chars().any(|c| c.is_control()) {
        return Err(s.validation_ssid_control.to_string());
    }
    if !replacing && config.rule_for_ssid(ssid).is_some() {
        return Err(s.validation_rule_taken.to_string());
    }
    Ok(ssid.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(id: &str, name: &str) -> ProxyProfile {
        ProxyProfile {
            id: id.to_string(),
            name: name.to_string(),
            protocol: ProxyProtocol::HttpHttps,
            host: "127.0.0.1".to_string(),
            port: 7890,
            bypass: DEFAULT_BYPASS.to_string(),
        }
    }

    #[test]
    fn default_config_is_valid_and_off() {
        let config = AppConfig::default();
        assert!(validate_config(&config).is_ok());
        assert!(!config.proxy_enabled);
        assert_eq!(config.fallback_profile_id.as_deref(), Some("p-local"));
        assert_eq!(config.resolve(None).unwrap().profile.id, "p-local");
    }

    #[test]
    fn default_for_language_localizes_the_starter_profile() {
        let zh = AppConfig::default_for_language(Language::ZhCn);
        let en = AppConfig::default_for_language(Language::En);
        assert_eq!(zh.language, Language::ZhCn);
        assert_eq!(zh.profiles[0].name, "本地代理");
        assert_eq!(en.language, Language::En);
        assert_eq!(en.profiles[0].name, "Local proxy");
        assert!(validate_config(&zh).is_ok());
        assert!(validate_config(&en).is_ok());
    }

    #[test]
    fn registry_values_are_protocol_specific() {
        assert_eq!(
            ProxyProtocol::HttpHttps.registry_value("127.0.0.1", 7890),
            "http=127.0.0.1:7890;https=127.0.0.1:7890"
        );
        assert_eq!(
            ProxyProtocol::Http.registry_value("proxy.lan", 8080),
            "http=proxy.lan:8080"
        );
        assert_eq!(
            ProxyProtocol::Https.registry_value("proxy.lan", 443),
            "https=proxy.lan:443"
        );
        assert_eq!(
            ProxyProtocol::Socks5.registry_value("127.0.0.1", 1080),
            "socks=127.0.0.1:1080"
        );
    }

    #[test]
    fn ipv6_hosts_are_bracketed_in_endpoints() {
        assert_eq!(
            ProxyProtocol::HttpHttps.registry_value("[::1]", 7890),
            "http=[::1]:7890;https=[::1]:7890"
        );
        let mut p = profile("p-1", "v6");
        p.host = "[::1]".to_string();
        assert_eq!(p.endpoint(), "[::1]:7890");
    }

    #[test]
    fn wildcard_rule_wins_only_in_auto_mode() {
        let mut config = AppConfig::default();
        config.profiles.push(profile("p-2", "办公室"));
        config.profiles[1].host = "10.0.0.8".to_string();
        config.wifi_rules.push(WifiRule {
            ssid: "Office-5G".to_string(),
            profile_id: "p-2".to_string(),
        });

        let office = config.resolve(Some("Office-5G")).unwrap();
        assert_eq!(office.profile.id, "p-2");
        assert_eq!(office.matched_ssid, Some("Office-5G"));
        assert!(office.is_wifi_rule());

        // Rules are exact and case-sensitive, like SSIDs themselves.
        let lower = config.resolve(Some("office-5g")).unwrap();
        assert_eq!(lower.profile.id, "p-local");
        assert!(lower.matched_ssid.is_none());

        // Disconnected or Ethernet -> default.
        assert_eq!(config.resolve(None).unwrap().profile.id, "p-local");

        config.auto_switch = false;
        assert_eq!(
            config.resolve(Some("Office-5G")).unwrap().profile.id,
            "p-local"
        );
    }

    #[test]
    fn resolve_handles_missing_rule_target() {
        let mut config = AppConfig::default();
        config.wifi_rules.push(WifiRule {
            ssid: "Broken".to_string(),
            profile_id: "missing".to_string(),
        });
        let resolved = config.resolve(Some("Broken")).unwrap();
        assert_eq!(resolved.profile.id, "p-local");
        assert!(resolved.matched_ssid.is_none());
        assert!(validate_config(&config).is_err());
    }

    #[test]
    fn resolve_without_profiles_is_none() {
        let mut config = AppConfig::default();
        config.profiles.clear();
        config.repair();
        assert!(config.resolve(Some("Office-5G")).is_none());
        assert!(validate_config(&config).is_ok());
    }

    #[test]
    fn repair_drops_dangling_rules_and_restores_fallback() {
        let mut config = AppConfig::default();
        config.profiles.push(profile("p-2", "备用"));
        config.fallback_profile_id = Some("p-2".to_string());
        config.wifi_rules = vec![
            WifiRule {
                ssid: "A".to_string(),
                profile_id: "p-2".to_string(),
            },
            WifiRule {
                ssid: "B".to_string(),
                profile_id: "p-local".to_string(),
            },
        ];
        config.profiles.retain(|p| p.id != "p-2");
        config.repair();
        assert_eq!(config.fallback_profile_id.as_deref(), Some("p-local"));
        assert_eq!(config.wifi_rules.len(), 1);
        assert_eq!(config.wifi_rules[0].ssid, "B");
        assert!(validate_config(&config).is_ok());
    }

    #[test]
    fn repair_clears_everything_when_no_profiles_remain() {
        let mut config = AppConfig::default();
        config.proxy_enabled = true;
        config.active_profile_id = Some("p-local".to_string());
        config.wifi_rules.push(WifiRule {
            ssid: "Office".to_string(),
            profile_id: "p-local".to_string(),
        });
        config.profiles.clear();
        config.repair();
        assert!(!config.proxy_enabled);
        assert!(!config.auto_switch);
        assert!(config.wifi_rules.is_empty());
        assert!(config.active_profile_id.is_none());
        assert_eq!(config.language, Language::ZhCn);
        assert!(validate_config(&config).is_ok());
    }

    #[test]
    fn validation_messages_use_the_config_language() {
        let mut config = AppConfig::default();
        config.language = Language::En;
        config.profiles.push(profile("p-2", "本地代理"));
        let err = validate_config(&config).unwrap_err();
        assert!(err.contains("Profile names must be unique"));

        config.language = Language::ZhCn;
        let err = validate_config(&config).unwrap_err();
        assert!(err.contains("配置名称不能重复"));
    }

    #[test]
    fn new_config_language_round_trips_through_json() {
        let mut config = AppConfig::default();
        config.language = Language::En;
        let json = serde_json::to_string(&config).unwrap();
        assert!(json.contains("\"language\":\"en\""));
        let back: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back.language, Language::En);
        assert_eq!(back, config);
    }

    #[test]
    fn repair_normalizes_ipv6_hosts_for_older_configs() {
        let mut config = AppConfig::default();
        config.profiles[0].host = "::1".to_string();
        config.profiles[0].port = 8080;
        assert!(validate_config(&config).is_err());
        config.repair();
        assert_eq!(config.profiles[0].host, "[::1]");
        assert!(validate_config(&config).is_ok());
        assert_eq!(
            config.profiles[0].registry_value(),
            "http=[::1]:8080;https=[::1]:8080"
        );
    }

    #[test]
    fn next_profile_id_uses_highest_numeric_suffix() {
        let mut config = AppConfig::default();
        config.profiles.push(profile("p-7", "A"));
        config.profiles.push(profile("custom", "B"));
        assert_eq!(config.next_profile_id(), "p-8");
    }

    #[test]
    fn unique_names_are_case_insensitive() {
        let config = AppConfig::default();
        assert_eq!(config.unique_profile_name("本地代理"), "本地代理 2");
        assert_eq!(config.unique_profile_name("办公室"), "办公室");
        assert_eq!(config.unique_profile_name("本地代理 2"), "本地代理 2");
    }

    #[test]
    fn host_normalization_accepts_hosts_and_ip_literals() {
        let lang = Language::En;
        assert_eq!(normalize_host(" 127.0.0.1 ", lang).unwrap(), "127.0.0.1");
        assert_eq!(
            normalize_host("proxy.example.com", lang).unwrap(),
            "proxy.example.com"
        );
        assert_eq!(normalize_host("::1", lang).unwrap(), "[::1]");
        assert_eq!(
            normalize_host("[2001:DB8::1]", lang).unwrap(),
            "[2001:db8::1]"
        );
        assert_eq!(normalize_host("代理.例子", lang).unwrap(), "代理.例子");
    }

    #[test]
    fn host_normalization_rejects_bad_input() {
        for bad in [
            "",
            "   ",
            "http://127.0.0.1",
            "127.0.0.1:7890",
            "a b",
            "user@host",
            "proxy/path",
            "[not-ipv6]",
            "host;https=evil",
            "..",
        ] {
            assert!(
                normalize_host(bad, Language::En).is_err(),
                "expected rejection for {bad:?}"
            );
        }
    }

    #[test]
    fn validation_rejects_duplicate_names_and_missing_fallback() {
        let mut config = AppConfig::default();
        config.profiles.push(profile("p-2", "本地代理"));
        assert!(
            validate_config(&config)
                .unwrap_err()
                .contains("名称不能重复")
        );

        let mut config = AppConfig::default();
        config.fallback_profile_id = Some("missing".to_string());
        assert!(validate_config(&config).is_err());

        let mut config = AppConfig::default();
        config.fallback_profile_id = None;
        assert!(validate_config(&config).is_err());
    }

    #[test]
    fn validation_rejects_bad_ports_rules_and_untrimmed_names() {
        let mut config = AppConfig::default();
        config.profiles[0].port = 0;
        assert!(validate_config(&config).unwrap_err().contains("端口"));

        let mut config = AppConfig::default();
        config.wifi_rules.push(WifiRule {
            ssid: "x".repeat(33),
            profile_id: "p-local".to_string(),
        });
        assert!(validate_config(&config).unwrap_err().contains("32 字节"));

        let mut config = AppConfig::default();
        config.wifi_rules.push(WifiRule {
            ssid: " Office".to_string(),
            profile_id: "p-local".to_string(),
        });
        assert!(validate_config(&config).is_err());

        let mut config = AppConfig::default();
        config.profiles[0].name = "    ".to_string();
        assert!(validate_config(&config).is_err());
    }

    #[test]
    fn validation_rejects_duplicate_rules() {
        let mut config = AppConfig::default();
        config.wifi_rules = vec![
            WifiRule {
                ssid: "Office".to_string(),
                profile_id: "p-local".to_string(),
            },
            WifiRule {
                ssid: "Office".to_string(),
                profile_id: "p-local".to_string(),
            },
        ];
        assert!(validate_config(&config).unwrap_err().contains("重复"));
    }

    #[test]
    fn rule_ssid_validation_trims_and_limits_bytes() {
        let config = AppConfig::default();
        assert_eq!(
            validate_rule_ssid(" Office ", &config, false).unwrap(),
            "Office"
        );
        assert!(validate_rule_ssid("", &config, false).is_err());
        assert!(
            validate_rule_ssid(
                "咖啡店-超长名称-咖啡店-超长名称-咖啡店-超长名称！",
                &config,
                false
            )
            .is_err()
        );
        // 32 one-byte characters are allowed.
        assert!(validate_rule_ssid(&"a".repeat(32), &config, false).is_ok());
    }

    #[test]
    fn serde_round_trip_keeps_all_fields() {
        let mut config = AppConfig::default();
        config.profiles.push(profile("p-2", "办公室"));
        config.wifi_rules.push(WifiRule {
            ssid: "Office-5G".to_string(),
            profile_id: "p-2".to_string(),
        });
        config.auto_switch = false;
        let json = serde_json::to_string(&config).unwrap();
        let back: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back, config);
    }

    #[test]
    fn serde_defaults_missing_optional_fields() {
        let minimal = r#"{
            "version": 1,
            "profiles": [],
            "wifi_rules": [],
            "fallback_profile_id": null
        }"#;
        let config: AppConfig = serde_json::from_str(minimal).unwrap();
        assert!(config.auto_switch);
        assert!(!config.proxy_enabled);
        assert!(config.active_profile_id.is_none());
        assert!(validate_config(&config).is_ok());
    }
}
