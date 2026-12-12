//! Screen layout geometry calculation for `spotitui`.

use ratatui::layout::{Constraint, Direction, Layout, Rect};

/// Computed screen regions for the main `spotitui` interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppLayout {
    /// Top header / search input bar area.
    pub header: Rect,
    /// Left library navigation sidebar area.
    pub sidebar: Rect,
    /// Right main content area.
    pub main: Rect,
    /// Bottom playback status and progress bar area.
    pub player: Rect,
    /// Single-line bottom key hint bar area.
    pub footer: Rect,
}

impl AppLayout {
    /// Splits `area` into header, sidebar, main pane, player bar, and footer regions.
    pub fn compute(area: Rect) -> Self {
        let vertical = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3),
                Constraint::Min(3),
                Constraint::Length(3),
                Constraint::Length(1),
            ])
            .split(area);

        let body = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(28), Constraint::Percentage(72)])
            .split(vertical[1]);

        Self {
            header: vertical[0],
            sidebar: body[0],
            main: body[1],
            player: vertical[2],
            footer: vertical[3],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_partitions_80x24_without_overlap() {
        let area = Rect::new(0, 0, 80, 24);
        let layout = AppLayout::compute(area);

        assert_eq!(layout.header.height, 3);
        assert_eq!(layout.player.height, 3);
        assert_eq!(layout.footer.height, 1);
        assert_eq!(
            layout.header.height
                + layout.sidebar.height
                + layout.player.height
                + layout.footer.height,
            24
        );
        assert_eq!(layout.sidebar.width + layout.main.width, 80);
    }
}
