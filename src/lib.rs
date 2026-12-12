//! `spotitui` — a fast, keyboard-first terminal user interface (TUI) Spotify client.
//!
//! The architecture follows a unidirectional Elm/Redux-style loop:
//! - [`event`] maps raw terminal events into [`event::Action`] values.
//! - [`app`] owns application state and performs pure state transitions in [`app::App::update`].
//! - [`ui`] renders [`app::App`] state purely with `ratatui` without I/O or network calls.
//! - [`config`], [`spotify`], [`playback`], and [`util`] provide configuration, API types,
//!   playback backends, and terminal text sanitization utilities.

pub mod app;
pub mod config;
pub mod event;
pub mod playback;
pub mod spotify;
pub mod ui;
pub mod util;
