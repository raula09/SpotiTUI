//! Input events, application actions, and key-to-action mapping.

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::app::RequestId;

/// Active keyboard input mode governing how key presses are interpreted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InputMode {
    /// Standard navigation and playback control bindings.
    #[default]
    Normal,
    /// Typing into the search query bar.
    Search,
    /// Viewing the centered help overlay.
    Help,
}

/// Raw terminal or timer events consumed by the main event loop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A keyboard event from the terminal backend.
    Key(KeyEvent),
    /// A periodic UI/progress tick.
    Tick,
    /// A terminal resize notification with `(width, height)`.
    Resize(u16, u16),
}

/// High-level actions dispatched to [`crate::app::App::update`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Move selection up in the active list.
    MoveUp,
    /// Move selection down in the active list.
    MoveDown,
    /// Focus the previous pane.
    FocusPrevPane,
    /// Focus the next pane.
    FocusNextPane,
    /// Confirm selection or submit the search query.
    Select,
    /// Cancel the current mode or clear transient messages.
    Cancel,
    /// Toggle play/pause state.
    TogglePlayback,
    /// Skip to the next track.
    NextTrack,
    /// Skip to the previous track.
    PreviousTrack,
    /// Enter search input mode.
    EnterSearch,
    /// Append a character to the search query.
    SearchInput(char),
    /// Delete the last character from the search query.
    SearchBackspace,
    /// Toggle the help overlay.
    ToggleHelp,
    /// Advance time-based state by one tick.
    Tick,
    /// Update recorded terminal dimensions.
    Resize {
        /// New terminal width in columns.
        width: u16,
        /// New terminal height in rows.
        height: u16,
    },
    /// Exit the application cleanly.
    Quit,
    /// Display a non-fatal status message from a background task.
    StatusMessage(String),
    /// Display an error message from a background task.
    ErrorOccurred(String),
    /// A search request finished successfully with its result `items`.
    SearchCompleted {
        /// Identifier of the search request that produced these results.
        request_id: RequestId,
        /// Search result labels, possibly empty.
        items: Vec<String>,
    },
    /// A search request failed with a human-readable `error`.
    SearchFailed {
        /// Identifier of the search request that failed.
        request_id: RequestId,
        /// Error message to surface in the UI.
        error: String,
    },
}

/// Maps a [`KeyEvent`] in the given [`InputMode`] to an optional [`Action`].
///
/// Key release and repeat events are ignored so actions only fire on key press.
pub fn map_key_event(key: KeyEvent, mode: InputMode) -> Option<Action> {
    if key.kind != KeyEventKind::Press {
        return None;
    }

    if key.modifiers.contains(KeyModifiers::CONTROL) && matches!(key.code, KeyCode::Char('c' | 'C'))
    {
        return Some(Action::Quit);
    }

    let has_ctrl_or_alt = key
        .modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);

    match mode {
        InputMode::Normal => match key.code {
            KeyCode::Char('q') if !has_ctrl_or_alt => Some(Action::Quit),
            KeyCode::Char('j') if !has_ctrl_or_alt => Some(Action::MoveDown),
            KeyCode::Down => Some(Action::MoveDown),
            KeyCode::Char('k') if !has_ctrl_or_alt => Some(Action::MoveUp),
            KeyCode::Up => Some(Action::MoveUp),
            KeyCode::Char('h') if !has_ctrl_or_alt => Some(Action::FocusPrevPane),
            KeyCode::Left => Some(Action::FocusPrevPane),
            KeyCode::Char('l') if !has_ctrl_or_alt => Some(Action::FocusNextPane),
            KeyCode::Right => Some(Action::FocusNextPane),
            KeyCode::Enter => Some(Action::Select),
            KeyCode::Char(' ') if !has_ctrl_or_alt => Some(Action::TogglePlayback),
            KeyCode::Char('n') if !has_ctrl_or_alt => Some(Action::NextTrack),
            KeyCode::Char('p') if !has_ctrl_or_alt => Some(Action::PreviousTrack),
            KeyCode::Char('/') if !has_ctrl_or_alt => Some(Action::EnterSearch),
            KeyCode::Esc => Some(Action::Cancel),
            KeyCode::Char('?') if !has_ctrl_or_alt => Some(Action::ToggleHelp),
            _ => None,
        },
        InputMode::Search => match key.code {
            KeyCode::Esc => Some(Action::Cancel),
            KeyCode::Enter => Some(Action::Select),
            KeyCode::Backspace => Some(Action::SearchBackspace),
            KeyCode::Char(c) if !has_ctrl_or_alt => Some(Action::SearchInput(c)),
            _ => None,
        },
        InputMode::Help => match key.code {
            KeyCode::Esc => Some(Action::Cancel),
            KeyCode::Char('?') if !has_ctrl_or_alt => Some(Action::ToggleHelp),
            KeyCode::Char('q') if !has_ctrl_or_alt => Some(Action::Quit),
            _ => None,
        },
    }
}

/// Maps a raw [`Event`] in the given [`InputMode`] to an optional [`Action`].
pub fn map_event(event: Event, mode: InputMode) -> Option<Action> {
    match event {
        Event::Key(key) => map_key_event(key, mode),
        Event::Tick => Some(Action::Tick),
        Event::Resize(width, height) => Some(Action::Resize { width, height }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn ignores_non_press_key_events() {
        let mut release = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE);
        release.kind = KeyEventKind::Release;
        assert_eq!(map_key_event(release, InputMode::Normal), None);

        let mut repeat = KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE);
        repeat.kind = KeyEventKind::Repeat;
        assert_eq!(map_key_event(repeat, InputMode::Normal), None);
    }

    #[test]
    fn ctrl_c_quits_in_all_modes() {
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(map_key_event(ctrl_c, InputMode::Normal), Some(Action::Quit));
        assert_eq!(map_key_event(ctrl_c, InputMode::Search), Some(Action::Quit));
        assert_eq!(map_key_event(ctrl_c, InputMode::Help), Some(Action::Quit));
    }

    #[test]
    fn normal_mode_bindings() {
        assert_eq!(
            map_key_event(press(KeyCode::Char('q')), InputMode::Normal),
            Some(Action::Quit)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('j')), InputMode::Normal),
            Some(Action::MoveDown)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Down), InputMode::Normal),
            Some(Action::MoveDown)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('k')), InputMode::Normal),
            Some(Action::MoveUp)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Up), InputMode::Normal),
            Some(Action::MoveUp)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('h')), InputMode::Normal),
            Some(Action::FocusPrevPane)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Left), InputMode::Normal),
            Some(Action::FocusPrevPane)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('l')), InputMode::Normal),
            Some(Action::FocusNextPane)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Right), InputMode::Normal),
            Some(Action::FocusNextPane)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Enter), InputMode::Normal),
            Some(Action::Select)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char(' ')), InputMode::Normal),
            Some(Action::TogglePlayback)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('n')), InputMode::Normal),
            Some(Action::NextTrack)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('p')), InputMode::Normal),
            Some(Action::PreviousTrack)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('/')), InputMode::Normal),
            Some(Action::EnterSearch)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Esc), InputMode::Normal),
            Some(Action::Cancel)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('?')), InputMode::Normal),
            Some(Action::ToggleHelp)
        );
    }

    #[test]
    fn search_mode_bindings() {
        assert_eq!(
            map_key_event(press(KeyCode::Char('a')), InputMode::Search),
            Some(Action::SearchInput('a'))
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('q')), InputMode::Search),
            Some(Action::SearchInput('q'))
        );
        assert_eq!(
            map_key_event(press(KeyCode::Backspace), InputMode::Search),
            Some(Action::SearchBackspace)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Enter), InputMode::Search),
            Some(Action::Select)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Esc), InputMode::Search),
            Some(Action::Cancel)
        );
        assert_eq!(
            map_key_event(
                KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL),
                InputMode::Search
            ),
            None
        );
    }

    #[test]
    fn help_mode_bindings() {
        assert_eq!(
            map_key_event(press(KeyCode::Esc), InputMode::Help),
            Some(Action::Cancel)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('?')), InputMode::Help),
            Some(Action::ToggleHelp)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('q')), InputMode::Help),
            Some(Action::Quit)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('j')), InputMode::Help),
            None
        );
    }

    #[test]
    fn map_event_handles_tick_and_resize() {
        assert_eq!(
            map_event(Event::Tick, InputMode::Normal),
            Some(Action::Tick)
        );
        assert_eq!(
            map_event(Event::Resize(120, 40), InputMode::Normal),
            Some(Action::Resize {
                width: 120,
                height: 40
            })
        );
    }
}
