//! Current Wi-Fi name detection.
//!
//! Primary source: the native WLAN API (`wlanapi.dll`).
//!
//! Windows 11 restricts SSID visibility to apps with location access. On those
//! machines `WlanQueryInterface` fails with ERROR_ACCESS_DENIED. For that case
//! we fall back to the connected network profile from
//! `Get-NetConnectionProfile`, which is available without location access. The
//! fallback is polled less frequently because starting PowerShell is heavier
//! than a WLAN API call.

use std::ffi::c_void;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::NetworkManagement::WiFi::{
    WLAN_CONNECTION_ATTRIBUTES, WLAN_INTERFACE_INFO, WlanCloseHandle, WlanEnumInterfaces,
    WlanFreeMemory, WlanOpenHandle, WlanQueryInterface, wlan_interface_state_connected,
    wlan_intf_opcode_current_connection,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Countdown used to space out background PowerShell fallback reads.
const FALLBACK_EVERY_TICKS: u32 = 3;
const FALLBACK_TIMEOUT: Duration = Duration::from_millis(3500);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum WifiSource {
    #[default]
    Unavailable,
    /// SSID read through `WlanQueryInterface`.
    WlanApi,
    /// SSID read from the Windows network connection profile because the WLAN
    /// API was denied or failed.
    NetworkProfileFallback,
}

#[derive(Clone, Debug, Default)]
pub struct WifiInfo {
    pub ssid: Option<String>,
    pub source: WifiSource,
    /// WLAN API error code when the network-profile fallback is in use. The
    /// message shown or logged for it is localized by the caller.
    pub wlan_error: Option<u32>,
}

impl WifiInfo {
    pub fn connected(ssid: String, source: WifiSource) -> Self {
        Self {
            ssid: Some(ssid),
            source,
            wlan_error: None,
        }
    }
}

pub struct WifiMonitor {
    last: WifiInfo,
    cached_fallback_ssid: Option<String>,
    fallback_ticks_left: u32,
    fallback_cached_once: bool,
    pending_fallback: Option<Receiver<Option<String>>>,
}

impl WifiMonitor {
    pub fn new() -> Self {
        Self {
            last: WifiInfo::default(),
            cached_fallback_ssid: None,
            fallback_ticks_left: 0,
            fallback_cached_once: false,
            pending_fallback: None,
        }
    }

    pub fn current(&self) -> &WifiInfo {
        &self.last
    }

    /// Poll the current Wi-Fi name. Normally cheap (WLAN API only).
    ///
    /// When the WLAN API is unavailable, the PowerShell fallback runs on a
    /// helper thread so periodic timer polls never block the UI message loop.
    /// A `force_fallback_refresh` (startup or the explicit "use current Wi-Fi"
    /// button) starts a fresh query and waits for its result.
    pub fn poll(&mut self, force_fallback_refresh: bool) -> &WifiInfo {
        match wlan_api_current_ssid() {
            Ok(ssid) => {
                self.last = WifiInfo {
                    ssid,
                    source: WifiSource::WlanApi,
                    wlan_error: None,
                };
                // No background result is needed while the WLAN API works. Keep
                // the last fallback value as a short-lived cache in case the
                // API becomes unavailable later.
                self.pending_fallback = None;
                self.fallback_ticks_left = 0;
            }
            Err(err) => {
                if force_fallback_refresh {
                    // Replace any older in-flight request with a fresh query
                    // and wait for it: the caller is explicitly asking for the
                    // current name (startup or "use current Wi-Fi").
                    self.pending_fallback = Some(self.spawn_fallback_query());
                    if let Some(receiver) = self.pending_fallback.take() {
                        if let Ok(ssid) =
                            receiver.recv_timeout(FALLBACK_TIMEOUT + Duration::from_secs(2))
                        {
                            self.cached_fallback_ssid = ssid;
                            self.fallback_cached_once = true;
                        }
                    }
                    self.fallback_ticks_left = FALLBACK_EVERY_TICKS.saturating_sub(1);
                } else {
                    // Pick up a result that arrived since the previous poll.
                    if self.collect_fallback_result() {
                        self.fallback_ticks_left = FALLBACK_EVERY_TICKS.saturating_sub(1);
                    }
                    // Start the next background query once the countdown ends.
                    if self.pending_fallback.is_none()
                        && (!self.fallback_cached_once || self.fallback_ticks_left == 0)
                    {
                        self.pending_fallback = Some(self.spawn_fallback_query());
                    }
                    // Only advance the countdown when no query is in flight, so
                    // a slow PowerShell start does not cause overlapping runs.
                    if self.pending_fallback.is_none() && self.fallback_cached_once {
                        self.fallback_ticks_left = self.fallback_ticks_left.saturating_sub(1);
                    }
                }
                self.last = WifiInfo {
                    ssid: self.cached_fallback_ssid.clone(),
                    source: WifiSource::NetworkProfileFallback,
                    wlan_error: Some(err),
                };
            }
        }
        &self.last
    }

    fn spawn_fallback_query(&self) -> Receiver<Option<String>> {
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(network_profile_ssid());
        });
        receiver
    }

    /// Non-blocking: returns `true` when a new result (possibly `None`, meaning
    /// no connected Wi-Fi) was collected.
    fn collect_fallback_result(&mut self) -> bool {
        let Some(receiver) = &self.pending_fallback else {
            return false;
        };
        match receiver.try_recv() {
            Ok(ssid) => {
                self.cached_fallback_ssid = ssid;
                self.fallback_cached_once = true;
                self.pending_fallback = None;
                true
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                // Treat a panicked worker like an empty result and let the next
                // poll retry; keep the previous cached value for display.
                self.pending_fallback = None;
                false
            }
        }
    }
}

impl Default for WifiMonitor {
    fn default() -> Self {
        Self::new()
    }
}

struct WlanHandle(HANDLE);

impl Drop for WlanHandle {
    fn drop(&mut self) {
        unsafe {
            WlanCloseHandle(self.0, std::ptr::null());
        }
    }
}

struct WlanMemory(*const c_void);

impl Drop for WlanMemory {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                WlanFreeMemory(self.0);
            }
        }
    }
}

/// Query the SSID of the connected wireless interface.
///
/// * `Ok(Some(ssid))` — connected
/// * `Ok(None)` — WLAN API works, but no wireless interface is connected
/// * `Err(code)` — WLAN API failed (for example ERROR_ACCESS_DENIED = 5 when
///   location services are disabled)
pub fn wlan_api_current_ssid() -> Result<Option<String>, u32> {
    unsafe {
        let mut negotiated = 0u32;
        let mut handle: HANDLE = std::ptr::null_mut();
        let err = WlanOpenHandle(2, std::ptr::null(), &mut negotiated, &mut handle);
        if err != 0 {
            return Err(err);
        }
        let _handle = WlanHandle(handle);

        let mut list_ptr: *mut windows_sys::Win32::NetworkManagement::WiFi::WLAN_INTERFACE_INFO_LIST =
            std::ptr::null_mut();
        let err = WlanEnumInterfaces(handle, std::ptr::null(), &mut list_ptr);
        let _list_memory = WlanMemory(list_ptr.cast());
        if err != 0 {
            return Err(err);
        }
        if list_ptr.is_null() {
            return Ok(None);
        }

        let mut result: Result<Option<String>, u32> = Ok(None);
        let list = &*list_ptr;
        let count = list.dwNumberOfItems;
        let infos = std::ptr::addr_of!(list.InterfaceInfo).cast::<WLAN_INTERFACE_INFO>();
        let mut saw_connected = false;

        for i in 0..count as usize {
            let info = &*infos.add(i);
            if info.isState != wlan_interface_state_connected {
                continue;
            }
            saw_connected = true;

            let mut data_size = 0u32;
            let mut data: *mut c_void = std::ptr::null_mut();
            let mut opcode_value_type = 0;
            let err = WlanQueryInterface(
                handle,
                &info.InterfaceGuid,
                wlan_intf_opcode_current_connection,
                std::ptr::null(),
                &mut data_size,
                &mut data,
                &mut opcode_value_type,
            );
            let _data_memory = WlanMemory(data.cast());
            if err != 0 {
                // Typically ERROR_ACCESS_DENIED when location access is off.
                result = Err(err);
                break;
            }
            if data.is_null() {
                continue;
            }

            if (data_size as usize) < std::mem::size_of::<WLAN_CONNECTION_ATTRIBUTES>() {
                result = Err(windows_sys::Win32::Foundation::ERROR_INVALID_DATA);
                break;
            }

            let connection = &*(data as *const WLAN_CONNECTION_ATTRIBUTES);
            let ssid_attr = &connection.wlanAssociationAttributes.dot11Ssid;
            let len = (ssid_attr.uSSIDLength as usize).min(ssid_attr.ucSSID.len());
            let raw = &ssid_attr.ucSSID[..len];
            let ssid = match std::str::from_utf8(raw) {
                Ok(text) if !text.is_empty() => Some(text.to_string()),
                _ => {
                    // Rare non-UTF-8 SSIDs: the associated profile name is a
                    // human-readable Unicode string and a better fallback than
                    // replacement characters.
                    let profile_len = connection
                        .strProfileName
                        .iter()
                        .position(|&unit| unit == 0)
                        .unwrap_or(connection.strProfileName.len());
                    let name = String::from_utf16_lossy(&connection.strProfileName[..profile_len]);
                    if name.is_empty() { None } else { Some(name) }
                }
            };
            if ssid.is_some() {
                result = Ok(ssid);
                break;
            }
        }

        // No connected interface at all is an authoritative "not on Wi-Fi".
        if !saw_connected { Ok(None) } else { result }
    }
}

/// Fallback used only when the WLAN API cannot read the SSID.
///
/// `Get-NetConnectionProfile` exposes the connected network's name without
/// location access. We filter to an adapter whose physical medium is 802.11 so
/// that Ethernet/VPN profiles are never reported as a Wi-Fi name.
fn network_profile_ssid() -> Option<String> {
    const SCRIPT: &str = r#"
$ErrorActionPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$profile = Get-NetConnectionProfile | Where-Object {
    $adapter = Get-NetAdapter -InterfaceIndex $_.InterfaceIndex -ErrorAction SilentlyContinue
    $adapter -and ($adapter.Status -eq 'Up') -and ($adapter.PhysicalMediaType -match '802\.11')
} | Select-Object -First 1
if ($null -ne $profile -and $profile.Name) {
    [Console]::Out.Write([string]$profile.Name)
}
"#;

    let mut command = Command::new("powershell.exe");
    command
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            SCRIPT,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);

    let mut child = command.spawn().ok()?;
    let mut stdout = child.stdout.take()?;

    // Read from a helper thread so a verbose profile/error can never fill the
    // pipe and block the process while we wait for it.
    let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        let _ = tx.send(buf);
    });

    let started = Instant::now();
    let mut finished = false;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                finished = true;
                break;
            }
            Ok(None) => {}
            Err(_) => break,
        }
        if started.elapsed() >= FALLBACK_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            break;
        }
        std::thread::sleep(Duration::from_millis(15));
    }

    let bytes = if finished {
        rx.recv_timeout(Duration::from_millis(500))
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let _ = reader.join();

    let text = String::from_utf8(bytes).ok()?;
    let name = text.trim_end_matches(['\r', '\n']);
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_fallback_result_is_collected_without_blocking() {
        let (sender, receiver) = mpsc::channel();
        let mut monitor = WifiMonitor::new();
        monitor.pending_fallback = Some(receiver);
        assert!(!monitor.collect_fallback_result());
        sender.send(Some("Cafe-5G".to_string())).unwrap();
        assert!(monitor.collect_fallback_result());
        assert_eq!(monitor.cached_fallback_ssid.as_deref(), Some("Cafe-5G"));
        assert!(monitor.fallback_cached_once);
        assert!(monitor.pending_fallback.is_none());
    }

    #[test]
    #[ignore = "depends on the machine's Wi-Fi adapter; run explicitly for diagnostics"]
    fn observed_wifi_reading_for_diagnostics() {
        // Not part of the default correctness contract: this test depends on
        // the machine having a Wi-Fi adapter. Run with
        // `cargo test --lib observed_wifi_reading -- --ignored --nocapture`.
        let wlan = wlan_api_current_ssid();
        let fallback = network_profile_ssid();
        println!("wlan_api={wlan:?} fallback={fallback:?}");
        let mut monitor = WifiMonitor::new();
        let info = monitor.poll(true);
        println!("monitor={info:?}");
    }
}
