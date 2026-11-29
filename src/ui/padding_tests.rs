use std::borrow::Cow;

use ratatui::text::{Line, Span};

use super::{spaces, width};

#[test]
fn short_runs_borrow_and_long_runs_own() {
    let short = spaces(3);
    let long = spaces(600);

    assert!(matches!(short, Cow::Borrowed("   ")));
    assert!(matches!(long, Cow::Owned(_)));
    assert_eq!(long.len(), 600);
    assert!(long.chars().all(|char| char == ' '));
}

#[test]
fn width_matches_the_line_width_for_ascii_wide_and_control_text() {
    let texts = ["plain ascii", "│ box", "wide 漢字", "tab\there", "emoji 🦀", ""];

    for text in texts {
        let line = Line::from(vec![Span::raw("ab "), Span::raw(text)]);

        assert_eq!(width(&line), line.width(), "{text:?}");
    }
}
