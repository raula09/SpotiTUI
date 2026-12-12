//! Bottom playback status and progress bar widget.

use ratatui::layout::Rect;
use ratatui::widgets::{Block, Borders, Gauge};
use ratatui::Frame;

use crate::app::{PlaybackState, PlaybackStatus};
use crate::ui::theme::Theme;
use crate::util::truncate_display;

/// Formats milliseconds as `MM:SS`.
fn format_ms(ms: u64) -> String {
    let total_secs = ms / 1000;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins:02}:{secs:02}")
}

/// Renders the playback bar showing play status, sanitized track/artist, and progress.
pub fn render(frame: &mut Frame, area: Rect, playback: &PlaybackState, theme: &Theme) {
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Playback ")
        .border_style(theme.border);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.width == 0 || inner.height == 0 {
        return;
    }

    let status_label = match playback.status {
        PlaybackStatus::Playing => "▶ Playing",
        PlaybackStatus::Paused => "⏸ Paused",
        PlaybackStatus::Stopped => "■ Stopped",
    };

    let track_info = match (&playback.track_title, &playback.artist) {
        (Some(title), Some(artist)) => format!("{title} — {artist}"),
        (Some(title), None) => title.clone(),
        (None, Some(artist)) => artist.clone(),
        (None, None) => "Nothing playing".to_string(),
    };

    let timing = if playback.duration_ms > 0 {
        format!(
            "{} / {}",
            format_ms(playback.progress_ms.min(playback.duration_ms)),
            format_ms(playback.duration_ms)
        )
    } else {
        "00:00 / 00:00".to_string()
    };

    let raw_label = format!("{status_label} | {track_info} ({timing})");
    let label = truncate_display(&raw_label, usize::from(inner.width));

    let ratio = if playback.duration_ms > 0 {
        (playback.progress_ms.min(playback.duration_ms) as f64 / playback.duration_ms as f64)
            .clamp(0.0, 1.0)
    } else {
        0.0
    };

    let gauge = Gauge::default()
        .gauge_style(theme.accent)
        .ratio(ratio)
        .label(label);

    frame.render_widget(gauge, inner);
}
