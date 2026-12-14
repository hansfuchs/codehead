//! The tools screen: the tools codehead works with that this machine lacks, 1 row each. A row
//! with a user-level install (npm -g, brew, go, cargo) has a checkbox; a system package shows its
//! line for the owner to run (codehead never runs an install as root). `portless trust` is its
//! own question and starts off: a CA in the OS trust store is the owner's call.

use super::{KeyCode, KeyEvent, Line, Span, Style, Wizard, theme};

const TRUST: &str = "portless trust";

pub(super) struct ToolRow {
    pub name: &'static str,
    /// What codehead does without the tool.
    pub without: &'static str,
    /// The command that installs it.
    pub line: String,
    /// codehead can run `line`: 0 root.
    pub auto: bool,
    pub picked: bool,
}

/// What the screen reads of a machine: its facts, and whether portless's local CA is in the OS
/// trust store (None: 0 portless).
pub(super) type Probe = fn() -> (crate::infra::tools::Machine, Option<bool>);

pub(super) fn this_machine() -> (crate::infra::tools::Machine, Option<bool>) {
    (
        crate::infra::tools::Machine::this(),
        crate::infra::portless::ca_trusted(),
    )
}

pub(super) struct ToolsState {
    probe: Probe,
    pub rows: Vec<ToolRow>,
    pub cursor: usize,
    /// portless's local CA is in the OS trust store. None: 0 portless yet.
    pub authority: Option<bool>,
    /// The owner's yes to `portless trust`: never preset.
    pub trust: bool,
    /// The picked installs run next (their own processes: the session starts them).
    pub pending: bool,
    /// An install ran in this setup.
    pub ran: bool,
}

impl ToolsState {
    /// The missing tools of the machine PROBE reads, each install with 0 root picked.
    pub(super) fn detect(probe: Probe) -> ToolsState {
        let (machine, authority) = probe();

        let rows = machine
            .missing()
            .into_iter()
            .map(|tool| {
                let auto = machine.recipe(tool).is_some();

                ToolRow {
                    name: tool.name,
                    without: tool.without,
                    line: machine.line(tool),
                    auto,
                    picked: auto,
                }
            })
            .collect();

        ToolsState {
            probe,
            rows,
            cursor: 0,
            authority,
            trust: false,
            pending: false,
            ran: false,
        }
    }

    /// The trust question shows: the CA is not in the trust store (or portless comes now).
    fn asks_trust(&self) -> bool {
        match self.authority {
            Some(trusted) => !trusted,
            None => self.rows.iter().any(|row| row.name == "portless"),
        }
    }

    /// 0 rows, 0 question: a real run skips the screen.
    pub(super) fn complete(&self) -> bool {
        self.rows.is_empty() && !self.asks_trust()
    }

    /// The tools to install now.
    pub(super) fn picked(&self) -> Vec<&'static str> {
        self.rows.iter().filter(|row| row.picked).map(|row| row.name).collect()
    }

    /// After a run: what is missing still, 0 picks (enter goes on, never installs twice).
    pub(super) fn ran(&mut self) {
        let cursor = self.cursor;

        *self = ToolsState::detect(self.probe);
        self.rows.iter_mut().for_each(|row| row.picked = false);
        self.cursor = cursor.min(self.count().saturating_sub(1));
        self.ran = true;
    }

    fn count(&self) -> usize {
        self.rows.len() + usize::from(self.asks_trust())
    }

    /// What setup does with the tools, for the plan.
    pub(super) fn plan(&self) -> Vec<String> {
        if self.ran {
            return vec!["tools: installed in this run (codehead tools: what is found now)".into()];
        }

        let commands: Vec<&str> = self
            .rows
            .iter()
            .filter(|row| row.picked)
            .map(|row| row.line.as_str())
            .collect();

        let installs = if commands.is_empty() {
            "tools: 0 installs".into()
        } else {
            format!("tools: {}", commands.join("; "))
        };

        let trust = if self.trust {
            "portless trust: yes (its local CA into the OS trust store, asks for your password)"
        } else {
            "portless trust: no (0 change to the OS trust store)"
        };

        vec![installs, trust.into()]
    }
}

pub(super) fn key_tools(wizard: &mut Wizard, key: KeyEvent) {
    let count = wizard.tools_state.count();
    let cursor = wizard.tools_state.cursor;

    match key.code {
        KeyCode::Up => wizard.tools_state.cursor = cursor.saturating_sub(1),
        KeyCode::Down => wizard.tools_state.cursor = (cursor + 1).min(count.saturating_sub(1)),
        KeyCode::Char(' ') => toggle(wizard),
        KeyCode::Char('c') => copy_line(wizard),
        KeyCode::Char('r') => {
            wizard.tools_state = ToolsState::detect(wizard.tools_state.probe);
            wizard.harness_state.note = format!("{} missing", wizard.tools_state.rows.len());
        }
        KeyCode::Enter => {
            let work = !wizard.tools_state.picked().is_empty() || wizard.tools_state.trust;

            if work && !wizard.dry {
                wizard.tools_state.pending = true;
            } else {
                wizard.go(wizard.screen + 1);
            }
        }
        _ => {}
    }
}

fn toggle(wizard: &mut Wizard) {
    let state = &mut wizard.tools_state;

    let Some(row) = state.rows.get_mut(state.cursor) else {
        state.trust = !state.trust;
        return;
    };

    if row.auto {
        row.picked = !row.picked;
    } else {
        wizard.harness_state.note = "needs root: run it yourself (c copies the line)".into();
    }
}

fn copy_line(wizard: &mut Wizard) {
    let state = &wizard.tools_state;
    let line = state.rows.get(state.cursor).map_or(TRUST, |row| row.line.as_str());

    wizard.harness_state.note = if crate::infra::clip::copy(line) {
        format!("copied: {line}")
    } else {
        "0 clipboard".into()
    };
}

pub(super) fn draw_tools(wizard: &Wizard, lines: &mut Vec<Line<'static>>) {
    let state = &wizard.tools_state;

    if state.rows.is_empty() {
        lines.push(Line::from(vec![
            Span::styled("  ✓ ", Style::default().fg(theme::pal().success())),
            Span::styled("every tool found", theme::text()),
        ]));
    }

    for (i, row) in state.rows.iter().enumerate() {
        lines.extend(row_lines(row, i == state.cursor));
    }

    if !state.asks_trust() {
        return;
    }

    let cur = state.cursor == state.rows.len();
    let mark = if state.trust { "[x] " } else { "[ ] " };

    lines.push(Line::from(""));
    lines.push(option_line(cur, mark, TRUST, "its local CA into the OS trust store"));
    lines.push(detail_line("yes: https://*.localhost without browser warnings."));
    lines.push(detail_line("     the OS asks for your password."));
    lines.push(detail_line("no:  0 change. browsers warn; run it later yourself."));
}

/// The row of 1 tool; under the cursor: its install line too.
fn row_lines(row: &ToolRow, cur: bool) -> Vec<Line<'static>> {
    let mark = match (row.auto, row.picked) {
        (true, true) => "[x] ",
        (true, false) => "[ ] ",
        (false, _) => " ·  ",
    };

    let hint = if row.auto { "" } else { "   needs root: yours to run" };
    let mut lines = vec![option_line(cur, mark, row.name, row.without)];

    if cur {
        lines.push(detail_line(&format!("{}{hint}", row.line)));
    }

    lines
}

fn option_line(cur: bool, mark: &'static str, name: &str, what: &str) -> Line<'static> {
    let spans = vec![
        Span::raw("  "),
        Span::styled(mark, if cur { theme::text() } else { theme::muted() }),
        Span::styled(
            format!("{name:<15}"),
            if cur { theme::accent_bold() } else { theme::text() },
        ),
        Span::styled(what.to_string(), theme::muted()),
    ];

    if cur {
        super::draw::focus_line(spans)
    } else {
        Line::from(spans)
    }
}

fn detail_line(text: &str) -> Line<'static> {
    Line::from(Span::styled(format!("      {text}"), theme::muted()))
}
