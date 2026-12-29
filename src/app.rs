//! Application orchestration: tray icon, message loop, Wi-Fi reconciliation
//! and the bridge between the configuration model and the native UI.

use crate::config::{AppConfig, CONFIG_VERSION, ProxyProtocol, validate_config};
use crate::i18n::{Language, fill, os_error_detail};
use crate::proxy::ProxyController;
use crate::store::{Paths, append_log, load_config, save_config};
use crate::ui::{SETTINGS_CLASS, SettingsUi};
use crate::wifi::{WifiInfo, WifiMonitor};
use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr;
use std::rc::Rc;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, GlobalFree, HINSTANCE, HWND, LPARAM, LRESULT,
    POINT, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{InvalidateRect, UpdateWindow};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{GHND, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, AppendMenuW, CS_HREDRAW, CS_VREDRAW, CreatePopupMenu,
    CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu, DispatchMessageW, FindWindowW,
    GWLP_USERDATA, GetCursorPos, GetMessageW, GetSystemMetrics, GetWindowLongPtrW,
    GetWindowThreadProcessId, HICON, IsIconic, IsWindowVisible, KillTimer, LoadCursorW, LoadIconW,
    LoadImageW, MSG, MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, SetForegroundWindow, SetMenuDefaultItem, SetTimer, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, TrackPopupMenuEx, TranslateMessage, WNDCLASSEXW, WS_OVERLAPPED,
};

const TRAY_CLASS: &str = "ProxySwitch.TrayHostWindow";
const TRAY_TITLE: &str = "ProxySwitch Tray Host";
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

const WM_APP: u32 = 0x8000;
const WM_TRAYICON: u32 = WM_APP + 1;
pub const WM_APP_SHOW_SETTINGS: u32 = WM_APP + 2;
const WM_TIMER: u32 = 0x0113;
const WM_CLOSE: u32 = 0x0010;
const WM_NULL: u32 = 0x0000;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_CONTEXTMENU: u32 = 0x007B;
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_QUERYENDSESSION: u32 = 0x0011;
const WM_ENDSESSION: u32 = 0x0016;

const TIMER_WIFI: usize = 1;
const WIFI_POLL_MS: u32 = 3000;
const TRAY_ICON_ID: u32 = 1;
const IDM_TOGGLE: usize = 1001;
const IDM_AUTO: usize = 1002;
const IDM_SETTINGS: usize = 1003;
const IDM_EXIT: usize = 1004;
const IDM_COPY_POWERSHELL_PROXY: usize = 1005;
const IDM_COPY_POWERSHELL_PROXY_CLEAR: usize = 1006;
const IDM_COPY_CMD_PROXY: usize = 1007;
const IDM_COPY_CMD_PROXY_CLEAR: usize = 1008;
const IDM_STATUS: usize = 1010;
const IDM_WIFI: usize = 1011;

const TPM_LEFTALIGN: u32 = 0;
const TPM_TOPALIGN: u32 = 0;
const TPM_RETURNCMD: u32 = 0x0100;
const TPM_RIGHTBUTTON: u32 = 0x0002;
const MF_STRING: u32 = 0;
const MF_CHECKED: u32 = 0x0008;
const MF_DISABLED: u32 = 0x0002;
const MF_GRAYED: u32 = 0x0001;
const MF_SEPARATOR: u32 = 0x0800;

const MB_OK: u32 = 0;
const MB_YESNO: u32 = 0x0004;
const MB_ICONERROR: u32 = 0x0010;
const MB_ICONINFORMATION: u32 = 0x0040;
const MB_ICONQUESTION: u32 = 0x0020;
const MB_DEFBUTTON2: u32 = 0x0100;
const MB_SETFOREGROUND: u32 = 0x0001_0000;
const IDYES: i32 = 6;

const NIIF_INFO: u32 = 0x0001;
const NIIF_ERROR: u32 = 0x0003;
const IMAGE_ICON: u32 = 1;
const LR_DEFAULTCOLOR: u32 = 0;
const SM_CXSMICON: i32 = 49;
const SM_CYSMICON: i32 = 50;
const SW_SHOWNORMAL: i32 = 1;
const SW_RESTORE: i32 = 9;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_SHOWWINDOW: u32 = 0x0040;
const HWND_TOPMOST: HWND = -1isize as HWND;
const HWND_NOTOPMOST: HWND = -2isize as HWND;
const ERROR_CLASS_ALREADY_EXISTS: u32 = 1410;
const IDC_ARROW: usize = 32512;
const IDI_APPLICATION: usize = 32512;

#[derive(Clone, Debug, Default)]
pub struct CommitReport {
    pub warning: Option<String>,
}

pub struct App {
    pub(crate) config: AppConfig,
    paths: Paths,
    proxy: ProxyController,
    wifi_monitor: WifiMonitor,
    wifi: WifiInfo,
    hinstance: HINSTANCE,
    cell_ptr: isize,
    pub(crate) settings: Option<SettingsUi>,
    tray_hwnd: HWND,
    tray_icon: HICON,
    tray_icon_owned: bool,
    tray_added: bool,
    tray_add_failure_logged: bool,
    taskbar_created_msg: u32,
    timer_running: bool,
    first_run: bool,
    startup_warning: Option<String>,
    exit_requested: bool,
    shutting_down: bool,
}

fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn copy_fixed(dest: &mut [u16], text: &str) {
    let mut units = text.encode_utf16();
    let mut index = 0;
    while index + 1 < dest.len() {
        match units.next() {
            Some(unit) => {
                dest[index] = unit;
                index += 1;
            }
            None => break,
        }
    }
    dest[index] = 0;
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut result: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    result.push('…');
    result
}

fn escape_menu(text: &str) -> String {
    text.replace('&', "&&")
}

fn proxy_env_values(profile: &crate::config::ProxyProfile) -> (String, String, String, String) {
    let endpoint = profile.endpoint();
    let no_proxy = profile
        .bypass
        .split(';')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(",");
    match profile.protocol {
        ProxyProtocol::Socks5 => (
            format!("socks5://{endpoint}"),
            format!("socks5://{endpoint}"),
            format!("socks5://{endpoint}"),
            no_proxy,
        ),
        ProxyProtocol::Https => (
            format!("http://{endpoint}"),
            format!("https://{endpoint}"),
            format!("http://{endpoint}"),
            no_proxy,
        ),
        ProxyProtocol::Http | ProxyProtocol::HttpHttps => (
            format!("http://{endpoint}"),
            format!("http://{endpoint}"),
            format!("http://{endpoint}"),
            no_proxy,
        ),
    }
}

fn powershell_proxy_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

fn powershell_proxy_commands(profile: &crate::config::ProxyProfile) -> String {
    let (http_proxy, https_proxy, all_proxy, no_proxy) = proxy_env_values(profile);
    format!(
        "$env:HTTP_PROXY = {}; $env:HTTPS_PROXY = {}; $env:ALL_PROXY = {}; $env:NO_PROXY = {}",
        powershell_proxy_quote(&http_proxy),
        powershell_proxy_quote(&https_proxy),
        powershell_proxy_quote(&all_proxy),
        powershell_proxy_quote(&no_proxy),
    )
}

fn powershell_proxy_clear_commands() -> String {
    [
        "Remove-Item Env:HTTP_PROXY -ErrorAction SilentlyContinue",
        "Remove-Item Env:HTTPS_PROXY -ErrorAction SilentlyContinue",
        "Remove-Item Env:ALL_PROXY -ErrorAction SilentlyContinue",
        "Remove-Item Env:NO_PROXY -ErrorAction SilentlyContinue",
    ]
    .join("; ")
}

fn cmd_proxy_commands(profile: &crate::config::ProxyProfile) -> String {
    let (http_proxy, https_proxy, all_proxy, no_proxy) = proxy_env_values(profile);
    [
        format!("set \"HTTP_PROXY={http_proxy}\""),
        format!("set \"HTTPS_PROXY={https_proxy}\""),
        format!("set \"ALL_PROXY={all_proxy}\""),
        format!("set \"NO_PROXY={no_proxy}\""),
    ]
    .join(" && ")
}

fn cmd_proxy_clear_commands() -> String {
    [
        "set \"HTTP_PROXY=\"",
        "set \"HTTPS_PROXY=\"",
        "set \"ALL_PROXY=\"",
        "set \"NO_PROXY=\"",
    ]
    .join(" && ")
}

fn copy_text_to_clipboard(hwnd: HWND, text: &str) -> bool {
    let mut wide = text.encode_utf16().collect::<Vec<_>>();
    wide.push(0);
    let bytes = wide.len().checked_mul(size_of::<u16>());
    let Some(bytes) = bytes else {
        return false;
    };
    unsafe {
        let handle = GlobalAlloc(GHND, bytes);
        if handle.is_null() {
            return false;
        }
        let locked = GlobalLock(handle);
        if locked.is_null() {
            GlobalFree(handle);
            return false;
        }
        ptr::copy_nonoverlapping(wide.as_ptr(), locked.cast::<u16>(), wide.len());
        GlobalUnlock(handle);
        if OpenClipboard(hwnd) == 0 {
            GlobalFree(handle);
            return false;
        }
        let result = if EmptyClipboard() == 0 {
            false
        } else {
            SetClipboardData(CF_UNICODETEXT as u32, handle).is_null() == false
        };
        CloseClipboard();
        if !result {
            GlobalFree(handle);
        }
        result
    }
}

fn tooltip_text(config: &AppConfig, wifi: &WifiInfo) -> String {
    let s = config.language.strings();
    let status = if config.proxy_enabled {
        s.tray_status_on
    } else {
        s.tray_status_off
    };
    let wifi_text = match wifi.ssid.as_deref() {
        Some(ssid) => fill(s.tray_wifi, &[("ssid", ssid)]),
        None => s.tray_no_wifi.to_string(),
    };
    let effective = config.resolve(wifi.ssid.as_deref());
    let profile_text = match effective {
        Some(resolved) => {
            let source = if resolved.is_wifi_rule() {
                s.source_wifi_rule
            } else {
                s.source_default
            };
            fill(
                s.tray_profile,
                &[
                    ("name", &resolved.profile.name),
                    ("endpoint", &resolved.profile.endpoint()),
                    ("source", source),
                ],
            )
        }
        None => s.tray_no_profiles.to_string(),
    };
    let mut text = fill(
        s.tray_tooltip,
        &[
            ("status", status),
            ("wifi", &wifi_text),
            ("profile", &profile_text),
        ],
    );
    // szTip holds at most 127 UTF-16 units plus a terminator.
    while text.encode_utf16().count() > 127 {
        let mut chars: Vec<char> = text.chars().collect();
        chars.pop();
        text = chars.into_iter().collect();
    }
    text
}

impl App {
    pub fn new(paths: Paths) -> Self {
        let loaded = load_config(&paths.config_file);
        let first_run = loaded.first_run;
        // Fresh installs follow the Windows display language, including the
        // name of the built-in starter profile.
        let config = if first_run {
            AppConfig::default_for_language(Language::system_default())
        } else {
            loaded.config
        };
        let startup_warning = loaded.warning.as_ref().map(|warning| {
            let lang = warning.preferred_language(config.language);
            warning.message(lang)
        });
        let mut wifi_monitor = WifiMonitor::new();
        let wifi = wifi_monitor.poll(true).clone();
        let proxy = ProxyController::new(paths.proxy_backup_file.clone(), paths.log_file.clone());
        proxy.set_language(config.language);
        let mut app = Self {
            config,
            paths,
            proxy,
            wifi_monitor,
            wifi,
            hinstance: ptr::null_mut(),
            cell_ptr: 0,
            settings: None,
            tray_hwnd: ptr::null_mut(),
            tray_icon: ptr::null_mut(),
            tray_icon_owned: false,
            tray_added: false,
            tray_add_failure_logged: false,
            taskbar_created_msg: 0,
            timer_running: false,
            first_run,
            startup_warning,
            exit_requested: false,
            shutting_down: false,
        };
        app.startup_recover();
        app
    }

    pub fn current_ssid(&self) -> Option<&str> {
        self.wifi.ssid.as_deref()
    }

    /// Save an interface-language preference immediately. This never touches
    /// the proxy settings or commits unsaved edits in the settings window.
    pub fn set_language(&mut self, language: Language) -> Result<(), String> {
        if self.config.language == language {
            return Ok(());
        }
        self.config.language = language;
        self.proxy.set_language(language);
        let save_result = save_config(&self.paths.config_file, &self.config);
        self.update_tray();
        if let Err(err) = save_result {
            let error = err.to_string();
            return Err(fill(
                language.strings().error_save_config,
                &[("error", &error), ("rollback", "")],
            ));
        }
        Ok(())
    }

    fn log(&self, message: &str) {
        append_log(&self.paths.log_file, message);
    }

    /// Re-apply state after an unclean shutdown. When ProxySwitch's config says
    /// the proxy should be enabled, verify/reapply it for the current network.
    /// When it says disabled but a backup remains, make sure the registry is
    /// left disabled and restored.
    fn startup_recover(&mut self) {
        let s = self.config.language.strings();
        if self.config.proxy_enabled {
            let resolved = self
                .config
                .resolve(self.wifi.ssid.as_deref())
                .map(|r| r.profile.clone());
            match resolved {
                Some(resolved) => match self.proxy.enable(&resolved) {
                    Ok(()) => {
                        self.config.active_profile_id = Some(resolved.id.clone());
                        if let Err(err) = save_config(&self.paths.config_file, &self.config) {
                            self.log(&format!("startup: could not save config: {err}"));
                        }
                    }
                    Err(err) => {
                        self.log(&format!("startup: re-enabling proxy failed: {err}"));
                        self.startup_warning =
                            Some(fill(s.startup_reenable_failed, &[("error", &err)]));
                        self.config.proxy_enabled = false;
                        self.config.active_profile_id = None;
                        let _ = self.proxy.disable();
                        let _ = save_config(&self.paths.config_file, &self.config);
                    }
                },
                None => {
                    self.config.repair();
                    let _ = save_config(&self.paths.config_file, &self.config);
                }
            }
        } else if self.proxy.had_backup() {
            match self.proxy.disable() {
                Ok(()) => {
                    self.config.active_profile_id = None;
                    let _ = save_config(&self.paths.config_file, &self.config);
                }
                Err(err) => {
                    self.log(&format!(
                        "startup: cleanup of previous proxy session failed: {err}"
                    ));
                    self.startup_warning = Some(fill(s.startup_cleanup_failed, &[("error", &err)]));
                }
            }
        }
    }

    /// A shared implementation used by UI saving, tray toggles and Wi-Fi
    /// reconciliation. Registry state is applied before the config is persisted;
    /// on a persistence error the previous registry state is restored.
    pub fn apply_new_config(&mut self, mut new: AppConfig) -> Result<CommitReport, String> {
        let lang = new.language;
        let s = lang.strings();
        self.proxy.set_language(lang);
        new.version = CONFIG_VERSION;
        new.repair();
        if new.profiles.is_empty() {
            new.proxy_enabled = false;
            new.active_profile_id = None;
        }
        let new_resolved = if new.proxy_enabled {
            new.resolve(self.wifi.ssid.as_deref())
                .map(|r| r.profile.clone())
        } else {
            None
        };
        if new.proxy_enabled && new_resolved.is_none() {
            new.proxy_enabled = false;
            new.repair();
        }
        new.active_profile_id = new_resolved.as_ref().map(|profile| profile.id.clone());
        validate_config(&new).map_err(|err| fill(s.error_invalid_config, &[("error", &err)]))?;

        let old = self.config.clone();
        let old_resolved = if old.proxy_enabled {
            old.resolve(self.wifi.ssid.as_deref())
                .map(|r| r.profile.clone())
        } else {
            None
        };
        let old_enabled = old.proxy_enabled && old_resolved.is_some();

        let apply_result = match &new_resolved {
            Some(resolved) => self.proxy.enable(resolved),
            None => {
                if old_enabled || self.proxy.had_backup() {
                    self.proxy.disable()
                } else {
                    Ok(())
                }
            }
        };
        if let Err(err) = apply_result {
            // Switch back to the previous working configuration where possible.
            if old_enabled {
                if let Some(resolved) = &old_resolved {
                    let _ = self.proxy.enable(resolved);
                }
            }
            self.log(&format!("apply_new_config: registry apply failed: {err}"));
            return Err(err);
        }

        if let Err(err) = save_config(&self.paths.config_file, &new) {
            let rollback_result = if let Some(resolved) = &old_resolved {
                self.proxy.enable(resolved)
            } else if old_enabled || self.proxy.had_backup() {
                self.proxy.disable()
            } else {
                Ok(())
            };
            let rollback_note = rollback_result
                .err()
                .map(|e| fill(s.error_rollback_note, &[("error", &e)]))
                .unwrap_or_default();
            self.log(&format!("apply_new_config: save config failed: {err}"));
            let error = err.to_string();
            return Err(fill(
                s.error_save_config,
                &[("error", &error), ("rollback", &rollback_note)],
            ));
        }

        let warning = if old_enabled && !new.proxy_enabled {
            Some(s.warning_proxy_was_disabled.to_string())
        } else {
            None
        };
        self.config = new;
        self.update_tray();
        Ok(CommitReport { warning })
    }

    pub fn set_proxy_enabled(&mut self, enabled: bool) -> Result<(), String> {
        if enabled && self.config.profiles.is_empty() {
            return Err(self
                .config
                .language
                .strings()
                .error_no_profiles_enable
                .to_string());
        }
        let mut new = self.config.clone();
        new.proxy_enabled = enabled;
        if !enabled {
            new.active_profile_id = None;
        }
        self.apply_new_config(new).map(|_| ())
    }

    pub fn set_auto_switch(&mut self, enabled: bool) -> Result<(), String> {
        let mut new = self.config.clone();
        new.auto_switch = enabled;
        if enabled && new.fallback_profile_id.is_none() && !new.profiles.is_empty() {
            new.fallback_profile_id = new.profiles.first().map(|p| p.id.clone());
        }
        self.apply_new_config(new).map(|_| ())
    }

    fn sync_settings_after_external_change(&mut self, was_clean: Option<bool>) {
        let Some(mut ui) = self.settings.take() else {
            return;
        };
        match was_clean {
            Some(true) => {
                ui.reset_from_config(&self.config, self.wifi.ssid.clone(), None);
            }
            Some(false) => {
                ui.sync_runtime_fields(&self.config);
            }
            None => {}
        }
        self.settings = Some(ui);
    }

    /// Poll the current Wi-Fi name and apply auto-switch rules if needed.
    /// Returns the current SSID (if connected).
    pub fn force_refresh_wifi(&mut self, force_fallback: bool) -> Option<String> {
        let s = self.config.language.strings();
        let old_ssid = self.wifi.ssid.clone();
        let info = self.wifi_monitor.poll(force_fallback).clone();
        let new_ssid = info.ssid.clone();
        let source_changed = info.source != self.wifi.source;
        if old_ssid == new_ssid && !source_changed {
            return new_ssid;
        }
        if source_changed {
            if let Some(code) = info.wlan_error {
                let error = code.to_string();
                self.log(&fill(s.wifi_fallback_note, &[("error", &error)]));
            }
        }
        self.wifi = info;
        if old_ssid != new_ssid {
            self.log(&format!("wifi changed: {old_ssid:?} -> {new_ssid:?}"));
            if self.config.proxy_enabled && self.config.auto_switch {
                let target = self
                    .config
                    .resolve(new_ssid.as_deref())
                    .map(|r| r.profile.id.clone());
                if target != self.config.active_profile_id {
                    let was_clean = self.settings.as_ref().map(|ui| !ui.is_dirty_public());
                    let desired = self.config.clone();
                    match self.apply_new_config(desired) {
                        Ok(_) => {
                            let profile_name = self
                                .config
                                .active_profile_id
                                .as_deref()
                                .and_then(|id| self.config.profile_by_id(id))
                                .map(|p| p.name.clone())
                                .unwrap_or_else(|| s.source_default.to_string());
                            let where_text = match new_ssid.as_deref() {
                                Some(ssid) => fill(s.notice_auto_wifi, &[("ssid", ssid)]),
                                None => s.notice_auto_no_wifi.to_string(),
                            };
                            self.tray_notify(
                                s.dialog_title,
                                &fill(
                                    s.notice_auto_switched,
                                    &[("name", &profile_name), ("wifi", &where_text)],
                                ),
                                false,
                            );
                            self.sync_settings_after_external_change(was_clean);
                        }
                        Err(err) => {
                            self.log(&format!("auto-switch apply failed: {err}"));
                            self.tray_notify(
                                s.dialog_title,
                                &fill(s.error_auto_apply, &[("error", &err)]),
                                true,
                            );
                        }
                    }
                }
            }
        }
        self.update_tray();
        if let Some(mut ui) = self.settings.take() {
            ui.set_current_wifi_from_app(self.wifi.ssid.clone());
            self.settings = Some(ui);
        }
        self.wifi.ssid.clone()
    }

    fn register_window_classes(&self) -> Result<(), String> {
        let lang = self.config.language;
        let s = lang.strings();
        let cursor = unsafe { LoadCursorW(ptr::null_mut(), IDC_ARROW as *const u16) };
        let class_icon = unsafe { LoadIconW(self.hinstance, 1 as *const u16) };
        let fallback_icon = if class_icon.is_null() {
            unsafe { LoadIconW(ptr::null_mut(), IDI_APPLICATION as *const u16) }
        } else {
            class_icon
        };

        let tray_class = to_wide(TRAY_CLASS);
        let mut tray_wc: WNDCLASSEXW = unsafe { zeroed() };
        tray_wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
        tray_wc.style = 0;
        tray_wc.lpfnWndProc = Some(tray_wndproc);
        tray_wc.hInstance = self.hinstance;
        tray_wc.hIcon = fallback_icon;
        tray_wc.hIconSm = fallback_icon;
        tray_wc.hCursor = cursor;
        tray_wc.lpszClassName = tray_class.as_ptr();
        let atom = unsafe { RegisterClassExW(&tray_wc) };
        if atom == 0 {
            let err = unsafe { GetLastError() };
            if err != ERROR_CLASS_ALREADY_EXISTS {
                let detail = os_error_detail(lang, err);
                return Err(fill(s.error_tray_class, &[("error", &detail)]));
            }
        }

        let settings_class = to_wide(SETTINGS_CLASS);
        let mut settings_wc: WNDCLASSEXW = unsafe { zeroed() };
        settings_wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
        settings_wc.style = CS_HREDRAW | CS_VREDRAW;
        settings_wc.lpfnWndProc = Some(settings_wndproc);
        settings_wc.hInstance = self.hinstance;
        settings_wc.hIcon = fallback_icon;
        settings_wc.hIconSm = fallback_icon;
        settings_wc.hCursor = cursor;
        settings_wc.lpszClassName = settings_class.as_ptr();
        let atom = unsafe { RegisterClassExW(&settings_wc) };
        if atom == 0 {
            let err = unsafe { GetLastError() };
            if err != ERROR_CLASS_ALREADY_EXISTS {
                let detail = os_error_detail(lang, err);
                return Err(fill(s.error_settings_class, &[("error", &detail)]));
            }
        }
        Ok(())
    }

    fn base_nid(&self) -> NOTIFYICONDATAW {
        let mut nid = NOTIFYICONDATAW::default();
        nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = self.tray_hwnd;
        nid.uID = TRAY_ICON_ID;
        nid.uCallbackMessage = WM_TRAYICON;
        nid.hIcon = self.tray_icon;
        nid
    }

    fn update_tray(&mut self) {
        if self.tray_hwnd.is_null() {
            return;
        }
        let text = tooltip_text(&self.config, &self.wifi);
        let mut nid = self.base_nid();
        copy_fixed(&mut nid.szTip, &text);

        if self.tray_added {
            nid.uFlags = NIF_TIP | NIF_ICON;
            let ok = unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
            if ok == 0 {
                // Explorer may have restarted; re-add on the next attempt.
                let err = unsafe { GetLastError() };
                self.log(&format!("tray modify failed: {err}"));
                self.tray_added = false;
            }
        } else {
            nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            let ok = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) };
            if ok != 0 {
                self.tray_added = true;
                self.tray_add_failure_logged = false;
            } else if !self.tray_add_failure_logged {
                let err = unsafe { GetLastError() };
                self.log(&format!("tray add failed: {err}"));
                self.tray_add_failure_logged = true;
            }
        }
    }

    fn tray_notify(&self, title: &str, body: &str, error: bool) {
        if self.tray_hwnd.is_null() || !self.tray_added {
            return;
        }
        let mut nid = self.base_nid();
        nid.uFlags = NIF_INFO;
        copy_fixed(&mut nid.szInfoTitle, title);
        copy_fixed(&mut nid.szInfo, body);
        nid.dwInfoFlags = if error { NIIF_ERROR } else { NIIF_INFO };
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    fn create_tray(&mut self, cell_ptr: isize) -> Result<(), String> {
        let lang = self.config.language;
        let s = lang.strings();
        self.cell_ptr = cell_ptr;
        if self.hinstance.is_null() {
            return Err(s.error_instance_handle.to_string());
        }
        self.register_window_classes()?;
        let class_w = to_wide(TRAY_CLASS);
        let title_w = to_wide(TRAY_TITLE);
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class_w.as_ptr(),
                title_w.as_ptr(),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                ptr::null_mut(),
                ptr::null_mut(),
                self.hinstance,
                ptr::null(),
            )
        };
        if hwnd.is_null() {
            let err = unsafe { GetLastError() };
            let detail = os_error_detail(lang, err);
            return Err(fill(s.error_tray_window, &[("error", &detail)]));
        }
        self.tray_hwnd = hwnd;
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cell_ptr as isize);
        }

        // Tray icon uses the small-icon metric so it is crisp at the current DPI.
        let (cx, cy) = unsafe {
            (
                GetSystemMetrics(SM_CXSMICON).max(16),
                GetSystemMetrics(SM_CYSMICON).max(16),
            )
        };
        let icon = unsafe {
            LoadImageW(
                self.hinstance,
                1 as *const u16,
                IMAGE_ICON,
                cx,
                cy,
                LR_DEFAULTCOLOR,
            ) as HICON
        };
        if icon.is_null() {
            let fallback = unsafe { LoadIconW(ptr::null_mut(), IDI_APPLICATION as *const u16) };
            if fallback.is_null() {
                return Err(s.error_tray_icon.to_string());
            }
            self.tray_icon = fallback;
            self.tray_icon_owned = false;
        } else {
            self.tray_icon = icon;
            self.tray_icon_owned = true;
        }

        let taskbar_name = to_wide("TaskbarCreated");
        self.taskbar_created_msg = unsafe { RegisterWindowMessageW(taskbar_name.as_ptr()) };
        unsafe {
            SetTimer(hwnd, TIMER_WIFI, WIFI_POLL_MS, None);
        }
        self.timer_running = true;
        self.tray_added = false;
        self.update_tray();
        Ok(())
    }

    fn show_error_dialog(&self, title: &str, text: &str) {
        let owner = self
            .settings
            .as_ref()
            .map(|ui| ui.hwnd)
            .filter(|hwnd| !hwnd.is_null() && unsafe { IsWindowVisible(*hwnd) } != 0)
            .unwrap_or(ptr::null_mut());
        let title_w = to_wide(title);
        let text_w = to_wide(text);
        unsafe {
            MessageBoxW(
                owner,
                text_w.as_ptr(),
                title_w.as_ptr(),
                MB_OK | MB_ICONERROR | MB_SETFOREGROUND,
            );
        }
    }

    fn open_settings(&mut self) {
        if let Some(ui) = self.settings.as_ref() {
            let hwnd = ui.hwnd;
            let visible = unsafe { IsWindowVisible(hwnd) } != 0;
            if !visible {
                let config = self.config.clone();
                let wifi = self.wifi.ssid.clone();
                let warning = self.startup_warning.take();
                if let Some(ui) = self.settings.as_mut() {
                    ui.reset_from_config(&config, wifi, warning);
                }
            }
            self.bring_settings_to_front(hwnd);
            return;
        }

        match SettingsUi::new(self.hinstance, self) {
            Ok(mut ui) => {
                let hwnd = ui.hwnd();
                unsafe {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, self.cell_ptr as isize);
                }
                let config = self.config.clone();
                let wifi = self.wifi.ssid.clone();
                let warning = self.startup_warning.take();
                ui.reset_from_config(&config, wifi, warning);
                self.settings = Some(ui);
                self.bring_settings_to_front(hwnd);
            }
            Err(err) => {
                let s = self.config.language.strings();
                self.log(&format!("open_settings failed: {err}"));
                self.show_error_dialog(
                    s.dialog_title,
                    &fill(s.error_open_settings, &[("error", &err)]),
                );
            }
        }
    }

    fn bring_settings_to_front(&mut self, hwnd: HWND) {
        unsafe {
            ShowWindow(hwnd, SW_SHOWNORMAL);
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            let brought = SetForegroundWindow(hwnd);
            if brought == 0 {
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
                );
                SetWindowPos(
                    hwnd,
                    HWND_NOTOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
                );
            }
            SetFocus(hwnd);
            InvalidateRect(hwnd, ptr::null(), 0);
            UpdateWindow(hwnd);
        }
    }

    fn show_tray_menu(&mut self) {
        let s = self.config.language.strings();
        let menu = unsafe { CreatePopupMenu() };
        if menu.is_null() {
            return;
        }
        let enabled = self.config.proxy_enabled;
        let status_toggle = if enabled {
            s.menu_disable_proxy
        } else {
            s.menu_enable_proxy
        };
        let status_text = if enabled {
            match self
                .config
                .active_profile_id
                .as_deref()
                .and_then(|id| self.config.profile_by_id(id))
            {
                Some(profile) => {
                    let name = truncate_chars(&profile.name, 20);
                    let endpoint = profile.endpoint();
                    fill(
                        s.menu_status_on,
                        &[("name", &name), ("endpoint", &endpoint)],
                    )
                }
                None => s.menu_status_on_no_profile.to_string(),
            }
        } else {
            s.menu_status_off.to_string()
        };
        let wifi_text = match self.wifi.ssid.as_deref() {
            Some(ssid) => {
                let ssid = truncate_chars(ssid, 28);
                fill(s.menu_wifi_current, &[("ssid", &ssid)])
            }
            None => s.menu_wifi_none.to_string(),
        };

        let add = |flags: u32, id: usize, text: &str| {
            let wide = to_wide(text);
            unsafe {
                AppendMenuW(menu, flags, id, wide.as_ptr());
            }
        };
        add(MF_STRING, IDM_TOGGLE, status_toggle);
        unsafe {
            SetMenuDefaultItem(menu, IDM_TOGGLE as u32, 0);
        }
        let profile = self
            .config
            .resolve(self.wifi.ssid.as_deref())
            .map(|resolved| resolved.profile);
        let copy_proxy_flags = if profile.is_some() {
            MF_STRING
        } else {
            MF_STRING | MF_DISABLED | MF_GRAYED
        };
        add(
            copy_proxy_flags,
            IDM_COPY_POWERSHELL_PROXY,
            s.menu_copy_powershell_proxy,
        );
        add(
            MF_STRING,
            IDM_COPY_POWERSHELL_PROXY_CLEAR,
            s.menu_copy_powershell_proxy_clear,
        );
        add(copy_proxy_flags, IDM_COPY_CMD_PROXY, s.menu_copy_cmd_proxy);
        add(
            MF_STRING,
            IDM_COPY_CMD_PROXY_CLEAR,
            s.menu_copy_cmd_proxy_clear,
        );
        add(MF_SEPARATOR, 0, "");
        add(
            MF_STRING | MF_DISABLED | MF_GRAYED,
            IDM_STATUS,
            &escape_menu(&status_text),
        );
        add(
            MF_STRING | MF_DISABLED | MF_GRAYED,
            IDM_WIFI,
            &escape_menu(&wifi_text),
        );
        add(MF_SEPARATOR, 0, "");
        let auto_flags = if self.config.profiles.is_empty() {
            MF_STRING | MF_DISABLED | MF_GRAYED
        } else {
            MF_STRING
                | if self.config.auto_switch {
                    MF_CHECKED
                } else {
                    0
                }
        };
        add(auto_flags, IDM_AUTO, s.menu_auto_switch);
        add(MF_SEPARATOR, 0, "");
        add(MF_STRING, IDM_SETTINGS, s.menu_settings);
        add(MF_SEPARATOR, 0, "");
        add(MF_STRING, IDM_EXIT, s.menu_exit);

        unsafe {
            SetForegroundWindow(self.tray_hwnd);
        }
        let mut point = POINT { x: 0, y: 0 };
        unsafe {
            GetCursorPos(&mut point);
        }
        let command = unsafe {
            TrackPopupMenuEx(
                menu,
                TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD | TPM_RIGHTBUTTON,
                point.x,
                point.y,
                self.tray_hwnd,
                ptr::null(),
            )
        };
        unsafe {
            PostMessageW(self.tray_hwnd, WM_NULL, 0, 0);
            DestroyMenu(menu);
        }
        match command as usize {
            IDM_TOGGLE => self.user_toggle_proxy(),
            IDM_AUTO => self.user_toggle_auto(),
            IDM_SETTINGS => self.open_settings(),
            IDM_EXIT => self.request_exit(),
            IDM_COPY_POWERSHELL_PROXY => self.copy_powershell_proxy(),
            IDM_COPY_POWERSHELL_PROXY_CLEAR => self.copy_powershell_proxy_clear(),
            IDM_COPY_CMD_PROXY => self.copy_cmd_proxy(),
            IDM_COPY_CMD_PROXY_CLEAR => self.copy_cmd_proxy_clear(),
            _ => {}
        }
    }

    fn copy_proxy_command(&mut self, command: String) {
        let s = self.config.language.strings();
        if copy_text_to_clipboard(self.tray_hwnd, &command) {
            self.tray_notify(s.dialog_title, s.notice_proxy_env_copied, false);
        } else {
            self.log("copy proxy environment commands to clipboard failed");
            self.show_error_dialog(s.dialog_title, s.error_proxy_env_copy);
        }
    }

    fn copy_powershell_proxy(&mut self) {
        let profile = self
            .config
            .resolve(self.wifi.ssid.as_deref())
            .map(|resolved| resolved.profile);
        if let Some(profile) = profile {
            let command = powershell_proxy_commands(profile);
            self.copy_proxy_command(command);
        }
    }

    fn copy_powershell_proxy_clear(&mut self) {
        self.copy_proxy_command(powershell_proxy_clear_commands());
    }

    fn copy_cmd_proxy(&mut self) {
        let profile = self
            .config
            .resolve(self.wifi.ssid.as_deref())
            .map(|resolved| resolved.profile);
        if let Some(profile) = profile {
            let command = cmd_proxy_commands(profile);
            self.copy_proxy_command(command);
        }
    }

    fn copy_cmd_proxy_clear(&mut self) {
        self.copy_proxy_command(cmd_proxy_clear_commands());
    }

    fn user_toggle_proxy(&mut self) {
        let s = self.config.language.strings();
        if self.config.profiles.is_empty() {
            self.show_error_dialog(s.dialog_title, s.error_no_profiles_tray);
            self.open_settings();
            return;
        }
        let was_clean = self.settings.as_ref().map(|ui| !ui.is_dirty_public());
        let enable = !self.config.proxy_enabled;
        match self.set_proxy_enabled(enable) {
            Ok(()) => {
                self.sync_settings_after_external_change(was_clean);
                let body = if enable {
                    let name = self
                        .config
                        .active_profile_id
                        .as_deref()
                        .and_then(|id| self.config.profile_by_id(id))
                        .map(|p| p.name.clone())
                        .unwrap_or_else(|| s.current_profile_fallback.to_string());
                    fill(s.notice_tray_proxy_on, &[("name", &name)])
                } else {
                    s.notice_tray_proxy_off.to_string()
                };
                self.tray_notify(s.dialog_title, &body, false);
            }
            Err(err) => {
                self.log(&format!("toggle proxy failed: {err}"));
                self.show_error_dialog(s.error_toggle_title, &err);
            }
        }
    }

    fn user_toggle_auto(&mut self) {
        let s = self.config.language.strings();
        let was_clean = self.settings.as_ref().map(|ui| !ui.is_dirty_public());
        let enable = !self.config.auto_switch;
        match self.set_auto_switch(enable) {
            Ok(()) => {
                self.sync_settings_after_external_change(was_clean);
                self.tray_notify(
                    s.dialog_title,
                    if enable {
                        s.notice_auto_on
                    } else {
                        s.notice_auto_off
                    },
                    false,
                );
            }
            Err(err) => {
                self.log(&format!("toggle auto switch failed: {err}"));
                self.show_error_dialog(s.error_auto_title, &err);
            }
        }
    }

    fn request_exit(&mut self) {
        let s = self.config.language.strings();
        if let Some(ui) = self.settings.as_ref() {
            if !ui.hwnd.is_null()
                && unsafe { IsWindowVisible(ui.hwnd) } != 0
                && ui.is_dirty_public()
            {
                let text = to_wide(s.confirm_quit);
                let title = to_wide(s.quit_title);
                let answer = unsafe {
                    MessageBoxW(
                        ui.hwnd,
                        text.as_ptr(),
                        title.as_ptr(),
                        MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
                    )
                };
                if answer != IDYES {
                    return;
                }
            }
        }
        self.exit_requested = true;
        unsafe {
            PostQuitMessage(0);
        }
    }

    fn on_tray_callback(&mut self, event: u32) {
        let s = self.config.language.strings();
        match event {
            WM_LBUTTONUP => {
                if self.config.profiles.is_empty() {
                    self.show_error_dialog(s.dialog_title, s.error_no_profiles_quick);
                    self.open_settings();
                } else {
                    self.user_toggle_proxy();
                }
            }
            WM_RBUTTONUP | WM_CONTEXTMENU => self.show_tray_menu(),
            WM_LBUTTONDBLCLK => {
                // The second click of a double click is ignored. Single left
                // click is the quick proxy toggle; the menu's Proxy settings
                // item opens this window.
                // opens this window.
            }
            _ => {}
        }
    }

    fn on_tray_message(
        &mut self,
        _hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_TRAYICON {
            let event = (lparam & 0xFFFF) as u32;
            self.on_tray_callback(event);
            return 0;
        }
        if msg == WM_TIMER && wparam == TIMER_WIFI {
            self.force_refresh_wifi(false);
            self.update_tray();
            return 0;
        }
        if msg == self.taskbar_created_msg && msg != 0 {
            // Explorer restarted: re-add the icon and refresh the network.
            self.tray_added = false;
            self.force_refresh_wifi(false);
            self.update_tray();
            return 0;
        }
        if msg == WM_APP_SHOW_SETTINGS {
            self.open_settings();
            return 0;
        }
        if msg == WM_QUERYENDSESSION {
            return 1;
        }
        if msg == WM_ENDSESSION {
            if wparam != 0 {
                self.exit_requested = true;
                unsafe {
                    PostQuitMessage(0);
                }
            }
            return 0;
        }
        if msg == WM_CLOSE {
            self.request_exit();
            return 0;
        }
        unsafe { DefWindowProcW(self.tray_hwnd, msg, wparam, lparam) }
    }

    pub fn shutdown(&mut self) {
        if self.shutting_down {
            return;
        }
        self.shutting_down = true;

        // Never leave a process-bound local proxy enabled after a clean exit.
        if self.config.proxy_enabled || self.proxy.had_backup() {
            match self.proxy.disable() {
                Ok(()) => {
                    self.config.proxy_enabled = false;
                    self.config.active_profile_id = None;
                    if let Err(err) = save_config(&self.paths.config_file, &self.config) {
                        self.log(&format!("shutdown: could not save disabled state: {err}"));
                    }
                }
                Err(err) => {
                    self.log(&format!("shutdown: could not disable system proxy: {err}"));
                }
            }
        }

        if !self.tray_hwnd.is_null() {
            if self.timer_running {
                unsafe {
                    KillTimer(self.tray_hwnd, TIMER_WIFI);
                }
                self.timer_running = false;
            }
            if self.tray_added {
                let nid = self.base_nid();
                unsafe {
                    Shell_NotifyIconW(NIM_DELETE, &nid);
                }
                self.tray_added = false;
            }
            unsafe {
                SetWindowLongPtrW(self.tray_hwnd, GWLP_USERDATA, 0);
                DefWindowProcW(self.tray_hwnd, WM_CLOSE, 0, 0);
            }
            self.tray_hwnd = ptr::null_mut();
        }
        if let Some(ui) = self.settings.take() {
            let hwnd = ui.hwnd;
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(hwnd);
            }
            drop(ui);
        }
        if self.tray_icon_owned && !self.tray_icon.is_null() {
            unsafe {
                DestroyIcon(self.tray_icon);
            }
            self.tray_icon_owned = false;
        }
        self.tray_icon = ptr::null_mut();
    }
}

unsafe fn app_from_hwnd(hwnd: HWND) -> Option<&'static RefCell<App>> {
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const RefCell<App>;
    if ptr.is_null() {
        None
    } else {
        Some(unsafe { &*ptr })
    }
}

unsafe extern "system" fn tray_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if let Some(cell) = unsafe { app_from_hwnd(hwnd) } {
        if let Ok(mut app) = cell.try_borrow_mut() {
            return app.on_tray_message(hwnd, msg, wparam, lparam);
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

unsafe extern "system" fn settings_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let Some(cell) = (unsafe { app_from_hwnd(hwnd) }) else {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    };
    let Ok(mut app) = cell.try_borrow_mut() else {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    };
    let Some(mut ui) = app.settings.take() else {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    };
    let result = ui.handle_message(&mut app, msg, wparam, lparam);
    app.settings = Some(ui);
    result
}

pub fn show_fatal_error(message: &str) {
    let lang = Language::system_default();
    let s = lang.strings();
    let title = to_wide(s.dialog_title);
    let text = to_wide(&fill(s.fatal_startup_prefix, &[("error", message)]));
    unsafe {
        MessageBoxW(
            ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR | MB_SETFOREGROUND,
        );
    }
}

pub fn show_version_message() {
    let s = Language::system_default().strings();
    let title = to_wide(s.dialog_title);
    let text = to_wide(&fill(s.cli_help, &[("version", APP_VERSION)]));
    unsafe {
        MessageBoxW(
            ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND,
        );
    }
}

/// Application entry point. Returns only after the tray loop exits.
#[cfg(test)]
mod proxy_environment_tests {
    use super::*;

    fn profile(protocol: ProxyProtocol) -> crate::config::ProxyProfile {
        crate::config::ProxyProfile {
            id: "test".to_string(),
            name: "Test".to_string(),
            protocol,
            host: "127.0.0.1".to_string(),
            port: 7890,
            bypass: "localhost;127.*;<local>".to_string(),
        }
    }

    #[test]
    fn powershell_commands_include_proxy_variables() {
        let command = powershell_proxy_commands(&profile(ProxyProtocol::HttpHttps));
        assert!(command.contains("$env:HTTP_PROXY"));
        assert!(command.contains("$env:HTTPS_PROXY"));
        assert!(command.contains("$env:ALL_PROXY"));
        assert!(command.contains("$env:NO_PROXY"));
        assert!(command.contains("localhost,127.*,<local>"));
    }

    #[test]
    fn cmd_commands_include_set_and_clear_forms() {
        let command = cmd_proxy_commands(&profile(ProxyProtocol::Socks5));
        assert!(command.contains("set \"HTTP_PROXY=socks5://127.0.0.1:7890\""));
        assert!(command.contains("set \"NO_PROXY=localhost,127.*,<local>\""));
        assert!(cmd_proxy_clear_commands().contains("set \"HTTP_PROXY=\""));
        assert!(powershell_proxy_clear_commands().contains("Remove-Item Env:NO_PROXY"));
    }
}

pub fn run() -> Result<(), String> {
    let arguments: Vec<String> = std::env::args().collect();
    if arguments
        .iter()
        .any(|arg| arg == "--version" || arg == "-V")
    {
        show_version_message();
        return Ok(());
    }
    if arguments.iter().any(|arg| arg == "--help" || arg == "-h") {
        show_version_message();
        return Ok(());
    }
    let show_settings = arguments
        .iter()
        .any(|arg| arg == "--settings" || arg == "-s");

    unsafe {
        // The manifest declares PerMonitorV2 as well; this call makes direct
        // debug launches consistent. It fails harmlessly if already set.
        let _ = SetProcessDpiAwarenessContext(-4isize as *mut c_void);
    }

    // Single instance: a second launch asks the running instance to show its
    // configuration window instead of starting another copy.
    let mutex_name = to_wide("Local\\ProxySwitch.Singleton.v1");
    let mutex = unsafe { CreateMutexW(ptr::null(), 0, mutex_name.as_ptr()) };
    if mutex.is_null() {
        let err = unsafe { GetLastError() };
        let lang = Language::system_default();
        let detail = os_error_detail(lang, err);
        return Err(fill(
            lang.strings().error_single_instance,
            &[("error", &detail)],
        ));
    }
    let already_running = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    if already_running {
        let class_w = to_wide(TRAY_CLASS);
        let existing = unsafe { FindWindowW(class_w.as_ptr(), ptr::null()) };
        if !existing.is_null() {
            let mut pid = 0u32;
            unsafe {
                GetWindowThreadProcessId(existing, &mut pid);
                AllowSetForegroundWindow(pid);
                PostMessageW(existing, WM_APP_SHOW_SETTINGS, 0, 0);
            }
        }
        unsafe {
            CloseHandle(mutex);
        }
        return Ok(());
    }

    let hinstance = unsafe { GetModuleHandleW(ptr::null()) };
    let paths = Paths::for_current_user();
    let app = App::new(paths);
    let first_run = app.first_run;
    let cell = Rc::new(RefCell::new(app));
    let cell_ptr = Rc::as_ptr(&cell) as isize;
    {
        let mut borrowed = cell.borrow_mut();
        borrowed.hinstance = hinstance;
        if let Err(err) = borrowed.create_tray(cell_ptr) {
            borrowed.shutdown();
            drop(borrowed);
            unsafe {
                CloseHandle(mutex);
            }
            return Err(err);
        }
    }

    let show_on_start = first_run || show_settings || cell.borrow().startup_warning.is_some();
    if show_on_start {
        cell.borrow_mut().open_settings();
    }

    let mut msg: MSG = unsafe { zeroed() };
    loop {
        let result = unsafe { GetMessageW(&mut msg, ptr::null_mut(), 0, 0) };
        if result == -1 || result == 0 {
            break;
        }
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    cell.borrow_mut().shutdown();
    unsafe {
        CloseHandle(mutex);
    }
    Ok(())
}
