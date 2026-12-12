//! Application state and pure Elm/Redux-style reducer logic (`App::update`).

use ratatui::widgets::ListState;

use crate::config::DEFAULT_TICK_RATE_MS;
use crate::event::{Action, InputMode};
use crate::ui::theme::Theme;

/// Advances `state` by `delta` entries with wrap-around over a list of `len` items.
///
/// An empty list clears the selection so rendering never points past the end.
fn step_selection(state: &mut ListState, len: usize, delta: isize) {
    if len == 0 {
        state.select(None);
        return;
    }

    let next_idx = match state.selected() {
        Some(current) => ((current as isize + delta).rem_euclid(len as isize)) as usize,
        None => {
            if delta >= 0 {
                0
            } else {
                len - 1
            }
        }
    };
    state.select(Some(next_idx));
}

/// Focusable UI panes in the main layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pane {
    /// Left library navigation sidebar.
    #[default]
    Library,
    /// Right main content area.
    Main,
}

impl Pane {
    /// Returns the next pane in cyclic order.
    pub fn next(self) -> Self {
        match self {
            Self::Library => Self::Main,
            Self::Main => Self::Library,
        }
    }

    /// Returns the previous pane in cyclic order.
    pub fn prev(self) -> Self {
        match self {
            Self::Library => Self::Main,
            Self::Main => Self::Library,
        }
    }

    /// Returns the human-readable title for the pane.
    pub fn title(self) -> &'static str {
        match self {
            Self::Library => "Library",
            Self::Main => "Main",
        }
    }
}

/// Explicit loading lifecycle for asynchronous data sources.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum LoadState<T> {
    /// No request has been initiated yet.
    #[default]
    Idle,
    /// A request is currently in flight.
    Loading,
    /// Data was loaded successfully.
    Loaded(T),
    /// The request failed with an error message.
    Failed(String),
}

/// Current Spotify playback state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaybackStatus {
    /// No active playback.
    #[default]
    Stopped,
    /// Actively playing audio.
    Playing,
    /// Playback is paused.
    Paused,
}

/// Snapshot of currently playing track metadata and progress.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlaybackState {
    /// Current play/pause/stopped status.
    pub status: PlaybackStatus,
    /// Title of the current track, if any.
    pub track_title: Option<String>,
    /// Artist display string of the current track, if any.
    pub artist: Option<String>,
    /// Current playback position in milliseconds.
    pub progress_ms: u64,
    /// Total track duration in milliseconds.
    pub duration_ms: u64,
}

/// Monotonically increasing identifier used to cancel or ignore stale async results.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RequestId(u64);

impl RequestId {
    /// Returns the underlying numeric identifier.
    pub fn as_u64(self) -> u64 {
        self.0
    }
}

/// Side effects emitted by [`App::update`] to be executed by background tasks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Toggle playback between playing and paused.
    TogglePlayback,
    /// Skip to the next track.
    NextTrack,
    /// Skip to the previous track.
    PreviousTrack,
    /// Execute a search query tagged with a [`RequestId`] for staleness checks.
    RunSearch {
        /// Identifier of this search request.
        request_id: RequestId,
        /// Non-empty trimmed search query.
        query: String,
    },
}

/// Single-owner application state container.
#[derive(Debug, Clone)]
pub struct App {
    /// Whether the main loop should exit after the current iteration.
    pub should_quit: bool,
    /// Currently focused pane.
    pub active_pane: Pane,
    /// Current keyboard input mode.
    pub input_mode: InputMode,
    /// Entries shown in the library navigation sidebar.
    pub library_items: Vec<String>,
    /// Ratatui selection state for the library list.
    pub library_state: ListState,
    /// Loading state of the main content area.
    pub content_state: LoadState<Vec<String>>,
    /// Ratatui selection state for the main content list.
    pub main_state: ListState,
    /// Current playback state shown in the bottom player bar.
    pub playback: PlaybackState,
    /// Live text inside the search bar.
    pub search_query: String,
    /// Identifier of the most recently dispatched search, if any.
    pub active_search_id: Option<RequestId>,
    next_request_id: u64,
    /// Transient informational status message.
    pub status_message: Option<String>,
    /// Transient error message.
    pub error_message: Option<String>,
    /// Last known terminal dimensions `(width, height)`.
    pub terminal_size: (u16, u16),
    /// Active visual theme (honors `NO_COLOR`).
    pub theme: Theme,
    /// Interval in milliseconds between UI/progress ticks.
    pub tick_rate_ms: u64,
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl App {
    /// Creates a new [`App`] with default state and a theme derived from the environment.
    pub fn new() -> Self {
        Self::with_theme(Theme::from_env())
    }

    /// Creates a new [`App`] using an explicit [`Theme`].
    pub fn with_theme(theme: Theme) -> Self {
        let mut library_state = ListState::default();
        library_state.select(Some(0));

        Self {
            should_quit: false,
            active_pane: Pane::Library,
            input_mode: InputMode::Normal,
            library_items: vec![
                "Playlists".to_string(),
                "Liked Songs".to_string(),
                "Albums".to_string(),
                "Artists".to_string(),
            ],
            library_state,
            content_state: LoadState::Idle,
            main_state: ListState::default(),
            playback: PlaybackState::default(),
            search_query: String::new(),
            active_search_id: None,
            next_request_id: 0,
            status_message: None,
            error_message: None,
            terminal_size: (80, 24),
            theme,
            tick_rate_ms: DEFAULT_TICK_RATE_MS,
        }
    }

    /// Overrides the UI/progress tick interval, typically from [`crate::config::Config`].
    pub fn with_tick_rate_ms(mut self, tick_rate_ms: u64) -> Self {
        self.tick_rate_ms = tick_rate_ms;
        self
    }

    /// Pure state transition function that applies `action` and returns any [`Effect`]s.
    pub fn update(&mut self, action: Action) -> Vec<Effect> {
        match action {
            Action::Quit => {
                self.should_quit = true;
                Vec::new()
            }
            Action::MoveDown => {
                self.move_selection(1);
                Vec::new()
            }
            Action::MoveUp => {
                self.move_selection(-1);
                Vec::new()
            }
            Action::FocusNextPane => {
                self.active_pane = self.active_pane.next();
                Vec::new()
            }
            Action::FocusPrevPane => {
                self.active_pane = self.active_pane.prev();
                Vec::new()
            }
            Action::EnterSearch => {
                self.input_mode = InputMode::Search;
                self.error_message = None;
                Vec::new()
            }
            Action::SearchInput(ch) => {
                if self.input_mode == InputMode::Search {
                    self.search_query.push(ch);
                }
                Vec::new()
            }
            Action::SearchBackspace => {
                if self.input_mode == InputMode::Search {
                    self.search_query.pop();
                }
                Vec::new()
            }
            Action::Select => self.handle_select(),
            Action::Cancel => {
                self.handle_cancel();
                Vec::new()
            }
            Action::ToggleHelp => {
                self.input_mode = match self.input_mode {
                    InputMode::Help => InputMode::Normal,
                    InputMode::Normal | InputMode::Search => InputMode::Help,
                };
                Vec::new()
            }
            Action::TogglePlayback => {
                self.playback.status = match self.playback.status {
                    PlaybackStatus::Playing => PlaybackStatus::Paused,
                    PlaybackStatus::Paused | PlaybackStatus::Stopped => PlaybackStatus::Playing,
                };
                vec![Effect::TogglePlayback]
            }
            Action::NextTrack => vec![Effect::NextTrack],
            Action::PreviousTrack => vec![Effect::PreviousTrack],
            Action::StatusMessage(msg) => {
                self.status_message = Some(msg);
                self.error_message = None;
                Vec::new()
            }
            Action::ErrorOccurred(err) => {
                self.error_message = Some(err);
                Vec::new()
            }
            Action::Resize { width, height } => {
                self.terminal_size = (width, height);
                Vec::new()
            }
            Action::SearchCompleted { request_id, items } => {
                if !self.is_current_search(request_id) {
                    return Vec::new();
                }
                self.main_state
                    .select(if items.is_empty() { None } else { Some(0) });
                self.content_state = LoadState::Loaded(items);
                self.error_message = None;
                self.status_message = None;
                Vec::new()
            }
            Action::SearchFailed { request_id, error } => {
                if !self.is_current_search(request_id) {
                    return Vec::new();
                }
                self.main_state.select(None);
                self.content_state = LoadState::Failed(error.clone());
                self.error_message = Some(error);
                Vec::new()
            }
            Action::Tick => {
                if self.playback.status == PlaybackStatus::Playing && self.playback.duration_ms > 0
                {
                    self.playback.progress_ms = self
                        .playback
                        .progress_ms
                        .saturating_add(self.tick_rate_ms)
                        .min(self.playback.duration_ms);
                }
                Vec::new()
            }
        }
    }

    /// Returns `true` if `id` matches the currently active search request.
    pub fn is_current_search(&self, id: RequestId) -> bool {
        self.active_search_id == Some(id)
    }

    /// Returns the currently selected item in the library sidebar, if any.
    pub fn selected_library_item(&self) -> Option<&str> {
        let idx = self.library_state.selected()?;
        self.library_items.get(idx).map(String::as_str)
    }

    /// Returns the currently selected item in the main content list, if any.
    pub fn selected_main_item(&self) -> Option<&str> {
        let LoadState::Loaded(items) = &self.content_state else {
            return None;
        };
        let idx = self.main_state.selected()?;
        items.get(idx).map(String::as_str)
    }

    /// Moves the selection of whichever pane currently has focus.
    fn move_selection(&mut self, delta: isize) {
        match self.active_pane {
            Pane::Library => {
                let len = self.library_items.len();
                step_selection(&mut self.library_state, len, delta);
            }
            Pane::Main => {
                let len = match &self.content_state {
                    LoadState::Loaded(items) => items.len(),
                    _ => {
                        self.main_state.select(None);
                        return;
                    }
                };
                step_selection(&mut self.main_state, len, delta);
            }
        }
    }

    fn handle_select(&mut self) -> Vec<Effect> {
        match self.input_mode {
            InputMode::Search => {
                self.input_mode = InputMode::Normal;
                let trimmed = self.search_query.trim();
                if trimmed.is_empty() {
                    self.active_search_id = None;
                    self.status_message = Some("Search cancelled: empty query".to_string());
                    Vec::new()
                } else {
                    self.next_request_id = self.next_request_id.wrapping_add(1);
                    let request_id = RequestId(self.next_request_id);
                    self.active_search_id = Some(request_id);
                    self.content_state = LoadState::Loading;
                    self.main_state.select(None);
                    vec![Effect::RunSearch {
                        request_id,
                        query: trimmed.to_string(),
                    }]
                }
            }
            InputMode::Normal => {
                self.status_message = Some(match self.active_pane {
                    Pane::Main => match self.selected_main_item() {
                        Some(item) => format!("Selected {item} in Main pane"),
                        None => "No track selected in Main pane".to_string(),
                    },
                    Pane::Library => {
                        let item = self.selected_library_item().unwrap_or("None");
                        format!("Selected {item} in Library pane")
                    }
                });
                Vec::new()
            }
            InputMode::Help => Vec::new(),
        }
    }

    fn handle_cancel(&mut self) {
        match self.input_mode {
            InputMode::Help => {
                self.input_mode = InputMode::Normal;
            }
            InputMode::Search => {
                self.input_mode = InputMode::Normal;
                self.search_query.clear();
                self.active_search_id = None;
            }
            InputMode::Normal => {
                self.error_message = None;
                self.status_message = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_app() -> App {
        App::with_theme(Theme::no_color())
    }

    #[test]
    fn quit_sets_should_quit() {
        let mut app = test_app();
        let effects = app.update(Action::Quit);
        assert!(effects.is_empty());
        assert!(app.should_quit);
    }

    #[test]
    fn library_navigation_wraps_around() {
        let mut app = test_app();
        assert_eq!(app.library_state.selected(), Some(0));

        // Wrap upward from index 0 to last item.
        app.update(Action::MoveUp);
        assert_eq!(app.library_state.selected(), Some(3));
        assert_eq!(app.selected_library_item(), Some("Artists"));

        // Wrap downward from last item back to index 0.
        app.update(Action::MoveDown);
        assert_eq!(app.library_state.selected(), Some(0));
        assert_eq!(app.selected_library_item(), Some("Playlists"));
    }

    #[test]
    fn library_navigation_handles_empty_list_without_panicking() {
        let mut app = test_app();
        app.library_items.clear();
        app.update(Action::MoveDown);
        assert_eq!(app.library_state.selected(), None);
        assert_eq!(app.selected_library_item(), None);

        app.update(Action::MoveUp);
        assert_eq!(app.library_state.selected(), None);
    }

    #[test]
    fn pane_switching_cycles_between_library_and_main() {
        let mut app = test_app();
        assert_eq!(app.active_pane, Pane::Library);

        app.update(Action::FocusNextPane);
        assert_eq!(app.active_pane, Pane::Main);

        app.update(Action::FocusNextPane);
        assert_eq!(app.active_pane, Pane::Library);

        app.update(Action::FocusPrevPane);
        assert_eq!(app.active_pane, Pane::Main);
    }

    #[test]
    fn search_input_backspace_and_submit_emit_request_id() {
        let mut app = test_app();
        app.error_message = Some("old error".to_string());

        app.update(Action::EnterSearch);
        assert_eq!(app.input_mode, InputMode::Search);
        assert_eq!(app.error_message, None);

        // Input outside Search mode is ignored, inside Search mode appends.
        app.update(Action::SearchInput('l'));
        app.update(Action::SearchInput('o'));
        app.update(Action::SearchInput('x'));
        app.update(Action::SearchBackspace);
        app.update(Action::SearchInput('f'));
        app.update(Action::SearchInput('i'));
        assert_eq!(app.search_query, "lofi");

        let effects = app.update(Action::Select);
        assert_eq!(app.input_mode, InputMode::Normal);
        assert_eq!(app.content_state, LoadState::Loading);
        assert_eq!(effects.len(), 1);

        let Effect::RunSearch { request_id, query } = &effects[0] else {
            panic!("expected RunSearch effect");
        };
        assert_eq!(query, "lofi");
        assert!(app.is_current_search(*request_id));
        assert_eq!(request_id.as_u64(), 1);

        // A second search invalidates the first RequestId.
        app.update(Action::EnterSearch);
        app.update(Action::SearchInput('2'));
        let effects2 = app.update(Action::Select);
        let Effect::RunSearch {
            request_id: id2, ..
        } = &effects2[0]
        else {
            panic!("expected RunSearch effect");
        };
        assert!(!app.is_current_search(*request_id));
        assert!(app.is_current_search(*id2));
    }

    #[test]
    fn search_input_ignored_outside_search_mode() {
        let mut app = test_app();
        app.update(Action::SearchInput('a'));
        app.update(Action::SearchBackspace);
        assert!(app.search_query.is_empty());
    }

    #[test]
    fn search_submit_with_empty_query_cancels_cleanly() {
        let mut app = test_app();
        app.update(Action::EnterSearch);
        app.update(Action::SearchInput(' '));
        let effects = app.update(Action::Select);
        assert!(effects.is_empty());
        assert_eq!(app.input_mode, InputMode::Normal);
        assert_eq!(app.active_search_id, None);
        assert!(app.status_message.is_some());
    }

    #[test]
    fn cancel_in_search_clears_query_and_invalidates_active_search() {
        let mut app = test_app();
        app.update(Action::EnterSearch);
        app.update(Action::SearchInput('a'));
        let effects = app.update(Action::Select);
        let Effect::RunSearch { request_id, .. } = effects[0] else {
            panic!("expected RunSearch effect");
        };
        assert!(app.is_current_search(request_id));

        app.update(Action::EnterSearch);
        app.update(Action::Cancel);
        assert_eq!(app.input_mode, InputMode::Normal);
        assert!(app.search_query.is_empty());
        assert!(!app.is_current_search(request_id));
    }

    #[test]
    fn help_toggle_and_esc_close() {
        let mut app = test_app();
        app.update(Action::ToggleHelp);
        assert_eq!(app.input_mode, InputMode::Help);

        app.update(Action::Cancel);
        assert_eq!(app.input_mode, InputMode::Normal);

        app.update(Action::ToggleHelp);
        assert_eq!(app.input_mode, InputMode::Help);
        app.update(Action::ToggleHelp);
        assert_eq!(app.input_mode, InputMode::Normal);
    }

    #[test]
    fn normal_select_and_cancel_clear_messages() {
        let mut app = test_app();
        app.update(Action::Select);
        assert_eq!(
            app.status_message.as_deref(),
            Some("Selected Playlists in Library pane")
        );

        app.update(Action::ErrorOccurred("boom".to_string()));
        assert_eq!(app.error_message.as_deref(), Some("boom"));

        app.update(Action::Cancel);
        assert_eq!(app.status_message, None);
        assert_eq!(app.error_message, None);
    }

    #[test]
    fn playback_actions_toggle_status_and_emit_effects() {
        let mut app = test_app();
        assert_eq!(app.playback.status, PlaybackStatus::Stopped);

        assert_eq!(
            app.update(Action::TogglePlayback),
            vec![Effect::TogglePlayback]
        );
        assert_eq!(app.playback.status, PlaybackStatus::Playing);

        assert_eq!(
            app.update(Action::TogglePlayback),
            vec![Effect::TogglePlayback]
        );
        assert_eq!(app.playback.status, PlaybackStatus::Paused);

        assert_eq!(app.update(Action::NextTrack), vec![Effect::NextTrack]);
        assert_eq!(
            app.update(Action::PreviousTrack),
            vec![Effect::PreviousTrack]
        );
    }

    #[test]
    fn tick_advances_progress_only_while_playing_and_clamps_to_duration() {
        let mut app = test_app();
        app.playback.duration_ms = 400;
        app.playback.progress_ms = 0;

        // Stopped: does not advance.
        app.update(Action::Tick);
        assert_eq!(app.playback.progress_ms, 0);

        // Playing: advances by 250ms, then clamps at 400ms.
        app.playback.status = PlaybackStatus::Playing;
        app.update(Action::Tick);
        assert_eq!(app.playback.progress_ms, 250);

        app.update(Action::Tick);
        assert_eq!(app.playback.progress_ms, 400);
    }

    /// Puts `app` into the Main pane with `items` loaded and `selected` highlighted.
    fn loaded_main(app: &mut App, items: &[&str], selected: Option<usize>) {
        app.active_pane = Pane::Main;
        app.content_state = LoadState::Loaded(items.iter().map(|i| (*i).to_string()).collect());
        app.main_state.select(selected);
    }

    #[test]
    fn search_completed_updates_main_selection_and_content() {
        let mut app = test_app();
        app.update(Action::EnterSearch);
        app.update(Action::SearchInput('x'));
        let effects = app.update(Action::Select);
        let Effect::RunSearch { request_id, .. } = effects[0] else {
            panic!("expected RunSearch effect");
        };
        app.status_message = Some("stale".to_string());
        app.error_message = Some("stale".to_string());

        let effects = app.update(Action::SearchCompleted {
            request_id,
            items: vec!["Track A".to_string(), "Track B".to_string()],
        });

        assert!(effects.is_empty());
        assert_eq!(app.main_state.selected(), Some(0));
        assert_eq!(
            app.content_state,
            LoadState::Loaded(vec!["Track A".to_string(), "Track B".to_string()])
        );
        assert_eq!(app.selected_main_item(), Some("Track A"));
        assert_eq!(app.status_message, None);
        assert_eq!(app.error_message, None);
    }

    #[test]
    fn search_completed_with_empty_results_clears_selection() {
        let mut app = test_app();
        app.update(Action::EnterSearch);
        app.update(Action::SearchInput('x'));
        let effects = app.update(Action::Select);
        let Effect::RunSearch { request_id, .. } = effects[0] else {
            panic!("expected RunSearch effect");
        };

        app.update(Action::SearchCompleted {
            request_id,
            items: Vec::new(),
        });

        assert_eq!(app.main_state.selected(), None);
        assert_eq!(app.content_state, LoadState::Loaded(Vec::new()));
        assert_eq!(app.selected_main_item(), None);
    }

    #[test]
    fn stale_search_completed_is_ignored() {
        let mut app = test_app();
        app.update(Action::EnterSearch);
        app.update(Action::SearchInput('x'));
        let effects = app.update(Action::Select);
        let Effect::RunSearch { request_id, .. } = effects[0] else {
            panic!("expected RunSearch effect");
        };

        // A newer search supersedes the first request.
        app.update(Action::EnterSearch);
        app.update(Action::SearchInput('y'));
        app.update(Action::Select);
        let loading_state = app.content_state.clone();

        let effects = app.update(Action::SearchCompleted {
            request_id,
            items: vec!["Stale".to_string()],
        });

        assert!(effects.is_empty());
        assert_eq!(app.content_state, loading_state);
        assert_eq!(app.main_state.selected(), None);
    }

    #[test]
    fn search_failed_records_error_and_clears_selection() {
        let mut app = test_app();
        app.update(Action::EnterSearch);
        app.update(Action::SearchInput('x'));
        let effects = app.update(Action::Select);
        let Effect::RunSearch { request_id, .. } = effects[0] else {
            panic!("expected RunSearch effect");
        };
        app.main_state.select(Some(2));

        let effects = app.update(Action::SearchFailed {
            request_id,
            error: "boom".to_string(),
        });

        assert!(effects.is_empty());
        assert_eq!(app.main_state.selected(), None);
        assert_eq!(app.content_state, LoadState::Failed("boom".to_string()));
        assert_eq!(app.error_message.as_deref(), Some("boom"));
    }

    #[test]
    fn stale_search_failed_is_ignored() {
        let mut app = test_app();
        app.update(Action::EnterSearch);
        app.update(Action::SearchInput('x'));
        let effects = app.update(Action::Select);
        let Effect::RunSearch { request_id, .. } = effects[0] else {
            panic!("expected RunSearch effect");
        };
        app.update(Action::EnterSearch);
        app.update(Action::SearchInput('y'));
        app.update(Action::Select);

        let effects = app.update(Action::SearchFailed {
            request_id,
            error: "boom".to_string(),
        });

        assert!(effects.is_empty());
        assert_eq!(app.content_state, LoadState::Loading);
        assert_eq!(app.error_message, None);
    }

    #[test]
    fn main_pane_navigation_wraps_and_leaves_library_untouched() {
        let mut app = test_app();
        loaded_main(&mut app, &["A", "B", "C"], Some(0));
        let library_selection = app.library_state.selected();

        app.update(Action::MoveUp);
        assert_eq!(app.main_state.selected(), Some(2));

        app.update(Action::MoveDown);
        assert_eq!(app.main_state.selected(), Some(0));

        app.update(Action::MoveDown);
        assert_eq!(app.main_state.selected(), Some(1));
        assert_eq!(app.library_state.selected(), library_selection);
    }

    #[test]
    fn main_pane_navigation_selects_edges_when_nothing_is_selected() {
        let mut app = test_app();
        loaded_main(&mut app, &["A", "B"], None);

        app.update(Action::MoveDown);
        assert_eq!(app.main_state.selected(), Some(0));

        app.main_state.select(None);
        app.update(Action::MoveUp);
        assert_eq!(app.main_state.selected(), Some(1));
    }

    #[test]
    fn main_pane_navigation_handles_empty_and_unloaded_content() {
        let mut app = test_app();
        loaded_main(&mut app, &[], Some(0));
        app.update(Action::MoveDown);
        assert_eq!(app.main_state.selected(), None);

        loaded_main(&mut app, &["A"], Some(0));
        app.content_state = LoadState::Loading;
        app.update(Action::MoveUp);
        assert_eq!(app.main_state.selected(), None);

        app.content_state = LoadState::Failed("nope".to_string());
        app.update(Action::MoveDown);
        assert_eq!(app.main_state.selected(), None);
    }

    #[test]
    fn select_in_main_pane_reports_selected_item_or_absence() {
        let mut app = test_app();
        loaded_main(&mut app, &["Track A", "Track B"], Some(1));

        app.update(Action::Select);
        assert_eq!(
            app.status_message.as_deref(),
            Some("Selected Track B in Main pane")
        );

        app.main_state.select(None);
        app.update(Action::Select);
        assert_eq!(
            app.status_message.as_deref(),
            Some("No track selected in Main pane")
        );
    }

    #[test]
    fn custom_tick_rate_advances_progress_and_clamps() {
        let mut app = test_app().with_tick_rate_ms(1000);
        assert_eq!(app.tick_rate_ms, 1000);
        app.playback.status = PlaybackStatus::Playing;
        app.playback.duration_ms = 1500;

        app.update(Action::Tick);
        assert_eq!(app.playback.progress_ms, 1000);

        app.update(Action::Tick);
        assert_eq!(app.playback.progress_ms, 1500);
    }

    #[test]
    fn default_tick_rate_comes_from_config_default() {
        assert_eq!(test_app().tick_rate_ms, crate::config::DEFAULT_TICK_RATE_MS);
    }

    #[test]
    fn resize_and_status_messages_update_state() {
        let mut app = test_app();
        app.update(Action::Resize {
            width: 120,
            height: 40,
        });
        assert_eq!(app.terminal_size, (120, 40));

        app.update(Action::ErrorOccurred("err".to_string()));
        app.update(Action::StatusMessage("ok".to_string()));
        assert_eq!(app.status_message.as_deref(), Some("ok"));
        assert_eq!(app.error_message, None);
    }
}
