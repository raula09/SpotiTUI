//! Terminal text sanitization and display-width-aware truncation utilities.

use unicode_width::UnicodeWidthChar;

/// Strips terminal escape sequences and control characters from untrusted text.
///
/// Replaces `\t`, `\n`, and `\r` with single spaces, removes ANSI CSI/OSC/DCS and
/// 2-byte ESC sequences, and drops all remaining C0/C1 control characters so that
/// untrusted API data cannot inject terminal escape sequences or break layout.
pub fn sanitize_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            skip_escape_sequence(&mut chars);
            continue;
        }

        if matches!(ch, '\t' | '\n' | '\r') {
            out.push(' ');
            continue;
        }

        if ch.is_control() {
            continue;
        }

        out.push(ch);
    }

    out
}

/// Consumes an ANSI/ECMA-48 escape sequence following an initial `\x1b` character.
fn skip_escape_sequence(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    let Some(&next) = chars.peek() else {
        return;
    };

    match next {
        // CSI: ESC [ ... final byte in 0x40..=0x7E
        '[' => {
            chars.next();
            for c in chars.by_ref() {
                if ('@'..='~').contains(&c) {
                    break;
                }
            }
        }
        // OSC / DCS / SOS / PM / APC: terminated by BEL (\x07) or ST (ESC \)
        ']' | 'P' | 'X' | '^' | '_' => {
            chars.next();
            while let Some(c) = chars.next() {
                if c == '\x07' {
                    break;
                }
                if c == '\x1b' && chars.peek() == Some(&'\\') {
                    chars.next();
                    break;
                }
            }
        }
        // Other nF / 2-byte escape sequences: intermediate 0x20..=0x2F, final 0x30..=0x7E
        _ => {
            while let Some(&c) = chars.peek() {
                chars.next();
                if ('0'..='~').contains(&c) {
                    break;
                }
                if !(' '..='/').contains(&c) {
                    break;
                }
            }
        }
    }
}

/// Sanitizes `input` and truncates it to fit within `max_width` terminal columns.
///
/// Uses [`unicode_width::UnicodeWidthChar`] to handle wide Unicode characters such as
/// CJK glyphs and emoji accurately. When truncation occurs and `max_width >= 1`,
/// appends `'…'` while staying within `max_width`. Returns an empty string when
/// `max_width == 0`.
pub fn truncate_display(input: &str, max_width: usize) -> String {
    if max_width == 0 {
        return String::new();
    }

    let clean = sanitize_text(input);
    let total_width: usize = clean
        .chars()
        .map(|ch| UnicodeWidthChar::width(ch).unwrap_or(0))
        .sum();

    if total_width <= max_width {
        return clean;
    }

    // Reserve 1 column for the trailing ellipsis character '…'.
    let budget = max_width.saturating_sub(1);
    let mut out = String::new();
    let mut used = 0usize;

    for ch in clean.chars() {
        let ch_width = UnicodeWidthChar::width(ch).unwrap_or(0);
        if ch_width == 0 && budget == 0 {
            continue;
        }
        if used + ch_width > budget {
            break;
        }
        out.push(ch);
        used += ch_width;
    }

    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use unicode_width::UnicodeWidthStr;

    #[test]
    fn sanitize_strips_ansi_csi_and_osc_sequences() {
        let input = "\x1b[31mRed Track\x1b[0m\x1b]0;Evil Title\x07 - Artist";
        assert_eq!(sanitize_text(input), "Red Track - Artist");
    }

    #[test]
    fn sanitize_strips_osc_st_and_controls_and_normalizes_whitespace() {
        let input = "\x1b]8;;https://example.com\x1b\\Link\x1b]8;;\x1b\\\nLine\t2\r\x00\u{0085}End";
        assert_eq!(sanitize_text(input), "Link Line 2 End");
    }

    #[test]
    fn truncate_returns_empty_when_max_width_is_zero() {
        assert_eq!(truncate_display("Hello", 0), "");
    }

    #[test]
    fn truncate_handles_max_width_one() {
        assert_eq!(truncate_display("Hello", 1), "…");
        assert_eq!(truncate_display("A", 1), "A");
    }

    #[test]
    fn truncate_ascii_within_and_beyond_limit() {
        assert_eq!(truncate_display("SpotiTUI", 8), "SpotiTUI");
        assert_eq!(truncate_display("SpotiTUI Player", 8), "SpotiTU…");
    }

    #[test]
    fn truncate_cjk_wide_characters_respects_display_width() {
        // Each CJK character has display width 2; "日本語テスト" is 12 columns.
        let s = "日本語テスト";
        let truncated = truncate_display(s, 5);
        assert_eq!(truncated, "日本…");
        assert!(truncated.width() <= 5);

        let exact = truncate_display("日本", 4);
        assert_eq!(exact, "日本");
    }

    #[test]
    fn truncate_emoji_respects_display_width() {
        let s = "🎵🔥🎧Music";
        let truncated = truncate_display(s, 5);
        assert!(truncated.width() <= 5);
        assert!(truncated.ends_with('…'));
    }

    #[test]
    fn truncate_sanitizes_before_measuring() {
        let s = "\x1b[32mGreen\x1b[0m";
        assert_eq!(truncate_display(s, 5), "Green");
    }
}
