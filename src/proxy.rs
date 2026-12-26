//! Windows manual system proxy integration.
//!
//! Settings live in `HKCU\Software\Microsoft\Windows\CurrentVersion\Internet
//! Settings`. We only manage the manual proxy values (`ProxyEnable`,
//! `ProxyServer`, `ProxyOverride`). Any `AutoConfigURL` (PAC) is deliberately
//! left untouched; that limitation is documented in the README and surfaced in
//! the UI status.
//!
//! Before the first enable, the existing manual values are saved to
//! `proxy-backup.json`. Disabling always sets `ProxyEnable=0`, then restores
//! those prior `ProxyServer`/`ProxyOverride` values so other local proxy tools
//! get their settings back. A previously enabled third-party proxy is never
//! re-enabled behind the user's back.

use crate::config::ProxyProfile;
use crate::i18n::{Language, fill, os_error_detail};
use crate::store::append_log;
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::fs;
use std::path::PathBuf;
use std::ptr;
use std::time::{SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, GetLastError};
use windows_sys::Win32::Networking::WinInet::{
    INTERNET_OPTION_REFRESH, INTERNET_OPTION_SETTINGS_CHANGED, InternetSetOptionW,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_DWORD, REG_EXPAND_SZ, REG_SZ,
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};

const INTERNET_SETTINGS_SUBKEY: &str =
    "Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ManualProxyState {
    pub proxy_enable: bool,
    pub proxy_server: Option<String>,
    pub proxy_override: Option<String>,
    pub auto_config_url: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct ProxyBackup {
    #[serde(default)]
    proxy_server: Option<String>,
    #[serde(default)]
    proxy_override: Option<String>,
    #[serde(default)]
    created_unix: u64,
}

pub struct ProxyController {
    backup_file: PathBuf,
    log_file: PathBuf,
    language: Cell<Language>,
}

impl ProxyController {
    pub fn new(backup_file: PathBuf, log_file: PathBuf) -> Self {
        Self {
            backup_file,
            log_file,
            language: Cell::new(Language::ZhCn),
        }
    }

    pub fn set_language(&self, language: Language) {
        self.language.set(language);
    }

    fn language(&self) -> Language {
        self.language.get()
    }

    /// Apply `profile` as the manual Windows system proxy.
    pub fn enable(&self, profile: &ProxyProfile) -> Result<(), String> {
        let lang = self.language();
        let s = lang.strings();
        if profile.port == 0 || profile.host.trim().is_empty() {
            return Err(s.proxy_incomplete.to_string());
        }

        // Preserve the pre-existing values only once per "enabled session".
        // If a backup already exists, this is a profile switch while enabled;
        // keep the original values so disabling later restores the right ones.
        if !self.backup_file.exists() {
            let state = self.read_manual_state()?;
            let backup = ProxyBackup {
                proxy_server: state.proxy_server,
                proxy_override: state.proxy_override,
                created_unix: now_unix(),
            };
            self.write_backup(&backup)?;
        }

        let server = profile.registry_value();
        let result = (|| -> Result<(), String> {
            let key = RegKey::open_write(lang)?;
            key.set_string("ProxyServer", &server)?;
            if profile.bypass.trim().is_empty() {
                key.delete_value("ProxyOverride")?;
            } else {
                key.set_string("ProxyOverride", &profile.bypass)?;
            }
            key.set_dword("ProxyEnable", 1)?;
            Ok(())
        })();

        if let Err(err) = result {
            // Best effort: do not leave a half-written configuration behind.
            let _ = self.write_disabled_and_restore();
            let _ = self.remove_backup();
            self.log(&format!("enable failed: {err}"));
            return Err(err);
        }
        if let Err(err) = refresh_wininet(lang) {
            let _ = self.write_disabled_and_restore();
            let _ = self.remove_backup();
            self.log(&format!("WinINet refresh failed after enable: {err}"));
            return Err(err);
        }
        Ok(())
    }

    /// Disable the manual system proxy and restore the proxy server/override
    /// values that existed before ProxySwitch took over.
    pub fn disable(&self) -> Result<(), String> {
        let lang = self.language();
        let result = self.write_disabled_and_restore();
        match result {
            Ok(()) => {
                let _ = self.remove_backup();
                if let Err(err) = refresh_wininet(lang) {
                    self.log(&format!("WinINet refresh failed after disable: {err}"));
                    return Err(err);
                }
                Ok(())
            }
            Err(err) => {
                self.log(&format!("disable failed: {err}"));
                Err(err)
            }
        }
    }

    /// Read the current manual proxy values. A missing value is represented as
    /// `None`. Used for diagnostics, tests and the "external override" hint.
    pub fn read_manual_state(&self) -> Result<ManualProxyState, String> {
        let key = RegKey::open_read(self.language())?;
        Ok(ManualProxyState {
            proxy_enable: key.get_dword("ProxyEnable")?.unwrap_or(0) != 0,
            proxy_server: key.get_string("ProxyServer")?,
            proxy_override: key.get_string("ProxyOverride")?,
            auto_config_url: key.get_string("AutoConfigURL")?,
        })
    }

    /// True when there is an unfinished enable session, i.e. a backup file.
    pub fn had_backup(&self) -> bool {
        self.backup_file.exists()
    }

    fn write_disabled_and_restore(&self) -> Result<(), String> {
        let backup = self.read_backup()?;
        let key = RegKey::open_write(self.language())?;
        // Turn the manual proxy off first: even if restoring the old values
        // fails, the user's explicit "off" action must leave the proxy off.
        key.set_dword("ProxyEnable", 0)?;
        if let Some(backup) = backup {
            match backup.proxy_server {
                Some(value) => key.set_string("ProxyServer", &value)?,
                None => key.delete_value("ProxyServer")?,
            }
            match backup.proxy_override {
                Some(value) => key.set_string("ProxyOverride", &value)?,
                None => key.delete_value("ProxyOverride")?,
            }
        }
        Ok(())
    }

    fn read_backup(&self) -> Result<Option<ProxyBackup>, String> {
        let lang = self.language();
        let s = lang.strings();
        let raw = match fs::read_to_string(&self.backup_file) {
            Ok(raw) => raw,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) => {
                let path = self.backup_file.display().to_string();
                let error = err.to_string();
                return Err(fill(
                    s.proxy_backup_read,
                    &[("path", &path), ("error", &error)],
                ));
            }
        };
        match serde_json::from_str::<ProxyBackup>(&raw) {
            Ok(backup) => Ok(Some(backup)),
            Err(err) => {
                let path = self.backup_file.display().to_string();
                let error = err.to_string();
                Err(fill(
                    s.proxy_backup_corrupt,
                    &[("path", &path), ("error", &error)],
                ))
            }
        }
    }

    fn write_backup(&self, backup: &ProxyBackup) -> Result<(), String> {
        let s = self.language().strings();
        if let Some(parent) = self.backup_file.parent() {
            fs::create_dir_all(parent).map_err(|err| {
                let path = parent.display().to_string();
                let error = err.to_string();
                fill(s.proxy_backup_dir, &[("path", &path), ("error", &error)])
            })?;
        }
        let bytes = serde_json::to_vec_pretty(backup).map_err(|err| {
            let error = err.to_string();
            fill(s.proxy_backup_serialize, &[("error", &error)])
        })?;
        let temp = self.backup_file.with_extension("json.tmp");
        fs::write(&temp, bytes).map_err(|err| {
            let error = err.to_string();
            fill(s.proxy_backup_write, &[("error", &error)])
        })?;
        fs::rename(&temp, &self.backup_file).map_err(|err| {
            let error = err.to_string();
            fill(s.proxy_backup_save, &[("error", &error)])
        })?;
        Ok(())
    }

    fn remove_backup(&self) -> Result<(), String> {
        let s = self.language().strings();
        match fs::remove_file(&self.backup_file) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => {
                let error = err.to_string();
                Err(fill(s.proxy_backup_delete, &[("error", &error)]))
            }
        }
    }

    fn log(&self, message: &str) {
        append_log(&self.log_file, message);
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

struct RegKey {
    key: HKEY,
    language: Language,
}

impl RegKey {
    fn open_read(language: Language) -> Result<Self, String> {
        Self::open(KEY_READ, language)
    }

    fn open_write(language: Language) -> Result<Self, String> {
        Self::open(KEY_READ | KEY_SET_VALUE, language)
    }

    fn open(access: u32, language: Language) -> Result<Self, String> {
        let subkey = wide(INTERNET_SETTINGS_SUBKEY);
        let mut key: HKEY = ptr::null_mut();
        let err = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, access, &mut key) };
        if err != ERROR_SUCCESS {
            let detail = os_error_detail(language, err);
            return Err(fill(
                language.strings().error_open_registry,
                &[("error", &detail)],
            ));
        }
        Ok(Self { key, language })
    }

    fn query_raw(&self, name: &str) -> Result<Option<(u32, Vec<u8>)>, String> {
        let s = self.language.strings();
        let name_w = wide(name);
        let mut value_type = 0u32;
        let mut size = 0u32;
        let err = unsafe {
            RegQueryValueExW(
                self.key,
                name_w.as_ptr(),
                ptr::null(),
                &mut value_type,
                ptr::null_mut(),
                &mut size,
            )
        };
        if err == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        if err != ERROR_SUCCESS {
            let detail = os_error_detail(self.language, err);
            return Err(fill(
                s.error_read_value,
                &[("name", name), ("error", &detail)],
            ));
        }
        let mut data = vec![0u8; size as usize];
        let err = unsafe {
            RegQueryValueExW(
                self.key,
                name_w.as_ptr(),
                ptr::null(),
                &mut value_type,
                data.as_mut_ptr(),
                &mut size,
            )
        };
        if err == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        if err != ERROR_SUCCESS {
            let detail = os_error_detail(self.language, err);
            return Err(fill(
                s.error_read_value,
                &[("name", name), ("error", &detail)],
            ));
        }
        data.truncate(size as usize);
        Ok(Some((value_type, data)))
    }

    fn get_dword(&self, name: &str) -> Result<Option<u32>, String> {
        let s = self.language.strings();
        let Some((value_type, data)) = self.query_raw(name)? else {
            return Ok(None);
        };
        if value_type != REG_DWORD || data.len() < 4 {
            return Err(fill(s.error_invalid_dword, &[("name", name)]));
        }
        Ok(Some(u32::from_le_bytes([
            data[0], data[1], data[2], data[3],
        ])))
    }

    fn get_string(&self, name: &str) -> Result<Option<String>, String> {
        let s = self.language.strings();
        let Some((value_type, data)) = self.query_raw(name)? else {
            return Ok(None);
        };
        if value_type != REG_SZ && value_type != REG_EXPAND_SZ {
            return Err(fill(s.error_invalid_string, &[("name", name)]));
        }
        if data.len() % 2 != 0 {
            return Err(fill(s.error_invalid_string_length, &[("name", name)]));
        }
        let mut units: Vec<u16> = data
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        if let Some(pos) = units.iter().position(|&unit| unit == 0) {
            units.truncate(pos);
        }
        Ok(Some(String::from_utf16_lossy(&units)))
    }

    fn set_dword(&self, name: &str, value: u32) -> Result<(), String> {
        let s = self.language.strings();
        let name_w = wide(name);
        let bytes = value.to_le_bytes();
        let err = unsafe {
            RegSetValueExW(
                self.key,
                name_w.as_ptr(),
                0,
                REG_DWORD,
                bytes.as_ptr(),
                bytes.len() as u32,
            )
        };
        if err != ERROR_SUCCESS {
            let detail = os_error_detail(self.language, err);
            return Err(fill(
                s.error_write_value,
                &[("name", name), ("error", &detail)],
            ));
        }
        Ok(())
    }

    fn set_string(&self, name: &str, value: &str) -> Result<(), String> {
        let s = self.language.strings();
        let name_w = wide(name);
        let value_w = wide(value);
        let err = unsafe {
            RegSetValueExW(
                self.key,
                name_w.as_ptr(),
                0,
                REG_SZ,
                value_w.as_ptr() as *const u8,
                (value_w.len() * 2) as u32,
            )
        };
        if err != ERROR_SUCCESS {
            let detail = os_error_detail(self.language, err);
            return Err(fill(
                s.error_write_value,
                &[("name", name), ("error", &detail)],
            ));
        }
        Ok(())
    }

    fn delete_value(&self, name: &str) -> Result<(), String> {
        let s = self.language.strings();
        let name_w = wide(name);
        let err = unsafe { RegDeleteValueW(self.key, name_w.as_ptr()) };
        if err == ERROR_SUCCESS || err == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        let detail = os_error_detail(self.language, err);
        Err(fill(
            s.error_delete_value,
            &[("name", name), ("error", &detail)],
        ))
    }
}

impl Drop for RegKey {
    fn drop(&mut self) {
        unsafe {
            RegCloseKey(self.key);
        }
    }
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn refresh_wininet(language: Language) -> Result<(), String> {
    let s = language.strings();
    unsafe {
        let settings_changed = InternetSetOptionW(
            ptr::null(),
            INTERNET_OPTION_SETTINGS_CHANGED,
            ptr::null(),
            0,
        );
        let changed_err = GetLastError();
        let refreshed = InternetSetOptionW(ptr::null(), INTERNET_OPTION_REFRESH, ptr::null(), 0);
        let refresh_err = GetLastError();
        if settings_changed == 0 {
            let detail = os_error_detail(language, changed_err.max(1));
            return Err(fill(s.error_settings_changed, &[("error", &detail)]));
        }
        if refreshed == 0 {
            let detail = os_error_detail(language, refresh_err.max(1));
            return Err(fill(s.error_refresh, &[("error", &detail)]));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{DEFAULT_BYPASS, ProxyProtocol};
    use std::path::Path;

    fn sample_profile() -> ProxyProfile {
        ProxyProfile {
            id: "p-test".into(),
            name: "测试".into(),
            protocol: ProxyProtocol::HttpHttps,
            host: "127.0.0.1".into(),
            port: 7890,
            bypass: DEFAULT_BYPASS.into(),
        }
    }

    fn scratch_controller(name: &str) -> (ProxyController, PathBuf) {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("test-tmp")
            .join(format!("proxy-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        (
            ProxyController::new(dir.join("proxy-backup.json"), dir.join("proxyswitch.log")),
            dir,
        )
    }

    #[test]
    fn backup_file_round_trip() {
        let (controller, dir) = scratch_controller("backup");
        let backup = ProxyBackup {
            proxy_server: Some("127.0.0.1:7890".into()),
            proxy_override: None,
            created_unix: 42,
        };
        controller.write_backup(&backup).unwrap();
        assert!(controller.had_backup());
        let read = controller.read_backup().unwrap().unwrap();
        assert_eq!(read.proxy_server.as_deref(), Some("127.0.0.1:7890"));
        assert!(read.proxy_override.is_none());
        assert_eq!(read.created_unix, 42);
        controller.remove_backup().unwrap();
        assert!(!controller.had_backup());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn corrupt_backup_is_reported() {
        let (controller, dir) = scratch_controller("corrupt");
        fs::write(&controller.backup_file, "not-json").unwrap();
        assert!(controller.read_backup().is_err());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn incomplete_profile_error_follows_controller_language() {
        let (controller, dir) = scratch_controller("language");
        controller.set_language(Language::En);
        let mut profile = sample_profile();
        profile.port = 0;
        let err = controller.enable(&profile).unwrap_err();
        assert!(err.contains("incomplete"));
        controller.set_language(Language::ZhCn);
        let err = controller.enable(&profile).unwrap_err();
        assert!(err.contains("不完整"));
        let _ = fs::remove_dir_all(dir);
    }

    /// Explicit-only smoke test: it changes the signed-in user's real manual
    /// proxy for a few milliseconds. It refuses to run if a proxy is already
    /// enabled so it never fights with other proxy software.
    #[test]
    #[ignore = "touches the real HKCU Internet Settings; run explicitly with --ignored"]
    fn real_registry_enable_switch_disable_smoke() {
        let (controller, dir) = scratch_controller("registry-smoke");
        let before = controller.read_manual_state().unwrap();
        assert!(
            !before.proxy_enable,
            "refusing to run smoke test while another system proxy is enabled"
        );
        println!("before={before:?}");

        // Guard restores ProxyEnable=0 and the original server/override on drop.
        struct Guard {
            server: Option<String>,
            override_: Option<String>,
        }
        impl Drop for Guard {
            fn drop(&mut self) {
                if let Ok(key) = RegKey::open_write(Language::ZhCn) {
                    let _ = key.set_dword("ProxyEnable", 0);
                    let _ = match &self.server {
                        Some(v) => key.set_string("ProxyServer", v),
                        None => key.delete_value("ProxyServer"),
                    };
                    let _ = match &self.override_ {
                        Some(v) => key.set_string("ProxyOverride", v),
                        None => key.delete_value("ProxyOverride"),
                    };
                }
            }
        }
        let _guard = Guard {
            server: before.proxy_server.clone(),
            override_: before.proxy_override.clone(),
        };

        let profile = sample_profile();
        controller.enable(&profile).unwrap();
        let active = controller.read_manual_state().unwrap();
        assert!(active.proxy_enable);
        assert_eq!(
            active.proxy_server.as_deref(),
            Some("http=127.0.0.1:7890;https=127.0.0.1:7890")
        );
        assert_eq!(active.proxy_override.as_deref(), Some(DEFAULT_BYPASS));
        assert!(controller.had_backup());
        // Snapshot must hold the original values, not the applied ones.
        let backup = controller.read_backup().unwrap().unwrap();
        assert_eq!(backup.proxy_server, before.proxy_server);
        assert_eq!(backup.proxy_override, before.proxy_override);

        // Switching while enabled keeps the original backup.
        let mut second = profile.clone();
        second.protocol = ProxyProtocol::Socks5;
        second.port = 10808;
        controller.enable(&second).unwrap();
        let switched = controller.read_manual_state().unwrap();
        assert_eq!(
            switched.proxy_server.as_deref(),
            Some("socks=127.0.0.1:10808")
        );
        let backup = controller.read_backup().unwrap().unwrap();
        assert_eq!(backup.proxy_server, before.proxy_server);

        controller.disable().unwrap();
        let after = controller.read_manual_state().unwrap();
        assert!(!after.proxy_enable);
        assert_eq!(after.proxy_server, before.proxy_server);
        assert_eq!(after.proxy_override, before.proxy_override);
        assert_eq!(after.auto_config_url, before.auto_config_url);
        assert!(!controller.had_backup());
        println!("after={after:?}");
        let _ = fs::remove_dir_all(dir);
    }
}
