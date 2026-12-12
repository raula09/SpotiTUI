//! Spotify Authorization Code with PKCE configuration and token storage abstractions.

use crate::config::DEFAULT_REDIRECT_URI;
use crate::spotify::SpotifyError;

/// Minimum OAuth scopes needed for browsing library, search, and playback control.
pub const DEFAULT_SCOPES: &[&str] = &[
    "user-read-playback-state",
    "user-modify-playback-state",
    "user-read-currently-playing",
    "user-library-read",
    "playlist-read-private",
];

/// Configuration for Spotify Authorization Code flow with PKCE.
///
/// Uses a public client ID and a loopback redirect URI; client secrets are never
/// embedded or stored by `spotitui`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthConfig {
    /// Spotify application client ID.
    pub client_id: String,
    /// Loopback redirect URI (for example `http://127.0.0.1:8888/callback`).
    pub redirect_uri: String,
    /// Requested OAuth scopes.
    pub scopes: Vec<String>,
}

impl AuthConfig {
    /// Creates an [`AuthConfig`] with default loopback redirect URI and minimal scopes.
    pub fn new(client_id: impl Into<String>) -> Self {
        Self {
            client_id: client_id.into(),
            redirect_uri: DEFAULT_REDIRECT_URI.to_string(),
            scopes: DEFAULT_SCOPES.iter().map(|s| (*s).to_string()).collect(),
        }
    }
}

/// Abstract storage for persisting Spotify OAuth refresh tokens securely.
///
/// Implementations store tokens in the OS keyring when available or fall back to
/// an owner-only (0600) file in the platform data directory.
pub trait TokenStorage: Send + Sync {
    /// Loads a previously persisted refresh token, if one exists.
    fn load_refresh_token(&self) -> Result<Option<String>, SpotifyError>;

    /// Persists a refresh token securely.
    fn save_refresh_token(&self, refresh_token: &str) -> Result<(), SpotifyError>;

    /// Removes any stored refresh token.
    fn delete_refresh_token(&self) -> Result<(), SpotifyError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_config_uses_pkce_defaults_without_client_secret() {
        let cfg = AuthConfig::new("client-123");
        assert_eq!(cfg.client_id, "client-123");
        assert_eq!(cfg.redirect_uri, DEFAULT_REDIRECT_URI);
        assert!(!cfg.scopes.is_empty());
    }
}
