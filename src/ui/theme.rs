//! Color theme definitions with `NO_COLOR` and non-truecolor degradation support.

use ratatui::style::{Color, Modifier, Style};

/// Visual styling tokens used across all `spotitui` widgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    /// Default style for inactive pane borders.
    pub border: Style,
    /// Style for the currently focused pane border.
    pub border_active: Style,
    /// Style for the selected item in a list.
    pub highlight: Style,
    /// Style for section titles and headings.
    pub title: Style,
    /// Style for secondary / muted metadata and hints.
    pub muted: Style,
    /// Style for error banners and failure states.
    pub error: Style,
    /// Accent style for active playback / progress gauges.
    pub accent: Style,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            border: Style::default().fg(Color::DarkGray),
            border_active: Style::default()
                .fg(Color::Green)
                .add_modifier(Modifier::BOLD),
            highlight: Style::default()
                .fg(Color::Black)
                .bg(Color::Green)
                .add_modifier(Modifier::BOLD),
            title: Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
            muted: Style::default().fg(Color::Gray),
            error: Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
            accent: Style::default().fg(Color::Green),
        }
    }
}

impl Theme {
    /// Returns a monochrome theme using only terminal modifiers (no ANSI colors).
    pub fn no_color() -> Self {
        Self {
            border: Style::default(),
            border_active: Style::default().add_modifier(Modifier::BOLD),
            highlight: Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD),
            title: Style::default().add_modifier(Modifier::BOLD),
            muted: Style::default().add_modifier(Modifier::DIM),
            error: Style::default().add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
            accent: Style::default().add_modifier(Modifier::BOLD),
        }
    }

    /// Selects either [`Theme::no_color`] or [`Theme::default`] based on `no_color`.
    pub fn from_no_color(no_color: bool) -> Self {
        if no_color {
            Self::no_color()
        } else {
            Self::default()
        }
    }

    /// Creates a theme honoring the `NO_COLOR` environment variable convention.
    ///
    /// Any non-empty `NO_COLOR` value disables color output per <https://no-color.org/>.
    pub fn from_env() -> Self {
        let no_color = std::env::var_os("NO_COLOR").is_some_and(|val| !val.is_empty());
        Self::from_no_color(no_color)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_no_color_selects_expected_variant() {
        assert_eq!(Theme::from_no_color(true), Theme::no_color());
        assert_eq!(Theme::from_no_color(false), Theme::default());
    }

    #[test]
    fn no_color_theme_sets_no_foreground_or_background_colors() {
        let t = Theme::no_color();
        for style in [
            t.border,
            t.border_active,
            t.highlight,
            t.title,
            t.muted,
            t.error,
            t.accent,
        ] {
            assert_eq!(style.fg, None);
            assert_eq!(style.bg, None);
        }
    }
}
