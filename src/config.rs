use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub struct Config {
    pub threads: usize,
    pub proxyless: bool,
    pub timeout_s: u64,
    pub retry: RetryConfig,
    pub checks: Checks,
    pub filters: Filters,
    pub outputs: Outputs,
}

/// Output files, written next to the executable. A relative path resolves against
/// the exe's directory; an absolute path (e.g. one picked via the GUI's browse
/// dialog) is used as-is.
#[derive(Clone, Serialize, Deserialize)]
pub struct Outputs {
    /// All working tokens (valid, filter-pass or not).
    pub worked_enabled: bool,
    pub worked_path: String,
    /// Working tokens that pass the active filters.
    pub matched_enabled: bool,
    pub matched_path: String,
    /// Flagged / locked tokens.
    pub locked_enabled: bool,
    pub locked_path: String,
    /// Dead tokens.
    pub invalid_enabled: bool,
    pub invalid_path: String,
}

impl Default for Outputs {
    fn default() -> Self {
        Self {
            worked_enabled: true,
            worked_path: "tokens-work.txt".into(),
            matched_enabled: true,
            matched_path: "matched.txt".into(),
            locked_enabled: true,
            locked_path: "tokens-locked.txt".into(),
            invalid_enabled: true,
            invalid_path: "invalid.txt".into(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct RetryConfig {
    pub max_attempts: usize,
    pub backoff_s: f64,
    pub max_backoff_s: f64,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Checks {
    pub guilds: bool,
    pub friends: bool,
    pub connections: bool,
    pub billing: bool,
    pub nitro_trial: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Filters {
    pub enabled: bool,
    pub match_mode: String,
    pub require_nitro_trial: bool,
    pub require_nitro: bool,
    pub require_bio: bool,
    pub require_avatar: bool,
    pub require_phone: bool,
    pub require_badges: bool,
    pub require_payment_source: bool,
    pub require_connections: bool,
    pub require_mfa: bool,
    pub require_email_verified: bool,
    pub require_username: bool,
    pub username_patterns: Vec<String>,
    pub min_guilds: i64,
    pub min_friends: i64,
    pub min_age_days: i64,
    pub max_guilds: i64,
    pub max_friends: i64,
    pub max_age_days: i64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            threads: 5,
            proxyless: false,
            timeout_s: 30,
            retry: RetryConfig {
                max_attempts: 5,
                backoff_s: 1.0,
                max_backoff_s: 15.0,
            },
            checks: Checks {
                guilds: true,
                friends: true,
                connections: true,
                billing: true,
                nitro_trial: true,
            },
            filters: Filters {
                enabled: true,
                match_mode: "all".into(),
                require_nitro_trial: false,
                require_nitro: false,
                require_bio: false,
                require_avatar: false,
                require_phone: false,
                require_badges: false,
                require_payment_source: false,
                require_connections: false,
                require_mfa: false,
                require_email_verified: true,
                require_username: false,
                username_patterns: vec!["4l".into()],
                min_guilds: 0,
                min_friends: 0,
                min_age_days: 0,
                max_guilds: 0,
                max_friends: 0,
                max_age_days: -1,
            },
            outputs: Outputs::default(),
        }
    }
}

/// The directory where output files and config are kept.
///
/// For a bare binary this is the folder the binary sits in. When running from a
/// macOS `.app` bundle (`…/Cratex Checker.app/Contents/MacOS/cratex-checker`) the
/// executable itself is buried inside the bundle, so we walk out to the folder that
/// *contains* the `.app` — that's what "next to the app" means to a user.
pub fn exe_dir() -> PathBuf {
    let Ok(exe) = std::env::current_exe() else {
        return PathBuf::from(".");
    };
    if let Some(macos) = exe.parent() {
        if macos.file_name().and_then(|n| n.to_str()) == Some("MacOS") {
            if let Some(contents) = macos.parent() {
                if contents.file_name().and_then(|n| n.to_str()) == Some("Contents") {
                    if let Some(app) = contents.parent() {
                        if app.extension().and_then(|e| e.to_str()) == Some("app") {
                            if let Some(outside) = app.parent() {
                                return outside.to_path_buf();
                            }
                        }
                    }
                }
            }
        }
        return macos.to_path_buf();
    }
    PathBuf::from(".")
}

/// Resolve a configured output path: absolute as-is, relative against the exe dir.
pub fn resolve_output(path: &str) -> PathBuf {
    let p = PathBuf::from(path);
    if p.is_absolute() {
        p
    } else {
        exe_dir().join(p)
    }
}

impl Config {
    fn path() -> PathBuf {
        exe_dir().join("checker-rs.json")
    }

    pub fn load() -> Self {
        fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> anyhow::Result<()> {
        fs::write(Self::path(), serde_json::to_string_pretty(self)?)?;
        Ok(())
    }
}
