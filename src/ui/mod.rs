//! Pure terminal UI rendering for `spotitui`.
//!
//! No I/O, no network requests, and no application state mutation happen here
//! (aside from `ratatui` widget scroll/selection state such as `ListState`).

pub mod layout;
pub mod theme;
pub mod widgets;

use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, Paragraph, Wrap};
use ratatui::Frame;

use crate::app::{App, LoadState, Pane};
use crate::event::InputMode;
use crate::ui::layout::AppLayout;
use crate::util::{sanitize_text, truncate_display};

/// Minimum terminal width required to render the full interface.
pub const MIN_WIDTH: u16 = 40;

/// Minimum terminal height required to render the full interface.
pub const MIN_HEIGHT: u16 = 12;

/// Key hint bar displayed at the bottom of the screen.
const KEY_HINT_BAR: &str =
    "j/k: move | h/l: pane | /: search | Space: play/pause | ?: help | q: quit";

/// Renders the full `spotitui` interface into `frame` from `app`.
pub fn draw(app: &mut App, frame: &mut Frame) {
    let area = frame.area();
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        draw_too_small(app, frame, area);
        return;
    }

    let layout = AppLayout::compute(area);
    draw_header(app, frame, layout.header);
    draw_sidebar(app, frame, layout.sidebar);
    draw_main(app, frame, layout.main);
    widgets::playback_bar::render(frame, layout.player, &app.playback, &app.theme);
    draw_footer(app, frame, layout.footer);

    if app.input_mode == InputMode::Help {
        draw_help_overlay(app, frame, area);
    }
}

fn draw_too_small(app: &App, frame: &mut Frame, area: Rect) {
    let msg = format!(
        "Terminal too small ({}x{}). Minimum: {}x{}.",
        area.width, area.height, MIN_WIDTH, MIN_HEIGHT
    );
    let text = Paragraph::new(truncate_display(&msg, usize::from(area.width)))
        .alignment(Alignment::Center)
        .style(app.theme.error)
        .wrap(Wrap { trim: true });

    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Fill(1),
            Constraint::Length(2),
            Constraint::Fill(1),
        ])
        .split(area);
    frame.render_widget(text, vertical[1]);
}

fn draw_header(app: &App, frame: &mut Frame, area: Rect) {
    let (title, border_style, text) = if app.input_mode == InputMode::Search {
        let query = sanitize_text(&app.search_query);
        (
            " Search (Enter to run, Esc to cancel) ",
            app.theme.border_active,
            format!("/ {query}_"),
        )
    } else {
        let query_hint = if app.search_query.is_empty() {
            "Press '/' to search".to_string()
        } else {
            format!("Last search: {}", sanitize_text(&app.search_query))
        };
        (
            " SpotiTUI ",
            app.theme.border,
            format!("SpotiTUI — {query_hint}"),
        )
    };

    let max_text = usize::from(area.width.saturating_sub(2));
    let header = Paragraph::new(truncate_display(&text, max_text))
        .style(app.theme.title)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(title)
                .border_style(border_style),
        );
    frame.render_widget(header, area);
}

fn draw_sidebar(app: &mut App, frame: &mut Frame, area: Rect) {
    let border_style = if app.active_pane == Pane::Library {
        app.theme.border_active
    } else {
        app.theme.border
    };

    let item_width = usize::from(area.width.saturating_sub(4));
    let items: Vec<ListItem<'_>> = app
        .library_items
        .iter()
        .map(|item| ListItem::new(truncate_display(item, item_width)))
        .collect();

    let list = List::new(items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(" Library ")
                .border_style(border_style),
        )
        .highlight_style(app.theme.highlight)
        .highlight_symbol("> ");

    frame.render_stateful_widget(list, area, &mut app.library_state);
}

fn draw_main(app: &mut App, frame: &mut Frame, area: Rect) {
    let border_style = if app.active_pane == Pane::Main {
        app.theme.border_active
    } else {
        app.theme.border
    };

    let title = format!(" {} ", app.selected_library_item().unwrap_or("Browse"));
    let block = Block::default()
        .borders(Borders::ALL)
        .title(truncate_display(
            &title,
            usize::from(area.width.saturating_sub(2)),
        ))
        .border_style(border_style);

    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.width == 0 || inner.height == 0 {
        return;
    }

    let body = match draw_status_banner(app, frame, inner) {
        Some(body) => body,
        None => return,
    };
    if body.width == 0 || body.height == 0 {
        return;
    }

    let max_width = usize::from(body.width);
    match &app.content_state {
        LoadState::Loaded(items) if !items.is_empty() => {
            let list_items: Vec<ListItem<'_>> = items
                .iter()
                .map(|item| ListItem::new(truncate_display(item, max_width.saturating_sub(2))))
                .collect();
            let list = List::new(list_items)
                .highlight_style(app.theme.highlight)
                .highlight_symbol("> ");
            frame.render_stateful_widget(list, body, &mut app.main_state);
        }
        state => {
            let line = match state {
                LoadState::Idle => Line::from(Span::styled(
                    truncate_display(
                        "Select a library section or press '/' to search Spotify.",
                        max_width,
                    ),
                    app.theme.muted,
                )),
                LoadState::Loading => Line::from(Span::styled(
                    truncate_display("Loading...", max_width),
                    app.theme.title,
                )),
                LoadState::Loaded(_) => Line::from(Span::styled(
                    truncate_display("No items found.", max_width),
                    app.theme.muted,
                )),
                LoadState::Failed(reason) => Line::from(Span::styled(
                    truncate_display(&format!("Failed to load: {reason}"), max_width),
                    app.theme.error,
                )),
            };
            frame.render_widget(Paragraph::new(line).wrap(Wrap { trim: false }), body);
        }
    }
}

/// Renders the one-line status/error banner at the top of `inner`, if any message is set.
///
/// Returns the remaining body area, or `None` when `inner` consists solely of the banner
/// row (so callers must not render a body).
fn draw_status_banner(app: &App, frame: &mut Frame, inner: Rect) -> Option<Rect> {
    let (text, style) = match (&app.error_message, &app.status_message) {
        (Some(err), _) => (format!("Error: {err}"), app.theme.error),
        (None, Some(status)) => (status.clone(), app.theme.accent),
        (None, None) => return Some(inner),
    };

    let banner_area = Rect { height: 1, ..inner };
    let banner = Paragraph::new(truncate_display(&text, usize::from(inner.width))).style(style);
    frame.render_widget(banner, banner_area);

    if inner.height == 1 {
        return None;
    }

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Min(0)])
        .split(inner);
    Some(rows[1])
}

fn draw_footer(app: &App, frame: &mut Frame, area: Rect) {
    let hints = truncate_display(KEY_HINT_BAR, usize::from(area.width));
    let footer = Paragraph::new(hints).style(app.theme.muted);
    frame.render_widget(footer, area);
}

fn draw_help_overlay(app: &App, frame: &mut Frame, area: Rect) {
    let popup = centered_rect(70, 70, area);
    frame.render_widget(Clear, popup);

    let help_lines = vec![
        Line::from(Span::styled("Keyboard Shortcuts", app.theme.title)),
        Line::from(""),
        Line::from("  j / Down       Move selection down"),
        Line::from("  k / Up         Move selection up"),
        Line::from("  h / Left       Focus previous pane"),
        Line::from("  l / Right      Focus next pane"),
        Line::from("  Enter          Select item / submit search"),
        Line::from("  Space          Play / pause playback"),
        Line::from("  n / p          Next / previous track"),
        Line::from("  /              Search"),
        Line::from("  Esc            Cancel / close overlay"),
        Line::from("  ?              Toggle this help overlay"),
        Line::from("  q / Ctrl+c     Quit"),
    ];

    let modal = Paragraph::new(help_lines)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(" Help (Esc or ? to close) ")
                .border_style(app.theme.border_active),
        )
        .wrap(Wrap { trim: false });

    frame.render_widget(modal, popup);
}

/// Computes a centered rectangle occupying `(percent_x%, percent_y%)` of `area`.
fn centered_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(area);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(vertical[1])[1]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Action;
    use crate::ui::theme::Theme;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    fn buffer_to_string(terminal: &Terminal<TestBackend>) -> String {
        let buf = terminal.backend().buffer();
        let mut out = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                out.push_str(buf[(x, y)].symbol());
            }
            out.push('\n');
        }
        out
    }

    #[test]
    fn draw_normal_80x24_renders_panes_player_and_hints() {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).expect("create test terminal");
        let mut app = App::with_theme(Theme::no_color());

        terminal
            .draw(|frame| draw(&mut app, frame))
            .expect("draw 80x24");

        let rendered = buffer_to_string(&terminal);
        assert!(rendered.contains("Library"));
        assert!(rendered.contains("Playlists"));
        assert!(rendered.contains("Playback"));
        assert!(rendered.contains("q: quit"));
    }

    #[test]
    fn draw_small_terminal_shows_too_small_message_without_panicking() {
        let backend = TestBackend::new(20, 6);
        let mut terminal = Terminal::new(backend).expect("create test terminal");
        let mut app = App::with_theme(Theme::no_color());

        terminal
            .draw(|frame| draw(&mut app, frame))
            .expect("draw 20x6");

        let rendered = buffer_to_string(&terminal);
        assert!(rendered.contains("Terminal too small"));
    }

    #[test]
    fn draw_search_mode_renders_search_bar_with_query() {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).expect("create test terminal");
        let mut app = App::with_theme(Theme::no_color());
        app.update(Action::EnterSearch);
        app.update(Action::SearchInput('d'));
        app.update(Action::SearchInput('a'));
        app.update(Action::SearchInput('f'));
        app.update(Action::SearchInput('t'));

        terminal
            .draw(|frame| draw(&mut app, frame))
            .expect("draw search mode");

        let rendered = buffer_to_string(&terminal);
        assert!(rendered.contains("Search"));
        assert!(rendered.contains("/ daft_"));
    }

    #[test]
    fn draw_help_overlay_renders_shortcuts_modal() {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).expect("create test terminal");
        let mut app = App::with_theme(Theme::no_color());
        app.update(Action::ToggleHelp);

        terminal
            .draw(|frame| draw(&mut app, frame))
            .expect("draw help overlay");

        let rendered = buffer_to_string(&terminal);
        assert!(rendered.contains("Help"));
        assert!(rendered.contains("Keyboard Shortcuts"));
        assert!(rendered.contains("Toggle this help overlay"));
    }

    #[test]
    fn draw_header_shows_spotitui_title() {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).expect("create test terminal");
        let mut app = App::with_theme(Theme::no_color());

        terminal
            .draw(|frame| draw(&mut app, frame))
            .expect("draw header");

        let rendered = buffer_to_string(&terminal);
        assert!(rendered.contains("SpotiTUI"));
    }

    #[test]
    fn draw_loaded_items_renders_stateful_list_with_highlight() {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).expect("create test terminal");
        let mut app = App::with_theme(Theme::no_color());
        app.content_state = LoadState::Loaded(vec!["Track A".to_string(), "Track B".to_string()]);
        app.main_state.select(Some(1));

        terminal
            .draw(|frame| draw(&mut app, frame))
            .expect("draw loaded list");

        let rendered = buffer_to_string(&terminal);
        assert!(rendered.contains("Track A"));
        assert!(rendered.contains("> Track B"));
    }

    #[test]
    fn draw_renders_error_and_status_banners() {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).expect("create test terminal");
        let mut app = App::with_theme(Theme::no_color());

        app.error_message = Some("network down".to_string());
        terminal
            .draw(|frame| draw(&mut app, frame))
            .expect("draw error banner");
        assert!(buffer_to_string(&terminal).contains("Error: network down"));

        app.error_message = None;
        app.status_message = Some("all good".to_string());
        terminal
            .draw(|frame| draw(&mut app, frame))
            .expect("draw status banner");
        assert!(buffer_to_string(&terminal).contains("all good"));
    }

    #[test]
    fn status_banner_occupies_entire_single_row_area() {
        let backend = TestBackend::new(20, 4);
        let mut terminal = Terminal::new(backend).expect("create test terminal");
        let mut app = App::with_theme(Theme::no_color());
        app.status_message = Some("msg".to_string());

        let mut body = Some(Rect::new(0, 0, 20, 4));
        terminal
            .draw(|frame| {
                body = draw_status_banner(&app, frame, Rect::new(0, 0, 20, 1));
            })
            .expect("draw single-row banner");

        assert_eq!(body, None);
        assert!(buffer_to_string(&terminal).contains("msg"));
    }

    #[test]
    fn status_banner_returns_body_below_banner() {
        let backend = TestBackend::new(20, 4);
        let mut terminal = Terminal::new(backend).expect("create test terminal");
        let mut app = App::with_theme(Theme::no_color());
        app.status_message = Some("msg".to_string());

        let mut body = None;
        terminal
            .draw(|frame| {
                body = draw_status_banner(&app, frame, Rect::new(0, 0, 20, 4));
            })
            .expect("draw banner");

        let body = body.expect("body area should remain");
        assert_eq!(body.height, 3);
        assert_eq!(body.y, 1);
    }

    #[test]
    fn draw_renders_all_load_states_safely() {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).expect("create test terminal");
        let mut app = App::with_theme(Theme::no_color());

        for state in [
            LoadState::Idle,
            LoadState::Loading,
            LoadState::Loaded(vec!["Track A".to_string()]),
            LoadState::Failed("Network timeout".to_string()),
        ] {
            app.content_state = state;
            terminal
                .draw(|frame| draw(&mut app, frame))
                .expect("draw load state");
        }
    }
}
