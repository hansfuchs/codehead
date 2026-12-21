//! `w` on a row: why the agent did it (its thoughts), then what ran, step by step.

use ratatui::text::Span;

use super::body::Body;
use super::shell::{OUTPUT, said};
use crate::features::chat::run::{Call, Run};
use crate::ui::theme;

/// The part of the whole command of call i.
const COMMAND: usize = 70_000;
/// Lines of a command and of its output before the rest is 1 line.
const SHOWN: usize = 6;

pub(super) fn body(run: &Run, body: &mut Body<'_, '_>) {
    let count = run.calls.len();

    for (i, call) in run.calls.iter().enumerate() {
        why(run, i, body);

        let right = if count > 1 {
            format!("step {} of {count}", i + 1)
        } else {
            String::new()
        };

        body.split(vec![Span::styled("what ran", theme::muted())], &right);
        ran(call, i, body);
        body.gap();
        body.output(OUTPUT + i, call, SHOWN);
        body.gap();
    }

    why(run, count, body);
}

fn ran(call: &Call, i: usize, body: &mut Body<'_, '_>) {
    if call.command().is_empty() {
        body.deep(&said(call), theme::text());
        return;
    }

    body.long(COMMAND + i, call.command(), SHOWN);
}

/// The thoughts before call AT.
fn why(run: &Run, at: usize, body: &mut Body<'_, '_>) {
    let thoughts: Vec<&str> = run
        .thoughts
        .iter()
        .filter(|(before, _)| *before == at)
        .map(|(_, text)| text.trim())
        .collect();
    if thoughts.is_empty() {
        return;
    }

    body.label("why");
    body.deep(&thoughts.join("\n"), theme::muted());
    body.gap();
}
