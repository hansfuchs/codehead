use super::{Line, Modifier, Resolved, SequenceBar, SequenceState, Span, Style, Wait, theme};
use std::fmt::Write as FormatWrite;

impl SequenceBar {
    /// The agent card's sequence line: `◆ 4/8 implement` (a gate wait: ⏸, finished: ✓,
    /// warnings: `!2`) and its style. None: 0 sequence.
    pub(crate) fn card_line(&self) -> Option<(String, Style)> {
        card_line_sequence_bar(self)
    }
    /// The row's text and style in WIDTH columns: the steps as a strip, their titles when they fit.
    pub(super) fn bar_line(&self, width: u16) -> (Vec<Span<'static>>, Style) {
        bar_line_sequence_bar(self, width)
    }
}
/// `· round 2/3` while the run is inside a loop that went round: the current step lies between
/// a loop's target and the step (an if's else, a gate's loop) that sent it back.
fn loop_round(bar: &SequenceBar, run: &SequenceState) -> Option<String> {
    bar.nodes.iter().enumerate().find_map(|(at, node)| {
        let (target, max) = node
            .branch
            .as_ref()
            .and_then(|branch| branch.otherwise)
            .or(node.loops.as_ref().map(|(target, _, max)| (*target, *max)))?;
        let round = run.round(&node.id);

        (round > 0 && (target..=at).contains(&run.node)).then(|| format!(" · round {}/{max}", round + 1))
    })
}

/// The wait as the owner reads it after the strip, which already names the step: `gate: answer below`.
fn wait_span(run: &SequenceState) -> Option<Span<'static>> {
    let (text, color) = match run.wait.as_ref()? {
        Wait::Gate => ("gate", theme::pal().attention()),
        Wait::LoopMax => ("max rounds", theme::pal().attention()),
        Wait::Call | Wait::Action => ("your call", theme::pal().attention()),
        Wait::Budget => ("over budget", theme::pal().attention()),
        Wait::CheckMax => ("check failed 3 times", theme::pal().error()),
    };

    Some(Span::styled(
        format!("  {text}: answer below"),
        theme::fg(color).add_modifier(Modifier::BOLD),
    ))
}

pub(super) fn push_wait_and_switches(
    run: &SequenceState,
    mut spans: Vec<Span<'static>>,
    style: Style,
    bar: &SequenceBar,
) -> (Vec<Span<'static>>, Style) {
    spans.extend(wait_span(run));

    if let Some(switch) = &run.pending {
        let name = bar
            .lib
            .sequence(&switch.sequence)
            .map_or(switch.sequence.clone(), |sequence| sequence.name.clone());

        spans.push(Span::styled(
            format!("  → {name} at the next tool boundary"),
            theme::fg(theme::pal().progress()),
        ));
    }

    if let Some(switch) = &run.queued {
        let name = bar
            .lib
            .sequence(&switch.sequence)
            .map_or(switch.sequence.clone(), |sequence| sequence.name.clone());

        spans.push(Span::styled(format!("  → queued: {name}"), theme::muted()));
    }

    if !bar.warnings.is_empty() {
        spans.push(Span::styled(
            format!("  ! {}", bar.warnings.len()),
            Style::default().fg(theme::pal().error()),
        ));
    }

    (spans, style)
}

/// How much of the strip fits: every title, the current one's only, or `⏸ 4/9 title` (the card's,
/// 0 head).
#[derive(Clone, Copy, PartialEq)]
enum Fit {
    Full,
    Marks,
    Count,
}

/// The steps as 1 row: `ship · @ada  ✓ implement ─ ● review ─ ◇ checks ok`.
fn strip(bar: &SequenceBar, run: &SequenceState, fit: Fit) -> Vec<Span<'static>> {
    let mut spans = vec![Span::raw(format!("{} · @{}  ", bar.name, bar.agent))];
    let gap = if fit == Fit::Full { " ─ " } else { " " };

    // the box's title names the sequence and its agent: the count form leaves the wait room
    if fit == Fit::Count {
        let Some(node) = bar.nodes.get(run.node) else {
            return spans;
        };

        spans.clear();
        spans.push(Span::styled(
            format!(
                "{} {}/{}",
                step_mark(run, run.node, node),
                run.node + 1,
                bar.nodes.len()
            ),
            mark_style(run, run.node, node),
        ));
        spans.push(Span::styled(format!(" {}", step_label(bar, run.node)), theme::bold()));
        spans.extend(loop_round(bar, run).map(|round| Span::styled(round, theme::muted())));
        return spans;
    }

    for (i, node) in bar.nodes.iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled(gap, theme::muted()));
        }

        spans.push(Span::styled(step_mark(run, i, node), mark_style(run, i, node)));

        if i == run.node {
            spans.push(Span::styled(format!(" {}", step_label(bar, i)), theme::bold()));
            spans.extend(loop_round(bar, run).map(|round| Span::styled(round, theme::muted())));
        } else if fit == Fit::Full {
            spans.push(Span::styled(format!(" {}", node.title), theme::muted()));
        }
    }

    spans
}

/// Node I's mark in the strip: ✓ ran, – skipped or never ran (a later start, a jump), ● now
/// (⏸ waits on the owner), ahead its kind's: ◆ an agent step, as in the builder.
fn step_mark(run: &SequenceState, i: usize, node: &Resolved) -> &'static str {
    if i == run.node {
        return if run.wait.is_some() { "⏸" } else { "●" };
    }

    if i > run.node {
        return super::kind_mark(node, ("◆", Style::default())).0;
    }

    let ran = run
        .history
        .iter()
        .rev()
        .find(|past| past.node == i)
        .is_some_and(|past| past.how != "skipped");

    if ran { "✓" } else { "–" }
}

fn mark_style(run: &SequenceState, i: usize, node: &Resolved) -> Style {
    match i.cmp(&run.node) {
        std::cmp::Ordering::Equal if run.wait.is_some() => {
            theme::fg(theme::pal().attention()).add_modifier(Modifier::BOLD)
        }
        std::cmp::Ordering::Equal => theme::accent_bold(),
        std::cmp::Ordering::Less if step_mark(run, i, node) == "✓" => theme::fg(theme::pal().success()),
        _ => theme::muted(),
    }
}

/// Node I's title; a guest step names who runs it (a guest not in the roster: 0, the owner's
/// agent runs it and the warning says why).
fn step_label(bar: &SequenceBar, i: usize) -> String {
    bar.nodes.get(i).map_or_default(|node| {
        if node.agent.is_empty() || bar.absent.contains(&node.agent) {
            node.title.clone()
        } else {
            format!("{} · @{} runs it", node.title, node.agent)
        }
    })
}

/// `stopped at 4/6`: the owner stopped the run there (over budget); None: it ran to its end.
fn stopped_at(bar: &SequenceBar, run: &SequenceState) -> Option<String> {
    let last = run
        .history
        .last()
        .filter(|past| run.finished && past.how == "stopped")?;

    Some(format!("stopped at {}/{}", last.node + 1, bar.nodes.len()))
}

/// ` · 74/90 min` from 80 % of the budget on: the owner sees it coming before it trips.
fn budget_span(run: &SequenceState, now: u64) -> Option<Span<'static>> {
    let used = run.used_ms(now);
    if run.budget_ms == 0 || used * 5 < run.budget_ms * 4 {
        return None;
    }

    Some(Span::styled(
        format!(" · {}/{} min", used / 60_000, run.budget_ms / 60_000),
        theme::muted(),
    ))
}

fn card_line_sequence_bar(bar: &SequenceBar) -> Option<(String, Style)> {
    let run = bar.state.as_ref()?;
    if let Some(stopped) = stopped_at(bar, run) {
        return Some((format!("{} {stopped}", bar.name), theme::muted()));
    }

    if run.finished {
        return Some((
            format!("✓ {} finished", bar.name),
            Style::default().fg(theme::pal().success()),
        ));
    }

    let step = step_label(bar, run.node);
    let mut text = format!(
        "{} {}/{} {step}",
        if run.wait.is_some() { "⏸" } else { "◆" },
        run.node + 1,
        bar.nodes.len()
    );

    if !bar.warnings.is_empty() {
        write!(text, " !{}", bar.warnings.len()).unwrap();
    }

    // a switch at the next tool boundary
    if let Some(switch) = &run.pending {
        write!(
            text,
            " → {}",
            bar.lib
                .sequence(&switch.sequence)
                .map_or(switch.sequence.clone(), |sequence| sequence.name.clone())
        )
        .unwrap();
    }

    let style = if run.wait.is_some() {
        theme::fg(theme::pal().attention())
    } else {
        theme::fg(theme::pal().progress())
    };

    Some((text, style))
}

fn bar_line_sequence_bar(bar: &SequenceBar, width: u16) -> (Vec<Span<'static>>, Style) {
    let Some(run) = &bar.state else {
        return (
            vec![Span::raw(format!("◆ @{} · no sequence: pick one", bar.agent))],
            theme::muted(),
        );
    };
    if let Some(stopped) = stopped_at(bar, run) {
        return (vec![Span::raw(format!("{} · {stopped}", bar.name))], theme::muted());
    }

    if run.finished {
        let spans = vec![Span::raw(format!("◆ {} · finished", bar.name))];

        return push_wait_and_switches(run, spans, theme::fg(theme::pal().success()), bar);
    }

    let budget = budget_span(run, crate::engine::now_ms());

    let with_budget = |fit| {
        let mut spans = strip(bar, run, fit);

        spans.extend(budget.clone());
        push_wait_and_switches(run, spans, theme::accent(), bar)
    };

    for fit in [Fit::Full, Fit::Marks] {
        let line = with_budget(fit);
        if Line::from(line.0.clone()).width() <= usize::from(width) {
            return line;
        }
    }

    with_budget(Fit::Count)
}
