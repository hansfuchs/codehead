use super::prefix::{Checkpoint, State};
use super::{
    Color, Colors, Drawn, Fold, Item, Line, Picker, Row, Run, Span, Style, Thread, UnicodeWidthStr, ask_rows,
    ask_title, badge, clock, color_of, draw_note, guard_rows, kid_rows, kid_tag, markdown, memo, metadata, sections,
    shell_rows, theme, thought_rows,
};
use crate::domain::chat::Ask;

mod owner;

/// The thread as plain rows: what every item needs, the rows so far, who spoke last and when.
struct Lines<'render> {
    thread: &'render Thread,
    colors: &'render Colors,
    roster: &'render [(String, String)],
    fold: &'render Fold<'render>,
    width: usize,
    drawn: Drawn,
    last_agent: Option<String>,
    minute: String,
}

/// The agents' message bodies of a full draw (`memo::warm_markdown`), as `draw_message_lines` lays them out.
fn line_jobs<'text>(thread: &'text Thread, colors: &Colors, width: usize) -> Vec<memo::Job<'text>> {
    thread
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Text { agent, text, .. } if !text.trim().is_empty() => {
                Some((text.as_str(), width, vec![bar("│ ", color_of(colors, agent))]))
            }
            _ => None,
        })
        .collect()
}

pub(super) fn draw_lines(
    thread: &Thread,
    width: u16,
    colors: &Colors,
    roster: &[(String, String)],
    fold: &Fold,
    ask: &Picker,
    (checkpoint, start): (Checkpoint, Option<(Drawn, State, usize)>),
) -> Drawn {
    let width = usize::from(width.max(10));

    // start from the earlier turns' rows of the last frame (`prefix`), else from the 1st item
    let (drawn, last_agent, minute, from) = match start {
        Some((drawn, State::Lines(agent, minute), from)) => (drawn, agent, minute, from),
        _ => (Drawn::default(), None, String::new(), 0),
    };

    if from == 0 {
        memo::warm_markdown(line_jobs(thread, colors, width));
    }

    let mut lines = Lines {
        thread,
        colors,
        roster,
        fold,
        width,
        drawn,
        last_agent,
        minute,
    };

    for (idx, item) in thread.items.iter().enumerate().skip(from) {
        checkpoint.mark(idx, &mut lines.drawn, || {
            State::Lines(lines.last_agent.clone(), lines.minute.clone())
        });

        lines.item(idx, item);
    }

    // the 1st open ask: below everything, its choices clickable
    if let Some(open_ask) = thread.asks.first() {
        lines.ask(open_ask, ask);
    }

    lines.drawn
}

impl<'render> Lines<'render> {
    fn item(&mut self, idx: usize, item: &Item) {
        self.drawn.starts.push(self.drawn.rows.len());

        // the owner's prompt alone is in this form
        if sections::draws_nothing(self.thread, self.fold, idx, item)
            || matches!(item, Item::Prompt { from, .. } if from != "owner")
        {
            return;
        }

        // an agent's text or run says again who spoke last
        let last = self.last_agent.take();

        match item {
            Item::Prompt { to, text, ts, .. } => {
                self.blank();
                owner::draw(&mut self.drawn, self.width, to, last.as_deref(), text, *ts);
            }
            Item::Message(message) => {
                let color = color_of(self.colors, &message.from);

                self.gap_unless(sections::follows_message(self.thread, idx));
                sections::draw_message(&self.site(idx, bar("┆ ", color)), &mut self.drawn, message, color);
            }
            Item::Text { .. } => self.text(item, last.as_deref()),
            Item::Run(run) => self.run(idx, run, last.as_deref()),
            Item::Sub { agent, sub, ts, key } => {
                let color = self.head(agent, *ts);

                sections::draw_sub(&self.site(idx, bar("│ ", color)), &mut self.drawn, *sub, *key);
            }
            Item::Kid {
                agent,
                title,
                state,
                text,
                ts,
            } => {
                let color = color_of(self.colors, agent);
                let mut head = badge(agent, color, *ts);

                head.splice(1..1, kid_tag(agent, state));
                let rows = kid_rows(title, state, text, self.width, &[bar("│ ", color)]);

                self.blank();
                self.push(head);
                self.drawn.rows.extend(rows);
            }
            Item::Shell {
                command,
                output,
                code,
                ts,
                dir,
            } => {
                let rows = shell_rows(command, output, *code, *ts, dir.as_deref(), self.width);

                self.blank();
                self.drawn.rows.extend(rows);
            }
            Item::Note(note) => draw_note(&mut self.drawn, note, self.fold, self.width),
            Item::Guard { agent, refs, later } => {
                self.drawn.rows.extend(guard_rows(agent, refs, later, self.width));
            }
            Item::House(house) => {
                sections::draw_house(&self.site(idx, Span::raw("  ")), &mut self.drawn, house);
            }
            Item::Settled { .. } => self.settled(item),
        }
    }

    fn push(&mut self, spans: Vec<Span<'static>>) {
        self.drawn.rows.push(Row::plain(Line::from(spans)));
    }

    fn blank(&mut self) {
        self.drawn.rows.push(Row::plain(Line::raw("")));
    }

    fn gap_unless(&mut self, joined: bool) {
        if !joined {
            self.blank();
        }
    }

    /// A blank row and AGENT's name row. Its color: out.
    fn head(&mut self, agent: &str, ts: u64) -> Color {
        let color = color_of(self.colors, agent);

        self.blank();
        self.push(badge(agent, color, ts));

        color
    }

    /// Where item IDX draws, BAR in front of every row.
    fn site(&self, idx: usize, bar: Span<'static>) -> sections::Site<'render> {
        sections::Site {
            thread: self.thread,
            fold: self.fold,
            item: idx,
            width: self.width,
            margin: vec![bar],
        }
    }

    /// A message under its agent's name; LAST spoke before it.
    fn text(&mut self, item: &Item, last: Option<&str>) {
        let Item::Text {
            agent,
            text,
            ts,
            thoughts,
            key,
        } = item
        else {
            return;
        };

        let color = color_of(self.colors, agent);
        let bar = [bar("│ ", color)];
        let minute = clock(*ts);

        if last == Some(agent) {
            self.blank();
            self.divider(color, &minute);
        } else {
            self.head(agent, *ts);
        }

        thought_rows(&mut self.drawn, thoughts, *key, self.fold, self.width, &bar);
        self.drawn.rows.extend(memo::markdown(text, self.width, &bar));
        self.drawn
            .rows
            .extend(metadata::needs_harness_rows(text, agent, self.roster, self.width, &[]));

        self.minute = minute;
        self.last_agent = Some(agent.clone());
    }

    /// A new minute AT under the same name: a rule with its time.
    fn divider(&mut self, color: Color, at: &str) {
        if self.minute == at {
            return;
        }

        let fill = self.width.saturating_sub(2 + at.width() + 1);

        self.push(vec![
            bar("│ ", color),
            Span::styled("─".repeat(fill), theme::line()),
            Span::styled(format!(" {at}"), theme::muted()),
        ]);
        self.push(vec![bar("│", color)]);
    }

    /// The row of RUN and what is open under it: under the agent's name, 0 rows between 2 of them.
    fn run(&mut self, idx: usize, run: &Run, last: Option<&str>) {
        let bar = bar("│ ", color_of(self.colors, &run.agent));

        if last != Some(&run.agent) {
            self.head(&run.agent, run.start);
            self.minute = clock(run.start);
        } else if !sections::follows_run(self.thread, self.fold, idx) {
            self.push(vec![bar.clone()]);
        }

        sections::draw(&self.site(idx, bar), &mut self.drawn, run);
        self.last_agent = Some(run.agent.clone());
    }

    /// An answered ask: 1 row.
    fn settled(&mut self, item: &Item) {
        let Item::Settled {
            agent,
            question,
            answer,
            allow,
            permission,
            ..
        } = item
        else {
            return;
        };

        let question = question.lines().next().unwrap_or_default();

        let text = match (permission, allow) {
            (false, _) => format!(
                "asked: {question} · answered: {}",
                answer.lines().map(str::trim).collect::<Vec<_>>().join(" ")
            ),
            (true, true) => format!("{question} · allowed"),
            (true, false) => format!("{question} · denied"),
        };

        let color = if *allow {
            theme::pal().success()
        } else {
            theme::pal().caution()
        };

        let pre = [
            bar("● ", color),
            Span::styled(format!("{agent} "), Style::default().fg(color_of(self.colors, agent))),
        ];

        self.drawn
            .rows
            .extend(markdown::plain(&text, self.width, Style::default().fg(color), &pre));
    }

    fn ask(&mut self, open_ask: &Ask, picker: &Picker) {
        let edge = theme::fg(theme::pal().attention());
        let mut title = vec![Span::styled("┃ ", edge)];

        title.extend(ask_title(self.thread, color_of(self.colors, &open_ask.agent), edge));
        self.blank();
        self.push(title);
        ask_rows(
            &mut self.drawn,
            open_ask,
            self.width,
            &[Span::styled("┃ ", edge)],
            picker,
        );
    }
}

fn bar(glyph: &'static str, color: Color) -> Span<'static> {
    Span::styled(glyph, Style::default().fg(color))
}
