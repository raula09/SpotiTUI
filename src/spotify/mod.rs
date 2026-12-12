//! Spotify Web API client wrapper, PKCE authentication, and rate-limit error types.

pub mod auth;
pub mod client;

use thiserror::Error;

/// Errors returned by Spotify authentication and Web API operations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SpotifyError {
    /// Spotify returned HTTP 429; callers must wait before retrying.
    #[error("Spotify rate limit exceeded; retry after {retry_after_secs}s")]
    RateLimited {
        /// Seconds requested by the `Retry-After` response header.
        retry_after_secs: u64,
    },

    /// Playback control was requested without an active Spotify Connect device.
    #[error("no active Spotify playback device found")]
    NoActiveDevice,

    /// Access token is missing, expired, or rejected with HTTP 401.
    #[error("Spotify authentication required or expired")]
    Unauthorized,

    /// General Spotify Web API or transport error.
    #[error("Spotify API error: {0}")]
    Api(String),
}
