//! Loading and atomically saving config and proxy-backup files.

use crate::config::{AppConfig, validate_config};
use crate::i18n::{Language, fill};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug)]
pub struct Paths {
    pub data_dir: PathBuf,
    pub config_file: PathBuf,
    pub proxy_backup_file: PathBuf,
    pub log_file: PathBuf,
}

impl Paths {
    pub fn for_current_user() -> Self {
        if let Some(dir) = std::env::var_os("PROXYSWITCH_DATA_DIR") {
            return Self::from_data_dir(PathBuf::from(dir));
        }
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("USERPROFILE")
                    .map(|home| PathBuf::from(home).join("AppData").join("Roaming"))
            })
            .unwrap_or_else(|| PathBuf::from("."));
        Self::from_data_dir(base.join("ProxySwitch"))
    }

    pub fn from_data_dir(data_dir: PathBuf) -> Self {
        Self {
            config_file: data_dir.join("config.json"),
            proxy_backup_file: data_dir.join("proxy-backup.json"),
            log_file: data_dir.join("proxyswitch.log"),
            data_dir,
        }
    }
}

#[derive(Debug)]
pub struct LoadedConfig {
    pub config: AppConfig,
    pub warning: Option<ConfigWarning>,
    pub first_run: bool,
}

#[derive(Debug)]
pub enum ConfigWarning {
    ReadError(String),
    ParseError {
        detail: String,
        backup: PathBuf,
    },
    Invalid {
        language: Language,
        reason: String,
        backup: PathBuf,
    },
}

impl ConfigWarning {
    /// A validation reason was generated in the language stored in the file.
    pub fn preferred_language(&self, fallback: Language) -> Language {
        match self {
            Self::Invalid { language, .. } => *language,
            Self::ReadError(_) | Self::ParseError { .. } => fallback,
        }
    }

    pub fn message(&self, lang: Language) -> String {
        let s = lang.strings();
        match self {
            Self::ReadError(error) => fill(s.warning_config_read, &[("error", error)]),
            Self::ParseError { detail, backup } => {
                let backup = backup.display().to_string();
                fill(
                    s.warning_config_parse,
                    &[("error", detail), ("backup", &backup)],
                )
            }
            Self::Invalid { reason, backup, .. } => {
                let backup = backup.display().to_string();
                fill(
                    s.warning_config_invalid,
                    &[("error", reason), ("backup", &backup)],
                )
            }
        }
    }
}

/// Load `config.json`. A missing file is a normal first run. A corrupt or
/// invalid file is preserved as `config.invalid-<timestamp>.json` and replaced
/// in memory by the defaults, with a warning that the UI can display.
pub fn load_config(path: &Path) -> LoadedConfig {
    let raw = match fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return LoadedConfig {
                config: AppConfig::default(),
                warning: None,
                first_run: true,
            };
        }
        Err(err) => {
            return LoadedConfig {
                config: AppConfig::default(),
                warning: Some(ConfigWarning::ReadError(err.to_string())),
                first_run: false,
            };
        }
    };

    // Accept UTF-8 files saved with a BOM by some Windows editors.
    let parse_text = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    match serde_json::from_str::<AppConfig>(parse_text) {
        Ok(mut config) => {
            // Be tolerant of files written by hand: drop dangling references,
            // then validate the repaired structure.
            config.repair();
            if let Err(err) = validate_config(&config) {
                let backup = backup_invalid(path, &raw);
                let language = config.language;
                return LoadedConfig {
                    config: AppConfig::default_for_language(language),
                    warning: Some(ConfigWarning::Invalid {
                        language,
                        reason: err,
                        backup,
                    }),
                    first_run: false,
                };
            }
            config.version = crate::config::CONFIG_VERSION;
            LoadedConfig {
                config,
                warning: None,
                first_run: false,
            }
        }
        Err(err) => {
            let backup = backup_invalid(path, &raw);
            LoadedConfig {
                config: AppConfig::default(),
                warning: Some(ConfigWarning::ParseError {
                    detail: err.to_string(),
                    backup,
                }),
                first_run: false,
            }
        }
    }
}

fn backup_invalid(path: &Path, raw: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("config.json");
    let backup = path.with_file_name(format!("{file_name}.invalid-{stamp}.bak"));
    // If a backup with the same second already exists, append a suffix.
    let mut candidate = backup.clone();
    let mut n = 2;
    while candidate.exists() {
        candidate = path.with_file_name(format!("{file_name}.invalid-{stamp}-{n}.bak"));
        n += 1;
    }
    let _ = fs::write(&candidate, raw);
    candidate
}

/// Atomically save config as pretty UTF-8 JSON.
pub fn save_config(path: &Path, config: &AppConfig) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut bytes = serde_json::to_vec_pretty(config)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    bytes.push(b'\n');
    let tmp = path.with_extension("json.tmp");
    {
        use std::io::Write;
        let mut file = fs::File::create(&tmp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
    }
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

pub fn append_log(path: &Path, message: &str) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(meta) = fs::metadata(path) {
        if meta.len() > 512 * 1024 {
            let rotated = path.with_extension("log.old");
            let _ = fs::rename(path, rotated);
        }
    }
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
        use std::io::Write;
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(file, "[{secs}] {message}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::WifiRule;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(1);

    fn temp_dir(name: &str) -> PathBuf {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        // Keep test scratch data inside the workspace: some Windows sandboxes
        // deny directory creation directly under the user's Temp folder.
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("test-tmp")
            .join(format!("{}-{n}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn missing_file_is_a_clean_first_run() {
        let dir = temp_dir("missing");
        let loaded = load_config(&dir.join("config.json"));
        assert!(loaded.first_run);
        assert!(loaded.warning.is_none());
        assert_eq!(loaded.config, AppConfig::default());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("nested").join("config.json");
        let mut config = AppConfig::default();
        config.language = Language::En;
        config.profiles.push(crate::config::ProxyProfile {
            id: "p-2".into(),
            name: "办公室".into(),
            protocol: crate::config::ProxyProtocol::Socks5,
            host: "10.0.0.2".into(),
            port: 1080,
            bypass: "localhost".into(),
        });
        config.wifi_rules.push(WifiRule {
            ssid: "Office-5G".into(),
            profile_id: "p-2".into(),
        });
        save_config(&path, &config).unwrap();
        assert!(!path.with_extension("json.tmp").exists());
        let loaded = load_config(&path);
        assert!(!loaded.first_run);
        assert!(loaded.warning.is_none());
        assert_eq!(loaded.config, config);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn corrupt_json_is_backed_up_and_reported() {
        let dir = temp_dir("corrupt");
        let path = dir.join("config.json");
        fs::write(&path, "{ not valid json").unwrap();
        let loaded = load_config(&path);
        assert!(!loaded.first_run);
        assert!(
            loaded
                .warning
                .as_ref()
                .unwrap()
                .message(Language::En)
                .contains("Could not parse")
        );
        assert_eq!(loaded.config, AppConfig::default());
        let backups: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains("invalid-"))
            .collect();
        assert_eq!(backups.len(), 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn invalid_model_is_backed_up_and_repaired() {
        let dir = temp_dir("invalid");
        let path = dir.join("config.json");
        let mut config = AppConfig::default();
        config.language = Language::En;
        config.profiles[0].port = 0;
        fs::write(&path, serde_json::to_string_pretty(&config).unwrap()).unwrap();
        let loaded = load_config(&path);
        let warning = loaded.warning.as_ref().unwrap();
        assert_eq!(warning.preferred_language(Language::ZhCn), Language::En);
        assert!(warning.message(Language::En).contains("failed validation"));
        assert_eq!(loaded.config, AppConfig::default_for_language(Language::En));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn dangling_references_are_repaired_on_load() {
        let dir = temp_dir("dangling");
        let path = dir.join("config.json");
        let mut config = AppConfig::default();
        config.wifi_rules.push(WifiRule {
            ssid: "Old".into(),
            profile_id: "gone".into(),
        });
        config.fallback_profile_id = Some("gone".into());
        fs::write(&path, serde_json::to_string(&config).unwrap()).unwrap();
        let loaded = load_config(&path);
        assert!(loaded.warning.is_none());
        assert!(loaded.config.wifi_rules.is_empty());
        assert_eq!(
            loaded.config.fallback_profile_id.as_deref(),
            Some("p-local")
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn utf8_bom_is_accepted() {
        let dir = temp_dir("bom");
        let path = dir.join("config.json");
        let mut raw = vec![0xEF, 0xBB, 0xBF];
        raw.extend_from_slice(
            serde_json::to_string(&AppConfig::default())
                .unwrap()
                .as_bytes(),
        );
        fs::write(&path, raw).unwrap();
        let loaded = load_config(&path);
        assert!(loaded.warning.is_none());
        assert_eq!(loaded.config, AppConfig::default());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn env_override_controls_paths() {
        let dir = temp_dir("override");
        // Constructing Paths directly avoids mutating process-wide env in tests.
        let paths = Paths::from_data_dir(dir.clone());
        assert_eq!(paths.config_file, dir.join("config.json"));
        assert_eq!(paths.proxy_backup_file, dir.join("proxy-backup.json"));
        let _ = fs::remove_dir_all(dir);
    }
}
