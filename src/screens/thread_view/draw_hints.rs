use super::header_labels::PromptHint;
use super::{Duration, Frame, Instant, Line, Modifier, Paragraph, Rect, Span, Style, View, theme, tilde};

impl View {
    /// The row under the prompt: the state of the thread's work (shell mode: its dir). 0 keys:
    /// the footer and the menu's quick tab hold them.
    pub(super) fn draw_hints(&mut self, frame: &mut Frame, hint: Rect) -> Rect {
        let shell = self.shell_mode();
        let mut state = Vec::new();

        if shell {
            shell_mode_spans(self, &mut state);
        } else {
            chat_mode_spans(self, &mut state, usize::from(hint.width));
        }

        self.layout.hint_rect = hint;
        let lead: u16 = state.iter().map(|span| span.content.chars().count() as u16).sum();

        frame.render_widget(Paragraph::new(Line::from(state)), hint);

        // the dir input: right of `in`, half the row at most
        let mut cwd_rect = Rect::default();

        if let Some(input) = self.shell_state.cwd_edit.as_mut().filter(|_| shell) {
            cwd_rect = Rect {
                x: hint.x + lead,
                width: (hint.width / 2)
                    .saturating_sub(lead)
                    .max(10)
                    .min(hint.width.saturating_sub(lead)),
                ..hint
            };
            input.render(frame, cwd_rect, true);
        }

        cwd_rect
    }
}

fn shell_mode_spans(view: &mut View, to: &mut Vec<Span<'static>>) {
    let shell_style = Style::default().fg(theme::shell());

    *to = vec![
        Span::styled("  ! shell mode", shell_style.add_modifier(Modifier::BOLD)),
        Span::styled(" · in ", theme::muted()),
    ];

    if view.shell_state.cwd_edit.is_none() {
        to.push(Span::styled(tilde(&view.shell_state.shell_cwd), theme::muted()));
    }
}

fn chat_mode_spans(view: &mut View, to: &mut Vec<Span<'static>>, width: usize) {
    to.push(Span::raw("  "));

    if view.shell_state.shell_running > 0 {
        to.push(Span::styled(
            format!("! {} running", view.shell_state.shell_running),
            Style::default().fg(theme::shell()),
        ));
        to.push(Span::styled(" · ", theme::muted()));
    }

    // where the thread works: repo ⎇ branch (worktree), per checkout
    if view
        .checkout_state
        .spots_at
        .is_none_or(|at| at.elapsed() > Duration::from_secs(3))
    {
        view.checkout_state.spots = crate::screens::thread_view::workspot::of_thread(&view.id);
        view.checkout_state.spots_at = Some(Instant::now());
    }

    let used: usize = to.iter().map(|span| span.content.chars().count()).sum();

    to.extend(crate::screens::thread_view::workspot::spans(
        &view.checkout_state.spots,
        width.saturating_sub(used + 1),
    ));
}

/// What the prompt's keys do now.
pub(super) fn prompt_hint(view: &View) -> PromptHint {
    let shell = view.shell_mode();

    if view.shell_state.cwd_edit.is_some() && shell {
        PromptHint::Directory
    } else if view.prompt.hist.is_open() {
        PromptHint::History
    } else if shell {
        PromptHint::Shell
    } else if view.prompt.input.is_empty() {
        PromptHint::Empty
    } else {
        PromptHint::Text
    }
}
