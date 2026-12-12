//! Configuration loading, defaults, and validation for `spotitui`.

use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Default loopback redirect URI required by Spotify PKCE authentication.
pub const DEFAULT_REDIRECT_URI: &str = "http://127.0.0.1:8888/callback";

/// Default UI/playback tick interval in milliseconds.
pub const DEFAULT_TICK_RATE_MS: u64 = 250;

/// Errors produced while loading or validating `spotitui` configuration.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// Failed to read the configuration file from disk.
    #[error("failed to read config file '{}': {source}", path.display())]
    Io {
        /// Path to the config file.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },

    /// Failed to parse TOML syntax or field types.
    #[error("invalid TOML in config file '{}': {source}", path.display())]
    Parse {
        /// Path to the config file.
        path: PathBuf,
        /// Underlying TOML deserialization error.
        #[source]
        source: toml::de::Error,
    },

    /// A parsed configuration value violated domain invariants.
    #[error("invalid config value in '{}' for key '{key}': {message}", path.display())]
    InvalidValue {
        /// Path to the config file.
        path: PathBuf,
        /// Name of the offending configuration key.
        key: &'static str,
        /// Description of why the value is invalid.
        message: String,
    },
}

/// Application configuration loaded from `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Optional user-provided Spotify application client ID.
    pub client_id: Option<String>,
    /// OAuth loopback redirect URI.
    pub redirect_uri: String,
    /// Interval in milliseconds between UI/progress ticks.
    pub tick_rate_ms: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            client_id: None,
            redirect_uri: DEFAULT_REDIRECT_URI.to_string(),
            tick_rate_ms: DEFAULT_TICK_RATE_MS,
        }
    }
}

impl Config {
    /// Parses and validates a [`Config`] from TOML `contents`, attributing errors to `path`.
    pub fn load_from_str(contents: &str, path: &Path) -> Result<Self, ConfigError> {
        let cfg: Self = toml::from_str(contents).map_err(|source| ConfigError::Parse {
            path: path.to_path_buf(),
            source,
        })?;
        cfg.validate(path)?;
        Ok(cfg)
    }

    /// Loads and validates a [`Config`] from `path`.
    ///
    /// Returns [`Config::default`] when `path` does not exist. Malformed TOML or
    /// invalid values always return an error rather than falling back silently.
    pub fn load_from_path(path: &Path) -> Result<Self, ConfigError> {
        match std::fs::read_to_string(path) {
            Ok(contents) => Self::load_from_str(&contents, path),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(source) => Err(ConfigError::Io {
                path: path.to_path_buf(),
                source,
            }),
        }
    }

    /// Loads and validates a [`Config`] from an explicitly requested `path`.
    ///
    /// Unlike [`Config::load_from_path`], a missing file is an error: an explicit
    /// `--config` / `SPOTITUI_CONFIG` path must exist, so typos never silently fall
    /// back to built-in defaults.
    pub fn load_required_from_path(path: &Path) -> Result<Self, ConfigError> {
        let contents = std::fs::read_to_string(path).map_err(|source| ConfigError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Self::load_from_str(&contents, path)
    }

    /// Returns the default platform-specific path to `config.toml`, if resolvable.
    pub fn default_path() -> Option<PathBuf> {
        ProjectDirs::from("", "", "spotitui").map(|dirs| dirs.config_dir().join("config.toml"))
    }

    fn validate(&self, path: &Path) -> Result<(), ConfigError> {
        if self.tick_rate_ms == 0 {
            return Err(ConfigError::InvalidValue {
                path: path.to_path_buf(),
                key: "tick_rate_ms",
                message: "must be greater than 0".to_string(),
            });
        }
        if let Some(id) = &self.client_id {
            if id.trim().is_empty() {
                return Err(ConfigError::InvalidValue {
                    path: path.to_path_buf(),
                    key: "client_id",
                    message: "must not be empty if specified".to_string(),
                });
            }
        }
        if self.redirect_uri.trim().is_empty() {
            return Err(ConfigError::InvalidValue {
                path: path.to_path_buf(),
                key: "redirect_uri",
                message: "must not be empty".to_string(),
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_values_match_spec() {
        let cfg = Config::default();
        assert_eq!(cfg.client_id, None);
        assert_eq!(cfg.redirect_uri, "http://127.0.0.1:8888/callback");
        assert_eq!(cfg.tick_rate_ms, 250);
    }

    #[test]
    fn load_from_str_parses_valid_toml_and_applies_defaults() {
        let toml = r#"
client_id = "my-client-id"
tick_rate_ms = 500
"#;
        let cfg =
            Config::load_from_str(toml, Path::new("config.toml")).expect("valid TOML should load");
        assert_eq!(cfg.client_id.as_deref(), Some("my-client-id"));
        assert_eq!(cfg.redirect_uri, DEFAULT_REDIRECT_URI);
        assert_eq!(cfg.tick_rate_ms, 500);
    }

    #[test]
    fn load_from_str_rejects_malformed_toml() {
        let err = Config::load_from_str("tick_rate_ms = [broken", Path::new("bad.toml"))
            .expect_err("malformed TOML must fail");
        assert!(matches!(err, ConfigError::Parse { .. }));
        assert!(err.to_string().contains("bad.toml"));
    }

    #[test]
    fn load_from_str_rejects_zero_tick_rate_ms() {
        let err = Config::load_from_str("tick_rate_ms = 0\n", Path::new("zero.toml"))
            .expect_err("zero tick_rate_ms must fail validation");
        assert!(matches!(
            err,
            ConfigError::InvalidValue {
                key: "tick_rate_ms",
                ..
            }
        ));
        assert!(err.to_string().contains("zero.toml"));
        assert!(err.to_string().contains("tick_rate_ms"));
    }

    #[test]
    fn load_from_path_returns_default_when_missing() {
        let missing = Path::new("/nonexistent/spotitui-test/does-not-exist.toml");
        let cfg = Config::load_from_path(missing).expect("missing file should yield default");
        assert_eq!(cfg, Config::default());
    }

    #[test]
    fn load_from_str_rejects_unknown_keys() {
        let err = Config::load_from_str("tick_rate = 500\n", Path::new("unknown.toml"))
            .expect_err("unknown keys must be rejected");
        assert!(matches!(err, ConfigError::Parse { .. }));
        assert!(err.to_string().contains("unknown.toml"));
        assert!(err.to_string().contains("tick_rate"));
    }

    #[test]
    fn load_from_str_rejects_empty_redirect_uri() {
        let err = Config::load_from_str("redirect_uri = \"  \"\n", Path::new("redirect.toml"))
            .expect_err("empty redirect_uri must fail validation");
        assert!(matches!(
            err,
            ConfigError::InvalidValue {
                key: "redirect_uri",
                ..
            }
        ));
        assert!(err.to_string().contains("redirect.toml"));
    }

    #[test]
    fn load_from_str_rejects_whitespace_client_id() {
        let err = Config::load_from_str("client_id = \"   \"\n", Path::new("client.toml"))
            .expect_err("whitespace client_id must fail validation");
        assert!(matches!(
            err,
            ConfigError::InvalidValue {
                key: "client_id",
                ..
            }
        ));
        assert!(err.to_string().contains("client.toml"));
        assert!(err.to_string().contains("must not be empty if specified"));
    }

    /// Builds a unique path under the system temp directory so parallel test runs never collide.
    fn unique_temp_path(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "spotitui-config-test-{}-{nanos}-{name}",
            std::process::id()
        ))
    }

    #[test]
    fn load_from_path_reads_valid_temp_file() {
        let path = unique_temp_path("valid.toml");
        std::fs::write(&path, "tick_rate_ms = 1000\n").expect("write temp config");
        let result = Config::load_from_path(&path);
        let _ = std::fs::remove_file(&path);

        let cfg = result.expect("valid temp config should load");
        assert_eq!(cfg.tick_rate_ms, 1000);
        assert_eq!(cfg.redirect_uri, DEFAULT_REDIRECT_URI);
    }

    #[test]
    fn load_from_path_reports_invalid_temp_file() {
        let path = unique_temp_path("invalid.toml");
        std::fs::write(&path, "tick_rate_ms = 0\n").expect("write temp config");
        let result = Config::load_from_path(&path);
        let _ = std::fs::remove_file(&path);

        let err = result.expect_err("zero tick_rate_ms must fail validation");
        assert!(matches!(
            err,
            ConfigError::InvalidValue {
                key: "tick_rate_ms",
                ..
            }
        ));
    }

    #[test]
    fn load_required_from_path_fails_when_missing() {
        let missing = unique_temp_path("missing.toml");
        let err = Config::load_required_from_path(&missing)
            .expect_err("explicit missing config must be an error");
        assert!(matches!(err, ConfigError::Io { .. }));
        assert!(err.to_string().contains("missing.toml"));
    }

    #[test]
    fn load_required_from_path_reads_existing_file() {
        let path = unique_temp_path("required.toml");
        std::fs::write(&path, "client_id = \"abc\"\n").expect("write temp config");
        let result = Config::load_required_from_path(&path);
        let _ = std::fs::remove_file(&path);

        let cfg = result.expect("existing explicit config should load");
        assert_eq!(cfg.client_id.as_deref(), Some("abc"));
    }
}
