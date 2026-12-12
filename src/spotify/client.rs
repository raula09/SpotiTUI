//! Spotify Web API client wrapper.

use crate::spotify::auth::AuthConfig;

/// Asynchronous Spotify Web API client holding PKCE [`AuthConfig`].
#[derive(Debug, Clone)]
pub struct SpotifyClient {
    auth: AuthConfig,
}

impl SpotifyClient {
    /// Creates a new [`SpotifyClient`] configured with the given [`AuthConfig`].
    pub fn new(auth: AuthConfig) -> Self {
        Self { auth }
    }

    /// Returns a reference to the client's PKCE [`AuthConfig`].
    pub fn auth_config(&self) -> &AuthConfig {
        &self.auth
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_stores_auth_config() {
        let auth = AuthConfig::new("test-client");
        let client = SpotifyClient::new(auth.clone());
        assert_eq!(client.auth_config(), &auth);
    }
}
