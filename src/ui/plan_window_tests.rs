use super::*;

const NOW: u64 = 100_000;

fn plan(label: &str, pct: f64, resets: u64, seen: u64) -> Window {
    Window {
        harness: "claude".into(),
        label: label.into(),
        pct,
        resets: Some(resets),
        seen: Some(seen),
        usd_per_pct: None,
    }
}

fn text(windows: &[Window], width: usize) -> String {
    heading(windows, "claude", NOW, width, width.saturating_sub(12))
        .iter()
        .map(|span| span.content.as_ref())
        .collect()
}

#[test]
fn a_wide_heading_shows_every_window_a_narrow_one_the_fullest() {
    let windows = [
        plan("five_hour", 38.0, NOW + 7200, NOW),
        plan("seven_day", 71.0, NOW + 2 * 86_400, NOW),
    ];

    let wide = text(&windows, 90);

    assert!(
        wide.starts_with("5h ") && wide.contains(" 38% used  2h    7d "),
        "{wide}"
    );
    assert!(wide.ends_with(" 71% used  2d"), "{wide}");

    let narrow = text(&windows, 40);

    assert!(narrow.starts_with("7d ") && !narrow.contains("38%"), "{narrow}");
    assert_eq!(text(&windows, 20), "", "0 cut number");
}

#[test]
fn an_old_number_says_its_age_and_a_reset_window_is_new() {
    assert!(text(&[plan("five_hour", 38.0, NOW + 60, NOW - 3 * 3600)], 60).ends_with(" 38% used · 3h ago"));
    assert!(text(&[plan("five_hour", 95.0, NOW - 1, NOW - 60)], 60).ends_with(" 0% used  new"));
    assert_eq!(text(&[], 60), "0 plan windows");
}
