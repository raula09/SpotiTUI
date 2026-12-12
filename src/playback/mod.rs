//! Playback backend trait and Web API / optional native playback implementations.

/// Small trait decoupling playback control from the rest of the application so
/// Web-API-only builds compile cleanly without `librespot`.
pub trait PlaybackBackend: Send + Sync {
    /// Human-readable backend name.
    fn name(&self) -> &'static str;

    /// Returns `true` if this backend is ready to accept playback commands.
    fn is_available(&self) -> bool;
}

/// Playback backend that controls Spotify Connect devices via the Spotify Web API.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct WebApiPlayback;

impl PlaybackBackend for WebApiPlayback {
    fn name(&self) -> &'static str {
        "spotify-web-api"
    }

    fn is_available(&self) -> bool {
        true
    }
}

/// Optional native Spotify Connect playback backend (via `librespot` when wired).
#[cfg(feature = "native-playback")]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct NativePlayback;

#[cfg(feature = "native-playback")]
impl PlaybackBackend for NativePlayback {
    fn name(&self) -> &'static str {
        "librespot-native"
    }

    fn is_available(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_api_playback_reports_name_and_availability() {
        let backend = WebApiPlayback;
        assert_eq!(backend.name(), "spotify-web-api");
        assert!(backend.is_available());
    }

    #[cfg(feature = "native-playback")]
    #[test]
    fn native_playback_reports_name() {
        let backend = NativePlayback;
        assert_eq!(backend.name(), "librespot-native");
        assert!(!backend.is_available());
    }
}
