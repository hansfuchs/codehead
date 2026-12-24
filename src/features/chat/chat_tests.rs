use super::*;
use serde_json::json;

/// The drawn rows on a test screen: (text per row, fg per cell).
fn cells(drawn: &Drawn, width: u16) -> Vec<(String, Vec<Option<Color>>)> {
    use ratatui::widgets::Paragraph;
    let height = drawn.rows.len() as u16;
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height.max(1))).unwrap();

    term.draw(|frame| {
        frame.render_widget(
            Paragraph::new(drawn.rows.iter().map(|row| row.line.clone()).collect::<Vec<_>>()),
            frame.area(),
        );
    })
    .unwrap();

    let buffer = term.backend().buffer().clone();

    (0..height)
        .map(|y| {
            (
                (0..width).map(|x| buffer[(x, y)].symbol().to_string()).collect(),
                (0..width)
                    .map(|x| Some(buffer[(x, y)].fg).filter(|color| *color != Color::Reset))
                    .collect(),
            )
        })
        .collect()
}

/// The fg of each cell of the 1st `@NAME` after row AFTER (0 match: panic).
fn mention_fg(rows: &[(String, Vec<Option<Color>>)], name: &str, after: usize) -> Vec<Option<Color>> {
    let at = format!("@{name}");

    for (text, fg) in &rows[after..] {
        if let Some(byte) = text.find(&at) {
            let x = text[..byte].chars().count();

            return fg[x..x + at.chars().count()].to_vec();
        }
    }

    panic!("0 {at}: {:?}", rows.iter().map(|row| &row.0).collect::<Vec<_>>());
}

fn event_of(agent: Option<&str>, kind: Kind) -> Event {
    Event {
        ts: 1_000_000,
        agent: agent.map(String::from),
        kind,
    }
}

pub(crate) fn turn_end(error: Option<&str>) -> Kind {
    Kind::TurnEnd {
        cost: 0.0,
        input: 0,
        output: 0,
        cache_read: 0,
        cache_write: 0,
        ctx: 0,
        window: 0,
        ms: 1,
        error: error.map(String::from),
    }
}

/// An existing file NAME in a temp dir of test TAG (attachments link only existing files).
fn attached_file(tag: &str, name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("codehead-attached-{tag}-{}", std::process::id()));

    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);

    std::fs::write(&path, b"x").unwrap();
    path
}

fn text(drawn: &Drawn) -> String {
    drawn
        .rows
        .iter()
        .map(|row| {
            row.line
                .spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect::<String>()
                .trim_end()
                .to_string()
                + "\n"
        })
        .collect()
}

/// The rows of DRAWN as drawn, 0 trim: a box's bg reaches its right end.
fn drawn_rows(drawn: &Drawn) -> Vec<String> {
    drawn
        .rows
        .iter()
        .map(|row| row.line.spans.iter().map(|span| span.content.as_ref()).collect())
        .collect()
}

/// Row I of DRAWN lies in a box: its last span on the box's bg.
fn in_box(drawn: &Drawn, i: usize) -> bool {
    drawn.rows[i]
        .line
        .spans
        .last()
        .is_some_and(|span| span.style.bg.is_some())
}

#[path = "chat_attachments_tests.rs"]
mod attachments;
#[path = "chat_boxes_tests.rs"]
mod boxes;
#[path = "chat_bubbles_tests.rs"]
mod bubbles;
#[path = "chat_colors_tests.rs"]
mod colors;
#[path = "chat_events_tests.rs"]
mod events;
#[path = "chat_folds_tests.rs"]
mod folds;
#[path = "chat_memo_tests.rs"]
mod memo;
#[path = "chat_notes_tests.rs"]
mod notes;
#[path = "chat_owners_tests.rs"]
mod owners;
#[path = "chat_sections_tests.rs"]
pub(crate) mod sections;
#[path = "chat_subthreads_tests.rs"]
mod subthreads;
#[path = "chat_thoughts_tests.rs"]
mod thoughts;
